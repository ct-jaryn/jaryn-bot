use crate::{
    context::Runtime,
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{Context, Result};
use bot_core::{RiskTier, ToolSpec};
use bot_store::repo;
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(MemorySaveTool);
    pipe.register(MemorySearchTool);
    pipe.register(SkillListTool);
}

struct MemorySaveTool;
impl ToolHandler for MemorySaveTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_memory_save",
            description: "沉淀软件路径、操作 SOP、账号风格或踩坑经验到长期记忆库。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "scope": {"type": "string", "default": "global"},
                    "key": {"type": "string"},
                    "content": {"type": "string"},
                    "tags": {"type": "string", "default": ""}
                },
                "required": ["key", "content"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier1Act
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let scope = args["scope"].as_str().unwrap_or("global");
        let key = args["key"].as_str().context("缺少 key")?;
        let content = args["content"].as_str().context("缺少 content")?;
        let tags = args["tags"].as_str().unwrap_or("");
        let conn = rt.store.open()?;
        let id = repo::memory::save(&conn, scope, key, content, tags)?;
        Ok(json!({"ok": true, "memory_id": id, "scope": scope, "key": key}))
    }
}

struct MemorySearchTool;
impl ToolHandler for MemorySearchTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_memory_search",
            description: "通过 SQLite FTS5 + 中文 bigram 检索历史操作经验与工作流技能。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "scope": {"type": "string"},
                    "limit": {"type": "integer", "default": 8}
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let query = args["query"].as_str().unwrap_or("");
        let scope = args["scope"].as_str().filter(|s| !s.trim().is_empty());
        let limit = args["limit"].as_i64().unwrap_or(8);
        let conn = rt.store.open()?;
        let items = repo::memory::search(&conn, query, scope, limit)?;
        Ok(json!({"ok": true, "items": items}))
    }
}

struct SkillListTool;
impl ToolHandler for SkillListTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_skill_list",
            description: "查询本机已沉淀的可复用桌面长任务技能 SOP 步骤清单（Tier 0 只读）。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "category": {"type": "string", "description": "可选分类过滤，如 software_install / browser_research / account_ops"}
                },
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let cat = args["category"].as_str().unwrap_or("");
        let conn = rt.store.open()?;
        let items = repo::sessions::list_skills_by_category(&conn, cat)?;
        Ok(json!({"ok": true, "items": items}))
    }
}
