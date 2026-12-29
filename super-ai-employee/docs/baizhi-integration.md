# 百智办公（MonkeyAI）双向接入指南

`baizhi-employee` 参考 `RSI-3.0` 的实战经验，采用**“本地安装百智办公 → 启动超级 AI 员工引擎 → 双向打通”**的零复杂配置接入方案。

---

## 1. 双向接入关系

1. **引擎主动连百智办公（Outbound）**：
   - `bz-emp` 启动后自动探测本机 `monkeyai-mcp` 连接器（支持环境变量 `BZ_EMP_MONKEYAI_MCP` 指定精确路径）；
   - 通过标准 JSON-RPC 2.0 NDJSON stdio 协议调用：
     - `monkeyai_list_projects`：拉取你在百智办公里的正式项目列表；
     - `monkeyai_list_models`：拉取当前账号可用的大模型/多模态模型列表；
     - `monkeyai_run_task` / `monkeyai_continue_task`：把长任务与阶段上下文下发到百智办公桌面原生窗口（`transport = "desktop-native"`），支持桌面实时围观；
     - `monkeyai_status`：本地只读状态轮询，用于 512 KiB / HTTP 401 回执兜底、活跃宽限与僵死检测；
     - `monkeyai_cancel_task`：必要时取消独立 CLI 会话。

2. **百智办公挂载引擎专家包（Inbound）**：
   - 执行 `./bz-emp pack-expert` 会把 [expert/](../expert/) 里的 `expert.json`、`mcp.json`（自动填入当前 `bz-emp` 二进制绝对路径）与 `agent/expert.md` 打包成可导入百智办公的专家目录 / 压缩包；
   - 在百智办公中导入该专家后，百智办公即可在对话和长任务中直接调用 17 个 `bzemp_*` 工具控制 Windows 正式桌面。

---

## 2. 一键接入步骤

### Step 1：确认百智办公本地运行
- 在 Windows 桌面上安装并登录百智办公客户端；
- 确认 `monkeyai-mcp` 连接器已在系统可用（默认位置为 `%USERPROFILE%\.local\bin\monkeyai-mcp.exe` 或 macOS/Linux 下的 `~/.local/bin/monkeyai-mcp`）。

### Step 2：运行 `bz-emp doctor` 自检
```bash
./bz-emp doctor
```
自检将依次输出：
- 当前操作系统与桌面驱动后端（Windows 原生 Win32/UIA 或跨平台仿真模式）；
- SQLite 数据目录、Vault 主密钥状态（权限检查）；
- `monkeyai-mcp` 可执行文件路径、连通性、探测到的百智办公项目数与模型数；
- 本机 Chrome/Edge 与 `winget` 可用状态。

### Step 3：打包并导入专家包到百智办公
```bash
./bz-emp pack-expert
```
默认输出到 `<data_dir>/baizhi-employee-expert/`（含自动生成的 `mcp.json`，直接指向当前可执行文件 `<abs_path>/bz-emp mcp`，Windows 下自动剥离 `\\?\` 扩展路径前缀防止外部启动器不兼容）。将其导入百智办公专家市场/本地专家即可生效。

### Step 4：启动本地工作台并派发第一个长任务
```bash
./bz-emp serve
```
打开 `http://127.0.0.1:17920`：
1. 顶部状态栏显示百智办公连接状态与检测到的项目/模型；
2. 选择一个预设（如“软件安装”“浏览器调研”“账号内容辅助运营”）或输入自然语言任务目标；
3. 点击「交给百智办公执行」→ 控制台通过非阻塞后台派单（`async: true`）提交任务并每 8 秒自动轮询刷新进度；
4. 需要审批（如安装软件、正式发布）或遇到人机验证/登录扫码时，控制台顶部自动弹出醒目处理卡，人工一键审批或在桌面完成验证后点击「解除锁定并恢复任务」。

---

## 3. 生产级稳定性设计（继承并升级自 RSI-3.0）

| 痛点 | 解决方案 |
| :--- | :--- |
| 长任务回复超 512 KiB 或偶发 401 读不到回执 | 检测 `delivered=true` + 有效 `session_id` 后自动降级为只读 `monkeyai_status` 元数据轮询；若轮询检出僵死或超时则安全转 `paused` 落审计事件，绝不静默误标完成 |
| 重复点击/超时导致百智办公重复开窗叠单 | 每次投递携带唯一 UUIDv4 `queue_id`，并发守卫在抢占 `running` 租约之前等待同项目活跃桌面会话空闲，避免等待超时遗留卡死任务 |
| 高质量长任务执行 30~60 分钟被误杀 | `ActivityWatch` 监控桌面会话 `updated_at`，持续刷新自动动态宽限，仅在时间戳持续停滞超阈值时准确判定 `Stalled` |
| 同一任务每步重开新窗口导致上下文割裂 | `baizhi_sessions` 记录任务绑定的 `session_id`（`ON CONFLICT DO UPDATE` 保留创建时间），续接阶段自动走 `monkeyai_continue_task` 复用同一窗口 |
| 防止 AI 通过 MCP 篡改安全策略或自己批自己的审批 | `bot-runtime::ToolPipeline` + `crates/bot-app/src/mcp/stdio.rs` 物理白名单隔离：审批批准、接管恢复、策略编辑、Vault 写入仅允许人类通过本地 CLI / HTTP 控制台执行 |
