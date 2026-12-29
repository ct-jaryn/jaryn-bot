# 09 · 轻量级四层认知记忆与资源自清理设计

> **状态标记**：`Bot 2.1 演进设计（Phase 8 目标架构）`  
> **与 v2.0.0 现状关系**：v2.0.0 的 `bot-store/src/repo/memory.rs` 仅提供平铺 KV + 中文 Bigram FTS5 检索（靠外部模型手动 `bzemp_memory_save`），缺乏“看过什么（视觉/屏幕轨迹）”与“做过什么（自动行动情景记忆）”，且磁盘无 GC 清理机制。本设计在不引入任何重型数据库或本地大模型的前提下，基于**单文件 SQLite** 构建专业、轻量、不拖垮宿主机电脑的四层认知记忆体系。

---

## 1. 核心约束：专业顶尖，但绝不“打死电脑”

| 约束维度 | 硬指标预算 | 工程实现策略 |
| :--- | :--- | :--- |
| **存储引擎** | 单文件 `employee.db`（SQLite WAL） | 零 Docker、零 Postgres/Qdrant/Milvus 独立服务 |
| **常驻内存占用** | 记忆子系统常驻 RAM ≤ **32 MB** | 仅常驻轻量索引元数据；向量检索按需扫描 SQLite `int8` 量化 BLOB（5 万条 × 512 维 int8 ≈ 25 MB，单次检索 < 8ms） |
| **本地 CPU / GPU 占用** | 空闲 CPU **< 0.5%**，零本地大模型 | 不在用户电脑跑本地 Embedding/LLM；向量化可选调极低价云端 Embedding API，未配置时自动纯走 FTS5 + 实体图谱混合打分 |
| **磁盘自封顶（GC）** | 截图目录默认上限 **500 MB**，日志/事件按 TTL 归档 | 内置后台维护线程按日/按容量自动清理旧截图、缩略图、过期工作区与 SQLite `WAL` checkpoint |
| **每轮提示词预算** | 记忆上下文注入硬顶 **≤ 1,200 Tokens** | 按四层优先级配额裁剪，避免长任务越跑上下文越肿 |

---

## 2. 四层认知记忆架构

```mermaid
flowchart TD
    OBS["实时观测 (屏幕画面 / DOM / UIA / 工具结果)"] --> L1["L1 工作记忆 Working Memory (当前目标树 + 最近N步状态)"]
    L1 -- "阶段完成 / 关键页面切换 / 失败" --> L2["L2 情景与视觉行动记忆 Episodic Memory (看过什么 + 做过什么 + 成效)"]
    L2 -- "后台空闲睡眠整理 Consolidation" --> L3["L3 语义与实体记忆 Semantic Memory (账号人设 / 偏好 / 事实 / 去重库)"]
    L2 -- "高频成功路径蒸馏" --> L4["L4 程序性技能记忆 Procedural Memory (可演进 SOP 技能库)"]
    L3 --> RECALL["混合召回器 (FTS5 BM25 + 可选 int8 余弦 + 实体 + 遗忘衰减)"]
    L2 --> RECALL
    L4 --> RECALL
    RECALL -- "≤ 1200 Token 精准注入" --> L1
```

### 各层定位与“微博持续运营”示例
1. **L1 工作记忆（Working Memory）**：
   - 存放当前激活的 `Root Goal`、当前 `GoalNode`、最近 6 步紧凑观测/动作对，以及实时更新的会话滚动摘要；随任务推进自动滚动，不无限膨胀。
2. **L2 情景与视觉行动记忆（Episodic & Visual Trace — 解决“看过什么、做过什么”）**：
   - **自动写入时机**：无需完全依赖模型自觉！每当发生以下事件时，引擎在后台轻量生成一条结构化 Episode：
     - 完成一个检查点 / `GoalNode`；
     - 发生重要页面或窗口切换（结合 dHash 画面显著变化）；
     - 触发失败、重试、审批或 HITL 接管；
     - 执行了外部影响动作（如发布草稿/帖子、安装软件）。
   - **存储字段**：`occurred_at`, `task_id`, `app_or_domain`, `what_seen`（页面/画面 1–2 句视觉与 DOM 核心摘要 + `dhash`）, `what_done`（关键动作摘要）, `outcome`（`ok`/`failed`/`blocked` + 原因）, `entities_json`（如 `#话题#`、`帖子URL`）, `thumb_path`（可选极小低清缩略图，受 TTL 管控）。
   - **效果**：AI 明天打开微博时，检索 L2 即可确切知道“昨天下午 3 点看过哪些热搜、发了哪条微博、哪类配图被限流或界面按钮搬到了哪里”。
3. **L3 语义与实体记忆（Semantic & Entity Memory）**：
   - 升级现有 `memories` 表，增加真实**访问强化与时间衰减**：
     - 每次被检索命中并进入提示词时，原子更新 `use_count += 1` 与 `last_used_at = now()`；
     - 综合相关度评分：
       $$\text{Score} = w_{\text{fts}}\cdot \widetilde{\text{BM25}} + w_{\text{vec}}\cdot \cos(q, v) + w_{\text{rec}}\cdot e^{-\Delta t / \tau(\text{use\_count})} + w_{\text{pin}}\cdot \mathbb{I}_{\text{pinned}}$$
       其中半衰期 $\tau(\text{use\_count}) = 14\text{d} \cdot (1 + \ln(1 + \text{use\_count}))$，常用核心记忆（如“本人微博人设与禁发红线”）越用越牢，一次性过时噪音自然衰减归档。
   - **轻量实体去重索引**：以结构化 `entity_key`（如 `weibo:published_topic:<hash>`）记录已发布选题与链接，防止跨天运营重复发相似内容。
4. **L4 程序性技能记忆（Procedural Memory）**：
   - 复用现有 `skills` 表，增加 `success_count` / `failure_count` / `last_verified_at`；当同一类操作（如“微博发布长图文流程”）因页面改版失败后通过视觉反思摸索出新路径时，整理器提出 SOP 修订草稿更新 `skills`，越用越熟练。

---

## 3. 混合检索与零重型依赖向量方案

- **模式 A（零配置默认 — 纯本地零外部调用）**：SQLite FTS5（ASCII 词元 + 中文 2-gram）+ `entity_key` 精确匹配 + 时间衰减与重要度重排，零网络延迟、零额外费用。
- **模式 B（增强混合检索 — 轻量云端 Embedding + SQLite BLOB）**：
  - 当用户在 `brain.toml` 配置 Embedding 接口（或复用自有 LLM 服务商的廉价 embedding 模型）时，新写入的记忆异步计算低维向量（如 512 维），标量量化为 `int8`（每条仅占 **512 字节**！）存入 `memory_vectors` 表；
  - 检索时先由 FTS5 + 近期窗口取候选集（或全量扫描 ≤ 20,000 条仅需 ~3ms），用纯 Rust SIMD 友好点积算余弦相似度，再以 **RRF（Reciprocal Rank Fusion）** 融合 FTS5 与语义得分。
  - **彻底免除本地部署嵌入模型或独立向量数据库带来的 GB 级内存杀手**。

---

## 4. 后台“睡眠整理（Consolidation）”与磁盘防爆 GC

在 `bot-runtime` 的后台低优先级维护线程中执行（仅在系统空闲、无活跃任务抢占桌面时运行）：

1. **每日记忆整理（Memory Consolidation）**：
   - 合并高度重复的情景/语义条目（去重压缩）；
   - 检测同一 `mkey`/实体上的新旧冲突事实（标记旧条目 `superseded_by`，保留可追溯历史但不占召回名额）；
   - 将超过 30 天且低频访问的原始 Episode 折叠为“周/月度复盘摘要”存入 L3，释放明细空间。
2. **全链路磁盘配额与 GC（根除 v2.0.0 磁盘无限增长风险）**：
   - `screenshots/`：超过配置上限（默认 500 MB 或保留超过 7 天，且未被未关闭 HITL/检查点引用）按 LRU 自动删除最旧 PNG；
   - `workspaces/<task_id>/`：已 `completed`/`failed` 超过 14 天的任务临时产物可按配置自动归档压缩或清理；
   - `employee.db`：定期执行 `PRAGMA wal_checkpoint(TRUNCATE)`，按保留期（默认 90 天）归档冷 `events` 分表；
   - `browser-profile/`：定期清理 Chromium `Cache/` 与 `Code Cache/`（严格保留 `Cookies`、`Local Storage` 等登录态目录）。

---

## 5. 隐私与安全边界

- **零明文凭据入记忆**：写入 L2/L3 前强制经过脱敏过滤器，自动拦截并擦除常见 API Key、Cookie、密码模式，并与 `bot-vault` 保持物理隔离；
- **可查看、可编辑、可一键遗忘**：所有 L2/L3/L4 记忆均在 Web 控制台「记忆与技能」面板透明可查、可手动固定（`pinned`）或彻底删除（同步清理 FTS5 与向量行，零孤儿索引）。
