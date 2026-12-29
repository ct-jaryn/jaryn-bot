use crate::proc_exec::exec_command_with_timeout;
use anyhow::Result;
use bot_core::ShellOutput;
use std::{path::Path, process::Command};

/// 受控执行 PowerShell（强制 UTF-8 编码防中文 GBK 乱码 + 并发排空管道防死锁 + 超时强杀）。
pub(super) fn run_powershell(command: &str, cwd: Option<&Path>, timeout_secs: u64) -> Result<ShellOutput> {
    let wrapped = format!(
        "[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [Console]::OutputEncoding; {command}"
    );
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &wrapped,
    ]);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    exec_command_with_timeout(cmd, timeout_secs.clamp(5, 600), "PowerShell")
}
