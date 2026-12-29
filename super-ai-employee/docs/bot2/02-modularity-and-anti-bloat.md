# 02 · 模块化设计与防臃肿工程规范

> **设计信条**：不能靠口头呼吁“写干净点”来防止代码臃肿；必须把模块化约束转化为**编译器强制的 Crate 边界、不可绕过的 Trait 扩展点、以及每次构建必跑的自动化架构门禁（Architecture Fitness Gate）**。

---

## 1. 量化防臃肿红线（硬门禁）

以下指标由 `scripts/check-arch.py` 在本地与 CI 强制校验，任一项超标直接退出码非 `0` 拦截合并：

| 指标项 | 硬上限 | 说明与唯一豁免规则 |
| :--- | :--- | :--- |
| 生产 Rust 源码单文件行数 | **≤ 300 行** | 统计 `crates/*/src/**/*.rs`（排除 `#[cfg(test)]` 模块与测试文件）；仅纯 Win32 ABI 声明文件 `win32/ffi.rs` 豁免至 **≤ 350 行** |
| 生产 Rust 单函数行数 | **≤ 60 行** | 含函数签名至闭合 `}`；超过即必须抽取内聚子函数或拆分 Handler |
| 单函数参数数量 | **≤ 6 个** | 超过 6 个参数必须封装为具名 Request/Config Struct（消灭 `#[allow(clippy::too_many_arguments)]`） |
| 前端单文件行数 | **≤ 250 行** | 统计 `crates/bot-app/assets/**/*.{html,css,js}` |
| `match` 路由分支膨胀 | **禁止集中式巨型 `match`** | MCP 工具分发严禁写 `match tool_name { ... }`，必须通过 `ToolRegistry` 动态注册 |
| SQLite 空表/幽灵表 | **0 张** | 每张建表 DDL 必须在 `bot-store/src/repo/` 中存在对应读写调用，严禁预建无主链路调用的表 |
| Crate 依赖方向 | **严格 DAG** | 禁止任何下层依赖上层，禁止 L1 与 L2 横向互引 |
| 编译与 lint 警告 | **0 warnings** | 强制 `RUSTFLAGS="-D warnings"` 与 `cargo clippy --workspace --all-targets -- -D warnings` |

---

## 2. 消灭臃肿的 4 大核心设计模式

### 模式一：`ToolHandler + ToolRegistry + ToolPipeline`（消灭 350 行 MCP 巨型 `match`）

1.0 的 `mcp_server.rs` 将 16 个工具的 JSON Schema 定义与执行逻辑全塞进 2 个超大函数，每加 1 个新工具就会让文件膨胀 40~60 行。Bot 2.0 改为**注册表 + 责任链管道**：

```rust
// crates/bot-core/src/tool.rs
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: serde_json::Value,
}

pub trait ToolHandler: Send + Sync {
    fn spec(&self) -> ToolSpec;
    fn default_risk(&self, args: &serde_json::Value) -> RiskTier;
    fn extract_target(&self, args: &serde_json::Value) -> String { String::new() }
    fn is_mutating_desktop(&self, _args: &serde_json::Value) -> bool { false }
    fn audit_detail(&self, args: &serde_json::Value) -> serde_json::Value {
        serde_json::json!({ "target": self.extract_target(args) })
    }
    fn execute(&self, ctx: &ToolContext, args: &serde_json::Value) -> anyhow::Result<serde_json::Value>;
}
```

```rust
// crates/bot-runtime/src/pipeline.rs（统一管道，仅 ~120 行）
pub struct ToolPipeline {
    handlers: HashMap<&'static str, Box<dyn ToolHandler>>,
}

impl ToolPipeline {
    pub fn register(&mut self, h: impl ToolHandler + 'static) {
        let name = h.spec().name;
        assert!(self.handlers.insert(name, Box::new(h)).is_none(), "重复注册工具: {name}");
    }

    pub fn invoke(&self, ctx: &ToolContext, name: &str, args: &Value, is_bg: bool) -> Result<Value> {
        let handler = self.handlers.get(name)
            .ok_or_else(|| anyhow!("安全边界：工具 '{name}' 不在白名单中"))?;
        // 1. 统一策略引擎 + Human-Lock 评估
        // 2. Tier 2 自动挂起审批单 / Tier 3 物理拦截或触发 HITL
        // 3. 调用 handler.execute(ctx, args)
        // 4. 调用 handler.audit_detail(args) 写入脱敏审计事件（Vault 永不落明文）
    }
}
```

**收益**：新增第 17 个桌面工具时，只需在对应域文件实现一个 40 行左右的 `struct` 并在启动装配处 `register(...)` 一行，**完全不碰策略层、MCP 协议壳与审计逻辑**。

---

### 模式二：按领域拆分的 Repository 模式（业务层零手写 SQL）

1.0 中 `orchestrator.rs`、`web.rs`、`policy.rs`、`vault.rs` 到处散布原始 SQL 字符串，导致改一个表字段需要全仓搜索。Bot 2.0 规定：
- **只有 `crates/bot-store/src/repo/*.rs` 允许出现 SQL 语句**；
- 上层服务通过强类型方法和领域 Struct 交互（例如 `TasksRepo::transition_status(&self, id: &TaskId, from: TaskStatus, to: TaskStatus, note: &str)`）；
- 使用 `TaskStatus` 枚举而非裸字符串 `"running"` / `"waiting_human"`，让编译期类型检查根除拼写错误和非法状态流转。

---

### 模式三：无状态纯策略内核（`bot-policy` 与存储解耦）

`bot-policy` 不直接依赖 `rusqlite`，而是定义极简只读端口 Trait：

```rust
// crates/bot-policy/src/evaluator.rs
pub trait PolicyStore {
    fn open_takeover(&self) -> anyhow::Result<Option<OpenTakeoverSummary>>;
    fn list_rules(&self) -> anyhow::Result<Vec<PolicyRule>>;
    fn consume_matching_approval(
        &self,
        task_id: Option<&TaskId>,
        tool: &str,
        target: &str,
    ) -> anyhow::Result<Option<GrantedApproval>>;
}
```

**收益**：测试 Tier 0~3 所有边界组合、优先级冲突（`deny > ask > allow`）与 Human-Lock 行为时，只需传内存 `FakePolicyStore`，零磁盘 I/O、微秒级执行。

---

### 模式四：分域路由表 + 零依赖模块化前端（消灭 481 行单页 HTML）

- **后端 Web 路由**：`bot-app::web::server` 只做 HTTP 读取、鉴权中间件（`auth.rs`）和前缀派发：
  - `/api/tasks*` → `routes::tasks`
  - `/api/approvals*`, `/api/takeovers*`, `/api/policies*` → `routes::governance`
  - `/api/desktop/*` → `routes::desktop`
  - `/api/vault*`, `/api/memory*`, `/api/events*`, `/api/baizhi/*` → `routes::system`
- **前端工作台**：拆分为独立源码文件，由 `bot-app` 在编译期通过 `include_str!` 嵌入单二进制并通过 `/assets/*` 路由提供（配合 `Content-Security-Policy: default-src 'self'` 彻底禁内联脚本！）：
  - `assets/index.html`（纯语义结构，零 `<script>` 内联逻辑）
  - `assets/style.css`
  - `assets/api.js`（统一 `fetch`、`X-BZ-EMP: console` 头、安全 DOM 工厂）
  - `assets/views/{tasks,governance,desktop,vault_memory}.js`（每视图 ≤ 150 行）

---

## 3. 自动化架构门禁（`scripts/check-arch.py`）规格

在 Phase 0 落地 `scripts/check-arch.py`，纳入 `build-unix.sh`、`build-windows.ps1` 与 GitHub Actions Windows CI 的前置门禁，执行 **6 项**确定性静态检查（脚本内置跨平台路径归一化 `/` 与 UTF-8 输出重配置，完整兼容 Windows）：

1. **文件行数审计**：遍历 `crates/*/src/**/*.rs`（跳过测试模块）与 `crates/bot-app/assets/**/*`，超阈值打印精确文件路径与实际行数并报错。
2. **函数粒度审计**：解析 Rust 顶层/impl 内 `fn` 块花括号深度，检出超过 60 行的生产函数与超过 6 个参数的函数。
3. **Crate DAG 依赖审计**：读取 `crates/*/Cargo.toml`，对照第 1 篇的合法依赖矩阵检查，检出任意非法跨层或循环依赖。
4. **SQL 泄漏审计**：扫描除 `crates/bot-store/` 之外的所有生产 `.rs` 文件，若出现 `SELECT ` / `INSERT INTO ` / `UPDATE ` / `DELETE FROM `（排除注释与文档测试）直接告警拦截。
5. **UTF-8 字节截断隐患审计**：禁止对文本变量（`stdout`/`stderr`/`haystack`/`text`/`summary` 等）直接调用 `String::truncate(...)`，强制统一使用 `bot_core::truncate_utf8_bytes`，从门禁层根除中文多字节截断 panic。
6. **工具与文档一致性审计**：从 `crates/bot-runtime/src/tools/` 提取所有注册的 `bzemp_*` 工具名（当前 17 个），核对与 `docs/mcp-tools-and-api.md` 工具表 100% 一致。

### 豁免治理规则
- 禁止随意加白名单绕过门禁；
- 唯一允许的文件行数豁免为 `crates/bot-desktop/src/win32/ffi.rs`（≤ 350 行，因其为纯 C ABI 声明表）；
- 若未来出现必须超限的特殊模块，须在 `docs/bot2/02-modularity-and-anti-bloat.md` 登记豁免理由与收敛截止期。

---

## 4. Bot 2.1 演进期间的防臃肿扩展约定（Phase 6 ~ Phase 9）

随着 `07`（双脑）、`08`（拟人动力学与虚拟 HID）、`09`（四层认知记忆）进入实施阶段，防臃肿门禁同步演进并**绝不放宽**：

1. **DAG 增量规则**：Phase 6 引入 L3 `crates/bot-brain` 时，在 `scripts/check-arch.py` 的 `ALLOWED_INTERNAL_DEPS` 中仅登记 `"bot-brain": {"bot-core"}`，严禁 `bot-brain` 与 `bot-baizhi` 横向互引；
2. **拟人引擎模块化切分**：`crates/bot-desktop/src/human/` 严格按 `rhythm.rs`、`mouse_kinematics.rs`、`keyboard_dynamics.rs`、`player.rs` 拆分为 4 个独立文件（单文件 ≤ 220 行、单函数 ≤ 60 行），参数统一收拢为具名 `HumanProfile` Struct（严禁超 6 参数签名）；
3. **虚拟 HID 驱动物理隔离**：Windows UMDF2 VHF 驱动位于 `super-ai-employee/drivers/bz-vhid/`，与单二进制 Rust Workspace 物理隔离，不影响 `bz-emp` 零外部依赖构建；
4. **0 空表铁律延续**：`10-config-protocol-and-driver-spec.md` 中的 Migration v2 增量表严禁提前建空壳，必须在对应 Phase 同步提交完整的 `bot-store::repo::*` 读写与主链路调用。
