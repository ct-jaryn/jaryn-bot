# 百智超级 AI 员工 · Bot 2.0 研发计划与架构设计总览

> 版本定位：Bot 2.0（v2.0.0 9-Crate 基线已落地）→ **Bot 2.1 演进设计（双脑可插拔 × 全虚拟化拟人键鼠 × 轻量四层认知记忆）**  
> 核心原则：**自有 LLM/VLM 与百智办公双脑可选 × 正式 Windows 桌面拟人化/全虚拟 HID 执行 × 5 层严格模块化 × 防臃肿硬门禁 × HITL 合规接管**

---

## 1. 架构定位与防臃肿核心原则

`baizhi-employee`（`bz-emp`）已完成从早期单体原型向 **5 层 9 Crate 单二进制 Rust Workspace（v2.0.0）** 的模块化收口，现以 **Bot 2.1（Phase 6～9）** 为演进主线推进四大方向：
- **双脑可插拔解耦**：自有 LLM/VLM 多模态大脑与百智办公（`monkeyai-mcp`）平级抽象，有自有模型时独立直连、无自有模型时自动借脑百智办公、两者兼具时混合协作；
- **全虚拟化拟人键鼠**：真人生物力学动力学（OU 节律漂移 + Fitts 弯曲轨迹 + 键盘波动节律）叠加三级 `InputBackend`（零驱动逐帧 `SendInput` / 纯软件 UMDF2 VHF 虚拟 HID / 可选 BLE HID）；
- **轻量四层认知记忆与磁盘自清理**：单文件 SQLite 记住“看过什么、做过什么”，兼顾专业召回与宿主机极轻开销；
- **自动化防臃肿门禁**：生产 `.rs` ≤ 300 行、单函数 ≤ 60 行、0 空表、严格 DAG 依赖，从编译期与门禁层杜绝长期演进熵增。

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
| 06 | [Bot 2.0 / 2.1 分阶段研发计划与验收里程碑](06-rd-roadmap-and-milestones.md) | Phase 0 ~ Phase 5（v2.0.0 基线）与 Phase 6 ~ Phase 9（双脑/虚拟 HID 拟人键鼠/四层记忆/不断链长目标）完整 WBS 与 DoD |
| 07 | [双大脑可插拔架构与不断链长任务自治设计](07-dual-brain-and-autonomy-design.md) | 自有 LLM/VLM 直连大脑 + 百智办公可选降级/能力插件（`auto`/`native_llm`/`baizhi_fallback`/`hybrid`）、真多模态视觉闭环、Goal Graph 跨天不断链引擎 |
| 08 | [全虚拟化键鼠模拟与真人生物力学动力学设计](08-virtual-hid-and-humanized-input.md) | OU 动态节律漂移、Fitts 定律弯曲鼠标轨迹/微震颤/过冲回拉、键盘 Dwell/Flight 节律、`InputBackend` 三级虚拟化后端（`Win32SendInput` / UMDF2 VHF 纯软件虚拟 HID / 可选 BLE HID）与急停看门狗 |
| 09 | [轻量级四层认知记忆与资源自清理设计](09-lightweight-cognitive-memory.md) | 单文件 SQLite 四层记忆（工作 / 情景视觉行动 / FTS5+可选 int8 向量语义 / 程序性 SOP）、睡眠整理与全链路磁盘 GC 防爆设计 |
| 10 | [Bot 2.1 工程落地规格手册](10-config-protocol-and-driver-spec.md) | `brain.toml`/`input.toml`/`memory.toml` 完整 Schema、UMDF2 VHF 复合 HID 报告结构与 IOCTL 协议、4 档动力学参数矩阵、Migration v2 DDL 与增量 HTTP API |

---

## 5. 已确认的立项决议

- **演进路径**：在当前 `super-ai-employee/` 原地演进升级为 Bot 2.0 Cargo Workspace；
- **防臃肿门禁标准**：生产 `.rs` ≤ 300 行（`win32/ffi.rs` ≤ 350 行）、生产函数 ≤ 60 行、前端单模块 ≤ 250 行；
- **落地进度（v2.0.0 基线）**：Phase 0 ~ Phase 4 已全部编码落地并完成全仓深度走读与 20 项安全/并发/Windows 兼容性整改（当前 95 个生产 `.rs` 文件、均 89.5 行、最大 281 行 ≤ 300；8 个前端文件最大 169 行 ≤ 250；全工作区 14 项跨平台测试与零警告 Release 编译全绿），现由根级 GitHub Actions 工作流（`../../.github/workflows/super-ai-employee-windows.yml`）持续执行 `windows-latest` MSVC 编译与 Clippy 门禁；
- **演进设计定稿（Bot 2.1 · Phase 6~9 预留）**：已完成 `07`（自有 LLM/VLM 与百智办公双脑解耦 + Goal Graph 不断链引擎）、`08`（真人生物力学键鼠动力学 + UMDF2 VHF 全软件虚拟化 HID 驱动架构）、`09`（单 SQLite 四层轻量认知记忆与磁盘 GC）与 `10`（配置 Schema / HID 字节协议 / 动力学参数矩阵 / Migration v2 DDL 落地规格）全套详设，待按 Phase 6 → Phase 9 依次编码落地并保持 `check-arch.py` 全绿。
