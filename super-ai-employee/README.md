# 百智超级 AI 员工（`baizhi-employee` / `bz-emp`）

**运行在正式 Windows 桌面上的 Rust 单二进制超级 AI 员工执行引擎**：当前 **v2.0.0 基线**已落地 5 层 9 Crate 架构并以本地**百智办公（MonkeyAI）**双向桥接驱动长任务；已定稿的 **Bot 2.1（Phase 6～9）演进蓝图**将进一步把百智办公解耦为**可选大脑与能力插件**，支持自有 LLM/VLM 多模态大脑直连、全虚拟化拟人键鼠（UMDF2 VHF + 真人生物力学动力学）、轻量四层认知记忆与跨天不断链目标自治。

> 设计融合了 **`RSI-3.0`** 的单二进制 Rust 引擎、百智办公原生 MCP 双向桥接、长任务租约/断点恢复与严谨宪法体系，以及 **`jaryn-bot`** 的个人 AI 同事事件溯源、分级审批、看屏接管与 AES-256-GCM Vault 盲填模型。

---

## 核心定位：为什么是「百智办公底座 + Rust Windows 桌面引擎」？

传统 RPA 只能写死坐标、一改界面就崩；纯聊天机器人只会给建议、不能真动手；而无约束的桌面代理极易误删文件、泄露密码或撞上人机验证死循环。

`baizhi-employee` 采用 **「双桥接（Dual-Bridge）+ 多通道感知执行 + 分级人工接管（HITL）」** 架构：

| 维度 | 能力说明 |
| :--- | :--- |
| **底座双向接入** | **v2.0.0 已落地**：引擎 ↔ 百智办公 `monkeyai-mcp` 双向 NDJSON 桥接（自动发现项目/模型、512 KiB/401 兜底轮询、并发防重派、会话窗口复用）+ 17 个 `bzemp_*` MCP 工具。<br>**Bot 2.1 演进设计（[07](docs/bot2/07-dual-brain-and-autonomy-design.md)）**：百智办公重构为**可选大脑与能力插件**——无自有 LLM 时借脑百智办公，配置自有 LLM/VLM API 后可独立直连或混合双脑协作。 |
| **多通道看画面** | 正式 Windows 桌面支持 **GDI/Win32 高 DPI 截屏 + Windows UI Automation (UIA) 控件树提取 + 纯 Rust Set-of-Mark (SoM) 视觉编号框叠加**；浏览器内优先走 **Chrome DevTools Protocol (CDP)** 获取 DOM 与无障碍树（Bot 2.1 补齐 VLM `image_url`/MCP `image` 视觉闭环与原生 COM UIA）。 |
| **真电脑动手能力** | **v2.0.0 已落地**：原生 Windows `SendInput` 键鼠、窗口控制、`winget` 静默装软件、防管道死锁 PowerShell、独立 Profile 真实 Chrome/Edge CDP。<br>**Bot 2.1 演进设计（[08](docs/bot2/08-virtual-hid-and-humanized-input.md)）**：引入**真人生物力学动力学层**（OU 节律漂移 + Fitts 弯曲鼠标轨迹/微震颤/过冲回拉 + 键盘 Dwell/Flight 节律）与三级 `InputBackend`（零驱动逐帧 `SendInput` / 纯软件全虚拟化 **UMDF2 VHF 复合 HID 驱动** / 可选 BLE HID 预留）。 |
| **长任务与轻量记忆** | **v2.0.0 已落地**：SQLite WAL 事件溯源（10 表 + 事务化 FTS5 中文 bigram）+ 阶段检查点 + 租约心跳 + 定时调度 + 崩溃自愈。<br>**Bot 2.1 演进设计（[07](docs/bot2/07-dual-brain-and-autonomy-design.md) / [09](docs/bot2/09-lightweight-cognitive-memory.md)）**：`GoalGraph` 跨天不断链目标树、60s 短心跳租约、单 SQLite 四层轻量认知记忆（记住“看过什么、做过什么”）与 500 MB 截图/日志自动磁盘 GC。 |
| **凭据盲填（Vault）** | AES-256-GCM 本地加密保险箱（Windows 原生 `BCryptGenRandom` CSPRNG / Unix `/dev/urandom` `0600` 分离保存）。**模型永远看不到明文密码**：浏览器盲填以 CDP 真实标签页 URL 核验反钓鱼白名单，桌面盲填禁用剪贴板直走 Unicode 注入防 `Win+V` 留痕。 |
| **人机验证合规接管** | 遇到 CAPTCHA / 滑块 / Turnstile / 短信验证码 / 扫码登录 / 2FA / 支付确认时，**严禁自动破解或绕过**；引擎立刻将任务切换为 `waiting_human`，激活 Human-Lock 冻结键鼠与浏览器标签变更、保留现场截图并推送提醒（控制台每 8 秒自动轮询弹出），由真人在正式 Windows 桌面上直接完成验证后一键恢复续跑。 |

---

## 快速开始

### 1. 前置条件
- **Windows 正式桌面环境（生产运行）**：Windows 10 / 11（已登录交互式桌面会话），已安装 Chrome 或 Edge、`winget`；智能大脑可选——v2.0.0 默认连接本机已登录的 **百智办公（MonkeyAI）**（`monkeyai-mcp.exe`），Bot 2.1（Phase 6 起）亦支持直接配置自有 LLM/VLM API 独立运行（此时无需安装百智办公）。
- **开发 / 测试环境（macOS / Linux / Windows）**：Rust 1.80+ 工具链（本仓库内置离线构建脚本，支持非 Windows 环境以确定性仿真桌面驱动运行全套单元与集成测试）。

### 2. 构建与自检
```bash
# macOS / Linux 构建与全量测试（支持复用离线工具链）
sh scripts/build-unix.sh test
sh scripts/build-unix.sh build --release

# Windows PowerShell 原生构建与打包专家包
powershell -ExecutionPolicy Bypass -File scripts/build-windows.ps1
```

### 3. 启动本地引擎并接入百智办公
```bash
# 1) 环境与百智办公连接自检
./bz-emp doctor

# 2) 生成可导入百智办公的专家包（含 expert.json / mcp.json / agent/expert.md）
./bz-emp pack-expert

# 3) 启动本地超级 AI 员工中枢与可视化工作台（默认 127.0.0.1:17920，兼容 localhost 访问）
./bz-emp serve
# 浏览器打开 http://127.0.0.1:17920（若配置 BZ_EMP_API_TOKEN，工作台会自动弹出令牌解锁条）

# 4) 常用治理 CLI（--help/--version 零目录污染）
./bz-emp policy list
./bz-emp policy add --effect allow --tool "bzemp_software_*" --prefix "Microsoft." --note "预批微软包"
./bz-emp policy remove 1
```

在 Windows 正式桌面上可直接运行一键启动脚本，或通过仓库根级 GitHub Actions 工作流（`../.github/workflows/super-ai-employee-windows.yml`）在 `windows-latest` 自动完成 MSVC 编译、Clippy 零警告门禁、全量测试与 `bz-emp.exe` + 专家包 ZIP 产物构建：
```powershell
powershell -ExecutionPolicy Bypass -File scripts/start-windows.ps1
```

---

## 典型长任务场景

仓库 [presets/](presets/) 目录内置了 3 类开箱即用的标准化任务模板与 SOP：
1. **软件安装与环境配置**（[presets/install-software.json](presets/install-software.json)）：优先走 `winget` 官方清单静默安装 + 版本核验；涉及提权/第三方安装包时自动触发 Tier 2 审批。
2. **真实浏览器长周期调研与周报产出**（[presets/browser-research-report.json](presets/browser-research-report.json)）：通过 CDP 驱动真实 Chrome/Edge 遍历目标站点、按检查点落盘素材、沉淀结构化报告。
3. **合规账号内容辅助运营**（[presets/account-content-ops.json](presets/account-content-ops.json)）：面向本人/团队自有授权账号的选题整理、素材与草稿准备、人工复核确认发布及数据复盘；遇登录扫码/人机验证自动触发 HITL 接管，禁止刷量与虚假互动。

---

## 工程结构（Bot 2.0 · 5 层 9 Crate Cargo Workspace）

> 严格受自动化防臃肿门禁 [scripts/check-arch.py](scripts/check-arch.py) 保护：生产 `.rs` 文件 ≤ **300 行**（`win32/ffi.rs` ≤ 350 行）、生产函数 ≤ **60 行**、参数 ≤ **6 个**、前端单模块 ≤ **250 行**、除 `bot-store` 外零原始 SQL 泄漏、禁止文本变量直接 `.truncate()` 防中文 UTF-8 panic、单向 DAG 零循环依赖，编译产物仍为单个零外部依赖二进制 `bz-emp` / `bz-emp.exe`。

```text
super-ai-employee/
├── Cargo.toml                     # [workspace] 9 Crate 物理分层，零重型外部运行时依赖
├── CONSTITUTION.md                # 超级 AI 员工执行宪法与合规红线（含 HITL 人机验证协议）
├── docs/
│   ├── bot2/                      # Bot 2.0 / 2.1 全套架构蓝图、双脑/虚拟HID/记忆详设与 Phase 0~9 研发计划
│   └── mcp-tools-and-api.md       # 17 个已注册 bzemp_* MCP 工具契约与本地控制台 HTTP API 参考
├── expert/                        # 百智办公专家包源码（expert.json / mcp.json / agent/expert.md）
├── presets/                       # 长任务预设与 SOP 模板
├── scripts/
│   ├── check-arch.py              # Bot 2.0 自动化防臃肿、UTF-8 截断与架构 DAG 门禁
│   ├── build-unix.sh              # macOS/Linux 离线构建与测试
│   ├── build-windows.ps1          # Windows 原生构建、隔离仿真单测、Clippy 与专家包 ZIP 打包
│   └── start-windows.ps1          # Windows 正式桌面交互会话一键启动
└── crates/
    ├── bot-core/                  # [L0] 强类型 ID、时间、UTF-8/路径安全工具、TaskStatus、RiskTier、ToolSpec
    ├── bot-store/                 # [L1] SQLite WAL 10 表迁移与 9 个原子化 Repository（含 SAVEPOINT FTS5 同步）
    ├── bot-policy/                # [L1] 无状态 Tier 0~3 确定性策略引擎、防绕过 Shell 分类与合规红线守卫
    ├── bot-vault/                 # [L1] AES-256-GCM 盲填保险箱（Windows BCryptGenRandom + 严格防钓鱼白名单）
    ├── bot-desktop/               # [L2] Win32 8 子模块 + proc_exec 防管道死锁执行器 + UIA + SoM + Mock
    ├── bot-browser/               # [L2] 真实 Chrome/Edge CDP 5 子模块（协议白名单 + React/Vue 表单输入）
    ├── bot-baizhi/                # [L3] 百智办公 monkeyai-mcp 5 子模块连接器与 512KiB/401 兜底轮询
    ├── bot-runtime/               # [L3] ToolPipeline（17 工具 7 域插件）+ 9 域长任务编排服务
    └── bot-app/                   # [L4] 单二进制 bz-emp（共享 Arc<Runtime> Web 网关 / 非阻塞派单 / 8 文件前端 / CLI / MCP）
```

---

## 文档导航

- **[Bot 2.0 / 2.1 研发计划与架构设计总览（唯一权威架构文档）](docs/bot2/README.md)**：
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
