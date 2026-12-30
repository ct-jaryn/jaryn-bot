# MCP 工具契约与 HTTP 控制台 API 参考（Bot 2.1 · v2.1.0）

## 1. MCP 工具清单（`bz-emp mcp`，stdio JSON-RPC 2.0 · 共 18 个工具）

所有暴露给百智办公与自有 VLM 主脑的工具均通过 `bot-runtime::ToolPipeline` 注册，受 `bot-policy` Tier 0~3 确定性策略与 Human-Lock 15ms 急停锁保护，并与 `scripts/check-arch.py` 自动保持双向同步。当 `brain.toml` 中开启 `mcp_inline_image = true` 时，含 `screenshot_path` 的工具响应会自动附加标准 MCP `{"type":"image","data":"...","mimeType":"image/png"}` 多模态内容块。

| 工具名 | 风险等级 | 说明 |
| :--- | :--- | :--- |
| `bzemp_screen_capture` | Tier 0 (read) | 截取正式桌面或指定窗口（`window_query`）画面并保存 PNG，可选叠加 Set-of-Mark (SoM) 编号框与返回元素索引 |
| `bzemp_desktop_inspect` | Tier 0 (read) | 返回虚拟桌面分辨率、全部可见窗口列表（含真实进程名）及焦点窗口常驻 STA UIA 交互控件树（包裹 `<untrusted_screen_data>`） |
| `bzemp_window_manage` | Tier 1 (act) | 激活前置、最大化、最小化、移动缩放或关闭指定窗口（人工接管期间锁定） |
| `bzemp_mouse_action` | Tier 1 (act) | 拟人生物力学鼠标操作（Fitts + 弯曲 Minimum-Jerk + 微震颤 + 过冲回拉，支持 SoM `element_id` 框内自然落点；Human-Lock 15ms 急停） |
| `bzemp_keyboard_action` | Tier 1 (act) | 对数正态击键节律与中文短语分块输入（长非密文支持剪贴板安全通道，Vault 密文强制 `no_clipboard=true`；Human-Lock 急停） |
| `bzemp_browser_session` | Tier 0/1 | 启动/探测正式桌面 Chrome/Edge CDP 会话（含 Windows 注册表 App Paths 兜底），支持 `ensure`/`probe`/`list_tabs`/`new_tab`/`close_tab` |
| `bzemp_browser_action` | Tier 0/1/2 | 通过 CDP 执行 `navigate`、`read_dom`（含只读 `hitl_signals`）、`ax_tree`、`click`、`type`、`scroll`、`wait_for`、`screenshot`、`extract` |
| `bzemp_software_manage` | Tier 0/2 | `list`/`search` 自动放行并结构化解析 `winget` 表格（含硬超时防挂死）；`install`/`upgrade`/`uninstall` 走 Tier 2 审批静默执行 |
| `bzemp_shell_exec` | Tier 1/2/3 | 受控执行 UTF-8 PowerShell/Shell 命令：Tier 3 硬拦破坏性命令，只读自动放行，写入走 Tier 2 审批 |
| `bzemp_vault_list` | Tier 0 (read) | 列出本地加密 Vault 可用凭据的 `alias`、类型与域名/应用白名单（**绝不返回明文**） |
| `bzemp_vault_use` | Tier 2 (sensitive) | 核验 CDP 真实标签页 URL 或系统真实前台进程名命中白名单后，由 Rust 引擎将瞬时解密凭据盲填至目标输入框（零剪贴板、零日志回显） |
| `bzemp_task_checkpoint` | Tier 0/1 | 为长任务落盘可恢复阶段检查点（同步沉淀 L2 情景记忆）、续租心跳并校验步数预算 |
| `bzemp_task_status` | Tier 0 (read) | 读取长任务当前状态、最近 5 个检查点、待处理审批与人工接管状态 |
| `bzemp_memory_save` | Tier 1 (act) | 沉淀软件路径、操作 SOP、账号风格或踩坑经验到长期记忆库（自动拦截疑似明文密码/Token） |
| `bzemp_memory_search` | Tier 0 (read) | 通过 SQLite FTS5 + 中文 bigram + 艾宾浩斯衰减与置顶权重检索历史操作经验 |
| `bzemp_skill_list` | Tier 0 (read) | 查询本机已沉淀的可复用桌面长任务技能 SOP 步骤清单（支持按 `category` 过滤） |
| `bzemp_request_human_takeover` | Tier 0 (HITL) | **人机验证/扫码登录/2FA/支付唯一合规出口**：立即触发 `Human-Lock` 与 `release_all()`、抓拍现场截图、写入 L2 情景并推送 HTTPS Webhook |
| `bzemp_baizhi_delegate` | Tier 1 (act) | （Hybrid 双脑可选插件）将指定子任务委派给本机百智办公（MonkeyAI）执行并取回结果，未安装或禁用百智时自动提示不可用 |

> **安全边界**：`resolve_approval`、`resolve_takeover`、`vault_put`、`policy_add`、`skill_save`、`memory_forget` 等治理动作**物理不存在于 `ToolPipeline`**，仅允许人类通过本地 CLI 或控制台执行。

---

## 2. 本地 HTTP 控制台 API（`bz-emp serve`，默认 `127.0.0.1:17920`）

所有响应统一附带严格安全头（`Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:`、`X-Frame-Options: DENY`、`X-Content-Type-Options: nosniff`、`Referrer-Policy: no-referrer`）。`POST /api/*` 校验 `Host`/`Origin`（环回地址兼容 `127.0.0.1` 与 `localhost` 等价）与 `X-BZ-EMP: console`；配置 `BZ_EMP_API_TOKEN` 时强制校验恒定时间 `Authorization: Bearer <token>`。

| 方法 | 路径 | 说明 |
| :--- | :--- | :--- |
| `GET` | `/` 及 `/assets/*` | 9 文件编译期嵌入式模块化中文工作台（含 Bot 2.1 双脑与拟人引擎面板，零内联脚本） |
| `GET` | `/healthz` | 健康检查（版本、桌面后端、Windows Session 0 诊断、Human-Lock 与待审批数） |
| `GET` | `/api/overview` | 全局仪表盘（百智连接路径、桌面会话健康、开放接管工单与核心统计） |
| `GET` | `/api/baizhi/connect` | 主动探测本机 `monkeyai-mcp`，返回正式项目与模型列表 |
| `GET` | `/api/brain/status` | 查询双脑路由配置、当前实际生效大脑（`native_llm`/`hybrid`/`baizhi_fallback`/`degraded`）、模型与预算状态 |
| `POST` | `/api/brain/config` | 热更新 `brain.toml` 大脑模式、Base URL、主模型、`mcp_inline_image` 与日预算（绝不落盘 API Key） |
| `GET` | `/api/input/status` | 查询当前激活输入后端（`virtual-hid-vhf`/`win32-sendinput`/`mock`）、拟人档位、OU 节律因子与 Human-Lock 状态 |
| `POST` | `/api/input/profile` | 热切换拟人动力学人设档位（`natural_default`/`careful_browse`/`fast_operator`）与输入后端偏好并落盘 `input.toml` |
| `GET` | `/api/tasks` | 列出全部长任务 |
| `GET` | `/api/tasks/detail?id=<tid>` | 获取单个任务完整详情（含最近 5 条检查点、待审批与开放接管单） |
| `GET` | `/api/tasks/goals?id=<tid>` | 获取任务跨天不断链目标树（`GoalGraph` 节点、当前活跃子目标与历史反思） |
| `POST` | `/api/tasks/goals/init` | 为指定任务幂等初始化目标树 |
| `POST` | `/api/tasks/goals/advance` | 推进当前活跃子目标并记录一次策略反思 |
| `POST` | `/api/tasks` | 创建长任务（自动按类别初始化 `GoalGraph` 目标树） |
| `POST` | `/api/tasks/dispatch` | 按双脑路由启动自主执行或原生续接至百智办公（支持 `async: true` 非阻塞后台派发） |
| `POST` | `/api/tasks/pause` / `/api/tasks/resume` | 手动暂停任务或将 `paused`/`failed` 任务恢复为 `queued` 继续从检查点续跑 |
| `GET` / `POST` | `/api/approvals` 与 `/api/approvals/resolve` | 列出或批准（`once`/`session`/`always`）/拒绝 Tier 2 审批单 |
| `GET` / `POST` | `/api/takeovers` 与 `/api/takeovers/resolve` | 列出或解除 HITL 人机验证/登录/2FA/支付接管工单（解除最后一个工单自动释放驱动层 Human-Lock） |
| `GET` / `POST` | `/api/desktop/windows`、`/api/desktop/screenshot`、`/api/desktop/capture` | 查看桌面窗口、获取截屏或触发全屏/单窗口 SoM 抓屏 |
| `GET` / `POST` | `/api/vault` 与 `/api/vault/remove` | 列出元数据、加密写入/轮换凭据（Windows 自动 DPAPI 保护 `vault.key`，硬禁 CVV）或删除凭据 |
| `GET` / `POST` | `/api/policies` 与 `/api/policies/delete` | 查看、新增或删除 `allow`/`ask`/`deny` 确定性策略规则 |
| `GET` / `POST` | `/api/memory`、`/api/memory/episodes`、`/api/memory/pin`、`/api/memory/forget` | 检索/保存 L3 长期事实、查询 L2 情景记忆、置顶强化或原子遗忘（同步删 FTS5 与向量） |
| `POST` | `/api/maintenance/gc` | 立即执行磁盘自维护 GC（LRU 清理超配额截图且保 `latest.png`/未决 HITL、清理浏览器缓存且保 Cookies、WAL 截断与 L2->L3 巩固） |
| `GET` / `POST` | `/api/skills` 与 `/api/skills/delete` | 列出、保存或删除可复用技能 SOP |
| `GET` / `POST` | `/api/sessions` 与 `/api/sessions/archive` | 查看或归档百智办公桌面会话台账 |
| `GET` | `/api/events` | 查询 append-only 审计事件流 |
