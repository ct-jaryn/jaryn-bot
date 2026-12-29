use crate::{
    context::Runtime,
    orchestrator::{checkpoint_svc, checkpoint_svc::CheckpointInput, task_svc},
    pipeline::{ToolHandler, ToolPipeline},
};
use anyhow::{Context, Result};
use bot_core::{RiskTier, ToolSpec};
use serde_json::{json, Value};

pub fn register(pipe: &mut ToolPipeline) {
    pipe.register(TaskCheckpointTool);
    pipe.register(TaskStatusTool);
}

struct TaskCheckpointTool;
impl ToolHandler for TaskCheckpointTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_task_checkpoint",
            description: "为长任务落盘阶段检查点并续延租约心跳；支持 mark_completed 标记任务完结。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "task_id": {"type": "string"},
                    "stage_no": {"type": "integer"},
                    "summary": {"type": "string"},
                    "window_title": {"type": "string"},
                    "url": {"type": "string"},
                    "screenshot_path": {"type": "string"},
                    "payload": {"type": "object"},
                    "mark_completed": {"type": "boolean", "default": false}
                },
                "required": ["task_id", "stage_no", "summary"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier1Act
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let tid = args["task_id"].as_str().context("缺少 task_id")?;
        let stage_no = args["stage_no"].as_i64().context("缺少 stage_no")?;
        let summary = args["summary"].as_str().context("缺少 summary")?;
        checkpoint_svc::record_checkpoint(
            &rt.store,
            &CheckpointInput {
                task_id: tid,
                stage_no,
                summary,
                window_title: args["window_title"].as_str().unwrap_or(""),
                url: args["url"].as_str().unwrap_or(""),
                screenshot_path: args["screenshot_path"].as_str().unwrap_or(""),
                payload: args.get("payload").unwrap_or(&json!({})),
                mark_completed: args["mark_completed"].as_bool().unwrap_or(false),
            },
        )
    }
}

struct TaskStatusTool;
impl ToolHandler for TaskStatusTool {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "bzemp_task_status",
            description: "查询长任务当前状态、最近检查点、待处理审批与人工接管状态。",
            input_schema: json!({
                "type": "object",
                "properties": {"task_id": {"type": "string"}},
                "required": ["task_id"],
                "additionalProperties": false
            }),
        }
    }
    fn default_risk(&self, _: &Value) -> RiskTier {
        RiskTier::Tier0Read
    }
    fn execute(&self, rt: &Runtime, args: &Value) -> Result<Value> {
        let tid = args["task_id"].as_str().context("缺少 task_id")?;
        task_svc::get_task_detail(&rt.store, tid)
    }
}
