# 超级 AI 员工（`baizhi-employee` / `bz-emp` · Bot 2.1）

**运行在正式 Windows 桌面上的 Rust 单二进制超级 AI 员工执行引擎（v2.1.0）**：采用 **5 层 10 Crate Cargo Workspace** 架构，原生支持 **双脑可插拔路由（自有 OpenAI 兼容 LLM/VLM 多模态自主大脑 + 百智办公 MonkeyAI 可选插件/回退）**、**真人生物力学键鼠动力学与三级虚拟 HID（含 UMDF2 VHF 驱动开发套件）**、**单 SQLite 四层轻量认知记忆与全自动磁盘 GC**、**`GoalGraph` 跨天不断链目标树与 4 类故障分级处置**，以及严格的 **Tier 0~3 安全策略、AES-256-GCM + Windows DPAPI Vault 盲填与 ≤ 15ms `Human-Lock` 人机验证合规接管**。

> 设计融合了 **`RSI-3.0`** 的单二进制 Rust 引擎、百智办公原生 MCP 双向桥接、长任务租约/断点恢复与严谨宪法体系，以及 **`jaryn-bot`** 的个人 AI 同事事件溯源、分级审批、看屏接管与 Vault 盲填模型。

---

## 核心能力矩阵（v2.1.0 全部落地）

| 维度 | 能力说明 |
| :--- | :--- |
| **双脑自主化（`bot-brain`）** | 支持 `auto` / `native_llm` / `hybrid` / `baizhi_fallback` 四种模式：配置 `BZ_EMP_LLM_API_KEY`（或本地 Ollama/vLLM）即可零百智依赖自主执行 OODA 视觉闭环；未配 API Key 时自动回退本机百智办公；`hybrid` 模式下额外提供 `bzemp_baizhi_delegate` 可选委托工具；内置 `rustls` TLS、dHash 视觉帧去重、工作记忆滚动压缩与 60s 短心跳租约。 |
| **多通道看画面** | 正式 Windows 桌面支持 **GDI/Win32 Per-Monitor DPI v2 截屏 + 常驻 STA Windows UIA 控件树（消除冷启动）+ 纯 Rust Set-of-Mark (SoM) 编号框**；浏览器优先走 **Chrome DevTools Protocol (CDP)**；支持 `mcp_inline_image = true` 输出原生 MCP `image` 块。 |
| **拟人动力学与虚拟 HID** | 纯 Rust **真人生物力学输入层**（OU 会话节律漂移 + Fitts 定律 + 贝塞尔弯曲 Minimum-Jerk + 8–12Hz 微震颤 + 过冲回拉 + 对数正态击键/CJK 短语节拍），统一挂载三级 `InputBackend`（Level 0 零驱动 `Win32SendInput` / Level 1 纯软件全虚拟化 `drivers/bz-vhid/` UMDF2 VHF 驱动 + 500ms 看门狗 / Level 2 BLE HID 预留）；任何 `Human-Lock` 触发后 ≤ 15ms 帧级急停并执行 `release_all()`。 |
| **轻量四层认知记忆与 GC** | 单 SQLite WAL（14 张高内聚表，0 幽灵表）：L1 滚动工作记忆、L2 `episodes` 情景记忆（自动记录看过什么/做过什么）、L3 `memories`（FTS5 中文 bigram + 艾宾浩斯遗忘强化 + 置顶/遗忘 + 密文防注入）+ 可选 `memory_vectors`（int8 标量量化与 RRF 融合）、L4 `skills` 技能 SOP；后台空闲自动执行 500 MB 截屏 LRU（保护 `latest.png`/未决 HITL）、浏览器 Cache 瘦身（保留 Cookies 登录态）与 WAL 截断。 |
| **GoalGraph 与故障分级** | 创建长任务自动生成分阶段跨天目标树（`goal_nodes` + `goal_reflections`），支持 4 类故障自动分级处置（瞬时网络/429 指数退避 10s/30s/120s、界面漂移看屏重定位、认证/验证码转 `waiting_human`、预算/安全红线自动暂停）。 |
| **凭据盲填（Vault）** | AES-256-GCM 本地加密保险箱（Windows 下主密钥 `vault.key` 自动启用 `crypt32.dll` DPAPI 保护；Unix `0600`）。**模型永远看不到明文密码**：浏览器盲填强校验 CDP 真实标签页 URL，桌面盲填强校验系统真实前台进程名且强制 `no_clipboard = true`。 |
| **人机验证合规接管** | 遇到 CAPTCHA / 滑块 / Turnstile / 短信验证码 / 扫码登录 / 2FA / 支付确认时，**严禁自动破解或绕过**；引擎立刻冻结键鼠、保留现场截图并推送 HTTPS Webhook 通知，由真人在正式 Windows 桌面上完成后一键解除恢复续跑。 |

---

## 快速开始

### 1. 构建与自检
```bash
# macOS / Linux 离线架构门禁 + 全量测试 + Release 构建
sh scripts/build-unix.sh test
sh scripts/build-unix.sh build --release

# Windows PowerShell 原生构建、Clippy 零警告门禁与专家包 ZIP 打包
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1
```

### 2. 启动本地引擎、双脑配置与控制台
```bash
# 1) 环境、双脑、输入驱动与百智办公连通自检
./bz-emp doctor

# 2) 查看或切换双脑运行模式（API Key 仅通过 BZ_EMP_LLM_API_KEY 等环境变量注入，绝不落盘）
./bz-emp brain status
./bz-emp brain mode auto

# 3) 查看或切换拟人动力学人设档位
./bz-emp input status
./bz-emp input profile natural_default

# 4) 启动本地超级 AI 员工中枢、定时调度器与中文工作台（默认 127.0.0.1:17920）
./bz-emp serve

# 5) 磁盘 GC、目标树查看与治理 CLI
./bz-emp gc
./bz-emp goal list <task_id>
./bz-emp pack-expert
```

### 3. 可选：Windows 10/11 UMDF2 VHF 虚拟 HID 驱动（Level 1）
普通用户无需安装任何驱动，引擎默认使用 Level 0 `Win32SendInput + 拟人动力学`。如需升级至硬件级纯软件虚拟 HID，请参见 [drivers/bz-vhid/README.md](drivers/bz-vhid/README.md) 使用管理员 PowerShell 在测试签名模式下编译并安装。

---

## 工程结构（Bot 2.1 · 5 层 10 Crate Cargo Workspace）

> 严格受自动化防臃肿门禁 [scripts/check-arch.py](scripts/check-arch.py) 保护：生产 `.rs` 文件 ≤ **300 行**（`*ffi.rs` ≤ 350 行）、生产函数 ≤ **60 行**、参数 ≤ **6 个**、前端单模块 ≤ **250 行**、除 `bot-store` 外零原始 SQL、禁止文本变量直接 `.truncate()` 防 UTF-8 panic、10 Crate 单向 DAG 零循环依赖，编译产物为单个零外部运行时依赖二进制 `bz-emp` / `bz-emp.exe`。

```text
super-ai-employee/
├── Cargo.toml                     # [workspace] v2.1.0，10 Crate 物理分层，rustls 纯 Rust TLS
├── CONSTITUTION.md                # 超级 AI 员工执行宪法与合规红线（v1.1）
├── docs/
│   ├── bot2/                      # Bot 2.0 / 2.1 完整架构蓝图与 Phase 0~9 研发计划
│   └── mcp-tools-and-api.md       # 18 个 bzemp_* MCP 工具契约与全部 HTTP API 参考
├── drivers/bz-vhid/               # [可选 Level 1] Windows UMDF2 + VHF 纯软件复合虚拟 HID 驱动开发套件
├── expert/                        # 百智办公专家包源码（expert.json / mcp.json / agent/expert.md）
├── presets/                       # 长任务预设与 SOP 模板
├── scripts/                       # check-arch.py / build-unix.sh / build-windows.ps1 / start-windows.ps1
└── crates/
    ├── bot-core/                  # [L0] 强类型 ID、时间、UTF-8/路径安全、BrainProvider/ToolExecutor 契约
    ├── bot-store/                 # [L1] SQLite WAL 14 表迁移与 11 个原子化 Repository（含 episodes/vectors/goals）
    ├── bot-policy/                # [L1] 无状态 Tier 0~3 确定性策略引擎、防绕过 Shell 分类与合规红线守卫
    ├── bot-vault/                 # [L1] AES-256-GCM + Windows DPAPI 盲填保险箱与反钓鱼白名单
    ├── bot-desktop/               # [L2] Win32 9 子模块（常驻 STA UIA/VHF 驱动客户端）+ 拟人动力学 + SoM + Mock
    ├── bot-browser/               # [L2] 真实 Chrome/Edge CDP 5 子模块（含注册表探测与协议白名单）
    ├── bot-brain/                 # [L3] 自有 OpenAI 兼容 LLM/VLM 大脑、dHash 帧去重、滚动压缩与双脑路由器
    ├── bot-baizhi/                # [L3] 百智办公 monkeyai-mcp 5 子模块可选连接器与 512KiB 兜底轮询
    ├── bot-runtime/               # [L3] ToolPipeline（18 工具 8 域插件）+ 14 域编排/记忆/GC/GoalGraph/故障分级服务
    └── bot-app/                   # [L4] 单二进制 bz-emp（Web 网关 / 9 文件前端 / CLI / 支持内联图片的 MCP）
```

---

## 文档导航

- **[Bot 2.0 / 2.1 研发计划与架构设计总览](docs/bot2/README.md)**：
  - [01 · 架构蓝图与 5 层 Crate 契约](docs/bot2/01-architecture-blueprint.md)
  - [02 · 模块化设计与防臃肿工程规范](docs/bot2/02-modularity-and-anti-bloat.md)
  - [03 · Windows 正式桌面与真实浏览器引擎设计](docs/bot2/03-windows-execution-engine.md)
  - [04 · 百智办公可选桥接与长任务编排设计](docs/bot2/04-baizhi-bridge-and-long-tasks.md)
  - [05 · 安全策略、Vault 盲填与 HITL 人机接管规范](docs/bot2/05-safety-vault-hitl.md)
  - [06 · Bot 2.0 / 2.1 分阶段研发计划与验收里程碑](docs/bot2/06-rd-roadmap-and-milestones.md)
  - [07 · 双大脑可插拔架构（自有 LLM/VLM + 百智办公可选接入）与不断链自治设计](docs/bot2/07-dual-brain-and-autonomy-design.md)
  - [08 · 全虚拟化键鼠模拟（虚拟 HID / 蓝牙抽象）与真人生物力学动力学设计](docs/bot2/08-virtual-hid-and-humanized-input.md)
  - [09 · 轻量级四层认知记忆与资源自清理设计](docs/bot2/09-lightweight-cognitive-memory.md)
  - [10 · Bot 2.1 工程落地规格手册（配置 Schema · 虚拟 HID 协议 · 动力学参数 · 数据迁移）](docs/bot2/10-config-protocol-and-driver-spec.md)
- [执行宪法与合规红线（v1.1）](CONSTITUTION.md)
- [MCP 工具契约与 HTTP API 参考](docs/mcp-tools-and-api.md)
