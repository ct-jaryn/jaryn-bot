# 03 · Windows 正式桌面与真实浏览器执行引擎设计

本文档详述 Bot 2.0 的 **L2 执行层**（`crates/bot-desktop` 与 `crates/bot-browser`），聚焦如何在**正式交互式 Windows 10/11 桌面**上稳定、精准、低 token 消耗地完成“看画面、控键鼠、管窗口、装软件、操控真实浏览器”全部操作。

---

## 1. 感知与执行分层通道（Structured-First 原则）

面对同一目标任务，AI 员工按可靠性从高到低依次选用执行通道，避免盲目依赖脆弱的像素猜测：

```mermaid
flowchart LR
    T["桌面/电脑任务"] --> C1{"是否软件安装/系统配置?"}
    C1 -- 是 --> W1["通道 1: winget / 受控 PowerShell (确定性最高)"]
    C1 -- 否 --> C2{"是否网页/浏览器内操作?"}
    C2 -- 是 --> W2["通道 2: Chrome/Edge CDP (DOM + AXTree)"]
    C2 -- 否 --> W3["通道 3: Windows UIA 控件树 + SoM 视觉编号"]
    W2 -- "Canvas / 跨源弹窗 / 系统文件选择框" --> W3
    W3 -- "无 UIA 暴露的纯自绘界面" --> W4["通道 4: 视觉像素坐标 + Win32 SendInput"]
```

---

## 2. `crates/bot-desktop` 模块化拆解与 2.0 增强

### 2.1 `win32/` 8 子模块职责规范
彻底拆分 1.0 中 715 行的单体 `win32.rs`：

| 子模块 | 职责 | 2.0 重点增强点 |
| :--- | :--- | :--- |
| `win32/mod.rs` | 装配 `Win32DesktopDriver` 并实现 `DesktopDriver` Trait | 增加 Session 0 交互桌面启动自检与 Per-Monitor DPI v2 感知探测 |
| `win32/ffi.rs` | 纯 C ABI 结构体与 `user32.dll` / `gdi32.dll` / `kernel32.dll` 声明 | 增加剪贴板 API（`OpenClipboard`/`EmptyClipboard`/`SetClipboardData`/`GlobalAlloc`）与 `GetWindowThreadProcessId` |
| `win32/capture.rs` | `BitBlt` + `GetDIBits` 捕获全虚拟桌面或指定窗口 | 支持按 `window_handle` 局部裁剪抓屏，减少多屏无关像素干扰 |
| `win32/input.rs` | `SendInput` 键鼠与中文文本输入 | **双通道中文输入 + 密文直通**：普通短文本走 `KEYEVENTF_UNICODE`，长文本/多行走剪贴板原子粘贴并还原；Vault 盲填标记 `no_clipboard=true` 强制直走 Unicode 防 `Win+V` 留痕 |
| `win32/window.rs` | 窗口枚举、激活前置、缩放、移动、关闭 | 解析真实进程名（`QueryFullProcessImageNameW` 替代 1.0 的硬编码 `"win32"`），解决同标题窗口误命中问题 |
| `win32/uia.rs` | Windows UI Automation 控件树采集 | 增加窗口句柄定向遍历、过滤不可见/禁用遮挡节点、输出可交互角色优先级排序 |
| `win32/software.rs` | `winget` 官方软件管理 | 保持无 Shell 直接 `Command::new("winget")` 传参 + `validate_winget_package_id`；解析结构化输出（名称/ID/已装版本/可升级版本） |
| `win32/shell.rs` + `proc_exec.rs` | 受控 PowerShell 与子进程执行 | 统一 UTF-8 输出编码 + 双线程并发排空管道防 Windows 匿名管道死锁 + `truncate_utf8_bytes` 字符边界截断防中文 panic |

### 2.2 多屏高 DPI 坐标归一化数学契约
在 Windows 多显示器（例如左副屏 `x = -1920`、主屏 150% 缩放）环境下，`SendInput` 配合 `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK` 要求将任意虚拟桌面物理像素 `(x, y)` 映射到 `[0, 65535]` 区间：

- 设虚拟桌面外接矩形为 `(vx, vy, vw, vh)`（来自 `SM_XVIRTUALSCREEN` ~ `SM_CYVIRTUALSCREEN`）；
- 归一化公式：
  $$nx = \left\lfloor \frac{\text{clamp}(x - vx,\ 0,\ vw - 1) \times 65535}{vw - 1} \right\rfloor,\quad ny = \left\lfloor \frac{\text{clamp}(y - vy,\ 0,\ vh - 1) \times 65535}{vh - 1} \right\rfloor$$
- 该算法独立置于跨平台 `driver.rs` 中，保证在 macOS/Linux 与 Windows 上均经过边界单元测试验证（含负坐标左副屏、越界钳位、最小尺寸防除零）。

### 2.3 Set-of-Mark (SoM) 视觉标注增强（`src/som.rs`）
- 抓屏后按 `max_width`（默认 1280px）等比降采样，控制多模态 VLM 视觉 token 成本；
- 将 `uia.rs` 提取的 Top-N 可交互控件按缩放比 `scale` 绘制高对比度 2px 边框 + 纯 Rust 点阵白字数字角标（`1`, `2`, `3`...）；
- `bzemp_mouse_action` 支持直接传入 `element_id`，由引擎按最新 UIA 坐标计算真实物理中心点 `(rect.x + rect.width/2, rect.y + rect.height/2)`，彻底消除 VLM 像素坐标估算误差。

---

## 3. `crates/bot-browser` 真实浏览器 CDP 引擎 2.0

### 3.1 为什么坚持「真实桌面 Chrome/Edge + CDP」而非无头浏览器？
1. **可视化与无缝接管**：长任务全程在正式 Windows 桌面可见窗口中运行，需要扫码登录、人机验证或人工微调时，人类可以直接在同一个浏览器窗口上接手操作；
2. **原生状态与兼容性**：使用独立员工 Profile（`<data_dir>/browser-profile`），Cookie、本地存储与常用插件持久保留，同时不干扰用户自己的日常浏览配置；
3. **零 Node.js/Playwright 依赖**：通过纯 Rust `ureq`（HTTP `/json/*` 发现）+ `tungstenite`（本地 `ws://127.0.0.1:<port>`）直连 CDP，完全融入单二进制交付形态。

### 3.2 5 子模块拆解与 2.0 能力升级
| 子模块 | 核心职责 | 2.0 升级项 |
| :--- | :--- | :--- |
| `detect.rs` | 跨平台探测 Edge / Chrome 正式路径 | 支持读取 Windows 注册表 App Paths 回退与 `BZ_EMP_BROWSER_BIN` 覆写 |
| `session.rs` | 启动独立 Profile、健康探测、标签页列举与新建/关闭标签 | 新增 `new_tab(url)`（前置协议白名单校验 + URL 安全编码）与 `close_tab(tab_id)`；受 Human-Lock 保护 |
| `cdp.rs` | WebSocket JSON-RPC 2.0 收发与连接超时保护 | 为 WebSocket 读写设置明确 TCP 超时（默认 15s），防止页面卡死拖垮整个线程 |
| `dom_scripts.rs` | 结构化 JS 注入片段管理 | 抽出可单独审查的 JS 常量：精简 DOM 交互元素表、兼容 React/Vue 的原生原型 `value` setter 表单填充、只读 HITL 观测信号（绝不自动交互验证） |
| `actions.rs` | `navigate`、`read_dom`、`ax_tree`、`click`、`type`、`screenshot`、`extract` | 所有读回页面文本与 AXTree 强制包裹 `<untrusted_screen_data>`；增加 URL 协议白名单（仅允许 `http://`、`https://`、`about:blank`，封禁 `file://` 与 `javascript:`） |

---

## 4. 正式 Windows 桌面运行环境与保活规范

1. **禁止 Session 0 运行**：`bz-emp doctor` 与 `scripts/start-windows.ps1` 主动校验进程 `SessionId != 0`；交互式任务必须挂载在已登录用户的 Windows 任务计划程序（「用户登录时触发」）。
2. **防锁屏与远程看屏**：
   - 关闭显示器休眠与系统睡眠；
   - 控制台实时看屏接口 `/api/desktop/screenshot` 支持轻量轮询刷新与按需抓拍（SoM/原图），不引入重型 WebRTC 媒体栈；
   - 遇到远程桌面（RDP）断开场景，文档推荐采用不锁定交互会话的远程桌面工具（如 RustDesk/Parsec/Sunshine）或保持物理/云桌面常驻会话。
