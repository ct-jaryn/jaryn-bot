# 10 · Bot 2.1 工程落地规格手册（配置 Schema · 虚拟 HID 协议 · 动力学参数 · 数据迁移）

> **状态标记**：`Bot 2.1 实施级规格（供 Phase 6 ~ Phase 9 编码直接对照，不引入空表或未注册工具）`  
> **定位**：将 `07`（双脑与自治）、`08`（全虚拟化键鼠与真人动力学）与 `09`（轻量四层认知记忆）中的架构设计收敛为可直接照单编码的**配置文件 Schema、字节级 HID 报告描述符、IOCTL 控制协议、动力学参数矩阵、SQLite 迁移 DDL 与增量 HTTP API 契约**。

---

## 1. 统一配置体系与环境变量覆盖规则

所有 Bot 2.1 增量配置均落盘于 `<data_dir>/config/`，采用极简 TOML / 环境变量双层加载（**零配置即可按默认安全值直接运行**），优先级严格遵循：**命令行参数 > 环境变量 > `<data_dir>/config/*.toml` > 代码内置安全默认值**。

### 1.1 `<data_dir>/config/brain.toml`（双脑与多模态配置）

```toml
[brain]
mode = "auto"                          # auto | native_llm | baizhi_fallback | hybrid
fallback_to_baizhi_on_quota = true     # 主脑连续 429/额度耗尽时是否允许自动回退百智办公
enable_baizhi_capability_tool = true   # hybrid 模式下是否挂载百智办公作为可选能力工具
max_cycle_steps = 24                   # 单次自主思考推进步数上限（到达后落盘检查点并按目标图续跑）
heartbeat_lease_secs = 60              # 短租约时长（每 20s 续期，崩溃重启秒级自愈）
daily_budget_usd = 5.0                 # 每日软预算上限（触顶自动休眠至次日，不标 failed）

[brain.llm]
provider = "openai_compat"             # openai_compat（兼容 DeepSeek/Qwen/Gemini/OpenAI/Ollama/vLLM）
base_url = "https://api.openai.com/v1"
api_key_env = "BZ_EMP_LLM_API_KEY"     # 严禁在配置文件中明文存 Key，仅引用环境变量名或 Vault alias
model = "gpt-4o-mini"
temperature = 0.3
max_tokens = 2048
timeout_secs = 90
max_retries = 3

[brain.vision]
enabled = true
reuse_llm = true                       # true 时直接复用 brain.llm；false 时启用下方独立 VLM
base_url = ""
api_key_env = "BZ_EMP_VISION_API_KEY"
model = ""
max_image_width = 1280
image_format = "jpeg"                  # jpeg | webp
image_quality = 75                     # 50..95
frame_diff_threshold = 0.03            # 64-bit dHash 汉明距离占比 < 3% 时跳过重传图像
mcp_inline_image = false               # 百智 MCP 模式下是否内联返回 image content block

[brain.baizhi]
enabled = true                         # 设为 false 时彻底禁用百智探测与外部依赖
bin_path = ""                          # 留空自动探测 monkeyai-mcp(.exe)
default_project_id = ""
default_model = ""
```

### 1.2 `<data_dir>/config/input.toml`（全虚拟化键鼠与真人动力学配置）

```toml
[input]
backend = "auto"                       # auto | virtual_hid_vhf | win32_send_input | external_ble_hid
fallback_to_win32 = true               # 当 virtual_hid_vhf 未安装或不可用时自动降级 Level 0
profile = "natural_default"            # natural_default | careful_browse | fast_operator
emergency_stop_hotkey = "ctrl+alt+pause"
deterministic_seed = 0                 # 0 表示操作系统 CSPRNG 真随机；非 0 仅用于测试回放

[input.vhid]
device_interface_guid = "{7E9B4C20-5A12-4F8B-9C41-3D2A8B6F0E11}"
watchdog_timeout_ms = 500              # 驱动端 Dead-Man's Switch 超时自动全键抬起

[input.rhythm_ou]
mu = 1.0                               # 长期节律均值
theta = 0.08                           # 均值回归速率 (1/s)
sigma = 0.14                           # 节律波动强度
min_pace = 0.76                        # 最快节律钳位
max_pace = 1.38                        # 最慢节律钳位

[input.mouse]
fitts_a_ms = 95.0
fitts_b_ms = 115.0
duration_min_ms = 75
duration_max_ms = 1450
curve_arch_min = 0.04                  # 贝塞尔控制点最小法向拱起比
curve_arch_max = 0.18                  # 贝塞尔控制点最大法向拱起比
tremor_amp_px = 1.1                    # 8-12Hz 生理微震颤基准振幅
overshoot_prob = 0.14                  # 大位移 (>220px) 偶发轻微过冲概率
overshoot_ratio_range = [0.03, 0.09]
frame_dt_ms_range = [5, 11]            # 约 90-200Hz 波动回报周期
hover_ms_range = [55, 210]
click_dwell_ms_range = [48, 132]

[input.keyboard]
dwell_median_ms = 72.0
dwell_sigma = 0.28
flight_median_ms = 108.0
flight_sigma = 0.36
punctuation_pause_ms_range = [160, 420]
sentence_pause_ms_range = [320, 1050]
thinking_pause_every_chars = [25, 55]
thinking_pause_ms_range = [400, 1200]
cjk_chunk_chars_range = [2, 5]         # 中文短语节拍分块粒度
allow_long_paste_above_chars = 180     # 仅限非密文草稿大段正文，0 表示禁用剪贴板通道
```

### 1.3 `<data_dir>/config/memory.toml`（四层记忆与磁盘 GC 配置）

```toml
[memory]
prompt_token_budget = 1200
max_episodes_retained = 20000
consolidation_hour_local = 3           # 凌晨 03:00 (UTC+8) 空闲时执行睡眠整理

[memory.embedding]
enabled = false                        # 默认纯本地 FTS5+实体图谱零网络消耗；开启后用轻量云端 Embedding
base_url = ""
api_key_env = "BZ_EMP_EMBED_API_KEY"
model = "text-embedding-3-small"
dimensions = 512                       # 标量量化为 int8（512 B/条）

[gc]
screenshots_max_mb = 500
screenshots_ttl_days = 7
completed_workspace_ttl_days = 14
events_archive_days = 90
browser_cache_max_mb = 512
```

### 1.4 关键环境变量清单（脱敏、可覆写）

| 环境变量 | 作用 | 默认行为 |
| :--- | :--- | :--- |
| `BZ_EMP_BRAIN_MODE` | 覆写 `brain.mode` | `auto` |
| `BZ_EMP_LLM_API_KEY` | 自有 LLM/VLM API 密钥（不落盘） | 未设时自动降级百智办公 |
| `BZ_EMP_LLM_BASE_URL` / `BZ_EMP_LLM_MODEL` | 覆写主模型地址与名称 | 读取 `brain.toml` |
| `BZ_EMP_VISION_API_KEY` / `BZ_EMP_VISION_MODEL` | 可选独立 VLM 密钥与模型 | 复用 `brain.llm` |
| `BZ_EMP_INPUT_BACKEND` | 强制指定输入后端（`auto`/`virtual_hid_vhf`/`win32_send_input`） | `auto` |
| `BZ_EMP_INPUT_PROFILE` | 覆写拟人档位 | `natural_default` |
| `BZ_EMP_MONKEYAI_MCP` | 可选指定 `monkeyai-mcp(.exe)` 路径 | 自动探测（无则跳过） |

---

## 2. UMDF2 VHF 纯软件全虚拟化 HID 驱动规格（`drivers/bz-vhid/`）

### 2.1 复合 HID 报告描述符（Report ID 1/2/3）

驱动在 `VhfCreate` 初始化时向 Windows HID 栈注册以下标准复合设备（同时包含相对鼠标、绝对指针与标准 6KRO 键盘三个 Top-Level Collection）：

```c
// drivers/bz-vhid/src/hid_descriptor.h (概念定型字节序列，实施时以 WDK hidparse 校验)
// Collection 1 (Report ID = 1): Relative Mouse (5 buttons, X/Y i16, Wheel/HWheel i8)
// Collection 2 (Report ID = 2): Absolute Mouse/Pointer (5 buttons, X/Y u16 0..32767)
// Collection 3 (Report ID = 3): Standard USB HID Keyboard (Modifiers u8 + Reserved u8 + 6KRO Keys[6])
```

对应的二进制 Report 结构（Rust 与 UMDF2 C 侧共享 `#[repr(C, packed)]` ABI，固定定长零堆分配）：

```rust
pub const REPORT_ID_REL_MOUSE: u8 = 1;
pub const REPORT_ID_ABS_MOUSE: u8 = 2;
pub const REPORT_ID_KEYBOARD:  u8 = 3;

#[repr(C, packed)]
pub struct VhidRelMouseReport {
    pub report_id: u8,     // = 1
    pub buttons: u8,       // bit0:L, bit1:R, bit2:M, bit3:X1, bit4:X2
    pub dx: i16,           // 相对位移 X (-32767..=32767)
    pub dy: i16,           // 相对位移 Y (-32767..=32767)
    pub wheel: i8,         // 垂直滚轮 (-127..=127)
    pub hwheel: i8,        // 水平滚轮 (-127..=127)
}

#[repr(C, packed)]
pub struct VhidAbsMouseReport {
    pub report_id: u8,     // = 2
    pub buttons: u8,
    pub x: u16,            // 虚拟桌面归一化绝对坐标 (0..=32767)
    pub y: u16,            // 虚拟桌面归一化绝对坐标 (0..=32767)
}

#[repr(C, packed)]
pub struct VhidKeyboardReport {
    pub report_id: u8,     // = 3
    pub modifiers: u8,     // bit0:LCtrl, bit1:LShift, bit2:LAlt, bit3:LGui, bit4..7:Right
    pub reserved: u8,      // = 0
    pub keycodes: [u8; 6], // USB HID Usage Page 0x07 (6-Key Rollover)
}
```

### 2.2 控制面 IOCTL 契约与安全防卡键协议

| IOCTL 名称 | 方向 | 负载 | 驱动行为与安全约束 |
| :--- | :--- | :--- | :--- |
| `IOCTL_BZVHID_SUBMIT_REPORT` | `METHOD_BUFFERED` (`FILE_WRITE_ACCESS`) | `VhidRelMouseReport` / `VhidAbsMouseReport` / `VhidKeyboardReport` | 校验长度与 `report_id` 合法后调用 `VhfReadReportSubmit`，并刷新该客户端句柄的看门狗时间戳 |
| `IOCTL_BZVHID_RELEASE_ALL` | `METHOD_BUFFERED` (`FILE_WRITE_ACCESS`) | 空 | 立即依次提交 `buttons=0` 鼠标报告与全零键盘报告，清空按键状态 |
| `IOCTL_BZVHID_HEARTBEAT` | `METHOD_BUFFERED` (`FILE_WRITE_ACCESS`) | `u32` (seq) | 空操作保活，刷新看门狗时间（避免长按拖拽或悬停被误判断连） |
| `IOCTL_BZVHID_GET_STATUS` | `METHOD_BUFFERED` (`FILE_READ_ACCESS`) | 返回 `VhidDriverStatus` | 返回驱动版本、活跃句柄数、已提交帧数、上次看门狗复位计数（供 `bz-emp doctor` 自检） |

**安全与自愈铁律**：
1. **单控制权独占 + SDDL 权限隔离**：设备接口仅允许 `SYSTEM` 与当前管理员/交互桌面用户打开，同一时刻仅允许 1 个 `bz-emp` 主控句柄持写权限；
2. **Dead-Man's Switch 看门狗**：当任何按钮或按键处于按下态且超过 `500ms` 无新报告/心跳，或 `bz-emp.exe` 句柄因崩溃/强杀关闭（触发 `EvtFileClose`），驱动**无条件**注入一次全零抬起报告；
3. **中文输入兼容策略**：HID Usage Page `0x07` 传递的是物理键码（受当前系统 IME 状态影响）。因此 `VirtualHidVhfBackend` 执行英文/快捷键/鼠标轨迹走 100% 虚拟 HID 报告；执行中文短语输入时采用**双策略切换**——支持通过 `Win32 KEYEVENTF_UNICODE` 辅助通道防输入法错乱，或在配置为纯物理键码模式时走原子剪贴板 + VHF 模拟 `Ctrl+V`（Vault 密文永远禁剪贴板）。

### 2.3 Windows 开发跑通与部署清单（Phase 7 交付脚本）

- `drivers/bz-vhid/scripts/build-vhid.ps1`：检测本机 WDK / MSBuild，编译 `bz-vhid.dll` + `bz-vhid.inf` + `.cat`；
- `drivers/bz-vhid/scripts/install-vhid-dev.ps1`：在开发/测试机生成自签测试证书、安装到本机受信任根与发布者存储、调用 `pnputil /add-driver` + `devgen /add` 创建虚拟 HID 根设备，并运行 `bz-emp doctor` 验证 `input_backend == "virtual-hid-vhf"`；
- `drivers/bz-vhid/scripts/uninstall-vhid.ps1`：一键卸载虚拟设备与驱动包，零残留清理；
- **未装驱动零阻碍**：任何未安装 `bz-vhid` 的机器上，`bz-emp` 自动在启动日志提示回退至 `Win32SendInputBackend`（Level 0），仍 100% 享有全部真人动力学算法。

---

## 3. 真人动力学 4 档人设参数矩阵（`HumanProfile`）

| 参数项 | `careful_browse`（谨慎浏览） | `natural_default`（日常真人默认） | `fast_operator`（熟练办公） | `instant_test`（仅 Mock 单测） |
| :--- | :---: | :---: | :---: | :---: |
| OU 节律区间 `pace_factor` | `[0.95, 1.48]` | `[0.76, 1.38]` | `[0.65, 1.15]` | `0.0` (禁用等待) |
| 菲茨定律 `(a, b)` ms | `(125, 145)` | `(95, 115)` | `(70, 90)` | `(0, 0)` |
| 鼠标拱起比区间 | `[0.06, 0.22]` | `[0.04, 0.18]` | `[0.03, 0.14]` | `0.0` |
| 微震颤基准振幅 (px) | `1.3` | `1.1` | `0.8` | `0.0` |
| 大位移过冲概率 | `16%` | `14%` | `10%` | `0%` |
| 到达悬停时间 (ms) | `90..280` | `55..210` | `35..140` | `0` |
| 点击按压驻留 Dwell (ms) | `60..145` | `48..132` | `40..105` | `0` |
| 击键飞行间隔中位数 (ms) | `140` | `108` | `78` | `0` |
| 句末思考停顿 (ms) | `450..1400` | `320..1050` | `200..650` | `0` |
| 滚轮簇间阅读停顿 (ms) | `800..2600` | `450..1800` | `250..900` | `0` |

> **可观测但不泄密**：每次拟人操作完成后，审计事件 `events` 仅记录聚合统计摘要（如 `{"backend":"virtual-hid-vhf","dist_px":642,"frames":68,"duration_ms":512,"overshoot":false,"pace":1.04}`），绝不把明文按键或 Vault 密码写入事件流。

---

## 4. Bot 2.1 SQLite 增量迁移草案（Migration v2，按 Phase 分批落地，严守 0 空表）

> **准入原则**：下表 DDL 严禁提前写入空表——`episodes` / `memory_vectors` 仅在 **Phase 8** 同步带仓储代码合入，`goal_nodes` / `goal_reflections` 仅在 **Phase 9** 同步带调度代码合入。

```sql
-- [Phase 8] L3 既有 memories 表增量列（记录访问强化与冲突演进）
ALTER TABLE memories ADD COLUMN use_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE memories ADD COLUMN last_used_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE memories ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE memories ADD COLUMN entity_key TEXT NOT NULL DEFAULT '';
ALTER TABLE memories ADD COLUMN superseded_by TEXT NOT NULL DEFAULT '';

-- [Phase 8] L2 情景与视觉行动记忆表（“看过什么、做过什么”）
CREATE TABLE IF NOT EXISTS episodes (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL DEFAULT '',
    occurred_at INTEGER NOT NULL,
    app_or_domain TEXT NOT NULL DEFAULT '',
    what_seen TEXT NOT NULL,
    what_done TEXT NOT NULL,
    outcome TEXT NOT NULL,                -- ok | failed | blocked | hitl
    entities_json TEXT NOT NULL DEFAULT '[]',
    screen_dhash TEXT NOT NULL DEFAULT '',
    thumb_path TEXT NOT NULL DEFAULT '',
    consolidated INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_episodes_time ON episodes(occurred_at DESC);
CREATE INDEX IF NOT EXISTS idx_episodes_domain ON episodes(app_or_domain, occurred_at DESC);

-- [Phase 8] 可选轻量语义向量表（int8 标量量化 BLOB + 缩放系数）
CREATE TABLE IF NOT EXISTS memory_vectors (
    source_kind TEXT NOT NULL,            -- memory | episode | skill
    source_id TEXT NOT NULL,
    model TEXT NOT NULL,
    dims INTEGER NOT NULL,
    scale REAL NOT NULL,
    vec_i8 BLOB NOT NULL,                 -- dims 字节，512 维仅 512 B
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (source_kind, source_id)
);

-- [Phase 9] 跨天不断链目标树与反思表
CREATE TABLE IF NOT EXISTS goal_nodes (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    parent_id TEXT NOT NULL DEFAULT '',
    phase_kind TEXT NOT NULL,             -- research | plan | draft | publish | review
    objective TEXT NOT NULL,
    acceptance TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending', -- pending | active | waiting_human | waiting_approval | done | failed
    cadence_json TEXT NOT NULL DEFAULT '{}',
    retry_count INTEGER NOT NULL DEFAULT 0,
    next_wake_at INTEGER NOT NULL DEFAULT 0,
    summary_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_goal_nodes_wake ON goal_nodes(task_id, status, next_wake_at);

CREATE TABLE IF NOT EXISTS goal_reflections (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    node_id TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    observed_outcome TEXT NOT NULL,
    gap_analysis TEXT NOT NULL,
    next_adjustment TEXT NOT NULL,
    metrics_json TEXT NOT NULL DEFAULT '{}'
);
```

---

## 5. Bot 2.1 控制台 HTTP API 增量路由契约（预留）

保持全部既有 `/api/*` 路由 100% 向后兼容，新增路由同样强制受 `Host`/`Origin` + `X-BZ-EMP: console` + 恒定时间 `Bearer Token` 保护：

| 阶段 | 方法与路径 | 用途 |
| :--- | :--- | :--- |
| Phase 6 | `GET /api/brain/status` | 返回当前激活的 `BrainMode`、自有 LLM/VLM 连通与预算消耗、百智可选接入状态 |
| Phase 6 | `POST /api/brain/config` | 人类在本地控制台切换大脑模式（`auto`/`native_llm`/`baizhi_fallback`/`hybrid`）与模型名称（API Key 仅引用环境变量或 Vault） |
| Phase 7 | `GET /api/input/status` | 返回当前激活的 `InputBackend`（Level 0/1/2）、当前 `HumanProfile`、驱动看门狗状态与最近轨迹波动指标 |
| Phase 7 | `POST /api/input/profile` | 切换拟人操作档位或触发一次安全测试画圆/移动自检（受 Human-Lock 保护） |
| Phase 8 | `GET /api/memory/episodes` | 按时间线/域名检索 L2 情景与视觉行动记忆，支持一键固定或彻底遗忘（含同步清理向量与 FTS5） |
| Phase 8 | `POST /api/maintenance/gc` | 立即触发一次磁盘配额回收与空闲记忆整理并回显释放字节数 |
| Phase 9 | `GET /api/tasks/goals?id=<tid>` | 可视化展示任务的 `GoalGraph` 目标树节点状态、下次唤醒时间与历史反思记录 |
