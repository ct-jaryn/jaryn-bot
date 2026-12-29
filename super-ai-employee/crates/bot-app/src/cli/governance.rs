use super::flag_value;
use anyhow::{bail, Context, Result};
use bot_runtime::{
    orchestrator::{approval_svc, hitl_svc, skill_svc},
    vault_svc::{self, PutSecretInput},
    Runtime,
};
use bot_store::repo::{self, policy_rules::NewPolicyRule};
use serde_json::json;

pub fn handle_approval(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("resolve") => {
            let aid = args.get(1).context("请提供 approval_id")?;
            let approve = args.iter().any(|a| a == "--approve");
            let deny = args.iter().any(|a| a == "--deny");
            if approve == deny {
                bail!("必须二选一指定 --approve 或 --deny");
            }
            let scope = flag_value(&args[2..], "--scope").unwrap_or_else(|| "once".into());
            let note = flag_value(&args[2..], "--note").unwrap_or_default();
            let res = approval_svc::resolve_approval(&rt.store, aid, approve, &scope, &note)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Some("list") => {
            println!("{}", serde_json::to_string_pretty(&approval_svc::list_approvals(&rt.store)?)?);
        }
        _ => bail!("用法：bz-emp approval list | resolve <id> --approve|--deny"),
    }
    Ok(())
}

pub fn handle_takeover(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("resolve") => {
            let tid = args.get(1).context("请提供 takeover_id")?;
            let note = flag_value(&args[2..], "--note").unwrap_or_else(|| "人类已在桌面完成人机验证".into());
            let res = hitl_svc::resolve_human_takeover(&rt.store, tid, &note)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Some("list") => {
            println!("{}", serde_json::to_string_pretty(&hitl_svc::list_takeovers(&rt.store)?)?);
        }
        _ => bail!("用法：bz-emp takeover list | resolve <id> [--note <说明>]"),
    }
    Ok(())
}

pub fn handle_vault(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("list") => {
            println!("{}", serde_json::to_string_pretty(&vault_svc::list_meta(&rt.store)?)?);
        }
        Some("put") => {
            let alias = args.get(1).context("请提供 alias")?;
            let secret = flag_value(&args[2..], "--secret").context("缺少 --secret")?;
            let kind = flag_value(&args[2..], "--kind").unwrap_or_else(|| "password".into());
            let domains = split_csv(flag_value(&args[2..], "--domains").as_deref());
            let apps = split_csv(flag_value(&args[2..], "--apps").as_deref());
            vault_svc::put_secret(
                &rt.store,
                &PutSecretInput {
                    alias,
                    kind: &kind,
                    plaintext: &secret,
                    allowed_domains: &domains,
                    allowed_apps: &apps,
                },
            )?;
            println!("{}", json!({"ok": true, "alias": alias}));
        }
        Some("remove") => {
            let alias = args.get(1).context("请提供 alias")?;
            let removed = vault_svc::remove_secret(&rt.store, alias)?;
            println!("{}", json!({"ok": removed, "alias": alias}));
        }
        _ => bail!("用法：bz-emp vault list|put|remove"),
    }
    Ok(())
}

pub fn handle_policy(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("list") => {
            let conn = rt.store.open()?;
            println!("{}", serde_json::to_string_pretty(&repo::policy_rules::list_recent_json(&conn)?)?);
        }
        Some("add") => {
            let effect = flag_value(&args[1..], "--effect").context("缺少 --effect")?;
            let tool = flag_value(&args[1..], "--tool").unwrap_or_default();
            let prefix = flag_value(&args[1..], "--prefix").unwrap_or_default();
            let note = flag_value(&args[1..], "--note").unwrap_or_default();
            let conn = rt.store.open()?;
            let id = repo::policy_rules::add(
                &conn,
                &NewPolicyRule {
                    effect: &effect,
                    tool_pattern: &tool,
                    target_prefix: &prefix,
                    risk_tier: "",
                    note: &note,
                },
            )?;
            println!("{}", json!({"ok": true, "rule_id": id}));
        }
        Some("remove") | Some("delete") => {
            let id: i64 = args.get(1).context("请提供 rule_id")?.parse().context("rule_id 必须是整数")?;
            let conn = rt.store.open()?;
            let deleted = repo::policy_rules::delete(&conn, id)?;
            println!("{}", json!({"ok": deleted, "rule_id": id}));
        }
        _ => bail!("用法：bz-emp policy list | add --effect allow|ask|deny --tool <glob> | remove <id>"),
    }
    Ok(())
}

fn split_csv(s: Option<&str>) -> Vec<String> {
    s.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(ToString::to_string)
        .collect()
}

pub fn handle_skill(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("list") => {
            let cat = flag_value(&args[1..], "--category").unwrap_or_default();
            println!("{}", serde_json::to_string_pretty(&skill_svc::list_skills(&rt.store, &cat)?)?);
        }
        Some("save") => {
            let slug = flag_value(&args[1..], "--slug").context("缺少 --slug")?;
            let name = flag_value(&args[1..], "--name").context("缺少 --name")?;
            let cat = flag_value(&args[1..], "--category").unwrap_or_else(|| "general".into());
            let steps: Vec<String> = flag_value(&args[1..], "--steps")
                .context("缺少 --steps（使用 '|' 分隔多步）")?
                .split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .collect();
            let res = skill_svc::save_skill(&rt.store, &slug, &name, &cat, &steps)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Some("delete") => {
            let slug = args.get(1).context("请提供 slug")?;
            println!("{}", serde_json::to_string_pretty(&skill_svc::delete_skill(&rt.store, slug)?)?);
        }
        _ => bail!("用法：bz-emp skill list | save --slug <s> --name <n> --steps <a|b> | delete <slug>"),
    }
    Ok(())
}

pub fn handle_session(rt: &Runtime, args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("list") => {
            let all = args.iter().any(|a| a == "--all");
            println!(
                "{}",
                serde_json::to_string_pretty(&skill_svc::list_baizhi_sessions(&rt.store, all)?)?
            );
        }
        Some("archive") => {
            let sid = args.get(1).context("请提供 session_id")?;
            println!(
                "{}",
                serde_json::to_string_pretty(&skill_svc::archive_baizhi_session(&rt.store, sid)?)?
            );
        }
        _ => bail!("用法：bz-emp session list [--all] | archive <session_id>"),
    }
    Ok(())
}
