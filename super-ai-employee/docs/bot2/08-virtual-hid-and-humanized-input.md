# 08 · 全虚拟化键鼠模拟（虚拟 HID / 蓝牙抽象）与真人生物力学动力学设计

> **状态标记**：`Bot 2.1 演进设计（Phase 7 目标架构）`  
> **与 v2.0.0 现状关系**：v2.0.0 的 `bot-desktop/src/win32/input.rs` 仅实现瞬移式用户态 `SendInput`（单帧跳点点击、批量整串输入、零随机波动）。本设计确立 **“真人生物力学动力学层 + 三级可插拔全虚拟化输入后端”** 双层架构，在不依赖昂贵外部设备的前提下实现高度拟人、自然波动、可随时被 Human-Lock 中断的桌面键鼠操控体系。

---

## 1. 技术边界澄清：Windows 上“全虚拟化模拟蓝牙/硬件键鼠”的工程真相

在进入设计前，必须先明确 Windows 操作系统的真实底层边界，避免走入不可行的技术死胡同：

1. **为什么纯用户态软件不能直接“变成蓝牙外设”连回本机？**  
   Windows 蓝牙协议栈（`BTHPORT.sys`）默认工作在 **Host / Central（主机端）** 角色，只能扫描并连接外部蓝牙外设，**不允许**一个普通用户态进程在无驱动情况下凭空伪装成“外部蓝牙键鼠（HID Peripheral）”向同一台电脑注入输入。
2. **纯软件“完全虚拟化硬件键鼠”（零实体外置硬件）的官方正确路径是什么？**  
   微软在 Windows 10/11 提供了官方 **VHF（Virtual HID Framework，基于 UMDF2 用户态驱动框架）**：通过创建一个极轻量的虚拟 HID 复合设备（Virtual HID Mouse + Keyboard），驱动向 Windows HID 类驱动（`hidclass.sys` → `mouhid.sys` / `kbdhid.sys`）提交标准 USB/Bluetooth 级别的 **HID Input Report**。
   - **效果**：在 Windows 设备管理器、输入子系统与上层应用看来，它就是一个真实的系统 HID 鼠标/键盘外设（不经过用户态 `SendInput` 路径，**不带 `LLMHF_INJECTED` 软注入标记**），且**完全软件虚拟化，不需要任何实体蓝牙芯片或 USB 加密狗**。
   - **前提与代价**：UMDF2 虚拟 HID 驱动安装需管理员权限（开发期可开启测试签名 `bcdedit /set testsigning on` 立即跑通；公开发布正式版需 EV/WHQL 驱动签名）。
3. **因此我们采用“后端三档解耦 + 拟人动力学前置共享”架构**：
   - **动力学引擎（`HumanizedInputEngine`）与物理发送层（`InputBackend`）彻底解耦**；
   - 默认零驱动即可开箱享受 100% 真人鼠标轨迹与键盘节律；需要系统级虚拟 HID 外设模拟时无缝切换至 VHF 虚拟 HID 后端；同时预留同一帧协议对接未来实体低成本 BLE HID（如 ESP32-S3）扩展。

---

## 2. 总体双层架构设计

```mermaid
flowchart TD
    AI["上层决策 (NativeLlmBrain / 百智办公 / UIA SoM)"] --> INTENT["高层操作意图 (ClickElement / MoveTo / TypeText / Scroll / Hotkey)"]
    INTENT --> GUARD["ToolPipeline + Human-Lock 实时中断令牌 (AtomicBool)"]
    GUARD --> ENG["HumanizedInputEngine (纯 Rust 无 OS 依赖, 跨平台可测)"]

    subgraph ENG_BOX["真人生物力学动力学层 (bot-desktop::human)"]
        OU["SessionRhythmModulator (OU 过程动态节律漂移)"]
        MK["MouseKinematics (Fitts定律 + 弯曲轨迹 + 最小急动度 + 微震颤 + 过冲回拉)"]
        KD["KeyboardDynamics (Dwell/Flight 对数正态 + 上下文节奏 + 思考停顿)"]
        PL["FramePlayer (可变节拍帧调度器, 每帧检查 Human-Lock 立即中止)"]
        OU --> MK
        OU --> KD
        MK --> PL
        KD --> PL
    end

    ENG --> TRAIT["InputBackend Trait (统一原子帧接口)"]
    TRAIT --> B0["Level 0: Win32SendInputBackend (默认零驱动开箱即用)"]
    TRAIT --> B1["Level 1: VirtualHidVhfBackend (纯软件全虚拟化 HID, UMDF2 VHF)"]
    TRAIT --> B2["Level 2: ExternalBleHidBackend (可选预留: ESP32-S3 BLE HID / CH9329)"]
```

---

## 3. 真人生物力学动力学引擎（`HumanizedInputEngine`）

本模块完全采用纯 Rust 编写（不依赖任何 Win32 API，可在 Windows/macOS/Linux 上毫秒级跑统计学回归测试），确保**每一次鼠标移动、点击、滚轮和敲击键盘都具有自然的生理波动与动态随机性**。

### 3.1 会话级动态节律漂移（Session Rhythm Modulator）

静态的均匀随机分布（例如每次都 `rand(50..100ms)`）很容易呈现人工合成的平直统计特征。本引擎引入离散时间 **Ornstein-Uhlenbeck (OU) 均值回归随机过程** 持续调制全局节律因子 `pace_factor`：

$$r_{t+1} = r_t + \theta(\mu - r_t)\Delta t + \sigma\sqrt{\Delta t}\,Z,\qquad Z \sim \mathcal{N}(0, 1)$$

- 参数默认：$\mu = 1.0$、$\theta = 0.08\text{ s}^{-1}$、$\sigma = 0.14$，钳位至 `[0.76, 1.38]`；
- **效果**：AI 在连续操作中会自然出现“流畅专注期（节奏稍快）”与“阅读思考期（节奏稍慢）”的平滑慢波起伏，而非相邻两步之间毫无关联的生硬跳变。

### 3.2 真人鼠标运动学模型（Mouse Kinematics）

#### 1) 落点安全内框高斯采样（Target Dispersion）
- 不再永远精准命中控件几何中心 `(cx, cy)`；
- 给定目标矩形 `Rect(x, y, w, h)`，先向内收缩安全边距（15% 或至少 3px 防点偏到边框外），再在安全内框内采样截断二维高斯分布 $\mathcal{N}\big((cx, cy),\, \text{diag}(\sigma_x^2, \sigma_y^2)\big)$，其中 $\sigma_x = 0.22 w_{\text{safe}}$、$\sigma_y = 0.22 h_{\text{safe}}$。

#### 2) 菲茨定律运动耗时（Fitts's Law Duration）
设起点到终点的欧氏距离为 $D$（像素），目标有效宽度为 $W$（像素，无控件框时默认 $W = 24$）：

$$T_{\text{move}} = \big(a + b \log_2(D / W + 1)\big) \cdot \text{pace\_factor} \cdot \exp(\mathcal{N}(0, 0.14^2))$$

- 默认基准：$a = 95\text{ ms}$、$b = 115\text{ ms/bit}$，钳位至 `[75ms, 1450ms]`；
- 短距精调（如 40px）约 180–320ms；跨屏大位移（如 1400px）约 650–1150ms，符合人体工学实测范围。

#### 3) 弯曲轨迹 + 非对称最小急动度速度剖面（Curved Minimum-Jerk + WindMouse）
- **宏观曲线**：采用带随机横向拱起的三次贝塞尔曲线，两个中间控制点 $P_1, P_2$ 沿起终点连线法向量偏移：偏移幅度 $\propto D \cdot \mathcal{U}(0.04, 0.18)$，左右拱起方向由当前手势惯性 + 随机翻转决定，并加入二次控制点不对称偏置模拟手腕自然弧度；
- **速度剖面（非对称钟形曲线）**：对归一化时间 $u \in [0, 1]$ 应用可变形最小急动度映射（Minimum-Jerk）：
  $$s(u) = 10u'^3 - 15u'^4 + 6u'^5,\qquad u' = u^{\gamma},\quad \gamma \sim \mathcal{U}(0.82, 1.18)$$
  当 $\gamma < 1$ 时前段加速更快、末段长尾精修更长（最常见于真人精准点击按钮）；
- **高频生理微震颤（Micro-Tremor）**：在轨迹中段叠加 8–12 Hz 衰减正弦/高斯噪声（振幅 `0.4–1.6px`），乘以窗函数 $\sin(\pi u)$ 保证起止点平滑收敛为零误差；
- **概率性轻微过冲与回拉（Probabilistic Overshoot）**：当 $D > 220\text{px}$ 时，以 10%–18% 概率沿切线方向越过目标 `3%–9%`（约 6–28px），停顿 `35–85ms` 后再用一段短距 Minimum-Jerk 轨迹自然回拉至最终落点；
- **非等间隔帧发射**：帧间采样间隔 $\Delta t$ 在 `5–11ms`（对应 ~90–200Hz 真实无线/蓝牙鼠标回报率）内微幅波动，避免死板固定 `10.000ms` 定时器指纹。

#### 4) 点击、拖拽、悬停与惯性滚轮动力学
| 动作 | 真人行为模型与波动参数 |
| :--- | :--- |
| **到达前/后悬停（Hover）** | 光标落位后延迟 `55–210ms`（对数正态 × `pace_factor`）再按下左键，期间允许 `0–1px` 极微稳定漂移 |
| **按键按压驻留（Click Dwell）** | 按下（Down）至抬起（Up）间隔 `48–132ms`（中位数 ~78ms），绝不 0ms 同帧按下抬起 |
| **双击（Double Click）** | 两次点击各自独立采样 Dwell（`45–105ms`），两次间隔 `80–155ms`，第二次点击允许 `±1px` 自然微移 |
| **拖拽（Drag）** | 落点悬停 → 按下驻留 `70–140ms` → 略慢速弯曲轨迹移动（速度系数 `0.78×`）→ 终点停稳 `65–150ms` → 抬起 |
| **滚轮浏览（Inertial Scroll）** | 将大滚动量拆分为 1～3 组滚动簇（Burst），每簇 3–7 个脉冲 tick（单 tick 60–120 滚轮单位），簇内间隔从 `28ms` 递增衰减到 `85ms` 模拟手指拨轮惯性，簇间穿插 `450–1800ms` 模拟阅读停顿 |

### 3.3 真人键盘动力学模型（Keyboard Dynamics）

告别 `SendInput` 一次性吞吐整段字符串的做法，按真实人手打字模型拆解为逐键/逐词事件流：

1. **双时间分布（Dwell + Flight）**：
   - **按键驻留时间（Key Dwell）**：$\text{LogNormal}(\ln 72,\, 0.28)\text{ ms}$（常见范围 `40–135ms`）；
   - **键间飞行间隔（Inter-Key Flight）**：$\text{LogNormal}(\ln 108,\, 0.36)\text{ ms} \times \text{pace\_factor}$（常见范围 `55–230ms`）。
2. **上下文节奏调制（Context-Aware Rhythm）**：
   - 相同字符连击（如 `oo`/`ll`）或高频英文双字母组合（`th`/`in`/`er`）：间隔系数 `0.72×`；
   - 大小写切换（涉及 `Shift`）或数字/符号行跨行伸手：间隔系数 `1.28×`；
   - 逗号/顿号后停顿 `160–420ms`；句号/问号/换行后插入思考停顿 `320–1050ms`；
   - 偶尔出现极短“构思停顿”（每 25–55 字符概率触发 1 次 `400–1200ms` 停顿）。
3. **修饰键与快捷键自然重叠时序**：
   - 以 `Ctrl+C` / `Ctrl+V` / `Alt+Tab` 为例：`Mod Down` → 延迟 `42–110ms` → `Key Down` → 驻留 `40–90ms` → `Key Up` → 延迟 `28–80ms` → `Mod Up`（支持自然按键重叠，绝不同毫秒齐落齐起）。
4. **中文文本与长文安全通道平衡**：
   - **短中文本（≤ 120 字）**：优先走“按词/短语（2–5 字）节奏化 Unicode 注入 + 词间自然停顿（`110–340ms`）”，既防止系统中文输入法候选词错乱，又保持真实输入流节奏；
   - **超长正文（如 500 字微博长文）**：支持 `streaming_chunks` 模式（按句/小段分段输入，段间模拟思考与微停顿），也可在用户显式配置下对草稿大段素材采用原子剪贴板粘贴（带粘贴前后的自然停顿）；
   - **Vault 凭据盲填铁律**：强制 `no_clipboard = true` + 逐字符加密内存直接发键（带自然打字节奏但**绝不打印任何击键内容到日志、不进剪贴板、不做误打回退**）。
5. **可配置人设档位（`HumanProfile`）**：
   - `natural_default`（默认日常真人操作，约 55–85 WPM 节奏）
   - `careful_browse`（更慢、更稳、阅读停顿更长，适合内容浏览与表单核验）
   - `fast_operator`（熟练办公人员节奏，适合高频文件与系统操作）
   - `instant_test`（仅允许在 `BZ_EMP_MOCK_DESKTOP=1` 单元测试下开启，跳过真实 sleep 加速 CI）

---

## 4. 三级全虚拟化输入后端规格（`InputBackend` Trait）

### 4.1 统一底层原子帧接口（`crates/bot-desktop/src/input_backend.rs`）

```rust
pub trait InputBackend: Send + Sync {
    fn backend_id(&self) -> &'static str;
    fn capabilities(&self) -> InputBackendCaps;
    fn cursor_position(&self) -> anyhow::Result<(i32, i32)>;
    fn move_abs(&self, nx: i32, ny: i32) -> anyhow::Result<()>;
    fn move_rel(&self, dx: i16, dy: i16) -> anyhow::Result<()>;
    fn mouse_button(&self, button: MouseBtn, pressed: bool) -> anyhow::Result<()>;
    fn mouse_wheel(&self, delta: i16) -> anyhow::Result<()>;
    fn key_vk(&self, vk: u16, scan: u16, pressed: bool) -> anyhow::Result<()>;
    fn unicode_char(&self, unit: u16, pressed: bool) -> anyhow::Result<()>;
    /// 紧急释放所有已按下键与鼠标键（Human-Lock / 异常退出看门狗强制调用）
    fn release_all(&self) -> anyhow::Result<()>;
}
```

### 4.2 Level 0：`Win32SendInputBackend`（零驱动默认后端）
- 复用现有 `win32/input.rs` 的 Win32 `SendInput` 封装，改造为逐帧原子原语（移除旧版“单次批量打包 MOVE+DOWN+UP”与“整串批量吞吐”）；
- 读取真实当前光标 `GetCursorPos` 作为平滑轨迹起点；
- 键盘优先填写硬件扫描码（`MapVirtualKeyW(vk, MAPVK_VK_TO_VSC)`）与扩展键位标记，提升游戏/Electron/浏览器等各类窗口的兼容性。

### 4.3 Level 1：`VirtualHidVhfBackend`（纯软件全虚拟化 HID 键鼠驱动）
面向用户要求的 **“完全虚拟化去模拟硬件键鼠，无需外置蓝牙实体硬件”**，采用微软官方 **UMDF2 Virtual HID Framework（VHF）** 独立子组件 `drivers/bz-vhid/`：

```mermaid
flowchart LR
    EMP["bz-emp.exe (Rust VirtualHidVhfBackend)"] -- "DeviceIoControl (受管理员/本机ACL保护命名设备接口)" --> UMDF["bz-vhid.dll (UMDF2 虚拟复合 HID 驱动)"]
    UMDF -- "VhfReadReportSubmit (标准 HID Report)" --> VHF["vhf.sys / hidclass.sys (Windows 原生 HID 栈)"]
    VHF --> OS["mouhid.sys + kbdhid.sys (Windows 系统真实键鼠输入队列)"]
```

- **复合 HID 报告描述符（Report Descriptor）**：
  - **Report ID 1 — 相对鼠标（Relative Mouse）**：按键位图（左/右/中/侧键）+ `dx(i16)` + `dy(i16)` + `wheel(i8)` + `hwheel(i8)`，用于丝滑高频率拟人轨迹；
  - **Report ID 2 — 绝对定位指针（Absolute Digitizer / Mouse）**：`x(u16: 0..32767)` + `y(u16: 0..32767)`，用于跨多屏高 DPI 初始绝对校准；
  - **Report ID 3 — 标准 HID 键盘（USB HID Usage Page 0x07）**：修饰键字节（Ctrl/Shift/Alt/GUI）+ 6KRO 键码数组（附带完整 `VK_* -> HID Usage ID` 映射表；中文字符在 VHF 模式下可自动切换剪贴板安全通道或结合 `Win32SendInputBackend` 的 Unicode 补充通道）。
- **通信与安全隔离（防恶意进程滥用虚拟外设）**：
  - 设备接口安全描述符（SDDL）仅允许 `LocalSystem` 与当前启动用户（或受控服务 SID）打开，拒绝低完整性（AppContainer / 浏览器沙盒）进程访问；
  - **Dead-Man's Switch（死人开关 / 防卡键看门狗）**：驱动端维持 500ms 活跃句柄监测，只要 `bz-emp.exe` 句柄关闭、崩溃或触发 `release_all()`，驱动立即提交“全按键清零 + 全鼠标键抬起”HID Report，彻底杜绝系统卡死 `Ctrl`/`Shift` 或鼠标左键按住不放。
- **工程跑通与部署路径**：
  - 独立放置于 `super-ai-employee/drivers/bz-vhid/`（WDF/UMDF2 C/Rust 工程，不污染主 Rust 9 Crate 单二进制编译）；
  - 开发自测期提供 `scripts/install-vhid-dev.ps1`（生成本地测试证书 + `pnputil` 安装虚拟根设备 + `bz-emp doctor` 校验 `input_backend == "virtual-hid-vhf"`）；
  - 主引擎自动降级：若本机未安装虚拟 HID 驱动，`InputBackend` 自动平滑回退至 `Win32SendInputBackend` 并在 `doctor` 中清晰标注。

### 4.4 Level 2：`ExternalBleHidBackend`（可选真蓝牙硬件桥接预留）
- 当用户未来需要在**零系统驱动安装、无测试签名、且完全物理隔离**环境下模拟真蓝牙外设时，同一套 `InputBackend` 帧协议只需通过串口/本地 BLE 桥接转发给一块低成本 **ESP32-S3（BLE HID）** 或 **CH9329（USB-HID）** 模块；
- 因为所有鼠标轨迹与打字节奏均在 `HumanizedInputEngine` 侧算好后再下发原子帧，切换三档后端时**上层大脑、策略、审计与拟人效果 100% 保持一致**。

---

## 5. Human-Lock 实时中断与合规底线

1. **毫秒级帧间中断**：`FramePlayer` 在发射每一帧鼠标微步或每一次击键前，都以 `Ordering::Acquire` 检查共享 `human_lock_active: AtomicBool` 与 `cancel_flag`。一旦触发人工接管或用户按下全局急停热键（如 `Ctrl+Alt+Pause`），立即终止剩余轨迹并调用 `backend.release_all()`，保证**零延迟把鼠标键盘归还真人**。
2. **绝不越过宪法第三编红线**：
   - 拟人动力学与虚拟 HID 的设计目的是：**还原真实自然的人机交互节奏、兼容现代前端组件动画与事件生命周期、提升桌面全场景操作稳定性**；
   - **严禁**将其用于自动破解 CAPTCHA、滑块拼图验证、反机器人质询或平台刷量作弊；遇到人机验证/扫码登录/二次认证/支付页时，仍由 `bot-policy` 与 `hitl_svc` 强制转入 `waiting_human` 交由真人亲自操作。

---

## 6. 统计学回归验证指标（自动化测试门禁）

在 `crates/bot-desktop` 中为 `HumanizedInputEngine` 建立确定性（可指定 PRNG Seed）与分布统计单元测试：
1. **轨迹非直线校验**：对 100 次随机起终点（$D \ge 200\text{px}$）轨迹计算最大法向偏离与路径曲折度（$\text{path\_len} / D \in [1.01, 1.35]$），断言 0 次直线瞬移；
2. **速度剖面钟形校验**：验证前 20% 加速、中段达峰、末 20% 减速，单帧最大跳变受物理速度上限约束；
3. **击键分布与非均匀性校验**：1000 字符样本下 Dwell 与 Flight 均满足正偏度（右偏长尾）、相邻样本变异系数 `CV > 0.15`、标点后平均停顿显著高于普通字母（$p < 0.01$）；
4. **急停与清零校验**：在轨迹播放 30% 时触发 `human_lock_active = true`，断言 15ms 内停止发射且调用 `release_all()` 恰好 1 次。
