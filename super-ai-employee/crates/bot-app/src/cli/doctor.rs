use anyhow::Result;
use bot_baizhi::{default_bin, list_projects_and_models};
use bot_brain::{brain_status_json, load_brain_config};
use bot_browser::{detect_browser_binary, probe_cdp_version, DEFAULT_CDP_PORT};
use bot_runtime::{vault_svc, Runtime};
use bot_store::repo;
use serde_json::{json, Value};
use std::env;

pub fn run_doctor(rt: &Runtime) -> Result<Value> {
    let bounds = rt.driver.virtual_screen_bounds().ok();
    let browser_bin = detect_browser_binary().map(|p| p.display().to_string());
    let cdp_ok = probe_cdp_version(DEFAULT_CDP_PORT).is_ok();
    let cfg = load_brain_config(rt.store.root());
    let bz_bin = if cfg.brain.baizhi.bin_path.trim().is_empty() {
        default_bin()
    } else {
        cfg.brain.baizhi.bin_path.clone()
    };
    let (bz_ok, baizhi) = if !cfg.brain.baizhi.enabled {
        (false, json!({"connected": false, "optional": true, "status": "disabled_in_config"}))
    } else {
        match list_projects_and_models(&bz_bin) {
            Ok((projects, models)) => (
                true,
                json!({"connected": true, "bin": bz_bin, "projects": projects, "models": models}),
            ),
            Err(e) => (
                false,
                json!({"connected": false, "optional": cfg.has_llm_key(), "bin": bz_bin, "error": e.to_string()}),
            ),
        }
    };
    let brain = brain_status_json(rt.store.root(), bz_ok);
    let conn = rt.store.open()?;
    let open_takeover = repo::takeovers::find_any_open(&conn)?;
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": env::consts::OS,
        "arch": env::consts::ARCH,
        "data_dir": rt.store.root().display().to_string(),
        "brain": brain,
        "input": rt.driver.input_status(),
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
