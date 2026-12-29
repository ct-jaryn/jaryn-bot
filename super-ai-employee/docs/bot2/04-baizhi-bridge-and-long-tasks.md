# 04 · 百智办公双向桥接与长任务编排设计

本文档定义 Bot 2.0 的 **L3 层**（`crates/bot-baizhi` 与 `crates/bot-runtime::orchestrator`）：如何以本地**百智办公（MonkeyAI）**为智能底座，稳定、抗中断地驱动跨小时/跨天的正式 Windows 桌面长任务。

---

## 1. 双向桥接架构（Dual-Bridge）

```mermaid
sequenceDiagram
    participant U as 人类操作者 (Web/CLI)
    participant RT as bot-runtime (编排与管线)
    participant BZ as bot-baizhi (NDJSON客户端)
    participant MA as 本地百智办公 (MonkeyAI)
    participant MCP as bot-app (bz-emp mcp)
    participant OS as Windows桌面 / Chrome CDP

    U->>RT: 创建并启动长任务 (关联正式项目与模型)
    RT->>BZ: dispatch_or_continue(queue_id, reuse_session_id, prompt)
    BZ->>MA: monkeyai_run_task / monkeyai_continue_task (desktop-native)
    loop 多步 OODA 执行
        MA->>MCP: tools/call (bzemp_screen_capture / browser / mouse / software...)
        MCP->>RT: ToolPipeline::invoke (策略评估 + Human-Lock + 执行 + 审计)
        RT->>OS: Win32 / UIA / CDP / winget
        OS-->>RT: 观测画面 / DOM / 执行结果
        RT-->>MCP: 脱敏结果 (<untrusted_screen_data> 包裹)
        MCP-->>MA: JSON-RPC 响应
        MA->>MCP: bzemp_task_checkpoint (落盘里程碑进度与心跳)
    end
    alt 回执正常返回
        MA-->>BZ: session_id + 文本回复
    else 命中 512 KiB 历史截断或 HTTP 401
        MA-->>BZ: isError=true, delivered=true, session_id
        BZ->>MA: 轮询只读 monkeyai_status (ActivityWatch 动态宽限)
    end
    BZ-->>RT: 本轮执行收口，更新任务状态与下次定时触发
```

---

## 2. `crates/bot-baizhi` 5 子模块协议规格

彻底拆分 1.0 中 567 行的 `monkeyai.rs`，消除 `#[allow(clippy::too_many_arguments)]`（统一改用 `DispatchRequest` 具名请求体）：

| 子模块 | 职责 | 关键健壮性保证 |
| :--- | :--- | :--- |
| `locator.rs` | 跨平台发现 `monkeyai-mcp` | 优先级：`BZ_EMP_MONKEYAI_MCP` → `RSI_MONKEYAI_MCP` → Windows `%USERPROFILE%\.local\bin\monkeyai-mcp.exe` → Unix `$HOME/.local/bin/monkeyai-mcp` → `PATH` |
| `transport.rs` | NDJSON stdio 批量会话 | 一次子进程启动完成 `initialize` + 多条 `tools/call`，严格超时强杀子进程防僵尸进程残留 |
| `codec.rs` | 响应解码与容错识别 | 同时兼容 `structuredContent`、JSON 文本与 `key: value --- output ---` 回退格式；当 `delivered=true` 且含有效 `session_id` 时，将 `exceeded 512 KiB` / `native read HTTP 401` 标记为 `receipt_fallback=true`，避免长任务误判失败 |
| `watcher.rs` | 活跃宽限与僵死监测 | 轮询本地只读 `monkeyai_status`（永不撞 512 KiB）；连续 2 次观测 `idle` 才确认收口防抖；`updated_at` 持续刷新自动动态宽限（+300s/次，不超过硬顶），长期无更新触发 `WaitIdleOutcome::Stalled` |
| `dispatcher.rs` | 业务派单与会话窗口复用 | 每次投递携带唯一 UUIDv4 `queue_id` 防重发；任务已绑定 `baizhi_session_id` 时自动走 `monkeyai_continue_task` 复用同一桌面窗口；派单前检查同项目活跃桌面会话，杜绝并发叠单 |

### 具名请求体设计（消除多参数函数）
```rust
pub struct DispatchRequest<'a> {
    pub bin: &'a str,
    pub transport: TransportMode, // DesktopNative | Cli
    pub project_id: Option<&'a str>,
    pub project_name: Option<&'a str>,
    pub reuse_session_id: Option<&'a str>,
    pub cwd: Option<&'a str>,
    pub model: Option<&'a str>,
    pub prompt: &'a str,
    pub context: &'a str,
    pub timeout_secs: u64,
}
```

---

## 3. 长任务状态机与 9 个高内聚编排子服务

### 3.1 严格强类型状态机（`bot_core::TaskStatus`）

```mermaid
stateDiagram-v2
    [*] --> queued: 创建任务
    queued --> running: dispatch_svc 领取租约
    running --> waiting_approval: 触发 Tier 2 敏感操作
    waiting_approval --> queued: 人类批准 (once/session/always)
    waiting_approval --> paused: 人类拒绝
    running --> waiting_human: 遇人机验证 / 扫码 / 2FA / 支付
    waiting_human --> queued: 人类完成操作并解除 Human-Lock
    running --> paused: 触达预算上限 / 人类手动暂停 / 启动租约自愈
    paused --> queued: 人类恢复
    running --> completed: 达成验收目标且无下次定时
    running --> queued: 本轮完成且存在 next_due 定时计划
    running --> failed: 连续失败达到 max_failures 熔断
```

### 3.2 `bot-runtime::orchestrator` 9 子服务职责边界
替代 1.0 中 856 行的巨石 `orchestrator.rs`，每个文件严格 ≤ 220 行：

| 子模块 | 单一职责 | 核心规则 |
| :--- | :--- | :--- |
| `task_svc.rs` | 任务创建、预设导入、查询、详情聚合、暂停/恢复 | 校验 `schedule` 与 `budget` 合法性；支持 `create_task_from_preset` 一键沉淀 SOP；详情一次性组装最新 5 条检查点、待批单与开放接管单 |
| `checkpoint_svc.rs` | 阶段检查点落盘、心跳续租与预算护栏 | 每次写入递增 `steps_used` 并刷新 `lease_expires`；当 `steps_used >= max_steps` 自动切为 `paused` 熔断防空烧 |
| `approval_svc.rs` | Tier 2 审批单创建与人类决议 | 同任务同工具同目标 `pending` 单自动去重复用；`once` 批准经 `WHERE status='approved'` 原子消费为 `consumed` 防并发重放 |
| `hitl_svc.rs` | HITL 人工接管发起与解除 | 同任务已有 `open` 接管单时幂等复用；截图文件名经 `sanitize_filename_token` 清洗；异步发 Webhook 防阻塞；解除后按剩余工单实时计算 `human_lock_active` |
| `prompt_builder.rs` | 派单上下文装配 | 按固定模板拼接：任务目标 + 最新检查点断点 + 匹配技能 SOP + FTS5 命中的 Top-5 历史记忆 + 宪法 4 条执行铁律 |
| `dispatch_svc.rs` | 进程内去重派单与结果收口 | `ACTIVE_TASKS` RAII 守卫；并发守卫先于租约抢占执行防任务卡死；512 KiB 兜底轮询若僵死/超时自动安全暂停而非误标完成 |
| `scheduler.rs` | 定时触发计算与后台调度循环 | 支持 `manual` / `daily`（东八区 HH:MM）/ `interval` / `continuous`；存在开放 Human-Lock 时自动让路不抢桌面 |
| `recovery.rs` | 崩溃/断电启动自愈 | 启动扫描 `status='running'` 且租约过期任务，保留最后一条检查点安全回退为 `paused` 并写入 `task.boot_recovered` 审计事件 |
| `skill_svc.rs` | 技能 SOP 与百智会话台账管理 | 提供技能增删查与百智桌面会话列表/归档管理 |

---

## 4. 技能 SOP 与长期操作记忆（FTS5 + 中文 Bigram）

1. **内置与自定义技能 SOP（`skills` 表 + `presets/`）**：
   - 启动时幂等预置 3 套标准桌面 SOP：`windows-software-install`、`browser-cdp-research`、`compliant-account-ops`；
   - Bot 2.0 在 `prompt_builder.rs` 中根据任务 `category` 自动注入匹配技能的步骤骨架，降低长任务发散与走弯路概率。
2. **记忆检索策略（`bot-store::repo::memory`）**：
   - 写入记忆时自动计算连续汉字 2-gram 存入 `bigrams` 列并同步至 `memories_fts`（`unicode61`）；
   - 检索优先走 FTS5 `BM25` 排序，无命中时自动降级 `LIKE` 模糊兜底；每轮派单最多注入 5 条高相关记忆，严格控制上下文体积。
