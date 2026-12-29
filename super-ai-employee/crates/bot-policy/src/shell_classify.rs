use anyhow::{ensure, Result};

/// 严格校验 winget 包 ID，彻底阻断命令注入与参数注入。
pub fn validate_winget_package_id(id: &str) -> Result<()> {
    let trimmed = id.trim();
    ensure!(
        (2..=128).contains(&trimmed.len()),
        "软件包 ID 长度必须在 2..=128 之间"
    );
    ensure!(
        trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')),
        "软件包 ID 仅允许字母、数字、点、横杠与下划线，拒绝潜在命令注入：{trimmed}"
    );
    ensure!(
        !trimmed.starts_with('-'),
        "软件包 ID 不能以 '-' 开头，防止参数注入"
    );
    Ok(())
}

/// 判断 Shell 命令是否属于纯只读低风险查询（Tier 1），否则归入 Tier 2 需审批。
pub fn is_readonly_shell_command(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('>')
        || trimmed.contains('<')
        || trimmed.contains('|')
        || trimmed.contains(';')
        || trimmed.contains('&')
        || trimmed.contains('$')
        || trimmed.contains('`')
        || trimmed.contains('(')
        || trimmed.contains(')')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains('\0')
    {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    let prefixes = [
        "winget list",
        "winget search",
        "where ",
        "which ",
        "dir ",
        "ls ",
        "pwd",
        "whoami",
        "hostname",
        "echo ",
        "git status",
        "git log",
        "node --version",
        "python --version",
        "rustc --version",
        "cargo --version",
        "get-process",
        "get-childitem",
    ];
    prefixes
        .iter()
        .any(|p| lower == p.trim() || lower.starts_with(p))
}
