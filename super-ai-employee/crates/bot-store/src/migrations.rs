use anyhow::Result;
use bot_core::now;
use rusqlite::{params, Connection};
use serde_json::json;

/// 幂等初始化 10 张高内聚核心表（零幽灵空表）并预置 3 套标准 SOP 技能。
pub fn apply(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_SQL)?;
    seed_default_skills(conn)?;
    Ok(())
}

const SCHEMA_SQL: &str = r#"
PRAGMA journal_mode=WAL;

CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT 'general',
    goal TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    schedule_json TEXT NOT NULL DEFAULT '{"mode":"manual","enabled":false}',
    budget_json TEXT NOT NULL DEFAULT '{"max_steps":40,"max_wall_secs":3600,"max_failures":3}',
    baizhi_project_id TEXT DEFAULT '',
    baizhi_project_name TEXT DEFAULT '',
    baizhi_session_id TEXT DEFAULT '',
    model TEXT DEFAULT '',
    lease_id TEXT DEFAULT '',
    lease_expires INTEGER DEFAULT 0,
    steps_used INTEGER DEFAULT 0,
    failures INTEGER DEFAULT 0,
    next_due INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    note TEXT DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_tasks_status_due ON tasks(status, next_due);

CREATE TABLE IF NOT EXISTS task_checkpoints (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL,
    stage_no INTEGER NOT NULL,
    summary TEXT NOT NULL,
    window_title TEXT DEFAULT '',
    url TEXT DEFAULT '',
    screenshot_path TEXT DEFAULT '',
    payload_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_checkpoints_task ON task_checkpoints(task_id, id DESC);

CREATE TABLE IF NOT EXISTS events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT DEFAULT '',
    at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    kind TEXT NOT NULL,
    detail_json TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_events_task_seq ON events(task_id, seq DESC);

CREATE TABLE IF NOT EXISTS approvals (
    id TEXT PRIMARY KEY,
    task_id TEXT DEFAULT '',
    tool TEXT NOT NULL,
    risk_tier TEXT NOT NULL,
    target TEXT NOT NULL,
    reason TEXT NOT NULL,
    args_summary TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    scope TEXT DEFAULT 'once',
    created_at INTEGER NOT NULL,
    resolved_at INTEGER,
    resolved_by TEXT DEFAULT '',
    resolution_note TEXT DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_approvals_status ON approvals(status, created_at DESC);

CREATE TABLE IF NOT EXISTS human_takeovers (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    reason_kind TEXT NOT NULL,
    summary TEXT NOT NULL,
    window_title TEXT DEFAULT '',
    url TEXT DEFAULT '',
    screenshot_path TEXT DEFAULT '',
    status TEXT NOT NULL DEFAULT 'open',
    created_at INTEGER NOT NULL,
    resolved_at INTEGER,
    human_note TEXT DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_takeovers_status ON human_takeovers(status, created_at DESC);

CREATE TABLE IF NOT EXISTS policy_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    effect TEXT NOT NULL,
    tool_pattern TEXT NOT NULL,
    target_prefix TEXT DEFAULT '',
    risk_tier TEXT DEFAULT '',
    note TEXT DEFAULT '',
    created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS vault_items (
    alias TEXT PRIMARY KEY,
    kind TEXT NOT NULL DEFAULT 'password',
    allowed_domains TEXT NOT NULL DEFAULT '[]',
    allowed_apps TEXT NOT NULL DEFAULT '[]',
    ciphertext_b64 TEXT NOT NULL,
    nonce_b64 TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS memories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    scope TEXT NOT NULL DEFAULT 'global',
    mkey TEXT NOT NULL,
    content TEXT NOT NULL,
    tags TEXT NOT NULL DEFAULT '',
    bigrams TEXT NOT NULL DEFAULT '',
    updated_at INTEGER NOT NULL,
    UNIQUE(scope, mkey)
);
CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
    mkey, content, tags, bigrams, tokenize='unicode61'
);

CREATE TABLE IF NOT EXISTS skills (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    steps_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS baizhi_sessions (
    session_id TEXT PRIMARY KEY,
    project_id TEXT DEFAULT '',
    task_id TEXT DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0
);
"#;

fn seed_default_skills(conn: &Connection) -> Result<()> {
    let ts = now();
    let builtins = [
        (
            "windows-software-install",
            "Windows 软件静默安装与验证",
            "software_install",
            json!([
                "调用 bzemp_software_manage(list/search) 核对官方 winget 包 ID",
                "提交 Tier 2 审批并静默安装软件",
                "核验软件版本与桌面主窗口启动状态，写入检查点与记忆"
            ]),
        ),
        (
            "browser-cdp-research",
            "真实浏览器长周期调研与周报产出",
            "browser_research",
            json!([
                "使用 bzemp_browser_session 确保 Chrome/Edge CDP 通道就绪",
                "按站点清单结构化读取 DOM/AXTree，遇登录或人机验证调用 bzemp_request_human_takeover",
                "分阶段写入 task_checkpoints 并落盘结构化中文报告"
            ]),
        ),
        (
            "compliant-account-ops",
            "自有授权账号内容辅助运营（草稿+审批发布）",
            "account_ops",
            json!([
                "检索历史账号风格记忆，使用保留登录态的员工浏览器 Profile",
                "如遇扫码/短信/人机验证立即调用 bzemp_request_human_takeover 等待真人处理",
                "先完成草稿排版与截图预览，经 Tier 2 人类审批后再执行正式发布"
            ]),
        ),
    ];
    for (slug, name, category, steps) in builtins {
        conn.execute(
            "INSERT OR IGNORE INTO skills(slug, name, category, steps_json, updated_at) VALUES(?, ?, ?, ?, ?)",
            params![slug, name, category, steps.to_string(), ts],
        )?;
    }
    Ok(())
}
