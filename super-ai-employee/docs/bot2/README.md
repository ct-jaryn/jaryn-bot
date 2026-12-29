# 百智超级 AI 员工 · Bot 2.0 研发计划与架构设计总览

> 版本定位：Bot 2.0（在现有 `super-ai-employee/` 1.0 原型上原地演进升级）  
> 核心原则：**百智办公底座双向驱动 × 正式 Windows 桌面原生执行 × 5 层 9 Crate 严格模块化 × 防臃肿硬门禁 × HITL 合规接管**

---

## 1. 为什么要启动 Bot 2.0 架构升级？

1.0 原型（`baizhi-employee v0.1.0`）已跑通核心概念验证：单二进制 4.6 MB、零警告离线构建、11 组全链路测试全绿，并已实测连通本机真实百智办公 `monkeyai-mcp`。但对 1.0 源码（合计 6,859 行 / 14 个 `.rs` 文件 + 481 行单页前端）的实证审计暴露了明确的**单体聚合膨胀风险**：

| 1.0 文件 | 行数 | 函数数 | 暴露的结构性问题 | Bot 2.0 治理方案 |
| :--- | ---: | ---: | :--- | :--- |
| `src/orchestrator.rs` | 856 | 16 | 任务/检查点/审批/接管/Prompt/派单/调度 7 职责混杂 | 拆为 `bot-runtime::orchestrator/` 下 7 个单职责小服务（每文件 ≤ 160 行） |
| `src/tests.rs` | 781 | 12 | 所有层级测试堆叠于单文件，难以分模块独立回归 | 按 Crate 下沉各层单元测试 + `crates/bot-app/tests/` 端到端集成测试 |
| `src/desktop/win32.rs` | 715 | 35 | Win32 FFI、截屏、窗口、键鼠、UIA、winget、Shell 混杂 | 拆为 `bot-desktop::win32/` 下 8 个子模块（每文件 ≤ 180 行） |
| `src/mcp_server.rs` | 704 | 3 | 仅 3 函数承载 704 行，含 ~350 行巨型 `match` 分发 | 引入 `ToolHandler + ToolRegistry + ToolPipeline`，按 7 域拆工具文件 |
| `src/monkeyai.rs` | 567 | 12 | 传输层、解码容错、轮询监测、业务派单紧耦合 | 独立为 `bot-baizhi` Crate，拆为 5 个子模块 |
| `src/web.rs` | 530 | 8 | 鉴权中间件、HTTP 协议与 20 条业务路由混于巨型 `match` | 拆为 `bot-app::web/`（`auth`、`server`、4 个分域路由模块） |
| `src/policy.rs` | 526 | 12 | Tier 3 红线、Shell 分类、Glob 与 SQLite 访问耦合 | 独立为 `bot-policy` Crate（无状态纯核心 + `PolicyStore` Trait 注入） |
| `src/schema.rs` | 493 | 16 | 时间算法、ID、DDL 与 FTS5 读写全在一个文件 | 基础算法入 `bot-core`；数据库按域拆为 `bot-store::repo/*` |
| `src/console.html` | 481 | — | HTML、CSS、API 封装与 6 视图逻辑塞在同一单文件 | 拆为 `assets/` 多文件模块（`index.html`/`style.css`/`api.js`/`views/*.js`）编译期嵌入 |

同时结合 `RSI-3.0/CONSTITUTION.md` 复盘的自主迭代教训（单进程膨胀至 13.8 万行、81 张零行表），Bot 2.0 确立的核心策略是：**在引入更多 Windows 长任务能力之前，先用物理 Crate 边界 + Trait 契约 + 自动化防臃肿门禁把模块化结构锁死。**

---

## 2. Bot 2.0 架构全景（5 层 9 Crate 严格 DAG）

```mermaid
flowchart TD
    subgraph L4["L4 接入与交付层（薄壳）"]
        APP["bot-app (bz-emp 单二进制: CLI / stdio MCP / Web / 前端)"]
    end

    subgraph L3["L3 底座连接与运行时编排层"]
        RT["bot-runtime (ToolPipeline 17工具 / 7域插件 / 9域编排服务)"]
        BZ["bot-baizhi (monkeyai-mcp 双向传输 / 512KiB容错 / 会话复用)"]
    end

    subgraph L2["L2 正式 Windows 桌面与浏览器层"]
        DT["bot-desktop (Win32 8子模块 / proc_exec防死锁 / UIA / SoM / Mock)"]
        BR["bot-browser (Chrome/Edge CDP WebSocket / DOM / AXTree)"]
    end

    subgraph L1["L1 持久化、策略与凭据安全层"]
        ST["bot-store (SQLite WAL 9原子仓储 / SAVEPOINT FTS5中文检索)"]
        PL["bot-policy (Tier 0~3策略 / 红线守卫 / 无状态核心)"]
        VT["bot-vault (AES-256-GCM盲填 / BCryptGenRandom / 严防钓鱼域名核验)"]
    end

    subgraph L0["L0 领域契约微内核（零I/O、零DB、零OS）"]
        CORE["bot-core (强类型ID / UTF-8与路径安全工具 / 领域模型 / 时间)"]
    end

    APP --> RT
    APP --> BZ
    APP --> DT
    APP --> ST
    APP --> PL
    APP --> VT
    RT --> BZ
    RT --> DT
    RT --> BR
    RT --> ST
    RT --> PL
    RT --> VT
    BZ --> CORE
    DT --> CORE
    BR --> CORE
    ST --> CORE
    PL --> CORE
    VT --> CORE
```

---

## 3. Bot 2.0 关键量化目标

| 维度 | 1.0 基线 | Bot 2.0 目标（硬门禁强制执行） |
| :--- | :--- | :--- |
| Crate 结构 | 单 Crate（14 个 `.rs`） | 5 层 9 Crate Cargo Workspace（单向 DAG，编译期禁反向依赖） |
| 生产 `.rs` 单文件行数 | 最大 856 行（7 文件 > 450 行） | **≤ 300 行**（仅纯 Win32 ABI 声明 `win32/ffi.rs` 豁免至 ≤ 350 行） |
| 生产单函数行数 | 最大 ~350 行（巨型 `match`） | **≤ 60 行**（通过 `ToolHandler` 与分域路由彻底消除巨型分支） |
| 前端单文件行数 | 481 行单文件 HTML | **≤ 250 行**（按视图与样式拆模块，仍编译期零依赖嵌入二进制） |
| 编译产物形态 | 单二进制 `bz-emp`（4.6 MB） | 保持**单二进制** `bz-emp` / `bz-emp.exe`（零外部运行时依赖） |
| 安全与合规底线 | Tier 0~3 + Human-Lock + Vault | 强化至类型层隔离、无状态纯策略测试、零明文审计与 HITL 标准化 |

---

## 4. 专门文档导航

| 编号 | 文档 | 核心内容 |
| :--- | :--- | :--- |
| 01 | [架构蓝图与 Crate 分层契约](01-architecture-blueprint.md) | 5 层 9 Crate 依赖矩阵、每个 Crate 的目录结构/职责/禁止项、1.0 → 2.0 精确拆解映射表 |
| 02 | [模块化与防臃肿工程规范](02-modularity-and-anti-bloat.md) | 行数与复杂度硬红线、4 大去耦合设计模式（`ToolPipeline` / 分域仓储 / 路由表 / 纯策略）、`check-arch.py` 自动化门禁规格 |
| 03 | [Windows 正式桌面与浏览器执行引擎设计](03-windows-execution-engine.md) | `win32/` 8 子模块详设、Per-Monitor DPI v2、中文输入与剪贴板安全通道、UIA+SoM 联合感知、真实 Chrome/Edge CDP 5 模块设计与保活方案 |
| 04 | [百智办公双向桥接与长任务编排设计](04-baizhi-bridge-and-long-tasks.md) | `bot-baizhi` 5 子模块协议、512 KiB/401 兜底与窗口复用、7 域编排服务、长任务状态机、检查点/预算熔断与技能记忆引擎 |
| 05 | [安全策略、Vault 盲填与 HITL 人机接管规范](05-safety-vault-hitl.md) | Tier 0~3 确定性策略引擎、人机验证/扫码/2FA/支付 HITL 接管全时序、Human-Lock 锁、Vault 盲填防钓鱼与自有账号合规运营规范 |
| 06 | [Bot 2.0 分阶段研发计划与验收里程碑](06-rd-roadmap-and-milestones.md) | Phase 0 ~ Phase 5 完整 WBS 任务分解、依赖关系、风险回退预案、测试分层矩阵与 Windows 真机验收清单 |

---

## 5. 已确认的立项决议

- **演进路径**：在当前 `super-ai-employee/` 原地演进升级为 Bot 2.0 Cargo Workspace；
- **防臃肿门禁标准**：生产 `.rs` ≤ 300 行（`win32/ffi.rs` ≤ 350 行）、生产函数 ≤ 60 行、前端单模块 ≤ 250 行；
- **落地进度（v2.0.0）**：Phase 0 ~ Phase 4 已全部编码落地并完成全仓深度走读与 20 项安全/并发/Windows 兼容性整改（当前 95 个生产 `.rs` 文件、均 89.5 行、最大 281 行 ≤ 300；8 个前端文件最大 169 行 ≤ 250；全工作区 14 项跨平台测试与零警告 Release 编译全绿），现由根级 GitHub Actions 工作流（`../../.github/workflows/super-ai-employee-windows.yml`）持续执行 `windows-latest` MSVC 编译与 Clippy 门禁。
