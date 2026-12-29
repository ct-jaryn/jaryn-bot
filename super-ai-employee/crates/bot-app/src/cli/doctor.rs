use anyhow::Result;
use bot_baizhi::{default_bin, list_projects_and_models};
use bot_browser::{detect_browser_binary, probe_cdp_version, DEFAULT_CDP_PORT};
use bot_runtime::{vault_svc, Runtime};
use bot_store::repo;
use serde_json::{json, Value};
use std::env;

pub fn run_doctor(rt: &Runtime) -> Result<Value> {
    let bounds = rt.driver.virtual_screen_bounds().ok();
    let browser_bin = detect_browser_binary().map(|p| p.display().to_string());
    let cdp_ok = probe_cdp_version(DEFAULT_CDP_PORT).is_ok();
    let bz_bin = default_bin();
    let baizhi = match list_projects_and_models(&bz_bin) {
        Ok((projects, models)) => json!({
            "connected": true,
            "bin": bz_bin,
            "projects": projects,
            "models": models
        }),
        Err(e) => json!({
            "connected": false,
            "bin": bz_bin,
            "error": e.to_string()
        }),
    };
    let conn = rt.store.open()?;
    let open_takeover = repo::takeovers::find_any_open(&conn)?;
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": env::consts::OS,
        "arch": env::consts::ARCH,
        "data_dir": rt.store.root().display().to_string(),
        "desktop_backend": rt.driver.backend_name(),
        "desktop_session": rt.driver.session_health(),
        "virtual_screen": bounds,
        "browser_binary": browser_bin,
        "cdp_9222_ready": cdp_ok,
        "baizhi": baizhi,
        "vault_items": vault_svc::list_meta(&rt.store)?.len(),
        "human_lock_active": open_takeover.is_some()
    }))
}
