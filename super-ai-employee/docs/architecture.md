# 系统架构设计（Architecture）

## 1. 总体拓扑：百智办公底座 × Rust Windows 桌面超级 AI 员工

`baizhi-employee`（二进制名 `bz-emp`）采用**单进程本地中枢 + 双向 MCP 桥接**架构，运行在已登录交互式桌面的正式 Windows 宿主机上：

```text
                    人类操作者（本机浏览器 / 远程安全隧道）
                                    │ HTTP (127.0.0.1:17920)
                                    │ 看屏 · 派单 · 审批 · HITL 人机验证接管
                        ┌──────────────▼──────────────┐
                        │   bz-emp Bot 2.0 单二进制    │
                        │  ├ bot-app/web (共享Runtime) │
                        │  ├ bot-runtime (9 编排服务)  │◄── bot-store (SQLite WAL 10 表)
                        │  ├ bot-policy (Tier 0~3)     │    tasks / checkpoints / events /
                        │  ├ bot-vault (AES-256-GCM)   │    approvals / human_takeovers /
                        │  └ bot-desktop/som (SoM)     │    vault / memories(FTS5) / skills
                        └─────┬─────────────────▲─────┘
                              │                 │
       [通道 A: 主动驱动]      │                 │      [通道 B: 能力赋能]
       bot-baizhi (NDJSON)    │                 │      bot-app/mcp (`bz-emp mcp`)
       run / continue / status│                 │      ToolPipeline 17 个 bzemp_* 工具
                              ▼           │
                    ┌─────────────────────┴─────┐
                    │   本地百智办公 (MonkeyAI)  │
                    │   ├ 大模型 / VLM 推理大脑  │
                    │   ├ 项目管理 / 对话窗口    │
                    │   └ 超级 AI 员工专家包     │
                    └─────────────┬─────────────┘
                                  │ 工具调用经 bz-emp 策略引擎审核后下发
         ┌────────────────────────┼────────────────────────┐
         ▼                        ▼                        ▼
 ┌───────────────┐      ┌──────────────────┐     ┌──────────────────┐
 │ Windows 桌面  │      │ 真实 Chrome/Edge │     │ 系统与软件管理    │
 │ Win32 FFI     │      │ CDP WebSocket    │     │ winget 静默安装  │
 │ SendInput     │      │ DOM / AXTree     │     │ 受控 PowerShell  │
 │ BitBlt + UIA  │      │ 独立员工 Profile │     │ 文件与工作区隔离 │
 └───────────────┘      └──────────────────┘     └──────────────────┘
```

---

## 2. 双向接入百智办公的协作闭环

### 2.1 通道 A：引擎主动驱动百智办公（`crates/bot-baizhi`）
参考并升级 `RSI-3.0/src/monkeyai_client.rs` 的实证架构：
1. **自动探测连接器**：按 `BZ_EMP_MONKEYAI_MCP` → Windows `%USERPROFILE%\.local\bin\monkeyai-mcp.exe` → Unix `$HOME/.local/bin/monkeyai-mcp` → `PATH` 顺序自动发现本机 `monkeyai-mcp`。
2. **项目与模型聚合发现**：一次 MCP 会话批量调用 `monkeyai_list_projects` + `monkeyai_list_models`（降低子进程启停开销）。
3. **长任务防重与回执兜底**：
   - 每次投递生成确定性 `queue_id`（UUIDv4）防止重复下发；
   - 遇到百智办公桌面端长会话 `512 KiB` 历史超限或偶发 `HTTP 401` 读回执异常时，不误判任务失败，自动切入本地只读 `monkeyai_status` 轮询；
   - 内置 `ActivityWatch` 活跃宽限（会话 `updated_at` 持续刷新则自动延长等待窗口）与僵死检测（连续无更新超阈值触发诊断/接管提醒）；
   - 同一任务的多个阶段优先通过 `monkeyai_continue_task` 复用同一百智办公桌面会话窗口，避免窗口泛滥。

### 2.2 通道 B：百智办公反向调用引擎桌面工具（`crates/bot-app/src/mcp/` + `crates/bot-runtime/src/tools/` + `expert/`）
- 通过 `./bz-emp pack-expert` 生成标准百智办公专家包（`expert.json` + `mcp.json` + `agent/expert.md`）；
- 安装进百智办公后，百智办公桌面端在执行任何任务时都会挂载 `bz-emp mcp` stdio 工具进程；
- 所有外部动作（看屏、点击、输入、装软件、操控浏览器、盲填凭据、发起人机验证接管）都通过 `bzemp_*` 工具流经 `bot-runtime::ToolPipeline`、确定性策略引擎（`crates/bot-policy`）与事件溯源日志（`bot-store::repo::events`），保证百智办公的大脑与底层操作系统之间有一道可审计、可暂停、可接管的强边界。

---

## 3. 感知—决策—执行—接管闭环（OODA + HITL）

单步桌面或浏览器执行遵循严格闭环：

```text
1. 感知 (Observe)
   ├─ 浏览器场景：优先 CDP 读取 URL / Title / AXTree / DOM 摘要 + 可选截图
   └─ 桌面场景：Win32 BitBlt 截屏 + UIA 控件树 → 纯 Rust SoM 编号叠加 → 输出标号图与元素表

2. 决策 (Orient & Decide — 由百智办公模型/VLM 完成)
   ├─ 对照任务目标、当前检查点与记忆库，选择下一步原子动作
   └─ 如发现人机验证 / 扫码登录 / 2FA / 支付确认 → 严禁猜测或破解，直接调用 bzemp_request_human_takeover

3. 策略门禁 (Policy Gate — 由 bz-emp Rust 引擎确定性执行)
   ├─ Tier 0/1：校验窗口/域名/预算后直接执行
   ├─ Tier 2：落盘 approvals 审批单，任务切为 waiting_approval，等待人类在控制台/CLI 放行
   └─ Tier 3：物理拦截并返回明确拒绝原因（或强制转为 waiting_human）

4. 执行与核验 (Act & Verify)
   ├─ 通过 Win32 SendInput / CDP / winget / Vault 盲填执行动作
   ├─ 写入 append-only events 审计表
   └─ 阶段完成后写入 task_checkpoints，供断点续跑
```

---

## 4. 核心数据模型（SQLite WAL · 10 张高内聚表）

全部状态落盘至 `<data_dir>/employee.db`（WAL 模式 + `PRAGMA synchronous=FULL` + `busy_timeout=8s`），零外部数据库依赖：

| 表名 | 职责 |
| :--- | :--- |
| `tasks` | 长任务主表：目标、场景类型、调度模式（`manual/interval/daily/continuous`）、状态机、预算、绑定百智办公 `project_id`/`session_id`、租约与心跳时间 |
| `task_checkpoints` | 阶段检查点：阶段号、摘要、当前 URL/窗口、截图路径、已确认产出，用于断电/重启续跑 |
| `events` | Append-only 审计事件流：记录全部感知、操作、策略判定、审批、接管、错误信息 |
| `approvals` | Tier 2 敏感操作审批单（`pending/approved/denied/expired`）与授权范围（`once/session/always`） |
| `human_takeovers` | HITL 人机验证 / 登录 / 2FA / 支付接管工单（原因分类、现场截图、窗口标题、人类处理结果） |
| `policy_rules` | 用户自定义的确定性策略规则（`deny > ask > allow`，按工具模式、风险级、目标前缀匹配） |
| `vault_items` | AES-256-GCM 密文凭据库（`alias`、允许域名/应用白名单、密文、nonce、轮换时间） |
| `memories` + `memories_fts` | 操作记忆、软件路径与避坑经验，采用 SQLite FTS5 + 自研中文 bigram 分词索引 |
| `skills` | 可复用桌面工作流 SOP（名称、触发标签、步骤清单、关联预设） |
| `baizhi_sessions` | 百智办公桌面会话台账（会话复用、活跃追踪、归档状态） |

---

## 5. 任务状态机

```text
          ┌───────────────────────────────────────────────────┐
          │                                                   ▼
       [queued] ──claim──► [running] ──Tier2触发──► [waiting_approval]
                              │  ▲                        │
                              │  └──────人类批准───────────┘
                              │
                              ├──遇人机验证/2FA/支付──► [waiting_human]
                              │  ▲                        │
                              │  └────人类完成并恢复────────┘
                              │
                              ├──全部阶段达成──► [completed]
                              ├──人类暂停/超预算──► [paused]
                              └──不可恢复错误──► [failed]
```

**关键健壮性保证**：
- 引擎重启时自动扫描残留 `running` 且租约过期的任务，按最后一条 `task_checkpoints` 恢复为可续接状态，绝不丢失上下文或盲目重复执行已完成阶段；
- 当存在未关闭的 `waiting_human` 接管工单时，桌面键鼠驱动在代码层进入 **Human-Lock 锁定态**，拒绝任何自动化键鼠输入，确保不会和正在操作鼠标键盘完成验证的人类“抢鼠标”。
