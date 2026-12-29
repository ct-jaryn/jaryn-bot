use anyhow::Result;
use bot_core::strip_windows_verbatim_prefix;
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// 生成可直接导入百智办公的专家包目录（自动注入当前可执行文件与数据目录绝对路径，并剥离 Windows `\\?\` 前缀）。
pub fn pack_expert(root: &Path, out_opt: Option<PathBuf>) -> Result<Value> {
    let out_dir = out_opt.unwrap_or_else(|| root.join("baizhi-employee-expert"));
    let agent_dir = out_dir.join("agent");
    fs::create_dir_all(&agent_dir)?;

    let exe_raw = env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "bz-emp".to_string());
    let exe = strip_windows_verbatim_prefix(&exe_raw);
    let data_raw = root
        .canonicalize()
        .unwrap_or_else(|_| root.to_path_buf())
        .display()
        .to_string();
    let abs_data = strip_windows_verbatim_prefix(&data_raw);

    let expert_json = include_str!("../../../../expert/expert.json");
    let expert_md = include_str!("../../../../expert/agent/expert.md");
    let mcp_json = serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "baizhi-employee": {
                "command": exe,
                "args": ["mcp", "--data", abs_data],
                "required": true
            }
        }
    }))?;

    fs::write(out_dir.join("expert.json"), expert_json)?;
    fs::write(out_dir.join("mcp.json"), mcp_json)?;
    fs::write(agent_dir.join("expert.md"), expert_md)?;
    Ok(json!({
        "ok": true,
        "expert_dir": out_dir.display().to_string(),
        "files": ["expert.json", "mcp.json", "agent/expert.md"]
    }))
}
