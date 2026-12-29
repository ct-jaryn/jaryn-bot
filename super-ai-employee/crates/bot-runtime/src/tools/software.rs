use crate::{
    context::Runtime,
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{Context, Result};
use bot_core::{RiskTier, SoftwareAction, ToolSpec};
use bot_policy::is_readonly_shell_command;
use serde_json::{json, Value};
use std::path::Path;

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(SoftwareManageTool);
    pipe.register(ShellExecTool);
}

struct SoftwareManageTool;
impl ToolHandler for SoftwareManageTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_software_manage",
            description: "管理 Windows 软件：list/search 自动放行；install/upgrade/uninstall 通过 winget 官方源静默执行并受 Tier 2 审批保护。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "action": {"type": "string", "enum": ["list", "search", "install", "upgrade", "uninstall"]},
                    "query": {"type": "string"},
                    "package_id": {"type": "string"}
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, args: &Value) -> RiskTier {
        if matches!(args["action"].as_str().unwrap_or("list"), "list" | "search") {
            RiskTier::Tier0Read
        } else {
            RiskTier::Tier2Sensitive
        }
    }
    fn extract_target(&self, args: &Value) -> String {
        args["package_id"]
            .as_str()
            .or_else(|| args["query"].as_str())
            .unwrap_or("")
            .to_string()
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let sa = SoftwareAction {
            action: args["action"].as_str().context("缺少 action")?.to_string(),
            query: args["query"].as_str().map(ToString::to_string),
            package_id: args["package_id"].as_str().map(ToString::to_string),
        };
        rt.driver.software_manage(&sa)
    }
}

struct ShellExecTool;
impl ToolHandler for ShellExecTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_shell_exec",
            description: "受控执行 PowerShell/Shell 命令：物理拦截 Tier 3 系统破坏指令，只读查询自动放行，写入命令触发 Tier 2 审批。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "command": {"type": "string"},
                    "cwd": {"type": "string"},
                    "timeout_secs": {"type": "integer", "default": 30}
                },
                "required": ["command"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, args: &Value) -> RiskTier {
        let cmd = args["command"].as_str().unwrap_or("");
        if is_readonly_shell_command(cmd) {
            RiskTier::Tier1Act
        } else {
            RiskTier::Tier2Sensitive
        }
    }
    fn extract_target(&self, args: &Value) -> String {
        args["command"].as_str().unwrap_or("").to_string()
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let cmd = args["command"].as_str().context("缺少 command")?;
        let cwd = args["cwd"].as_str().map(Path::new);
        let timeout = args["timeout_secs"].as_u64().unwrap_or(30);
        let out = rt.driver.shell_exec(cmd, cwd, timeout)?;
        Ok(json!({
            "ok": out.exit_code == 0,
            "exit_code": out.exit_code,
            "stdout": out.stdout,
            "stderr": out.stderr,
            "truncated": out.truncated
        }))
    }
}
