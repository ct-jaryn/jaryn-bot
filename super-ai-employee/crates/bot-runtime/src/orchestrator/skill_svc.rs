use anyhow::Result;
use bot_store::{repo, Store};
use serde_json::{json, Value};

pub fn list_skills(store: &Store, category: &str) -> Result<Vec<Value>> {
    let conn = store.open()?;
    repo::sessions::list_skills_by_category(&conn, category)
}

pub fn save_skill(
    store: &Store,
    slug: &str,
    name: &str,
    category: &str,
    steps: &[String],
) -> Result<Value> {
    let conn = store.open()?;
    repo::sessions::upsert_skill(&conn, slug, name, category, steps)?;
    let _ = repo::events::append(
        &conn,
        "",
        "human",
        "skill.saved",
        &json!({"slug": slug, "name": name, "category": category, "steps_count": steps.len()}),
    );
    Ok(json!({"ok": true, "slug": slug, "name": name, "category": category}))
}

pub fn delete_skill(store: &Store, slug: &str) -> Result<Value> {
    let conn = store.open()?;
    let deleted = repo::sessions::delete_skill(&conn, slug)?;
    if deleted {
        let _ = repo::events::append(&conn, "", "human", "skill.deleted", &json!({"slug": slug}));
    }
    Ok(json!({"ok": deleted, "slug": slug}))
}

pub fn list_baizhi_sessions(store: &Store, include_archived: bool) -> Result<Vec<Value>> {
    let conn = store.open()?;
    repo::sessions::list_sessions(&conn, include_archived)
}

pub fn archive_baizhi_session(store: &Store, session_id: &str) -> Result<Value> {
    let conn = store.open()?;
    let archived = repo::sessions::archive_session(&conn, session_id)?;
    if archived {
        let _ = repo::events::append(
            &conn,
            "",
            "human",
            "baizhi.session_archived",
            &json!({"session_id": session_id}),
        );
    }
    Ok(json!({"ok": archived, "session_id": session_id}))
}
