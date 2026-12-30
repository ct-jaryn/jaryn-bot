use anyhow::Result;
use bot_core::truncate_utf8_bytes;
use bot_store::{
    repo::{self, episodes::NewEpisode, memory::MemoryUpsert},
    Store,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoryFileConfig {
    pub memory: MemorySection,
    pub gc: GcSection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MemorySection {
    pub prompt_token_budget: usize,
    pub max_episodes_retained: i64,
    pub consolidation_hour_local: u8,
    pub embedding: EmbeddingSection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingSection {
    pub enabled: bool,
    pub base_url: String,
    pub api_key_env: String,
    pub model: String,
    pub dimensions: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GcSection {
    pub screenshots_max_mb: u64,
    pub screenshots_ttl_days: u64,
    pub completed_workspace_ttl_days: u64,
    pub events_archive_days: u64,
    pub browser_cache_max_mb: u64,
}

impl Default for MemorySection {
    fn default() -> Self {
        Self {
            prompt_token_budget: 1200,
            max_episodes_retained: 20_000,
            consolidation_hour_local: 3,
            embedding: EmbeddingSection::default(),
        }
    }
}

impl Default for EmbeddingSection {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            api_key_env: "BZ_EMP_EMBED_API_KEY".into(),
            model: "text-embedding-3-small".into(),
            dimensions: 512,
        }
    }
}

impl Default for GcSection {
    fn default() -> Self {
        Self {
            screenshots_max_mb: 500,
            screenshots_ttl_days: 7,
            completed_workspace_ttl_days: 14,
            events_archive_days: 90,
            browser_cache_max_mb: 512,
        }
    }
}

pub fn memory_config_path(root: &Path) -> PathBuf {
    root.join("config").join("memory.toml")
}

pub fn load_memory_config(root: &Path) -> MemoryFileConfig {
    fs::read_to_string(memory_config_path(root))
        .ok()
        .and_then(|s| toml::from_str::<MemoryFileConfig>(&s).ok())
        .unwrap_or_default()
}

/// 写入一条 L2 情景与视觉行动记忆，并按配置上限滚动裁剪。
pub fn record_episode(store: &Store, ep: &NewEpisode<'_>) -> Result<String> {
    let cfg = load_memory_config(store.root());
    let conn = store.open()?;
    let id = repo::episodes::insert(&conn, ep)?;
    let _ = repo::episodes::prune_excess(&conn, cfg.memory.max_episodes_retained);
    if cfg.memory.embedding.enabled {
        let text = format!("{} | {} | {}", ep.app_or_domain, ep.what_seen, ep.what_done);
        if let Some(vec) = fetch_optional_embedding(&cfg.memory.embedding, &text) {
            let _ = repo::vectors::upsert(&conn, "episode", &id, &cfg.memory.embedding.model, &vec);
        }
    }
    Ok(id)
}

/// 四层认知混合召回（严格 ≤ prompt_token_budget，默认 1,200 tokens ≈ 3,000 字符）：
/// 组合 L3 置顶/高权重语义事实（触发访问强化）与 L2 近期情景记忆。
pub fn build_cognitive_context(store: &Store, query: &str, domain_hint: &str) -> String {
    let cfg = load_memory_config(store.root());
    let max_bytes = (cfg.memory.prompt_token_budget.clamp(300, 4000)) * 3;
    let Ok(conn) = store.open() else {
        return String::new();
    };
    let mut sections = Vec::new();
    let mems = repo::memory::search(&conn, query, None, 8).unwrap_or_default();
    if !mems.is_empty() {
        let ids: Vec<i64> = mems.iter().filter_map(|m| m["id"].as_i64()).collect();
        repo::memory::touch_used(&conn, &ids);
        let mut s = String::from("\n【L3 长期认知事实（按艾宾浩斯权重与置顶排序）】\n");
        for m in mems.iter().take(6) {
            let pin = if m["pinned"].as_bool() == Some(true) { "[置顶] " } else { "" };
            s.push_str(&format!(
                "- {pin}[{}] {}\n",
                m["key"].as_str().unwrap_or(""),
                m["content"].as_str().unwrap_or("")
            ));
        }
        sections.push(s);
    }

    let dom = (!domain_hint.trim().is_empty()).then_some(domain_hint);
    let eps = repo::episodes::list_recent(&conn, dom, query, 5).unwrap_or_default();
    if !eps.is_empty() {
        let mut s = String::from("\n【L2 近期情景记忆（看过什么 / 做过什么）】\n");
        for ep in eps.iter().take(5) {
            s.push_str(&format!(
                "- [{}|{}] 见: {} -> 做: {}\n",
                ep["app_or_domain"].as_str().unwrap_or("-"),
                ep["outcome"].as_str().unwrap_or("ok"),
                ep["what_seen"].as_str().unwrap_or(""),
                ep["what_done"].as_str().unwrap_or("")
            ));
        }
        sections.push(s);
    }
    let joined = sections.join("");
    let (clipped, _) = truncate_utf8_bytes(&joined, max_bytes);
    clipped.to_string()
}

/// 轻量睡眠巩固：将未整理的 L2 情景按域名/应用归纳提炼为 L3 长期事实并标记 consolidated=1。
pub fn consolidate_idle_episodes(store: &Store) -> Result<Value> {
    let conn = store.open()?;
    let pending = repo::episodes::list_unconsolidated(&conn, 120)?;
    if pending.is_empty() {
        return Ok(json!({"consolidated_episodes": 0, "distilled_memories": 0}));
    }
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut ids = Vec::with_capacity(pending.len());
    for ep in &pending {
        if let Some(id) = ep["id"].as_str() {
            ids.push(id.to_string());
        }
        let dom = ep["app_or_domain"].as_str().unwrap_or("desktop").trim();
        let key = if dom.is_empty() { "desktop" } else { dom }.to_string();
        let item = format!(
            "{}({})",
            ep["what_done"].as_str().unwrap_or(""),
            ep["outcome"].as_str().unwrap_or("ok")
        );
        grouped.entry(key).or_default().push(item);
    }
    let mut distilled = 0usize;
    for (dom, items) in grouped {
        if items.len() < 2 {
            continue;
        }
        let summary: String = items.iter().rev().take(4).cloned().collect::<Vec<_>>().join("；");
        let mkey = format!("episode_summary:{dom}");
        if repo::memory::save_full(
            &conn,
            &MemoryUpsert {
                scope: "auto_consolidated",
                mkey: &mkey,
                content: &format!("近期在 {dom} 的高频操作回顾：{summary}"),
                tags: "episode,auto",
                entity_key: &dom,
                pinned: false,
            },
        )
        .is_ok()
        {
            distilled += 1;
        }
    }
    let marked = repo::episodes::mark_consolidated(&conn, &ids)?;
    Ok(json!({"consolidated_episodes": marked, "distilled_memories": distilled}))
}

pub fn list_episodes(store: &Store, domain: Option<&str>, query: &str, limit: i64) -> Result<Vec<Value>> {
    let conn = store.open()?;
    repo::episodes::list_recent(&conn, domain, query, limit)
}

pub fn forget_memory(store: &Store, id: i64) -> Result<bool> {
    let conn = store.open()?;
    let deleted = repo::memory::delete(&conn, id)?;
    if deleted {
        let _ = repo::events::append(&conn, "", "human", "memory.forgotten", &json!({"id": id}));
    }
    Ok(deleted)
}

pub fn pin_memory(store: &Store, id: i64, pinned: bool) -> Result<bool> {
    let conn = store.open()?;
    repo::memory::set_pinned(&conn, id, pinned)
}

fn fetch_optional_embedding(cfg: &EmbeddingSection, text: &str) -> Option<Vec<f32>> {
    if !cfg.enabled || cfg.base_url.trim().is_empty() {
        return None;
    }
    let key = env::var(&cfg.api_key_env).ok().filter(|s| !s.trim().is_empty())?;
    let url = format!("{}/embeddings", cfg.base_url.trim().trim_end_matches('/'));
    let body = json!({"model": cfg.model, "input": text, "dimensions": cfg.dimensions});
    let resp = ureq::post(&url)
        .timeout(Duration::from_secs(12))
        .set("Authorization", &format!("Bearer {}", key.trim()))
        .send_json(body)
        .ok()?
        .into_json::<Value>()
        .ok()?;
    let arr = resp["data"][0]["embedding"].as_array()?;
    let vec: Vec<f32> = arr.iter().filter_map(|v| v.as_f64().map(|x| x as f32)).collect();
    (!vec.is_empty()).then_some(vec)
}
