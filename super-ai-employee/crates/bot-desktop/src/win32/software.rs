use crate::driver::{parse_winget_table_output, validate_package_id};
use anyhow::{bail, Context, Result};
use bot_core::SoftwareAction;
use serde_json::{json, Value};
use std::process::Command;

/// 封装 Windows 官方 `winget` 静默包管理（直接传参，零 Shell 拼接；list/search 自动结构化解析）。
pub(super) fn run_winget(action: &SoftwareAction) -> Result<Value> {
    let mut cmd = build_winget_command(action)?;
    let out = cmd
        .output()
        .context("无法执行 winget（请确认 Windows 应用安装程序已就绪）")?;
    let stdout_full = String::from_utf8_lossy(&out.stdout);
    let parsed_packages = if matches!(action.action.as_str(), "list" | "search") {
        parse_winget_table_output(&stdout_full)
    } else {
        vec![]
    };
    Ok(json!({
        "backend": "winget",
        "action": action.action,
        "exit_code": out.status.code().unwrap_or(-1),
        "packages": parsed_packages,
        "stdout": stdout_full.chars().take(16_000).collect::<String>(),
        "stderr": String::from_utf8_lossy(&out.stderr).chars().take(4_000).collect::<String>()
    }))
}

fn build_winget_command(action: &SoftwareAction) -> Result<Command> {
    let mut cmd = Command::new("winget");
    match action.action.as_str() {
        "list" => {
            cmd.args(["list", "--accept-source-agreements"]);
            if let Some(q) = action.query.as_deref().filter(|s| !s.trim().is_empty()) {
                cmd.args(["--name", q.trim()]);
            }
        }
        "search" => {
            let q = action
                .query
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .context("search 必须提供 query")?;
            cmd.args(["search", q.trim(), "--accept-source-agreements"]);
        }
        "install" | "upgrade" => {
            let pkg = action.package_id.as_deref().context("必须提供 package_id")?;
            validate_package_id(pkg)?;
            cmd.args([
                action.action.as_str(),
                "--id",
                pkg.trim(),
                "--exact",
                "--silent",
                "--disable-interactivity",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ]);
        }
        "uninstall" => {
            let pkg = action.package_id.as_deref().context("uninstall 必须提供 package_id")?;
            validate_package_id(pkg)?;
            cmd.args(["uninstall", "--id", pkg.trim(), "--exact", "--silent", "--disable-interactivity"]);
        }
        other => bail!("不支持的软件管理操作：{other}"),
    }
    Ok(cmd)
}
