# 01 · Bot 2.0 架构蓝图与 Crate 分层契约

本文档定义 Bot 2.0（`baizhi-employee` Cargo Workspace）的**物理分层结构、依赖有向无环图（DAG）、每个 Crate 的职责与禁止项**，以及从 1.0 单体代码向 2.0 模块化工程的精确迁移映射。

---

## 1. Workspace 物理目录蓝图

```text
super-ai-employee/
├── Cargo.toml                     # [workspace] 统一管理 9 个 Crate 与共享依赖版本
├── Cargo.lock                     # 统一锁文件（支持完全离线构建）
├── CONSTITUTION.md                # 执行宪法（Tier 0~3 红线）
├── docs/
│   └── bot2/                      # Bot 2.0 专门架构与研发文档（本目录）
├── expert/                        # 百智办公专家包模板（expert.json / mcp.json / agent/expert.md）
├── presets/                       # 开箱即用长任务与 SOP 预设
├── scripts/
│   ├── check-arch.py              # 防臃肿与 DAG 依赖自动化架构门禁
│   ├── build-unix.sh              # macOS/Linux 离线构建与测试
│   ├── build-windows.ps1          # Windows 原生构建、Clippy 与专家包打包
│   └── start-windows.ps1          # Windows 正式桌面交互会话一键启动
└── crates/
    ├── bot-core/                  # [L0] 强类型 ID、时间、UTF-8/路径安全工具、风险枚举、桌面类型、ToolSpec
    ├── bot-store/                 # [L1] SQLite WAL 持久化与 9 个原子化 Repository
    ├── bot-policy/                # [L1] 无状态 Tier 0~3 确定性策略引擎与红线守卫
    ├── bot-vault/                 # [L1] AES-256-GCM 盲填保险箱（BCryptGenRandom + 严防钓鱼白名单）
    ├── bot-desktop/               # [L2] Windows Win32 8子模块 + proc_exec 防死锁执行器 + UIA + SoM + Mock
    ├── bot-browser/               # [L2] 真实 Chrome/Edge CDP WebSocket 驱动与 DOM/AXTree 感知
    ├── bot-baizhi/                # [L3] 百智办公 monkeyai-mcp 双向连接器与容错轮询
    ├── bot-runtime/               # [L3] ToolPipeline（17工具/7域）+ 9域长任务编排服务
    └── bot-app/                   # [L4] 单二进制 bz-emp 装配壳（共享 Arc<Runtime> Web / 8文件前端 / CLI / MCP）
```

---

## 2. 严格单向依赖矩阵（编译期 DAG 护栏）

每个 Crate 的 `[dependencies]` 必须严格落入下表允许范围，`scripts/check-arch.py` 将在每次构建时自动审计 `crates/*/Cargo.toml`：

| 层级 | Crate | 允许依赖的内部 Crate | 严格禁止的依赖与职责 | 主要外部 Crate |
| :---: | :--- | :--- | :--- | :--- |
| **L0** | `bot-core` | **无** | 禁止任何内部 Crate、SQLite、HTTP、WebSocket、OS FFI | `anyhow`, `serde`, `serde_json`, `sha2`, `hex` |
| **L1** | `bot-store` | `bot-core` | 禁止依赖 `bot-policy`/`bot-vault`/`bot-desktop`/`bot-browser`/`bot-baizhi`；禁止含业务编排或网络 I/O | `rusqlite (bundled)` |
| **L1** | `bot-policy` | `bot-core` | 禁止直接依赖 `rusqlite` 或 `bot-store`（通过 `PolicyStore` Trait 解耦）；禁止执行外部命令 | `anyhow`, `serde_json` |
| **L1** | `bot-vault` | `bot-core` | 禁止调用桌面键盘或浏览器输入；禁止在任何返回类型或日志中序列化明文密码 | `aes-gcm`, `base64`, `sha2`, `hex` |
| **L2** | `bot-desktop` | `bot-core` | 禁止依赖 SQLite、Vault 或策略引擎；仅执行纯物理感知与操作 | `png` (+ Windows `user32`/`gdi32` FFI) |
| **L2** | `bot-browser` | `bot-core` | 禁止依赖 SQLite、Vault 或策略引擎；所有页面读回必须经 `bot_core::wrap_untrusted` | `ureq`, `tungstenite`, `base64` |
| **L3** | `bot-baizhi` | `bot-core` | 禁止直接操作桌面或 SQLite；仅负责与本机 `monkeyai-mcp` 协议通信与容错 | `anyhow`, `serde_json` |
| **L3** | `bot-runtime` | `bot-core`, `bot-store`, `bot-policy`, `bot-vault`, `bot-desktop`, `bot-browser`, `bot-baizhi` | 禁止直接绑定 HTTP 端口、解析 CLI 参数或读写 stdio 管道 | `ureq` (可选 Webhook 提醒) |
| **L4** | `bot-app` | `bot-core`, `bot-store`, `bot-policy`, `bot-vault`, `bot-desktop`, `bot-browser`, `bot-baizhi`, `bot-runtime` | 禁止在路由/CLI/MCP 内编写业务状态机、手写 SQL 或绕过 `ToolPipeline` 直接调底层驱动 | `tiny_http` |

> **关键设计收益**：
> - `bot-policy` 和 `bot-vault` 彻底脱离具体桌面与数据库，可在毫秒级运行高覆盖率边界测试；
> - `bot-desktop` 与 `bot-browser` 作为纯执行器，被策略与 Human-Lock 牢牢隔离在 `bot-runtime` 的 `ToolPipeline` 之后，**任何新接入的通道（CLI / MCP / Web / 未来桌面托盘）都不可能绕过安全门禁**。

---

## 3. 各 Crate 内部模块规划与行数预算

### 3.1 `crates/bot-core`（L0 契约内核）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/lib.rs` | 公共符号重导出 | ≤ 40 |
| `src/ids.rs` | 强类型 `TaskId`/`ApprovalId`/`TakeoverId`/`SessionId`、`gen_id`、`gen_uuid_v4` | ≤ 110 |
| `src/time.rs` | 东八区整数日历算法、`format_local_datetime`、`parse_iso8601_utc_secs` | ≤ 120 |
| `src/risk.rs` | `RiskTier`、`PolicyDecision`（含 `HumanLockBlocked`）、`wrap_untrusted` | ≤ 80 |
| `src/desktop_types.rs` | `Rect`, `WindowInfo`, `UiElement`, `MouseAction`, `KeyboardAction`（含 `no_clipboard`）, `SoftwareAction`, `ShellOutput` | ≤ 120 |
| `src/text.rs` | UTF-8 字符边界安全截断、`sanitize_filename_token`、Windows `\\?\` 路径前缀剥离 | ≤ 60 |
| `src/tool.rs` | `ToolSpec` MCP 工具契约定义 | ≤ 40 |

### 3.2 `crates/bot-store`（L1 SQLite WAL 仓储）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/conn.rs` | `Store` 封装、`open`/`init`、WAL 与 `PRAGMA` 配置 | ≤ 80 |
| `src/migrations.rs` | 10 张高内聚核心表 DDL + 3 套内置技能 SOP 幂等预置 | ≤ 200 |
| `src/repo/tasks.rs` | `tasks` 表的创建、查询、状态流转、租约与到期调度查询 | ≤ 180 |
| `src/repo/checkpoints.rs` | `task_checkpoints` 写入与最近 N 条读取 | ≤ 90 |
| `src/repo/approvals.rs` | `approvals` 防重创建、有效授权检索、`once` 原子消费与决议 | ≤ 140 |
| `src/repo/takeovers.rs` | `human_takeovers` 幂等创建、Human-Lock 查询与解除 | ≤ 110 |
| `src/repo/events.rs` | `events` append-only 写入与倒序查询 | ≤ 80 |
| `src/repo/policy_rules.rs` | `policy_rules` 增查（同时实现 `bot_policy::PolicyStore` 适配器） | ≤ 90 |
| `src/repo/memory.rs` | `chinese_bigrams` + `memories`/`memories_fts` 写入与 BM25/LIKE 双级检索 | ≤ 160 |
| `src/repo/vault.rs` | `vault_items` 密文行读写（仅暴露密文字节与元数据，不接触主密钥） | ≤ 100 |
| `src/repo/sessions.rs` | `baizhi_sessions` 百智桌面会话台账维护 | ≤ 70 |

### 3.3 `crates/bot-policy`（L1 确定性策略引擎）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/tier3_guard.rs` | 破坏性 Shell、CAPTCHA 自动绕过企图、自动支付/CVV 红线检测 | ≤ 150 |
| `src/shell_classify.rs` | 只读命令白名单判定 + `validate_winget_package_id` 防注入校验 | ≤ 90 |
| `src/glob.rs` | 零依赖 `*`/`?` 通配符匹配器 | ≤ 50 |
| `src/evaluator.rs` | `PolicyStore` Trait 定义 + `evaluate_tool_call` 四步确定性求值 | ≤ 160 |

### 3.4 `crates/bot-vault`（L1 加密盲填保险箱）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/keystore.rs` | `BZ_EMP_VAULT_KEY` / `vault.key`（`0600`）主密钥加载与熵生成 | ≤ 100 |
| `src/cipher.rs` | AES-256-GCM 封装 + `EphemeralSecret`（`Drop` 强制 `write_volatile` 清零） | ≤ 80 |
| `src/domain_guard.rs` | URL Host 提取、严格精确/子域匹配（拦截仿冒域） | ≤ 70 |
| `src/service.rs` | `VaultMeta`、`put_secret`（硬禁 CVV）、`resolve_for_blind_fill` | ≤ 120 |

### 3.5 `crates/bot-desktop`（L2 正式 Windows 桌面驱动）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/driver.rs` | `DesktopDriver` Trait、`default_driver`、跨平台坐标归一化/键码映射/UIA 解析 | ≤ 190 |
| `src/som.rs` | `RgbImage`、等比降采样、纯 Rust 位图字体 SoM 编号绘制与 PNG 编码 | ≤ 190 |
| `src/mock.rs` | 跨平台仿真桌面驱动（Windows `cmd /C` + Unix `/bin/sh -c`，复用于 `Runtime::open_mock`） | ≤ 250 |
| `src/proc_exec.rs` | 跨平台双线程并发排空管道子进程执行器（防 Windows 管道死锁 + UTF-8 边界截断） | ≤ 100 |
| `src/win32/mod.rs` | `Win32DesktopDriver` 入口、Per-Monitor DPI v2 探测与 trait 汇总转发 | ≤ 110 |
| `src/win32/ffi.rs` | 纯 Win32 ABI 结构体与 `user32`/`gdi32` 外部函数声明 | ≤ 220 (豁免上限 350) |
| `src/win32/capture.rs` | `BitBlt` + `GetDIBits` 高 DPI 虚拟桌面截屏 | ≤ 110 |
| `src/win32/input.rs` | `SendInput` 规范鼠标 + `KEYEVENTF_UNICODE` + 剪贴板大文本安全粘贴 | ≤ 180 |
| `src/win32/window.rs` | `EnumWindows`、焦点激活、最大化/最小化/移动/关闭 | ≤ 120 |
| `src/win32/uia.rs` | PowerShell `UIAutomationClient` 交互控件树采集 | ≤ 90 |
| `src/win32/software.rs` | `winget` 官方源 list/search/install/upgrade/uninstall | ≤ 100 |
| `src/win32/shell.rs` | 受控 PowerShell 执行（超时强杀 + 输出截断） | ≤ 80 |

### 3.6 `crates/bot-browser`（L2 真实浏览器 CDP 客户端）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/detect.rs` | Windows/macOS/Linux 正式 Chrome/Edge 可执行路径探测 | ≤ 70 |
| `src/session.rs` | 独立员工 Profile 拉起、`/json/version` 探测、`/json/list` 标签页列举 | ≤ 120 |
| `src/cdp.rs` | `tungstenite` WebSocket CDP JSON-RPC 调用与错误传播 | ≤ 90 |
| `src/dom_scripts.rs` | 隔离存放页面摘要提取、安全点击、表单输入 JS 模板 | ≤ 90 |
| `src/actions.rs` | 高层动作调度 + `<untrusted_screen_data>` 边界包装 | ≤ 120 |

### 3.7 `crates/bot-baizhi`（L3 百智办公连接器）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/locator.rs` | 跨平台 `monkeyai-mcp(.exe)` 探测 | ≤ 50 |
| `src/transport.rs` | NDJSON stdio 批量/单次会话管理与超时控制 | ≤ 180 |
| `src/codec.rs` | `structuredContent`/文本回退解析 + 512 KiB/HTTP 401 回执容错 | ≤ 130 |
| `src/watcher.rs` | `ActivityWatch` 活跃宽限、僵死检测与 `wait_desktop_session_idle` | ≤ 130 |
| `src/dispatcher.rs` | 项目/模型拉取、`dispatch_or_continue`（含 `queue_id` 与窗口复用） | ≤ 120 |

### 3.8 `crates/bot-runtime`（L3 插件化工具管线与编排层）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/context.rs` | `Runtime` 共享依赖容器（含 `Runtime::open_mock` 测试隔离构造）与 `StorePolicyAdapter` | ≤ 90 |
| `src/pipeline.rs` | `ToolHandler` Trait、`ToolPipeline` 注册表与统一门禁/锁/执行/审计管线 | ≤ 200 |
| `src/tools/{desktop,browser,software,vault,task,memory,hitl}.rs` | 7 领域 17 工具的独立 `ToolHandler` 实现 | 每文件 ≤ 290 |
| `src/orchestrator/{task_svc,checkpoint_svc,approval_svc,hitl_svc,prompt_builder,dispatch_svc,scheduler,recovery,skill_svc}.rs` | 9 个单职责编排与技能/会话服务（替代原 856 行巨石文件） | 每文件 ≤ 220 |

### 3.9 `crates/bot-app`（L4 单二进制接入壳）
| 文件 | 核心职责 | 行数预算 |
| :--- | :--- | ---: |
| `src/main.rs` | 全局 `--data` 解析与顶层子命令路由 | ≤ 110 |
| `src/cli/{doctor,task,governance,pack_expert}.rs` | 各 CLI 子命令格式化输出与薄调用 | 每文件 ≤ 120 |
| `src/mcp/stdio.rs` | JSON-RPC 2.0 stdio 协议转发给 `ToolPipeline` | ≤ 130 |
| `src/web/{auth,server}.rs` + `routes/{tasks,governance,desktop,system}.rs` | 安全鉴权中间件、多线程监听与分域 API 路由 | 每文件 ≤ 150 |
| `assets/{index.html,style.css,api.js}` + `assets/views/{tasks,governance,desktop,vault_memory}.js` | 零外部依赖嵌入式模块化前端（编译期 `include_str!`） | 每文件 ≤ 150 |

---

## 4. 1.0 → 2.0 精确拆解迁移映射表

| 1.0 源文件 | 目标 2.0 落点 | 预期最大单文件降幅 |
| :--- | :--- | :--- |
| `src/schema.rs` (493 行) | `bot-core::{ids,time}` + `bot-store::{conn,migrations,repo/*}` | 493 → ≤ 200 行 |
| `src/policy.rs` (526 行) | `bot-core::risk` + `bot-policy::{tier3_guard,shell_classify,glob,evaluator}` | 526 → ≤ 160 行 |
| `src/vault.rs` (327 行) | `bot-vault::{keystore,cipher,domain_guard,service}` + `bot-store::repo::vault` | 327 → ≤ 120 行 |
| `src/som.rs` + `src/desktop/*` (1,469 行) | `bot-core::desktop_types` + `bot-desktop::{driver,som,mock,win32/*}` | 715 → ≤ 220 行 |
| `src/browser.rs` (311 行) | `bot-browser::{detect,session,cdp,dom_scripts,actions}` | 311 → ≤ 120 行 |
| `src/monkeyai.rs` (567 行) | `bot-baizhi::{locator,transport,codec,watcher,dispatcher}` | 567 → ≤ 180 行 |
| `src/orchestrator.rs` (856 行) | `bot-runtime::orchestrator/{8 个小服务}` | 856 → ≤ 160 行 |
| `src/mcp_server.rs` (704 行) | `bot-runtime::{pipeline,tools/*}` + `bot-app::mcp::stdio` | 704 → ≤ 180 行 |
| `src/web.rs` + `console.html` (1,011 行) | `bot-app::web/{auth,server,routes/*}` + `assets/{7 模块}` | 530 → ≤ 150 行 |
| `src/main.rs` (295 行) | `bot-app::{main,cli/*}` | 295 → ≤ 120 行 |
| `src/tests.rs` (781 行) | 下沉至 9 个 Crate 内单元测试 + `crates/bot-app/tests/` 集成套件 | 781 → 每文件 ≤ 220 行 |
