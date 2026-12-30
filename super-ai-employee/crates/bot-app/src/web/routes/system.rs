use super::extract_query_param;
use anyhow::{Context, Result};
use bot_baizhi::{default_bin, list_projects_and_models};
use bot_runtime::{
    orchestrator::{gc_svc, memory_svc, skill_svc, task_svc},
    vault_svc::{self, PutSecretInput},
    Runtime,
};
use bot_store::repo;
use serde_json::{json, Value};

pub fn try_handle(rt: &Runtime, method: &str, route: &str, body: &Value) -> Result<Option<Value>> {
    match (method, route) {
        ("GET", "/healthz") => Ok(Some(handle_healthz(rt)?)),
        ("GET", "/api/overview") => Ok(Some(handle_overview(rt)?)),
        ("GET", "/api/baizhi/connect") => Ok(Some(handle_baizhi_connect())),
        ("GET", "/api/vault") => Ok(Some(json!({"items": vault_svc::list_meta(&rt.store)?}))),
        ("POST", "/api/vault") => Ok(Some(handle_vault_put(rt, body)?)),
        ("POST", "/api/vault/remove") => {
            let alias = body["alias"].as_str().context("缺少 alias")?;
            let removed = vault_svc::remove_secret(&rt.store, alias)?;
            Ok(Some(json!({"ok": removed, "alias": alias})))
        }
        ("GET", p) if p == "/api/memory/episodes" || p.starts_with("/api/memory/episodes?") => {
            let dom = extract_query_param(p, "domain");
            let q = extract_query_param(p, "q").unwrap_or_default();
            Ok(Some(json!({"items": memory_svc::list_episodes(&rt.store, dom.as_deref(), &q, 40)?})))
        }
        ("POST", "/api/memory/forget") => {
            let id = body["id"].as_i64().context("缺少记忆整数 id")?;
            Ok(Some(json!({"ok": memory_svc::forget_memory(&rt.store, id)?, "id": id})))
        }
        ("POST", "/api/memory/pin") => {
            let id = body["id"].as_i64().context("缺少记忆整数 id")?;
            let pinned = body["pinned"].as_bool().unwrap_or(true);
            Ok(Some(json!({"ok": memory_svc::pin_memory(&rt.store, id, pinned)?, "id": id, "pinned": pinned})))
        }
        ("POST", "/api/maintenance/gc") => Ok(Some(gc_svc::run_disk_gc(&rt.store)?)),
        ("GET", p) if p == "/api/memory" || p.starts_with("/api/memory?") => {
            let q = extract_query_param(p, "q").unwrap_or_default();
            let conn = rt.store.open()?;
            Ok(Some(json!({"items": repo::memory::search(&conn, &q, None, 25)?})))
        }
        ("POST", "/api/memory") => {
            let conn = rt.store.open()?;
            let id = repo::memory::save(
                &conn,
                body["scope"].as_str().unwrap_or("global"),
                body["key"].as_str().context("缺少 key")?,
                body["content"].as_str().context("缺少 content")?,
                body["tags"].as_str().unwrap_or(""),
            )?;
            Ok(Some(json!({"ok": true, "memory_id": id})))
        }
        ("GET", "/api/events") => {
            let conn = rt.store.open()?;
            Ok(Some(json!({"items": repo::events::list_recent(&conn, 100)?})))
        }
        _ => try_handle_skills_and_sessions(rt, method, route, body),
    }
}

fn try_handle_skills_and_sessions(
    rt: &Runtime,
    method: &str,
    route: &str,
    body: &Value,
) -> Result<Option<Value>> {
    match (method, route) {
        ("GET", p) if p == "/api/skills" || p.starts_with("/api/skills?") => {
            let cat = extract_query_param(p, "category").unwrap_or_default();
            Ok(Some(json!({"items": skill_svc::list_skills(&rt.store, &cat)?})))
        }
        ("POST", "/api/skills") => {
            let slug = body["slug"].as_str().context("缺少 slug")?;
            let name = body["name"].as_str().context("缺少 name")?;
            let cat = body["category"].as_str().unwrap_or("general");
            let steps: Vec<String> = body["steps"]
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
                .unwrap_or_default();
            Ok(Some(skill_svc::save_skill(&rt.store, slug, name, cat, &steps)?))
        }
        ("POST", "/api/skills/delete") => {
            let slug = body["slug"].as_str().context("缺少 slug")?;
            Ok(Some(skill_svc::delete_skill(&rt.store, slug)?))
        }
        ("GET", p) if p == "/api/sessions" || p.starts_with("/api/sessions?") => {
            let all = extract_query_param(p, "all").as_deref() == Some("1");
            Ok(Some(json!({"items": skill_svc::list_baizhi_sessions(&rt.store, all)?})))
        }
        ("POST", "/api/sessions/archive") => {
            let sid = body["session_id"].as_str().context("缺少 session_id")?;
            Ok(Some(skill_svc::archive_baizhi_session(&rt.store, sid)?))
        }
        _ => Ok(None),
    }
}

fn handle_healthz(rt: &Runtime) -> Result<Value> {
    let conn = rt.store.open()?;
    Ok(json!({
        "ok": true,
        "version": env!("CARGO_PKG_VERSION"),
        "desktop_backend": rt.driver.backend_name(),
        "desktop_session": rt.driver.session_health(),
        "human_lock_active": repo::takeovers::find_any_open(&conn)?.is_some(),
        "pending_approvals": repo::approvals::count_pending(&conn)
    }))
}

fn handle_overview(rt: &Runtime) -> Result<Value> {
    let conn = rt.store.open()?;
    let tasks = task_svc::list_tasks(&rt.store)?;
    let open_takeover = repo::takeovers::find_any_open(&conn)?;
    let windows = rt.driver.list_windows().unwrap_or_default();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "desktop_backend": rt.driver.backend_name(),
        "desktop_session": rt.driver.session_health(),
        "monkeyai_bin": default_bin(),
        "human_lock_active": open_takeover.is_some(),
        "open_takeover": open_takeover,
        "counts": {
            "tasks": tasks.len(),
            "pending_approvals": repo::approvals::count_pending(&conn),
            "memories": repo::memory::count(&conn),
            "vault_items": repo::vault::count(&conn),
            "windows": windows.len()
        }
    }))
}

fn handle_baizhi_connect() -> Value {
    let bin = default_bin();
    match list_projects_and_models(&bin) {
        Ok((projects, models)) => json!({"connected": true, "bin": bin, "projects": projects, "models": models}),
        Err(e) => json!({"connected": false, "bin": bin, "error": e.to_string(), "projects": [], "models": []}),
    }
}

fn handle_vault_put(rt: &Runtime, body: &Value) -> Result<Value> {
    let alias = body["alias"].as_str().context("缺少 alias")?;
    let kind = body["kind"].as_str().unwrap_or("password");
    let secret = body["secret"].as_str().context("缺少 secret")?;
    let domains: Vec<String> = body["allowed_domains"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
        .unwrap_or_default();
    let apps: Vec<String> = body["allowed_apps"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(ToString::to_string).collect())
        .unwrap_or_default();
    vault_svc::put_secret(
        &rt.store,
        &PutSecretInput { alias, kind, plaintext: secret, allowed_domains: &domains, allowed_apps: &apps },
    )?;
    Ok(json!({"ok": true, "alias": alias}))
}
