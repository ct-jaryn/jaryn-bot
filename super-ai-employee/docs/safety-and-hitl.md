# 安全模型、Vault 盲填与人机验证 HITL 接管规范

## 1. 人机验证（CAPTCHA）与认证边界的合规处理

在真实电脑上操作浏览器和各类软件时，经常会遇到图形验证码、滑块拼图、Cloudflare Turnstile、reCAPTCHA、短信验证码、App 扫码登录或双因素认证（2FA）。

### 明确红线
- 本项目**严禁且不包含**任何自动破解、识别、计算、模拟绕过 CAPTCHA / 反机器人校验 / 访问控制的功能或第三方打码集成。

### 标准工程方案：HITL（Human-in-the-Loop）实时接管
`bz-emp` 将“人类接管”设计为一等状态机，做到**“遇到验证秒停、人类无冲突操作、完成后无缝续跑”**：

1. **识别与挂起**：当百智办公模型在截屏或网页 DOM 中识别到人机验证/扫码登录/2FA/支付页时，立即调用 `bzemp_request_human_takeover(task_id, reason_kind, summary, window_title, url)`。
2. **物理冻结键鼠与浏览器写操作（Human-Lock）**：
   - Rust 引擎将 `human_takeovers` 表插入 `status='open'` 工单，并将对应 `tasks.status` 置为 `waiting_human`；
   - 只要数据库存在任意 `open` 状态的接管工单，策略引擎返回 `PolicyDecision::HumanLockBlocked`，物理拒绝所有桌面键鼠写入（`mouse_action`/`keyboard_action`/`window_manage`）与浏览器变更（含 `bzemp_browser_session` 的新建/关闭标签），且绝不重复创建新工单；
   - 多工单并存时，`resolve_human_takeover` 按剩余未关闭工单实时计算 `human_lock_active`，确保全部接管都处理完毕才彻底解锁。
3. **保留现场与强提醒**：
   - 引擎自动抓拍一张高清晰度现场截图保存至 `<data_dir>/screenshots/`（任务 ID 经 `sanitize_filename_token` 清洗，彻底杜绝路径穿越）；
   - 控制台每 8 秒温和轮询并置顶高亮显示接管工单（含受鉴权 Blob 现场图预览），同时在后台线程异步触发可选 Webhook，不阻塞 Human-Lock 即时生效。
4. **人类亲自验证并一键恢复**：
   - 你直接在正式 Windows 桌面（或远程桌面）上亲自滑完滑块、扫完码、输入手机验证码；
   - 在控制台点击「我已完成验证，恢复 AI 继续执行」（或运行 `./bz-emp takeover resolve <takeover_id> --note "已通过人机验证"`）；
   - 引擎解除 Human-Lock、记录审计事件，并通过 `monkeyai_continue_task` 续接同一百智办公桌面会话，从最后一个检查点继续执行后续长任务！

---

## 2. AES-256-GCM 凭据盲填（Vault）

参考 `jaryn-bot` 的 Vault 模型，彻底切断凭据泄露路径：
- **密钥隔离**：首次初始化自动在 `<data_dir>/vault.key` 生成 32 字节操作系统级 CSPRNG 随机主密钥（Windows 原生调用 `bcrypt.dll` 的 `BCryptGenRandom`，Unix 读取 `/dev/urandom` 并设 `0600` 权限），也可由环境变量 `BZ_EMP_VAULT_KEY`（64 位十六进制）注入。
- **Write-Only 对模型不可见与双层防钓鱼**：
  - `bzemp_vault_list` 仅返回 `alias`、`kind`、`allowed_domains`、`allowed_apps`、`updated_at`；
  - `domain_guard.rs` 严格截断 `/ ? # \` 后的 authority，物理禁止 `@`（拦截 `https://evil.com?x=@baizhi.cloud` 与 `https://baizhi.cloud@evil.com`）及 `javascript:`/`file:` 等非 HTTP 协议，且进程名白名单不做宽泛子串匹配；
  - 执行 `bzemp_vault_use` 时，`browser_cdp` 模式强制读取 CDP **真实标签页 URL** 核验白名单（不轻信模型自报 `current_url`）；`desktop_keyboard` 模式强制开启 `no_clipboard = true` 直走 Unicode 键码注入（永不进入 Windows `Win+V` 剪贴板历史），写入完成后立刻通过 `write_volatile` 清零瞬时内存缓冲，**明文永远不写入审计日志、事件表或模型返回值**。

---

## 3. 账号运营场景的合规边界

对于“运营账号”类长任务，系统按以下合规框架约束：
1. **授权自有账号原则**：仅用于用户本人或所属团队拥有合法管理权的账号，禁止批量注册虚假账号、模拟水军、刷量、刷赞或规避平台风控策略。
2. **草稿优先 + 发布审批**：默认策略规则对 `account.publish` / 正式发布动作设为 **Tier 2（需人工审批）**——AI 员工自动完成资料调研、素材整理、图文/文档撰写、编辑器草稿填充与预览截图，经你一键审阅确认后再点击发布。
3. **操作留痕与可回溯**：每一次浏览器跳转、草稿保存、发布确认都记录在 `events` 表与 `task_checkpoints` 中，方便事后复盘与合规审计。
