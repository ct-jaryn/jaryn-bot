# MCP 工具契约与 HTTP 控制台 API 参考（Bot 2.0）

## 1. MCP 工具清单（`bz-emp mcp`，stdio JSON-RPC 2.0 · 共 17 个工具）

所有暴露给百智办公的工具均通过 `bot-runtime::ToolPipeline` 注册，受 `bot-policy` Tier 0~3 确定性策略与 Human-Lock 物理键鼠锁保护，并与 `scripts/check-arch.py` 自动保持双向同步：

| 工具名 | 风险等级 | 说明 |
| :--- | :--- | :--- |
| `bzemp_screen_capture` | Tier 0 (read) | 截取正式桌面或指定窗口（`window_query`）画面并保存 PNG，可选叠加 Set-of-Mark (SoM) 编号框与返回元素索引 |
| `bzemp_desktop_inspect` | Tier 0 (read) | 返回虚拟桌面分辨率、全部可见窗口列表（含真实进程名）及焦点窗口 UIA 交互控件树（包裹 `<untrusted_screen_data>`） |
| `bzemp_window_manage` | Tier 1 (act) | 激活前置、最大化、最小化、移动缩放或关闭指定窗口（人工接管期间锁定） |
| `bzemp_mouse_action` | Tier 1 (act) | 鼠标移动、左/右键单击、双击、拖拽、滚轮（支持按 SoM `element_id` 或像素坐标操作；接管锁定期间物理拒绝） |
| `bzemp_keyboard_action` | Tier 1 (act) | 中文双通道输入（短文本 Unicode / 长文本剪贴板原子粘贴并还原）与组合快捷键（接管锁定期间物理拒绝） |
| `bzemp_browser_session` | Tier 0/1 | 启动/探测正式桌面 Chrome/Edge CDP 会话，支持 `ensure` / `probe` / `list_tabs` / `new_tab` / `close_tab` |
| `bzemp_browser_action` | Tier 0/1/2 | 通过 CDP 执行 `navigate`、`read_dom`（含只读 `hitl_signals`）、`ax_tree`、`click`、`type`、`scroll`、`wait_for`、`screenshot`、`extract` |
| `bzemp_software_manage` | Tier 0/2 | `list`/`search` 自动放行并结构化解析 `winget` 表格；`install`/`upgrade`/`uninstall` 走 Tier 2 审批静默执行 |
| `bzemp_shell_exec` | Tier 1/2/3 | 受控执行 UTF-8 PowerShell/Shell 命令：Tier 3 硬拦破坏性命令，只读自动放行，写入走 Tier 2 审批 |
| `bzemp_vault_list` | Tier 0 (read) | 列出本地加密 Vault 可用凭据的 `alias`、类型与域名/应用白名单（**绝不返回明文**） |
| `bzemp_vault_use` | Tier 2 (sensitive) | 核验当前域名/应用命中白名单后，由 Rust 引擎将瞬时解密凭据盲填至目标输入框（模型与日志全程不见明文） |
| `bzemp_task_checkpoint` | Tier 0/1 | 为长任务落盘可恢复阶段检查点（阶段号、摘要、截图、上下文）并续租心跳与校验步数预算 |
| `bzemp_task_status` | Tier 0 (read) | 读取长任务当前状态、最近 5 个检查点、待处理审批与人工接管状态 |
| `bzemp_memory_save` | Tier 1 (act) | 沉淀软件路径、操作 SOP、账号风格或踩坑经验到长期记忆库 |
| `bzemp_memory_search` | Tier 0 (read) | 通过 SQLite FTS5 + 中文 bigram 检索历史操作经验 |
| `bzemp_skill_list` | Tier 0 (read) | 查询本机已沉淀的可复用桌面长任务技能 SOP 步骤清单（支持按 `category` 过滤） |
| `bzemp_request_human_takeover` | Tier 0 (HITL) | **人机验证/扫码登录/2FA/支付唯一合规出口**：自动抓拍现场截图、激活 Human-Lock 冻结键鼠并提醒人类桌面介入 |

> **安全边界**：`resolve_approval`、`resolve_takeover`、`vault_put`、`policy_add`、`skill_save` 等治理动作**物理不存在于 `ToolPipeline`**，仅允许人类通过本地 CLI 或控制台执行。

---

## 2. 本地 HTTP 控制台 API（`bz-emp serve`，默认 `127.0.0.1:17920`）

所有响应统一附带严格安全头（`Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:`、`X-Frame-Options: DENY`、`X-Content-Type-Options: nosniff`、`Referrer-Policy: no-referrer`）。`POST /api/*` 校验 `Host`/`Origin`（环回地址兼容 `127.0.0.1` 与 `localhost` 等价）与 `X-BZ-EMP: console`；配置 `BZ_EMP_API_TOKEN` 时强制校验恒定时间 `Authorization: Bearer <token>`，前端控制台内置令牌解锁与受鉴权 Blob 截图加载。

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `GET` | `/` 及 `/assets/*` | 8 文件编译期嵌入式模块化中文工作台（零内联脚本） |
| `GET` | `/healthz` | 健康检查（版本、桌面后端、Windows Session 0 诊断、Human-Lock 与待审批数） |
| `GET` | `/api/overview` | 全局仪表盘（百智连接路径、桌面会话健康、开放接管工单与核心统计） |
| `GET` | `/api/baizhi/connect` | 主动探测本机 `monkeyai-mcp`，返回正式项目与模型列表 |
| `GET` | `/api/tasks` | 列出全部长任务 |
| `GET` | `/api/tasks/detail?id=<tid>` | 获取单个任务完整详情（含最近 5 条检查点、待审批与开放接管单） |
| `POST` | `/api/tasks` | 创建长任务（支持调度模式、预算与绑定百智项目） |
| `POST` | `/api/tasks/dispatch` | 将任务派发或原生续接至百智办公（支持 `async: true` 非阻塞后台派发与桌面并发防重派守卫） |
| `POST` | `/api/tasks/pause` | 手动暂停任务 |
| `POST` | `/api/tasks/resume` | 将 `paused`/`failed` 任务恢复为 `queued` 继续从检查点续跑 |
| `GET` | `/api/approvals` | 列出 Tier 2 审批记录 |
| `POST` | `/api/approvals/resolve` | 人类批准（`once`/`session`/`always`）或拒绝审批单 |
| `GET` | `/api/takeovers` | 列出 HITL 人机验证/登录/2FA/支付接管工单 |
| `POST` | `/api/takeovers/resolve` | 人类确认桌面验证完成，解除 Human-Lock 锁定并恢复任务 |
| `GET` | `/api/desktop/windows` | 列出当前所有可见桌面窗口与会话健康状态 |
| `GET` | `/api/desktop/screenshot?file=<png>` | 读取 `<data_dir>/screenshots/` 下单段 PNG 截图（用于看屏与 HITL 现场图预览） |
| `POST` | `/api/desktop/capture` | 触发全屏或指定 `window_query` 单窗口抓屏与 SoM 标注 |
| `GET` | `/api/vault` | 列出 Vault 凭据元数据（无密文、无明文） |
| `POST` | `/api/vault` 与 `/api/vault/remove` | 加密写入/轮换凭据（硬禁 CVV）或删除指定凭据 |
| `GET` / `POST` | `/api/policies` 与 `/api/policies/delete` | 查看、新增或删除 `allow`/`ask`/`deny` 确定性策略规则 |
| `GET` / `POST` | `/api/memory` | 检索（`?q=`）或保存 FTS5 中文长期操作记忆 |
| `GET` / `POST` | `/api/skills` 与 `/api/skills/delete` | 列出、保存或删除可复用技能 SOP |
| `GET` / `POST` | `/api/sessions` 与 `/api/sessions/archive` | 查看或归档百智办公桌面会话台账 |
| `GET` | `/api/events` | 查询 append-only 审计事件流 |

---

## 3. Bot 2.1 接口与多模态演进预留（尚未注册入当前 v2.0.0 代码）

> **门禁说明**：上方第 1 节的 17 个工具与第 2 节的 HTTP 路由代表当前 **v2.0.0 已实现并受 `scripts/check-arch.py` 双向校验**的精确契约。Bot 2.1（Phase 6～9）规划的以下扩展将在对应 Phase 编码落地时再并入正式契约表（完整规格见 [10-config-protocol-and-driver-spec.md](bot2/10-config-protocol-and-driver-spec.md)）：
> - **MCP 视觉多模态内联**：当配置开启 `mcp_inline_image = true` 时，截屏类工具除返回 `type: "text"` JSON 外，同步附带标准 MCP `type: "image"` 内容块；
> - **百智办公可选能力委托**：在 `hybrid` 双脑模式下，计划向自有大脑按需开放百智委托子任务能力（见 [07-dual-brain-and-autonomy-design.md](bot2/07-dual-brain-and-autonomy-design.md) §6）；
> - **增量控制台 API**：预留 `/api/brain/status`、`/api/brain/config`、`/api/input/status`、`/api/input/profile`、`/api/memory/episodes`、`/api/maintenance/gc` 与 `/api/tasks/goals`。
