use crate::context::Runtime;
use anyhow::{ensure, Result};
use bot_core::{sanitize_filename_token, TaskStatus};
use bot_store::{
    repo::{self, takeovers::NewTakeover},
    Store,
};
use serde_json::{json, Value};

pub struct TakeoverInput<'a> {
    pub task_id: &'a str,
    pub reason_kind: &'a str,
    pub summary: &'a str,
    pub window_title: &'a str,
    pub url: &'a str,
}

/// 发起 HITL 人工接管（人机验证/扫码登录/2FA/支付唯一合规通道）：幂等防重 + 抓屏 + 激活 Human-Lock。
pub fn request_human_takeover(rt: &Runtime, req: &TakeoverInput<'_>) -> Result<Value> {
    rt.driver.set_human_lock(true);
    let tid = if req.task_id.trim().is_empty() { "adhoc" } else { req.task_id.trim() };
    let conn = rt.store.open()?;
    if let Some((existing_id, shot)) = repo::takeovers::find_open_for_task(&conn, tid) {
        return Ok(json!({
            "takeover_id": existing_id,
            "task_id": tid,
            "status": "open",
            "reused": true,
            "human_lock_active": true,
            "reason_kind": req.reason_kind,
            "summary": req.summary,
            "screenshot_path": shot
        }));
    }

    let shot_path = capture_scene_screenshot(rt, tid);
    drop(conn);
    let id = persist_open_takeover(&rt.store, tid, req, &shot_path)?;
    notify_webhook(&id, tid, req);
    Ok(json!({
        "takeover_id": id,
        "task_id": tid,
        "status": "open",
        "human_lock_active": true,
        "reason_kind": req.reason_kind,
        "summary": req.summary,
        "screenshot_path": shot_path,
        "instruction": "已冻结自动化键鼠输入，请人类在正式 Windows 桌面上直接完成人机验证/登录/支付后，在控制台或 CLI 解除接管以恢复任务。"
    }))
}

fn persist_open_takeover(
    store: &Store,
    tid: &str,
    req: &TakeoverInput<'_>,
    shot_path: &str,
) -> Result<String> {
    let conn = store.open()?;
    let id = repo::takeovers::insert(
        &conn,
        &NewTakeover {
            task_id: tid,
            reason_kind: req.reason_kind,
            summary: req.summary,
            window_title: req.window_title,
            url: req.url,
            screenshot_path: shot_path,
        },
    )?;
    if tid != "adhoc" {
        let _ = repo::tasks::set_status(
            &conn,
            tid,
            TaskStatus::WaitingHuman,
            &format!("等待人工接管({})：{}", req.reason_kind, req.summary),
        );
    }
    let _ = repo::episodes::insert(
        &conn,
        &repo::episodes::NewEpisode {
            task_id: tid,
            app_or_domain: if !req.url.trim().is_empty() { req.url } else { req.window_title },
            what_seen: req.summary,
            what_done: &format!("触发人工接管({})并锁定自动化输入", req.reason_kind),
            outcome: "hitl",
            entities: &[req.reason_kind.to_string()],
            screen_dhash: "",
            thumb_path: shot_path,
        },
    );
    let _ = repo::events::append(
        &conn,
        tid,
        "engine",
        "hitl.requested",
        &json!({
            "takeover_id": id,
            "reason_kind": req.reason_kind,
            "summary": req.summary,
            "window_title": req.window_title,
            "url": req.url,
            "screenshot_path": shot_path
        }),
    );
    Ok(id)
}

fn capture_scene_screenshot(rt: &Runtime, tid: &str) -> String {
    let Ok(img) = rt.driver.capture_screen() else {
        return String::new();
    };
    let safe_tid = sanitize_filename_token(tid, 48);
    let name = format!("hitl_{}_{}.png", safe_tid, bot_core::now());
    let path = rt.store.root().join("screenshots").join(name);
    if img.save_png(&path).is_ok() {
        path.display().to_string()
    } else {
        String::new()
    }
}

fn notify_webhook(id: &str, tid: &str, req: &TakeoverInput<'_>) {
    let Ok(url) = std::env::var("BZ_EMP_NOTIFY_WEBHOOK") else {
        return;
    };
    let trimmed = url.trim().to_string();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return;
    }
    let payload = json!({
        "event": "human_takeover_required",
        "takeover_id": id,
        "task_id": tid,
        "reason_kind": req.reason_kind,
        "summary": req.summary,
        "window_title": req.window_title,
        "url": req.url
    });
    std::thread::spawn(move || {
        let _ = ureq::post(&trimmed)
            .timeout(std::time::Duration::from_secs(3))
            .send_json(payload);
    });
}

pub fn resolve_human_takeover(store: &Store, takeover_id: &str, human_note: &str) -> Result<Value> {
    let conn = store.open()?;
    let (task_id, cur_status) = repo::takeovers::get_status(&conn, takeover_id)?;
    ensure!(
        cur_status == "open",
        "接管工单 {takeover_id} 当前状态为 {cur_status}，无需重复解除"
    );
    repo::takeovers::mark_resolved(&conn, takeover_id, human_note)?;
    if task_id != "adhoc" {
        let _ = repo::tasks::transition_if_matches(
            &conn,
            &task_id,
            TaskStatus::WaitingHuman,
            TaskStatus::Queued,
            &format!("人工接管已完成（{takeover_id}）：{human_note}"),
        );
    }
    let still_locked = repo::takeovers::find_any_open(&conn)?.is_some();
    let _ = repo::episodes::insert(
        &conn,
        &repo::episodes::NewEpisode {
            task_id: &task_id,
            app_or_domain: "desktop",
            what_seen: "人工接管处理完成",
            what_done: human_note,
            outcome: "ok",
            entities: &["hitl_resolved".into()],
            screen_dhash: "",
            thumb_path: "",
        },
    );
    let _ = repo::events::append(
        &conn,
        &task_id,
        "human",
        "hitl.resolved",
        &json!({
            "takeover_id": takeover_id,
            "human_note": human_note,
            "human_lock_active": still_locked
        }),
    );
    Ok(json!({
        "takeover_id": takeover_id,
        "task_id": task_id,
        "status": "resolved",
        "human_lock_active": still_locked
    }))
}

pub fn list_takeovers(store: &Store) -> Result<Vec<Value>> {
    let conn = store.open()?;
    repo::takeovers::list_recent(&conn)
}
