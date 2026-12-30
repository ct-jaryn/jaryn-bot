use crate::{
    driver::{parse_winget_table_output, validate_package_id},
    proc_exec::exec_command_with_timeout,
};
use anyhow::{bail, Context, Result};
use bot_core::SoftwareAction;
use serde_json::{json, Value};
use std::process::Command;

/// 封装 Windows 官方 `winget` 静默包管理（直接传参，零 Shell 拼接；带硬超时防挂死）。
pub(super) fn run_winget(action: &SoftwareAction) -> Result<Value> {
    let (cmd, timeout_secs) = build_winget_command(action)?;
    let out = exec_command_with_timeout(cmd, timeout_secs, "winget")
        .context("无法执行 winget（请确认 Windows 应用安装程序已就绪）")?;
    let parsed_packages = if matches!(action.action.as_str(), "list" | "search") {
        parse_winget_table_output(&out.stdout)
    } else {
        vec![]
    };
    Ok(json!({
        "backend": "winget",
        "action": action.action,
        "exit_code": out.exit_code,
        "truncated": out.truncated,
        "packages": parsed_packages,
        "stdout": out.stdout,
        "stderr": out.stderr
    }))
}

fn build_winget_command(action: &SoftwareAction) -> Result<(Command, u64)> {
    let mut cmd = Command::new("winget");
    let timeout_secs = match action.action.as_str() {
        "list" => {
            cmd.args(["list", "--accept-source-agreements"]);
            if let Some(q) = action.query.as_deref().filter(|s| !s.trim().is_empty()) {
                cmd.args(["--name", q.trim()]);
            }
            35
        }
        "search" => {
            let q = action
                .query
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .context("search 必须提供 query")?;
            cmd.args(["search", q.trim(), "--accept-source-agreements"]);
            35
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
            180
        }
        "uninstall" => {
            let pkg = action.package_id.as_deref().context("uninstall 必须提供 package_id")?;
            validate_package_id(pkg)?;
            cmd.args(["uninstall", "--id", pkg.trim(), "--exact", "--silent", "--disable-interactivity"]);
            180
        }
        other => bail!("不支持的软件管理操作：{other}"),
    };
    Ok((cmd, timeout_secs))
}
