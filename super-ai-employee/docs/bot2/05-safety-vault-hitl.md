# 05 · 安全策略、Vault 盲填与 HITL 人机接管规范

本文档定义 Bot 2.0 的安全防御纵深，覆盖 **Tier 0~3 确定性策略引擎、人机验证/支付 HITL 接管协议、AES-256-GCM 盲填防钓鱼、账号合规运营与本地 Web 控制台鉴权**。

---

## 1. 四级确定性策略求值管线（`crates/bot-policy`）

每次工具调用在 `bot-runtime::ToolPipeline` 中均按以下**固定顺序**执行确定性求值，下级规则绝不能覆写上级安全红线：

1. **第 1 关 — Human-Lock 物理键鼠锁**：
   - 若工具声明 `is_mutating_desktop() == true` 且数据库存在任意 `status='open'` 的人工接管工单，立即返回 `PolicyDecision::HumanLockBlocked { takeover_id, reason_kind, reason }`；
   - **关键不变量**：命中 `HumanLockBlocked` 时只拒绝动作，**绝不重复创建新的接管单**（根除 1.0 审计中发现并修复的“二次建单导致解不开锁”类缺陷）。
2. **第 2 关 — Tier 3 物理与合规硬红线（不可覆写）**：
   - **系统破坏拦截**：拦截格式化磁盘（`format`、`diskpart`）、删系统目录（`C:\Windows`、`rm -rf /`）、关闭 Windows Defender/防火墙/UAC、修改引导或强制关机；
   - **CAPTCHA 绕过拦截**：拦截任何企图调用打码平台（`2captcha`/`capsolver` 等）或自动破解/绕过人机验证的命令与参数，强制转为 `RequireHumanTakeover(captcha_verification)`；
   - **自动支付与 CVV 拦截**：拦截向支付结算页或含 `确认支付`/`pay now`/`cvv` 特征目标的写入与点击，强制转为 `RequireHumanTakeover(payment_confirmation)`。
3. **第 3 关 — 用户自定义规则（`deny > ask > allow`）**：
   - 按工具名通配符（`glob`）、目标前缀、风险等级精确匹配；若命中 `ask` 且当前为后台无人值守任务，严格 **fail-closed 拒绝**；前台命中 `ask` 时先核验是否存在已批准匹配授权再决定是否挂起审批（杜绝自定义 `ask` 规则审批死循环）。
4. **第 4 关 — 有效审批授权消费与默认分级**：
   - Tier 0（只读感知）与 Tier 1（常规工作区交互）默认放行；
   - Tier 2（`winget install/upgrade/uninstall`、写入型 PowerShell、`vault_use`、外部正式发布）检查 `approvals` 表是否存在匹配的有效授权（`always` / 同任务 `session` / 一次性 `once`，其中 `once` 匹配即原子更新为 `consumed`）；无授权时前台挂起 `waiting_approval`，后台直接 fail-closed 拒绝。

---

## 2. 人机验证 / 登录 / 2FA / 支付 HITL 接管协议 2.0

### 合规底线
- **严禁**任何形式的 CAPTCHA 自动识别、滑块轨迹模拟破解、反机器人校验绕过或访问控制规避；
- 当桌面或浏览器出现人机验证、扫码登录、短信验证码、2FA 或支付确认时，HITL 接管是**唯一合法出口**。

### 完整状态流转时序

```mermaid
sequenceDiagram
    participant AI as 百智办公模型
    participant PIPE as ToolPipeline + bot-policy
    participant HITL as hitl_svc + bot-store
    participant DT as bot-desktop
    participant UI as 本地控制台 / 人类操作者

    AI->>PIPE: bzemp_request_human_takeover(captcha_verification, summary)
    PIPE->>HITL: 幂等检查并创建 human_takeovers(status='open')
    HITL->>DT: capture_screen() 保存现场 PNG 截图
    HITL->>HITL: 任务状态 -> waiting_human，激活 Human-Lock
    HITL-->>UI: 控制台置顶红色接管条 + 现场截图 (+ 可选 Webhook)

    opt 若 AI 在解锁前尝试操作键鼠/浏览器写动作
        AI->>PIPE: bzemp_mouse_action(...)
        PIPE-->>AI: HumanLockBlocked (物理拒绝，不与真人抢鼠标，不重复建单)
    end

    UI->>UI: 真人在正式 Windows 桌面上亲自完成验证 / 扫码 / 支付
    UI->>HITL: 点击「已完成验证，解除锁定」或 bz-emp takeover resolve
    HITL->>HITL: 工单 -> resolved，释放 Human-Lock，任务 -> queued
    UI->>HITL: 触发续跑，携带人类备注通过 monkeyai_continue_task 续接原会话
```

---

## 3. AES-256-GCM 凭据盲填 2.0（`crates/bot-vault`）

| 安全防线 | 实现机制 |
| :--- | :--- |
| **主密钥隔离** | 优先读取环境变量 `BZ_EMP_VAULT_KEY`（64 位 hex），否则首次自动生成 32 字节操作系统级 CSPRNG 密钥（Windows `BCryptGenRandom` / Unix `/dev/urandom` `0600`）写入 `<data_dir>/vault.key`，与 SQLite 数据库分离备份 |
| **类型级零明文泄露** | 对外暴露结构体 `VaultMeta` 物理上不包含任何 secret 字段；解密仅返回受保护的 `EphemeralSecret`，实现 `Drop` 以 `ptr::write_volatile` 清零内存缓冲 |
| **严防钓鱼域名与进程白名单** | `domain_guard.rs` 先按 `/ ? # \` 切出 authority 并禁止 `@` 与非 `http(s)://` 协议，阻断 `evil.com?x=@baizhi.cloud`、`baizhi.cloud@evil.com` 与仿冒子串进程名 |
| **零 CVV 红线** | `put_secret` 硬拒绝 `kind` 或 `alias` 含 `cvv`/`cvc` 的凭据写入 |
| **盲填执行隔离** | `bzemp_vault_use` 在 `browser_cdp` 模式强制以 CDP 真实标签页 URL 校验白名单（不轻信模型自报 `current_url`），在 `desktop_keyboard` 模式强制 `no_clipboard=true` 直走 Unicode 防 `Win+V` 留痕，MCP 返回值与 `events` 审计表仅记录 `{"alias": ..., "blind_filled": true}` |

---

## 4. 自有授权账号内容辅助运营合规规范

针对“运营账号”类长任务，Bot 2.0 确立以下确定性治理规则：
1. **授权边界**：仅面向用户本人或明确授权的团队自有账号，配合独立员工浏览器 Profile 保存正常登录态；禁止批量注册、虚假互动、刷赞刷量或规避平台风控；
2. **草稿优先 + Tier 2 发布闸门**：`bzemp_browser_action` 若传入 `sensitive_publish: true` 或触发 `publish`/`submit_external`，默认落入 **Tier 2 敏感操作**——AI 先完成素材整理、正文排版、保存草稿并抓拍预览截图，经人类审批卡片确认后再执行发布；
3. **防提示注入（Untrusted Data）**：所有网页正文、评论文本、桌面 UIA 控件文字一律封装在 `<untrusted_screen_data>...</untrusted_screen_data>` 中，防止恶意页面通过文字诱导 AI 泄露凭据或越权点击。

---

## 5. 本地控制台与治理边界安全（`crates/bot-app`）

- **MCP 治理隔离**：`resolve_approval`、`resolve_takeover`、`vault_put`、`policy_add` 等治理接口**物理上不存在于 `ToolRegistry`**，百智办公侧大模型无任何通道自批自放；
- **Web 防护纵深**：
  - 默认严格仅监听 `127.0.0.1:17920`（绑定非回环地址且未设 `BZ_EMP_API_TOKEN` 时输出醒目警告）；
  - 全部请求校验 `Host` 与 `Origin`（环回绑定时兼容 `127.0.0.1` 与 `localhost` 等价，同时阻断任意外部域名 DNS Rebinding 与跨站请求）；
  - 所有 `POST /api/*` 强制校验自定义头 `X-BZ-EMP: console` 防 CSRF；
  - 配置 `BZ_EMP_API_TOKEN` 时采用恒定时间字节比对校验 `Authorization: Bearer <token>`，前端内置令牌解锁条与受鉴权 Blob 截图加载；
  - 前端拆分静态资源后启用严格 `Content-Security-Policy: default-src 'self'; img-src 'self' data: blob:`、`X-Frame-Options: DENY`、`X-Content-Type-Options: nosniff`、`Referrer-Policy: no-referrer`；
  - `/api/desktop/screenshot` 强制校验单段 `.png` 文件名，彻底阻断路径穿越。

---

## 6. Bot 2.1 双脑同权受限与虚拟 HID 安全纵深

1. **双脑模式零安全降级**：无论由自有 `NativeLlmBrain` 直接在进程内执行，还是由外部百智办公经 `bz-emp mcp` 回调，所有桌面、浏览器、Shell、软件与凭据动作都**必须**经由同一个 `ToolPipeline` 与 `bot-policy` 确定性门禁，治理写接口同样对内置大脑物理隔离；
2. **拟人轨迹毫秒级急停与防卡键保护**：
   - `HumanizedInputEngine` 的帧调度器每发射 1 帧均以原子读取校验 `human_lock_active` 与急停热键（默认 `Ctrl+Alt+Pause`），命中后 15ms 内停止并调用 `InputBackend::release_all()`；
   - `VirtualHidVhfBackend`（Level 1 UMDF2 VHF 驱动）设备接口启用严格 SDDL ACL（拒绝低完整性/沙盒进程打开），并在驱动端内置 **500ms Dead-Man's Switch 看门狗**，即使 `bz-emp.exe` 异常崩溃也能瞬间自动抬起全部按键与鼠标按钮；
3. **Vault 盲填 Windows 纵深加固（Phase 8）**：
   - 主密钥文件 `<data_dir>/vault.key` 在 Windows 上演进为通过 **DPAPI（`CryptProtectData`）** 加密绑定当前系统用户，替换 v2.0.0 明文 hex 文件落盘；
   - `desktop_keyboard` 通道盲填不再仅信模型入参，强制从 `DesktopDriver` 实时核验当前前台窗口真实进程名命中 `allowed_apps` 白名单；盲填过程强制跳过剪贴板且不向审计日志回显任何击键明细；
4. **HTTPS Webhook 提醒可达性修复（Phase 6）**：伴随 `ureq` 开启纯 Rust `rustls` TLS，HITL 接管通知可直接安全投递至飞书/企业微信/钉钉等 `https://` Webhook，不再静默失败。
