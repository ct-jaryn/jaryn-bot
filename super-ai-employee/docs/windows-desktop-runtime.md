# Windows 正式桌面运行手册

本文档说明 `bz-emp` 在正式 Windows 10 / 11 桌面环境中的底层驱动机制、部署要求与长周期保活实践。

---

## 1. 为什么强调「正式 Windows 桌面」？

许多桌面自动化方案跑在无头会话（Session 0 Windows Service）或精简容器里，会立即遇到三大死穴：
1. Session 0 隔离导致 `BitBlt` 截屏全黑、`SendInput` 被操作系统丢弃；
2. 无头浏览器（Headless Chrome）与真实办公软件（微信/飞书/WPS/Office/各类客户端）不兼容；
3. 需要人类介入扫码登录或人机验证时无可见桌面可操作。

因此 `bz-emp` 明确面向**正式交互式 Windows 用户桌面会话（Console / RDP 活跃会话）**运行：
- 本地物理机 / 迷你主机 / Windows 11 云桌面 / Hyper-V 或 VMware 正式 Windows 虚拟机；
- 登录固定专用 Windows 员工账号，开启交互式桌面；
- 本地安装并启动**百智办公（MonkeyAI）Windows 客户端**。

---

## 2. 底层驱动机制（`crates/bot-desktop/src/win32/` 8 子模块）

### 2.1 高 DPI 与多显示器坐标归一化
- Windows 在 125% / 150% / 200% 缩放下，逻辑坐标与物理像素极易错位；
- `bz-emp` 启动时声明 **Per-Monitor DPI Aware v2**（通过 `SetProcessDpiAwarenessContext` 动态探测回退 `SetProcessDPIAware`）；
- 所有鼠标移动与点击统一使用 `SendInput` 配合 `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`，并通过虚拟桌面边界 `(SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN)` 将屏幕像素坐标精确映射到 `0..=65535` 规范坐标空间。

### 2.2 屏幕捕获 + UIA 控件树 + Set-of-Mark (SoM)
- **截屏**：调用 Win32 `GetDC(NULL)` + `CreateCompatibleDC` + `BitBlt(SRCCOPY)` 捕获当前桌面帧，使用纯 Rust `png` crate 编码落盘至 `<data_dir>/screenshots/`；
- **UI Automation 控件树**：通过轻量 PowerShell 调用 .NET `System.Windows.Automation` 抓取当前焦点窗口的可交互子控件（`Name`、`ControlType`、`AutomationId`、`BoundingRect`、`IsEnabled`），返回严格 JSON；
- **SoM 视觉标注（`crates/bot-desktop/src/som.rs`）**：将 UIA 提取出的可点击元素在原始截屏上绘制高对比度边框与内置位图数字编号（`[1]`, `[2]`, `[3]...`），同时生成结构化索引表；百智办公的 VLM 只需说“点击 `[14]` 号按钮”，由引擎反查精确中心坐标执行，彻底消除纯视觉坐标漂移。

### 2.3 键盘与中文输入防坑
- 快捷键（如 `Ctrl+C`、`Alt+Tab`、`Win+R`、`Enter`、`Escape`）通过 `SendInput` 发送标准 Win32 虚拟键码（`VK_*`）；
- 任意中文/英文混合文本输入短文本（≤ 64 字符）走 `KEYEVENTF_UNICODE` 逐 UTF-16 码元注入（完全不受当前微软拼音/搜狗输入法中英文切换状态影响），超长非密文文本走剪贴板原子写入 → `Ctrl+V` → 自动还原原剪贴板；
- 当执行 Vault 凭据盲填时强制 `no_clipboard = true`，无视长度一律直走 Unicode 键码注入，避免密码残留在 Windows `Win+V` 剪贴板历史；
- 受控 PowerShell 与子进程统一走 `crates/bot-desktop/src/proc_exec.rs`，通过双线程并发排空 `stdout`/`stderr` 彻底根除 Windows 匿名管道缓冲区死锁，并使用 `bot_core::truncate_utf8_bytes` 做 UTF-8 字符边界安全截断防中文 panic。

### 2.4 软件安装管理（`winget` 优先）
- `bzemp_software_manage` 封装 Windows 官方包管理器 `winget`：
  - `search` / `list` 属于 Tier 0 只读；
  - `install` / `upgrade` / `uninstall` 属于 **Tier 2（需审批）**，默认附带 `--accept-source-agreements --accept-package-agreements --silent --disable-interactivity`，并严格校验包 ID 仅允许 `[A-Za-z0-9._-]` 防止命令注入。

### 2.5 真实浏览器操控（CDP 直连，`crates/bot-browser` 5 子模块）
- 自动探测本机正式安装的 `msedge.exe` / `chrome.exe`；
- 支持两种模式：
  1. **独立员工 Profile 模式（推荐）**：以 `--remote-debugging-port=9222 --user-data-dir=<data_dir>\browser-profile` 启动真实桌面浏览器窗口（可视、可随时人工接管、持久化 Cookie/登录态，不与你日常个人浏览器冲突）；
  2. **附着已有调试端口模式**：直接连接 `http://127.0.0.1:9222/json/list`，通过纯 Rust `tungstenite` WebSocket 发送标准 CDP 命令（`Page.navigate`、`Runtime.evaluate`、`Accessibility.getFullAXTree`、`Page.captureScreenshot` 等）；`navigate` 与 `new_tab` 均强制校验 `http(s)://`/`about:blank` 协议白名单，且表单输入脚本优先调用原生 `HTMLInputElement`/`HTMLTextAreaElement` 原型 setter，完整兼容 React/Vue 创作后台受控输入框。

---

## 3. 长周期无人值守防休眠与远程看屏建议

1. **禁止系统息屏/锁屏中断桌面会话**：
   - 在 Windows 电源选项中关闭“关闭显示器”和“使计算机进入睡眠状态”；
   - 若使用远程桌面（RDP）连接后断开，建议使用 `tscon` 切回控制台会话或使用 RustDesk / Parsec / Sunshine 等不锁定桌面会话的远程工具，避免 RDP 断开导致 GUI 会话挂起。
2. **安全网络边界**：
   - `bz-emp serve` 默认严格只监听 `127.0.0.1:17920`（环回访问同时兼容 `127.0.0.1:17920` 与 `localhost:17920` 的 `Host`/`Origin` 头，同时阻断任意外部域名 DNS Rebinding）；
   - 如需从手机或另一台电脑远程审批、看屏或触发接管，请通过 Tailscale / WireGuard / Caddy TLS 反代接入，并在环境变量中配置 `BZ_EMP_API_TOKEN`（前端工作台内置令牌解锁条与受鉴权 Blob 截图加载）。
3. **开机自启动**：
   - 将 `scripts/start-windows.ps1` 加入当前交互用户的 Windows 任务计划程序（触发器选择“用户登录时”，**不要**作为 Session 0 系统服务安装）。
