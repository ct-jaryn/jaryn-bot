# `bz-vhid` — Windows 10/11 UMDF2 + VHF 纯软件全虚拟化键鼠驱动套件

本目录提供 Super AI Employee Bot 2.1 的 **Level 1 硬件级虚拟 HID 驱动** 源码与开发测试脚本。

## 为什么采用 UMDF2 + Virtual HID Framework (VHF)？
- **零蓝屏风险**：运行在 Windows 用户态驱动宿主 (`WUDFHost.exe`)，即使驱动异常也只重启驱动宿主，绝不引发内核 BSOD。
- **硬件级输入通道**：通过微软官方 `vhf.sys` 向 Windows 桌面注入标准复合 HID 设备（相对鼠标 Report ID=1 + 绝对指针 Report ID=2 + 标准 6KRO 键盘 Report ID=3），事件沿真实 HID 管线进入 `win32k`，不带软件注入标识位。
- **500ms Dead-Man's Switch 看门狗**：任何按键/鼠标按住超过 500ms 无新帧或心跳、或 `bz-emp.exe` 异常退出，驱动自动注入全键抬起报告，彻底杜绝卡键。
- **未安装零阻碍**：普通用户无需安装本驱动，`bz-emp.exe` 会自动静默回退至 Level 0 `Win32SendInputBackend`，仍享有 100% 真人动力学鼠标轨迹与击键节律。

## 合规声明
本驱动**仅用于**提升桌面操作自然度、保护现代 UI 交互兼容性与多模态办公效率，严禁用于绕过 CAPTCHA、人机校验或平台反自动化限制。遇到人机验证/扫码登录/支付时，系统必须触发 `Human-Lock` 并交给真人接管。

## 本机编译与开发测试签名步骤（Windows 10/11 x64，管理员 PowerShell）
1. 安装 Visual Studio 2022（含 C++ 桌面开发）与对应版本的 Windows Driver Kit (WDK)。
2. 编译驱动：`.\scripts\build-vhid.ps1`
3. 安装开发测试证书并创建虚拟 HID 设备：`.\scripts\install-vhid-dev.ps1`（需先启用 `bcdedit /set testsigning on` 并重启）
4. 验证：`bz-emp.exe doctor` 查看 `input.active_backend.name == "virtual-hid-vhf"`。
5. 一键清理卸载：`.\scripts\uninstall-vhid.ps1`
