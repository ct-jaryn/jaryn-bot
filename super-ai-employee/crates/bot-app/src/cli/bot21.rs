use anyhow::{bail, Context, Result};
use bot_baizhi::{default_bin, status as baizhi_status};
use bot_brain::{brain_status_json, load_brain_config, save_brain_config};
use bot_core::BrainMode;
use bot_runtime::{
    orchestrator::{gc_svc, goal_svc},
    Runtime,
};
use serde_json::json;

pub fn handle_brain(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("status") | None => {
            let cfg = load_brain_config(rt.store.root());
            let bz_ok = cfg.brain.baizhi.enabled && baizhi_status(&default_bin(), None).is_ok();
            println!("{}", serde_json::to_string_pretty(&brain_status_json(rt.store.root(), bz_ok))?);
        }
        Some("mode") => {
            let mode_raw = args.get(1).context("用法：bz-emp brain mode <auto|native_llm|baizhi_fallback|hybrid>")?;
            let parsed = BrainMode::parse(mode_raw).context("非法大脑模式")?;
            let mut cfg = load_brain_config(rt.store.root());
            cfg.brain.mode = parsed.as_str().to_string();
            save_brain_config(rt.store.root(), &cfg)?;
            println!("{}", json!({"ok": true, "mode": cfg.brain.mode}));
        }
        _ => bail!("用法：bz-emp brain status | mode <auto|native_llm|baizhi_fallback|hybrid>"),
    }
    Ok(())
}

pub fn handle_input(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("status") | None => {
            println!("{}", serde_json::to_string_pretty(&rt.driver.input_status())?);
        }
        Some("profile") => {
            let prof = args.get(1).context("用法：bz-emp input profile <natural_default|careful_browse|fast_operator>")?;
            let res = rt.driver.set_input_profile(prof, None)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        _ => bail!("用法：bz-emp input status | profile <natural_default|careful_browse|fast_operator>"),
    }
    Ok(())
}

pub fn handle_gc(rt: &Runtime) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&gc_svc::run_disk_gc(&rt.store)?)?);
    Ok(())
}

pub fn handle_goal(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("list") => {
            let tid = args.get(1).context("请提供 task_id")?;
            println!("{}", serde_json::to_string_pretty(&goal_svc::get_goal_graph(&rt.store, tid)?)?);
        }
        _ => bail!("用法：bz-emp goal list <task_id>"),
    }
    Ok(())
}
