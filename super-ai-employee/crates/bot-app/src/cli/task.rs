use super::flag_value;
use anyhow::{bail, Context, Result};
use bot_runtime::{
    build_default_pipeline,
    orchestrator::{dispatch_svc, task_svc},
    Runtime,
};
use serde_json::json;

pub fn handle_capture(rt: &Runtime, args: &[String]) -> Result<()> {
    let annotate = args.iter().any(|a| a == "--som");
    let pipe = build_default_pipeline();
    let res = pipe.invoke(
        rt,
        "bzemp_screen_capture",
        &json!({"annotate_som": annotate, "max_width": 1280}),
        false,
    )?;
    println!("{}", serde_json::to_string_pretty(&res)?);
    Ok(())
}

pub fn handle_task(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("create") => {
            let name = flag_value(&args[1..], "--name").context("缺少 --name")?;
            let goal = flag_value(&args[1..], "--goal").context("缺少 --goal")?;
            let project_id = flag_value(&args[1..], "--project").unwrap_or_default();
            let category = flag_value(&args[1..], "--category").unwrap_or_else(|| "general".into());
            let res = task_svc::create_task(
                &rt.store,
                &json!({
                    "name": name,
                    "goal": goal,
                    "category": category,
                    "baizhi_project_id": project_id
                }),
            )?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Some("list") => {
            println!("{}", serde_json::to_string_pretty(&task_svc::list_tasks(&rt.store)?)?);
        }
        Some("dispatch") => {
            let tid = args.get(1).context("请提供 task_id")?;
            let res = dispatch_svc::dispatch_task_to_baizhi(&rt.store, tid)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Some("pause") => {
            let tid = args.get(1).context("请提供 task_id")?;
            println!("{}", serde_json::to_string_pretty(&task_svc::pause_task(&rt.store, tid)?)?);
        }
        Some("resume") => {
            let tid = args.get(1).context("请提供 task_id")?;
            let note = flag_value(&args[2..], "--note").unwrap_or_default();
            println!("{}", serde_json::to_string_pretty(&task_svc::resume_task(&rt.store, tid, &note)?)?);
        }
        Some("detail") => {
            let tid = args.get(1).context("请提供 task_id")?;
            println!("{}", serde_json::to_string_pretty(&task_svc::get_task_detail(&rt.store, tid)?)?);
        }
        Some("from-preset") => {
            let path = args.get(1).context("请提供预设 JSON 文件路径")?;
            let project_id = flag_value(&args[2..], "--project").unwrap_or_default();
            let res = task_svc::create_task_from_preset(&rt.store, std::path::Path::new(path), &project_id)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        _ => bail!("用法：bz-emp task create|from-preset|list|detail|dispatch|pause|resume"),
    }
    Ok(())
}
