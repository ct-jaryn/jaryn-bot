use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// MCP 工具元数据契约（供 ToolRegistry 自动输出 `tools/list`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

impl ToolSpec {
    pub fn to_mcp_json(&self) -> Value {
        json!({
            "name": self.name,
            "description": self.description,
            "inputSchema": self.input_schema
        })
    }
}
