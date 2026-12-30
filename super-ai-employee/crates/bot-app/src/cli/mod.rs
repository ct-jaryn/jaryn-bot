pub mod bot21;
pub mod doctor;
pub mod governance;
pub mod pack_expert;
pub mod task;

use crate::{mcp, web};
use anyhow::{bail, Result};
use bot_runtime::Runtime;
use std::{env, path::PathBuf};

pub fn resolve_data_dir(args: &[String]) -> (PathBuf, Vec<String>) {
    let mut data_dir = env::var("BZ_EMP_DATA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--data" && i + 1 < args.len() {
            data_dir = Some(PathBuf::from(&args[i + 1]));
            i += 2;
            continue;
        }
        rest.push(args[i].clone());
        i += 1;
    }
    (data_dir.unwrap_or_else(|| PathBuf::from("data")), rest)
}

pub fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

pub fn run(raw_args: &[String]) -> Result<()> {
    let (root, args) = resolve_data_dir(raw_args);
    let Some(cmd) = args.first().map(String::as_str) else {
        print_help();
        return Ok(());
    };
    match cmd {
        "-h" | "--help" | "help" => {
            print_help();
            return Ok(());
        }
        "version" | "--version" => {
            println!("bz-emp {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let rt = Runtime::open(&root)?;
    match cmd {
        "doctor" => println!("{}", serde_json::to_string_pretty(&doctor::run_doctor(&rt)?)?),
        "serve" => {
            let addr = flag_value(&args[1..], "--addr")
                .or_else(|| env::var("BZ_EMP_ADDR").ok())
                .unwrap_or_else(|| "127.0.0.1:17920".to_string());
            web::serve(root, &addr)?;
        }
        "mcp" => mcp::serve_stdio(&rt)?,
        "pack-expert" => {
            let out = flag_value(&args[1..], "--out").map(PathBuf::from);
            println!("{}", serde_json::to_string_pretty(&pack_expert::pack_expert(&root, out)?)?);
        }
        "capture" => task::handle_capture(&rt, &args[1..])?,
        "task" => task::handle_task(&rt, &args[1..])?,
        "approval" => governance::handle_approval(&rt, &args[1..])?,
        "takeover" => governance::handle_takeover(&rt, &args[1..])?,
        "vault" => governance::handle_vault(&rt, &args[1..])?,
        "policy" => governance::handle_policy(&rt, &args[1..])?,
        "skill" => governance::handle_skill(&rt, &args[1..])?,
        "session" => governance::handle_session(&rt, &args[1..])?,
        "brain" => bot21::handle_brain(&rt, &args[1..])?,
        "input" => bot21::handle_input(&rt, &args[1..])?,
        "gc" => bot21::handle_gc(&rt)?,
        "goal" => bot21::handle_goal(&rt, &args[1..])?,
        other => bail!("未知子命令：{other}（运行 bz-emp --help 查看帮助）"),
    }
    Ok(())
}

fn print_help() {
    println!(
        "百智超级 AI 员工引擎 Bot 2.1 (bz-emp v{})\n\n\
         用法：bz-emp [--data <目录>] <子命令> [参数]\n\n\
         常用子命令：\n\
           doctor                                     环境、双脑、输入驱动与百智办公连通自检\n\
           serve [--addr 127.0.0.1:17920]             启动本地中枢、调度器与中文工作台\n\
           mcp                                        以 stdio MCP Server 运行（供百智办公挂载）\n\
           pack-expert [--out <目录>]                 生成可导入百智办公的超级 AI 员工专家包\n\
           brain status | mode <auto|native_llm|baizhi_fallback|hybrid>\n\
           input status | profile <natural_default|careful_browse|fast_operator>\n\
           gc                                         一键执行磁盘自维护 GC 与情景记忆巩固\n\
           goal list <task_id>                        查看任务跨天不断链目标树 (GoalGraph) 与反思\n\
           capture [--som]                            抓取桌面画面并可选叠加 SoM 元素编号\n\
           task create --name <名> --goal <目标>      创建长任务（支持 --project / --category）\n\
           task from-preset <json> [--project <id>]   从 presets/*.json 一键导入并创建任务\n\
           task list | detail <id> | dispatch <id> | pause <id> | resume <id>\n\
           skill list | save --slug <s> --name <n> --steps <a|b> | delete <slug>\n\
           session list [--all] | archive <sid>       管理百智办公桌面会话台账\n\
           approval resolve <id> --approve|--deny [--scope once|session|always]\n\
           takeover resolve <id> [--note <说明>]      解除人机验证/登录接管锁并恢复任务\n\
           vault put <alias> --secret <值> --domains <d1,d2> [--apps <a1,a2>] | list | remove <alias>\n\
           policy list | add --effect allow|ask|deny --tool <glob> [--prefix <前缀>] [--note <说明>] | remove <id>",
        env!("CARGO_PKG_VERSION")
    );
}
