# 07 · 双大脑可插拔架构（自有 LLM/VLM + 百智办公可选接入）与不断链自治设计

> **状态标记**：`Bot 2.1 演进设计（Phase 6 / Phase 9 目标架构）`  
> **与 v2.0.0 现状关系**：v2.0.0 仅实现了通过 `bot-baizhi` 强绑定外部 `monkeyai-mcp` 作为唯一大脑；本设计将**百智办公重构为可选大脑与外部能力插件**，同时原生补齐**自有 LLM/VLM 多模态大脑**与**跨天不断链目标自治循环**，彻底消除“无百智不能跑”或“有自有大模型却接不进来”的耦合限制。

---

## 1. 设计目标与核心原则

1. **有自有大模型时自主直连**：用户只需配置任意 OpenAI Chat Completions 兼容接口（DeepSeek / Qwen-VL / Gemini / OpenAI / 本地 Ollama 或 vLLM），`bz-emp` 即可独立完成视觉看屏、目标拆解、自主思考探索、工具调用与反思续跑，**零百智办公依赖**。
2. **无自有大模型时平滑借脑百智办公**：若用户未配置 LLM API Key，系统自动发现并回退至本地 `monkeyai-mcp`（百智办公大脑），保持与 v2.0.0 完全一致的零配置开箱体验。
3. **百智办公兼作可选能力插件（Hybrid 模式）**：当用户同时拥有自有 LLM/VLM 与百智办公时，可由自有 VLM 担任主思考大脑，将百智办公作为按需调用的外部能力工具（例如读取百智项目上下文、委托特定代码/文档子任务）或主模型限流/超预算时的熔断备用大脑。
4. **视觉与长目标不断链**：补齐真多模态视觉闭环（截图压缩 + 帧差去重 + 原生 `image_url` / MCP `image` 块），引入持久化 `GoalGraph`（目标树状态机）、60s 短周期心跳租约与分层错误自愈，确保类似“持续运营本人微博账号”的跨天任务不中断。
5. **严守防臃肿与轻量化铁律**：延续 `02-modularity-and-anti-bloat.md` 规范——新增 `crates/bot-brain`（L3，与 `bot-baizhi` 平级），单文件 ≤ 300 行、单函数 ≤ 60 行、零重型运行时（复用 `ureq + rustls` 同步轻量 HTTP，不引入 Tokio 与本地推理重引擎）。

---

## 2. 双脑架构全景（5 层 DAG 增量演进）

```mermaid
flowchart TD
    subgraph L4["L4 接入层 (bot-app)"]
        APP["CLI / Web 控制台 / stdio MCP"]
    end

    subgraph L3["L3 大脑路由与编排层"]
        RT["bot-runtime (ToolPipeline / GoalGraph / 编排与调度)"]
        BRN["bot-brain (BrainRouter + NativeLlmBrain + VisionPipeline)"]
        BZ["bot-baizhi (可选: BaizhiBrainAdapter + 百智外部能力工具)"]
    end

    subgraph L2["L2 Windows 感知与拟人执行层"]
        DT["bot-desktop (Win32 / UIA / SoM / HumanizedInputEngine / Virtual HID)"]
        BR["bot-browser (真实 Chrome/Edge CDP)"]
    end

    subgraph L1["L1 持久化、认知记忆与安全治理层"]
        ST["bot-store (SQLite WAL: 任务 / GoalGraph / 四层认知记忆)"]
        PL["bot-policy (Tier 0~3 + 分级后台策略 + Human-Lock)"]
        VT["bot-vault (AES-256-GCM + Windows DPAPI)"]
    end

    subgraph L0["L0 契约内核 (bot-core)"]
        CORE["BrainRequest / BrainStep / GoalNode / InputIntent / ToolSpec"]
    end

    APP --> RT
    RT --> BRN
    RT --> BZ
    RT --> DT
    RT --> BR
    RT --> ST
    RT --> PL
    RT --> VT
    BRN --> CORE
    BZ --> CORE
```

> **DAG 零破坏声明**：`bot-brain` 与 `bot-baizhi` 同属 L3，**两者互相零依赖**，统一通过 `bot-core` 中的 `BrainProvider` Trait 解耦，由 `bot-runtime` 的 `BrainRouter` 在装配期统一编排与故障切换。

---

## 3. 核心契约设计（`bot-core` + `bot-brain`）

### 3.1 `BrainProvider` 统一抽象（位于 `bot-core/src/brain.rs`）

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrainMode {
    /// 仅使用自有 LLM/VLM API 直连，不依赖百智办公
    NativeLlm,
    /// 未配置自有模型时，回退使用本地百智办公作为大脑
    BaizhiFallback,
    /// 自有 LLM/VLM 为主脑；百智办公挂载为可选能力工具与备用脑
    Hybrid,
    /// 自动探测：有可用 LLM Key 则 NativeLlm（若同时检测到百智则 Hybrid），否则 BaizhiFallback
    Auto,
}

#[derive(Debug, Clone)]
pub struct BrainCapabilities {
    pub supports_vision: bool,        // 是否支持原生图像输入 (image_url)
    pub supports_tool_calling: bool,  // 是否支持结构化 Function/Tool Calling
    pub supports_streaming: bool,     // 是否支持 SSE 流式输出
    pub max_context_tokens: u32,
}

pub trait BrainProvider: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> BrainCapabilities;
    fn health_check(&self) -> anyhow::Result<BrainHealth>;
    /// 执行一轮有界思考与行动推进（支持中途被 Human-Lock / Cancel 立即中断）
    fn run_cycle(&self, req: &BrainCycleRequest, sink: &dyn CycleEventSink) -> anyhow::Result<BrainCycleOutcome>;
}
```

### 3.2 三种大脑运行模式对照

| 配置场景 | 实际生效模式 | 主大脑 | 百智办公角色 | 适用人群 |
| :--- | :--- | :--- | :--- | :--- |
| 配了 `BZ_EMP_LLM_API_KEY`（无百智） | `NativeLlm` | `NativeLlmBrain`（内置多模态 ReAct 循环） | 完全不启动，零依赖 | 仅用自有模型 API 的独立用户 |
| 未配 LLM Key（本机已装百智） | `BaizhiFallback` | `BaizhiBrainAdapter`（复用 `bot-baizhi`） | 外部主大脑（经 `bz-emp mcp` 回调工具） | 无独立 API Key、复用百智办公额度的用户 |
| 同时配了 LLM Key + 已装百智 | `Hybrid` | `NativeLlmBrain`（支持按任务覆写指定百智） | ① 可选能力工具 `bzemp_baizhi_delegate`；② 主脑连续失败熔断时的可选备脑 | 追求自有视觉大模型高频操作 + 复用百智办公知识/生态的用户 |
| 两者均未配置 | `Degraded` | 无自动大脑（Web/CLI 手动工具与审批仍可用） | 未连接 | `bz-emp doctor` 给出明确配置引导 |

### 3.3 `crates/bot-brain` 内部模块划分（严守 ≤ 300 行红线）

| 模块文件 | 单一职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/config.rs` | `BrainConfig` / `LlmProfile` 加载（支持多模型档位：`fast` 轻量思考、`vision` 视觉看屏、`reasoner` 复杂规划） | ≤ 160 |
| `src/http_llm.rs` | 基于 `ureq`（开启 `rustls` TLS）的 OpenAI 兼容 `/chat/completions` 客户端、指数退避重试与用量统计 | ≤ 220 |
| `src/vision_pipe.rs` | 视觉帧管线：缩放（默认长边 ≤ 1280px）、JPEG/WebP 压缩、dHash 帧差去重（画面变化 < 阈值不重复发图）、Token 预算记账 | ≤ 180 |
| `src/agent_loop.rs` | 内置 **Plan → Observe → Act → Verify → Reflect** 自主循环；工具直调 `ToolPipeline`（不经过外部 stdio 往返）；支持中途 Human-Lock 立即挂起 | ≤ 240 |
| `src/compactor.rs` | 工作记忆滚动压缩：将早期多步观测与工具结果结构化摘要写入 `user/assistant` 延续上下文（彻底杜绝摘要被 `system` 过滤丢弃） | ≤ 150 |
| `src/router.rs` | `BrainRouter`：按 `BrainMode`、任务级 `brain_override` 与熔断健康度选择 `NativeLlmBrain` 或 `BaizhiBrainAdapter` | ≤ 140 |

### 3.4 配置文件预留（`<data_dir>/brain.toml` + 环境变量覆写）

```toml
[brain]
mode = "auto"                    # auto | native_llm | baizhi_fallback | hybrid
fallback_to_baizhi_on_quota = true
enable_baizhi_capability_tool = true

[brain.llm]
# 主决策/日常执行模型（支持 DeepSeek / Qwen / OpenAI / Gemini OpenAI-compat / 本地 Ollama）
base_url = "https://api.openai.com/v1"
api_key_env = "BZ_EMP_LLM_API_KEY"
model = "gpt-4o-mini"
timeout_secs = 90
max_retries = 3

[brain.vision]
# 可选独立视觉模型（留空则复用 brain.llm；纯文本模型作主脑时可单独配便宜 VLM 看屏）
enabled = true
base_url = ""
api_key_env = "BZ_EMP_VISION_API_KEY"
model = ""
max_image_width = 1280
jpeg_quality = 75
frame_diff_threshold = 0.03      # dHash 差异 < 3% 时跳过重复传图，大幅省 Token

[brain.baizhi]
# 百智办公可选接入配置（仅在 baizhi_fallback / hybrid 模式或显式调用时激活）
enabled = true
bin_path = ""                    # 空则自动探测 monkeyai-mcp.exe
default_project_id = ""
default_model = ""
```

> **安全与依赖顺带收益**：由于 `bot-brain` 为 `ureq` 开启了纯 Rust `rustls` TLS（仍保持零 OpenSSL 外部 DLL 依赖），`bot-runtime::orchestrator::hitl_svc` 发送飞书/企业微信/钉钉 `https://` Webhook 通知静默失败的 v2.0.0 历史缺陷也将一并根除。

---

## 4. 真多模态视觉闭环（修复“睁眼瞎”短板）

### 4.1 两种大脑的统一视觉交付
1. **自有大脑（`NativeLlmBrain`）**：当 `bzemp_screen_capture` 或 `bzemp_browser_action(screenshot)` 落盘 PNG 后，`vision_pipe.rs` 自动生成压缩帧并附加为 OpenAI 多模态消息块（`{"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,...", "detail": "auto"}}`），同时附带结构化 UIA/DOM 文本摘要，保证模型**既看得见画面又能精准选中元素**。
2. **百智办公模式（`bz-emp mcp`）**：升级 `crates/bot-app/src/mcp/stdio.rs`，当工具返回包含 `screenshot_path` 且配置开启 `mcp_inline_image = true` 时，按 MCP 标准协议同时返回 `{"type": "text", ...}` 与 `{"type": "image", "data": "<base64>", "mimeType": "image/jpeg"}` 两个内容块，不再强迫宿主自己去猜本地路径读图。

### 4.2 低算力低 Token 节流策略
- **结构化优先（Structured-First）**：浏览网页优先读精简 DOM / AXTree，仅在视觉排版检查、Canvas、自绘客户端或元素定位失败时触发截图传 VLM；
- **帧差门控（dHash）**：相邻两步截屏感知哈希汉明距离小于阈值时，只回传 `"screen_unchanged": true` 与耗时，不重传整张图片；
- **双模型路由**：支持“高性价比 VLM 看画面 + 强推理文本模型定计划”，或单多模态模型一体化执行，由 `brain.toml` 自由搭配。

---

## 5. 跨天不断链长任务自治引擎（Goal Graph）

传统单轮/单会话 Agent 在跨小时或跨天任务（例如“持续运营本人微博账号”）中极易中断，根因是：**无持久目标图、长租约重启失联、单次报错直接挂死、后台审批策略“一刀切”**。Bot 2.1 在 `bot-runtime` 与 `bot-store` 中引入 **Goal Graph（目标图）+ 自愈驱动循环**。

### 5.1 宏目标拆解与持久状态树

新增 2 张高内聚表（严守零空表原则，仅在 Phase 9 落地时迁入 `bot-store`）：
- `goal_nodes`：把一个宏目标（Root Goal）持久化为多阶段有向图节点（`node_id`, `task_id`, `parent_id`, `phase_kind`, `objective`, `acceptance_criteria`, `status`, `cadence_json`, `retry_count`, `next_wake_at`, `summary_json`）；
- `goal_reflections`：每次子阶段完成或失败后生成的结构化反思记录（`observed_outcome`, `gap_analysis`, `next_adjustment`, `metrics_json`），下次唤醒自动注入工作记忆。

```mermaid
flowchart TD
    G["Root Goal: 持续运营本人微博账号"] --> N1["Phase 1: 热点与领域情报采集 (每4h)"]
    G --> N2["Phase 2: 选题规划与去重校验 (每日)"]
    N1 --> N2
    N2 --> N3["Phase 3: 图文草稿生成与浏览器预览"]
    N3 --> N4{"发布闸门 (按策略)"}
    N4 -- "自动白名单 / 人类批准" --> N5["Phase 4: 合规发布并记录回读链接"]
    N4 -- "遇登录扫码 / 人机验证" --> H["HITL 冻结 + Webhook 通知真人"]
    H -- "真人解除 Human-Lock" --> N3
    N5 --> N6["Phase 5: T+2h / T+24h 阅读互动采集与策略复盘"]
    N6 -- "写入认知记忆与次日调优" --> N2
```

### 5.2 不断链五大工程保障（逐项修复审计发现的断链点）

| 传统断链原因 | v2.0.0 现状短板 | Bot 2.1 根治设计 |
| :--- | :--- | :--- |
| **进程崩溃 / 电脑重启后卡死** | 初始租约 3600s，未过期重启不触发恢复 | 改为 **60s 短心跳续租**（每步或后台心跳线程每 20s 续期）；启动恢复扫描 `lease_expires < now()` 秒级切回 `queued` 并自动续跑，无需人工重派 |
| **单次网络抖动或 UI 改版直接停摆** | 派单异常一次即转 `paused` 等人工 | 建立 **4 类故障分诊**：① 瞬态网络/模型 429 → 指数退避自动重试（10s/30s/120s）；② 元素定位漂移 → 切视觉兜底 + `Reflect` 重规划（最多 3 次）；③ 登录过期/验证码/风控 → 转 `waiting_human` 走 HITL；④ 连续触顶或 Tier 3 → 安全暂停并推通知 |
| **上下文爆窗或压缩丢记忆** | Bot 1.x 摘要被过滤；Bot 2.0 依赖外部会话窗口 | 内置 `compactor.rs` 按阶段节点收口：每完成一个 `goal_node` 自动将执行细节蒸馏进**情景记忆**（见 `09`），工作上下文仅保留 `Root Goal + 当前子目标 + 最近 6 步 + 历史反思摘要` |
| **预算与墙钟失控** | `max_wall_secs` 在代码中未强制执行 | 在 `agent_loop.rs` 与 `scheduler.rs` 真实校验单轮 `max_wall_secs`、每日 `max_tokens`/`max_cost_usd` 与单平台每日发帖频控；达到日配额自动休眠到次日窗口而非标记 `failed` |
| **后台自治策略“全拒或全放”两难** | `is_background` 未在生产路径透传 | 生产调度线程严格传入 `is_background = true`，并允许按任务绑定细粒度预批策略包（例如：`account_ops_readonly` 自动放行浏览/采集/草稿保存；公开发布按用户选择走 Tier 2 审批或显式时段白名单） |

---

## 6. 百智办公作为可选能力插件的接入规格

当处于 `Hybrid` 模式（自有 LLM 为主脑）时，`bot-baizhi` 不再强占调度主权，而是向 `ToolPipeline` 注册 1 个受控可选工具（仅在 `brain.baizhi.enabled == true` 且探测到 `monkeyai-mcp` 时注册）：

- **`bzemp_baizhi_delegate`（Tier 1/2 可配）**：允许自有大脑把某个明确子任务（如“利用百智办公已配置的企业知识库/代码工作区生成一段调研简报”）委派给本地百智办公，复用 `bot-baizhi` 成熟的 512 KiB 回执兜底与并发防重派机制，拿回结构化结果后继续由自有大脑推进后续 Windows 操作。
- **零侵入退化**：若用户机器上**根本未安装百智办公**，`bz-emp doctor` 仅将其标为 `optional: not_installed`（不报红错），系统 100% 正常运行在 `NativeLlm` 模式。
