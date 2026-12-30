# 06 · Bot 2.0 / 2.1 分阶段研发计划与验收里程碑

本文档是 **Bot 2.0（v2.0.0 5 层 9 Crate 基线，Phase 0 → Phase 5）** 与 **Bot 2.1（双脑自主化 · 拟人全虚拟键鼠 · 轻量四层认知记忆 · 跨天不断链目标，Phase 6 → Phase 9）** 的可执行研发路线图。**每个 Phase 结束必须达成独立的编译全绿、测试全绿与防臃肿门禁通过，严禁半成品跨阶段堆积。**

---

## 1. 阶段总览与依赖关系

```mermaid
flowchart LR
    P0["Phase 0: 骨架与门禁 (已完成)"]
    P1["Phase 1: L0/L1 核心 (已完成)"]
    P2["Phase 2: L2 桌面与CDP (已完成)"]
    P3["Phase 3: L3 桥接与管线 (已完成)"]
    P4["Phase 4: L4 CLI/MCP/Web (已完成)"]
    P5["Phase 5: v2.0.0 Windows真机与CI验收"]
    P6["Phase 6: 双脑解耦 + 自有VLM大脑 + TLS修复"]
    P7["Phase 7: 拟人动力学 + 全虚拟化HID键鼠"]
    P8["Phase 8: 四层轻量认知记忆 + 原生COM UIA + 磁盘GC"]
    P9["Phase 9: GoalGraph不断链自治 + 微博运营真机验收"]

    P0 --> P1 --> P2 --> P3 --> P4 --> P5
    P5 --> P6
    P5 --> P7
    P6 --> P8
    P6 --> P9
    P7 --> P9
    P8 --> P9
```

---

> **当前落地状态（v2.1.0）**：Bot 2.0（Phase 0 ~ Phase 5）与 Bot 2.1 全部四阶段代码开发（Phase 6 双脑自主大脑 + Phase 7 拟人动力学与 UMDF2 VHF 虚拟 HID 套件 + Phase 8 四层轻量认知记忆/磁盘 GC/Windows 五项加固 + Phase 9 `GoalGraph` 目标树/4 类故障分级/控制台与 CLI 升级）已全部落地并通过本地与 `windows-latest` CI 门禁；仅剩需在交互式 Windows 10/11 物理桌面手工演练的真机体验验收项（如测试签名安装 `bz-vhid` 驱动、实测微博/百智真实界面流）。

---

## 2. 分阶段 WBS 任务清单与验收标准（DoD）

### Phase 0：Workspace 骨架与防臃肿门禁先行（已完成 ✅）
- **前置**：本套 `docs/bot2/` 文档经用户评审定稿（已完成）。
- **核心任务**：
  1. 落盘根级 `[workspace]` `Cargo.toml`（统一 `[workspace.dependencies]`，锁定与离线缓存 100% 兼容的版本）；
  2. 创建 9 个 Crate 的目录与最小 `Cargo.toml` 声明（固化 L0 → L1/L2 → L3 → L4 依赖矩阵）；
  3. 编写自动化架构门禁脚本 `scripts/check-arch.py`（实现文件 ≤ 300 行、函数 ≤ 60 行、参数 ≤ 6、DAG 依赖矩阵、SQL 泄漏检查、工具清单与文档一致性检查）；
  4. 更新 `scripts/build-unix.sh` 与 `scripts/build-windows.ps1`，将 `check-arch.py` 设为构建前置必跑项。
- **Definition of Done**：
  - `python3 scripts/check-arch.py` 可独立运行并正确识别违规样例（附自测断言）；
  - `cargo metadata --offline --no-deps` 成功输出 9 个 Workspace 成员。

---

### Phase 1：L0 契约内核与 L1 存储/策略/安全拆分（已完成 ✅）
- **核心任务**：
  1. **`crates/bot-core`**：迁出强类型 ID（`TaskId`/`ApprovalId`/`TakeoverId`/`SessionId`）、东八区时间算法、`RiskTier`/`PolicyDecision`、`desktop_types` 及核心 `ToolHandler`/`ToolSpec` Trait；
  2. **`crates/bot-store`**：拆出 `conn.rs`、`migrations.rs`（10 表 + 3 预设技能）与 9 个独立 `repo/*.rs`（所有 SQL 收敛于此，零泄漏）；
  3. **`crates/bot-policy`**：拆出 `tier3_guard.rs`、`shell_classify.rs`、`glob.rs`、`evaluator.rs`（无状态纯核心 + `PolicyStore` Trait）；
  4. **`crates/bot-vault`**：拆出 `keystore.rs`、`cipher.rs`（`EphemeralSecret` Drop 清零）、`domain_guard.rs`、`service.rs`；
  5. 为 4 个 Crate 分别编写独立单元测试（涵盖原 `t01`~`t04` 全部断言并新增 `TaskStatus` 状态机枚举与 `FakePolicyStore` 边界单测）。
- **Definition of Done**：
  - `RUSTFLAGS="-D warnings" cargo test --offline -p bot-core -p bot-store -p bot-policy -p bot-vault` 退出码 `0`；
  - `check-arch.py` 对 L0/L1 全绿（单文件 ≤ 300 行、单函数 ≤ 60 行、零跨层依赖）。

---

### Phase 2：L2 正式 Windows 桌面与真实浏览器引擎升级（已完成 ✅）
- **核心任务**：
  1. **`crates/bot-desktop`**：
     - 迁移 `driver.rs`、`som.rs`、`mock.rs`；
     - 将原 715 行 `win32.rs` 按单一职责彻底拆为 `win32/{mod,ffi,capture,input,window,uia,software,shell}.rs`（8 文件）；
     - 落地 2.0 关键增强：**长文本剪贴板安全写入 + 还原**、`QueryFullProcessImageNameW` 真实进程名提取、PowerShell 强制 UTF-8 输出编码、局部窗口抓屏支持；
  2. **`crates/bot-browser`**：
     - 拆为 `detect.rs`、`session.rs`、`cdp.rs`、`dom_scripts.rs`、`actions.rs`；
     - 落地 2.0 关键增强：CDP WebSocket 读写超时保护、多标签 `new_tab`/`close_tab`、严格禁止 `file://` 与 `javascript:` 导航；
  3. 编写 `bot-desktop` 与 `bot-browser` 单元测试（覆盖多屏负偏移坐标、键码映射、UIA 单对象/数组解析、SoM PNG 输出、本地环回 WebSocket CDP 通信）。
- **Definition of Done**：
  - `RUSTFLAGS="-D warnings" cargo test --offline -p bot-desktop -p bot-browser` 退出码 `0`；
  - 对 `win32/` 8 文件逐行完成 FFI ABI 与 `-D warnings` 静态审查；
  - `check-arch.py` 对 L2 全绿（`win32/ffi.rs` ≤ 350 行，其余 ≤ 300 行）。

---

### Phase 3：L3 百智双向连接与插件化运行时重构（已完成 ✅）
- **核心任务**：
  1. **`crates/bot-baizhi`**：拆为 `locator.rs`、`transport.rs`、`codec.rs`、`watcher.rs`、`dispatcher.rs`，用 `DispatchRequest` 结构体取代多参数函数签名，零 `#[allow(clippy::too_many_arguments)]`；
  2. **`crates/bot-runtime`**：
     - 实现 `ToolHandler` + `ToolPipeline`（统一策略评估、Human-Lock 阻断、Tier 2 审批挂起、脱敏审计）；
     - 按 7 大能力域拆分 17 个工具 Handler（`tools/{desktop,browser,software,vault,task,memory,hitl}.rs`）；
     - 将原 856 行 `orchestrator.rs` 拆为 9 个小服务（`task_svc` / `checkpoint_svc` / `approval_svc` / `hitl_svc` / `prompt_builder` / `dispatch_svc` / `scheduler` / `recovery` / `skill_svc`）；
     - 在 `prompt_builder` 中自动按任务类别注入匹配技能 SOP；
  3. 下沉并扩展单元测试（迁移并扩充至 14 项全工作区跨平台回归测试，覆盖 `Runtime::open_mock` 隔离、CDP 真实 URL 盲填防钓鱼、管道防死锁与僵死检测）。
- **Definition of Done**：
  - `RUSTFLAGS="-D warnings" cargo test --offline -p bot-baizhi -p bot-runtime` 退出码 `0`；
  - 17 个 `bzemp_*` 工具全部通过 `ToolHandler` 注册，代码库中零巨型 `match tool_name`；
  - `check-arch.py` 对 L3 全绿。

---

### Phase 4：L4 薄接入层与模块化 Web 工作台（已完成 ✅）
- **核心任务**：
  1. **`crates/bot-app`**：
     - 精简 `main.rs`（≤ 110 行），按子命令拆出 `cli/{doctor,task,governance,pack_expert}.rs`；
     - 实现薄 stdio MCP 适配层 `mcp/stdio.rs`（≤ 130 行，全部委托 `ToolPipeline`）；
     - 拆分 `web/{auth,server}.rs` 与 `web/routes/{tasks,governance,desktop,system}.rs`；
     - 将原 481 行 `console.html` 拆分为 `assets/{index.html,style.css,api.js}` + `assets/views/{tasks,governance,desktop,vault_memory}.js`，编译期 `include_str!` 嵌入并通过 `/assets/*` 提供，启用严格 `Content-Security-Policy: default-src 'self'`（彻底禁内联脚本）；
  2. 移除 1.0 根目录遗留的旧 `src/` 单体目录（在所有测试迁完且全绿后清理）。
- **Definition of Done**：
  - `RUSTFLAGS="-D warnings" cargo build --release --offline -p bot-app` 零警告产出单二进制 `target/release/bz-emp`；
  - `check-arch.py` 全仓 100% 通过（所有后端 `.rs` ≤ 300 行、所有函数 ≤ 60 行、所有前端文件 ≤ 250 行）。

---

### Phase 5：全栈集成验收、Windows 真机联调与文档收敛（进行中）
- **核心任务**：
  1. 在 `crates/bot-app/tests/` 编写跨 Crate 端到端集成测试（CLI 全命令、stdio MCP 完整对话、HTTP 鉴权与静态资源、百智 NDJSON 仿真联动、HITL 完整闭环）——**已完成 ✅**；
  2. 运行全套离线自动化验收门禁与真实本机 `bz-emp doctor`（核验连通本机百智办公 `monkeyai-mcp`）——**已完成 ✅**；
  3. 同步更新根级 [README.md](../../README.md)、[mcp-tools-and-api.md](../mcp-tools-and-api.md) 与全套 `docs/` / `docs/bot2/` 文档，消除旧单文件结构与旧工具计数描述——**已完成 ✅**；
  4. **Windows 10/11 正式桌面与 `windows-latest` CI 验收清单**：
     - [ ] GitHub Actions `.github/workflows/super-ai-employee-windows.yml`（`windows-latest`）：`check-arch.py`、`cargo test --workspace --locked`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `build-windows.ps1` 产出 `bz-emp.exe` + `baizhi-employee-expert.zip` 全绿；
     - [ ] `bz-emp doctor`：确认 `SessionId != 0`、`desktop_backend == "windows-win32-uia"`、`baizhi.connected == true`；
     - [ ] 专家包导入百智办公：在百智办公对话中确认识别全部 17 个 `bzemp_*` 工具；
     - [ ] 场景 1（装软件）：触发 `winget` 安装 → Tier 2 审批挂起 → 控制台批准一次 → 静默安装并核验版本；
     - [ ] 场景 2（看屏与中文输入）：SoM 抓屏编号 → 按 `element_id` 点击 → 长段中文剪贴板安全写入且原剪贴板无损（Vault 盲填强制 `no_clipboard=true` 不进剪贴板）；
     - [ ] 场景 3（真实浏览器 CDP）：独立员工 Profile 启动 Edge/Chrome → 导航、React/Vue 表单输入与 DOM 提取正常；
     - [ ] 场景 4（人机验证 HITL 接管）：遇到验证页 → Human-Lock 冻结键鼠与浏览器写操作 → 真人桌面完成验证 → 一键解锁续接百智原会话跑完任务。

---

### Phase 6：双脑解耦与自有 LLM/VLM 多模态大脑（Bot 2.1 · 已完成 ✅）
- **核心任务**：
  1. 在 `bot-core` 定义 `BrainProvider`、`BrainMode`（`auto` / `native_llm` / `baizhi_fallback` / `hybrid`）、`BrainCapabilities` 与 `BrainCycleRequest` 契约；
  2. 新增 L3 Crate `crates/bot-brain`（同步更新 `scripts/check-arch.py` 的 DAG 矩阵）：实现 `brain.toml` 加载、开启 `ureq` 的纯 Rust `rustls` TLS、OpenAI 兼容多模态 `/chat/completions` 客户端、视觉帧压缩与 dHash 去重管线（`vision_pipe.rs`）、自主 `agent_loop.rs`、滚动压缩 `compactor.rs` 与 `BrainRouter`；
  3. 将 `bot-baizhi` 适配为 `BaizhiBrainAdapter`（无 LLM Key 时零配置自动回退），并在 `Hybrid` 模式下注册可选工具 `bzemp_baizhi_delegate`；未装百智办公时 `bz-emp doctor` 仅标 `optional` 不阻断启动；
  4. 升级 `bot-app::mcp::stdio` 支持按配置内联返回 MCP `image` 内容块；顺带验证 `hitl_svc` 向真实 `https://` Webhook 发送通知成功；
  5. 补齐 `max_wall_secs` 硬顶校验、60s 短周期心跳续租与后台调度 `is_background = true` 透传。
- **Definition of Done**：
  - 单元测试覆盖 4 种 `BrainMode` 路由、Mock 多模态 LLM 多步工具闭环、dHash 帧差跳过、无百智环境零报错启动与 HTTPS Webhook；
  - `check-arch.py`、`cargo test --workspace` 与零警告 Clippy 全绿。

---

### Phase 7：真人生物力学动力学与全虚拟化 HID 键鼠跑通（Bot 2.1 · 已完成 ✅，VHF 驱动套件待 Windows WDK 真机签名实测）
- **核心任务**：
  1. **纯 Rust 拟人动力学引擎（`bot-desktop::human`）**：实现 OU 会话节律漂移（`rhythm.rs`）、Fitts 定律 + 弯曲轨迹 + 非对称最小急动度 + 微震颤 + 过冲回拉鼠标模型（`mouse_kinematics.rs`）、Dwell/Flight 对数正态与上下文节奏键盘模型（`keyboard_dynamics.rs`）、支持 `AtomicBool` 毫秒级 Human-Lock 急停的可变节拍帧播放器（`player.rs`）；
  2. **三级 `InputBackend` Trait 重构**：将现有 `win32/input.rs` 改造为逐帧 `Win32SendInputBackend`（Level 0 默认开箱即用，含硬件扫描码与真实光标起点）；Vault 盲填继续强制零剪贴板、零日志回显；
  3. **纯软件全虚拟化 HID 驱动攻关与跑通（Level 1 · `drivers/bz-vhid/`）**：基于 Windows 官方 UMDF2 **Virtual HID Framework (VHF)** 实现虚拟复合 HID 鼠标/键盘驱动 + ACL 保护的 IOCTL 接口 + 500ms Dead-Man's Switch 防卡键看门狗；编写 `scripts/install-vhid-dev.ps1` 与卸载脚本，在 Windows 真机跑通 `VirtualHidVhfBackend` 并验证未安装时自动回退 Level 0；
  4. 预留 `ExternalBleHidBackend`（Level 2）统一帧协议文档与接口占位。
- **Definition of Done**：
  - 统计学单测验证 100 条随机轨迹曲折度/钟形速度分布、1000 字符击键对数正态分布与 `CV > 0.15`、Human-Lock 15ms 内中断并触发 `release_all()`；
  - Windows 真机实测 Level 0（零驱动）与 Level 1（UMDF2 VHF 虚拟 HID）均可平滑拖拽、点击、滚轮阅读与节拍打字，且拔掉/强杀 `bz-emp.exe` 后零卡键。

---

### Phase 8：轻量四层认知记忆、常驻 STA UIA 与磁盘 GC（Bot 2.1 · 已完成 ✅）
- **核心任务**：
  1. 在 `bot-store` 新增 `episodes`（自动记录“看过什么、做过什么、结果如何”）与可选 `memory_vectors`（`int8` 量化 BLOB）；为 `memories` 补齐 `use_count` / `last_used_at` 访问强化与艾宾浩斯衰减排序；
  2. 实现 RRF 混合召回（零配置纯 FTS5+实体图谱，配 Embedding Key 时自动开启 `int8` 余弦混合召回），每轮硬限 ≤ 1,200 Tokens；
  3. 实现后台空闲“睡眠整理（Consolidation）”与全链路磁盘 GC（`screenshots/` 500MB/7d LRU、旧 `workspaces/` 清理、WAL checkpoint、Chromium Cache 瘦身）；
  4. Windows 性能与安全硬化：将 `win32/uia.rs` 从每次冷启 PowerShell 升级为原生 Rust COM UIA（支持按 `HWND` 定向与过滤禁用节点）；补齐 `winget` 超时保护、`detect.rs` 注册表探测、窗口防遮挡截屏、`vault.key` Windows DPAPI 保护与桌面盲填真实前台进程校验。
- **Definition of Done**：
  - 记忆召回单测验证“看过什么/做过什么”跨天可检索、已发选题去重命中、5 万条 `int8` 检索 < 15ms 且进程 RSS 保持轻量化；
  - 原生 COM UIA 延迟实测 < 100ms（较 PowerShell 冷启下降 > 10×）；磁盘配额 GC 单测全绿。

---

### Phase 9：Goal Graph 不断链自治、故障分级与控制台升级（Bot 2.1 · 代码与 CI 已完成 ✅，微博真机跨天联调清单保留）
- **核心任务**：
  1. 在 `bot-store` 与 `bot-runtime` 落地 `goal_nodes` / `goal_reflections` 与宏目标自动拆解/阶段唤醒器；
  2. 落地 4 类故障自动分诊与指数退避重试，实现进程重启/休眠唤醒后分钟级断点自动续跑；
  3. **微博本人授权账号连续运营端到端真机验收**：
     - [ ] **双脑双路径验证**：分别在 `NativeLlm`（无百智，自有 VLM）与 `BaizhiFallback`（无自有 LLM，借脑百智）模式下跑通选题调研 → 图文草稿 → 预览截图；
     - [ ] **跨天不断链验证**：中途人工强杀 `bz-emp.exe` 并重启，确认 60s 内自动恢复租约并从上一 `goal_node` 无缝续跑，不重复发帖；
     - [ ] **拟人键鼠 + HITL 合规闭环**：浏览热搜与编辑草稿全程呈现自然鼠标曲线与波动打字节奏；遇登录扫码/滑块人机验证时立即冻结鼠标、推送 HTTPS Webhook 通知，真人完成后无缝续跑；发布走审批或白名单并完成 T+2h 互动复盘入库。

---

## 3. 测试分层金字塔（替代 1.0 单体 781 行 `tests.rs`）

| 测试层 | 位置 | 覆盖重点 | 运行方式 |
| :--- | :--- | :--- | :--- |
| **契约与纯逻辑单测** | `bot-core`, `bot-policy`, `bot-vault` | 强类型 ID、时间算法、Tier 0~3 优先级矩阵、CAPTCHA/支付红线、防钓鱼域名、AES-GCM 零明文 | `cargo test -p bot-core -p bot-policy -p bot-vault`（毫秒级无磁盘） |
| **仓储与执行单测** | `bot-store`, `bot-desktop`, `bot-browser`, `bot-baizhi` | 10 表 CRUD、FTS5 中文 bigram、多屏 DPI 坐标与键码、SoM PNG、本地 WebSocket CDP、NDJSON 512 KiB 兜底 | `cargo test -p bot-store -p bot-desktop -p bot-browser -p bot-baizhi` |
| **运行时管线单测** | `bot-runtime` | `ToolPipeline` 白名单、Human-Lock 防重、Tier 2 `once` 消费、检查点预算熔断、启动租约自愈 | `cargo test -p bot-runtime` |
| **跨 Crate 端到端集成** | `crates/bot-app/tests/` | 真实二进制 CLI、stdio MCP 管道、HTTP 鉴权与前端资源路由、`pack-expert` | `cargo test --workspace` |
| **架构防臃肿门禁** | `scripts/check-arch.py` | 文件行数、函数行数、参数数、DAG 依赖、SQL 零泄漏、工具-文档同步 | `python3 scripts/check-arch.py` |

---

## 4. 风险清单与回退策略

| 风险 | 影响 | 缓解与回退策略 |
| :--- | :--- | :--- |
| Workspace 拆分初期接口变动频繁导致编译阻塞 | 研发节奏变慢 | 严格执行 Phase 0 先锁定 `bot-core` 契约与 Trait；旧 `src/` 保持可编译直至 Phase 4 全部测试切完再移除 |
| 离线缓存缺少新增 Crate 依赖 | 离线构建失败 | Bot 2.0 **不新增任何外部 Crate**，100% 复用 1.0 已验证的 12 个离线缓存依赖 |
| Windows `win32/` 子模块拆分引入 FFI 可见性或警告回归 | Windows 真机编译报错 | `ffi.rs` 统一内部 `pub(super)` 封装并加精确 `#[allow(dead_code)]`，跨平台纯逻辑留在 `driver.rs` 随 macOS CI 同步回归 |
| 严苛的 300 行 / 60 行门禁导致过度碎片化 | 文件过多难导航 | 保持按业务领域高内聚切分（每目录 4~8 个文件），避免为拆而拆出 10 行无意义空壳文件 |
| UMDF2 VHF 虚拟 HID 驱动正式分发需要 EV/WHQL 签名 | 普通用户双击安装门槛升高 | 默认 Level 0 `Win32SendInput + 拟人动力学` 零驱动开箱即用；Level 1 VHF 驱动作为可选增强模块独立安装（开发期支持测试签名立即跑通） |
| 拟人轨迹播放期间突发需要人工接管鼠标 | AI 与真人抢夺光标 | `FramePlayer` 每帧检测原子 `human_lock_active` 并在 15ms 内停止 + 调用 `release_all()`；VHF 驱动侧叠加 500ms Dead-Man's Switch 防卡键 |
| 多模态 VLM 高频看屏导致 Token 费用失控 | 长周期运营成本过高 | 坚持 Structured-First（优先 DOM/UIA）、dHash 帧差门控跳过静态帧、支持独立廉价 VLM + 每日 `max_cost_usd` 预算软休眠 |
