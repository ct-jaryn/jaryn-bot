use super::task_svc::get_task_detail;
use anyhow::Result;
use bot_store::{repo, Store};

/// 组装发送给百智办公的结构化长任务派单指令（自动注入断点检查点、匹配技能 SOP 与历史记忆）。
pub fn build_dispatch_prompt(store: &Store, task_id: &str) -> Result<String> {
    let detail = get_task_detail(store, task_id)?;
    let name = detail["name"].as_str().unwrap_or("");
    let goal = detail["goal"].as_str().unwrap_or("");
    let category = detail["category"].as_str().unwrap_or("");
    let note = detail["note"].as_str().unwrap_or("");

    let mut prompt = format!(
        "【百智超级 AI 员工长任务派单】\n任务ID: {task_id}\n任务名称: {name}\n任务目标: {goal}\n"
    );
    if !note.is_empty() {
        prompt.push_str(&format!("最新状态备注: {note}\n"));
    }
    if let Some(cp) = detail["checkpoints"].as_array().and_then(|a| a.first()) {
        prompt.push_str(&format!(
            "\n【断点续跑检查点】\n- 上次完成阶段: #{}\n- 摘要: {}\n- 窗口/URL: {} | {}\n",
            cp["stage_no"].as_i64().unwrap_or(0),
            cp["summary"].as_str().unwrap_or(""),
            cp["window_title"].as_str().unwrap_or("-"),
            cp["url"].as_str().unwrap_or("-"),
        ));
    }

    let conn = store.open()?;
    if !category.is_empty() && category != "general" {
        if let Ok(skills) = repo::sessions::list_skills_by_category(&conn, category) {
            if let Some(sk) = skills.first() {
                prompt.push_str(&format!("\n【推荐技能 SOP：{}】\n", sk["name"].as_str().unwrap_or("")));
                if let Some(steps) = sk["steps"].as_array() {
                    for (i, st) in steps.iter().enumerate() {
                        prompt.push_str(&format!("{}. {}\n", i + 1, st.as_str().unwrap_or("")));
                    }
                }
            }
        }
    }

    if let Ok(memories) = repo::memory::search(&conn, name, None, 5) {
        if !memories.is_empty() {
            prompt.push_str("\n【相关历史操作记忆】\n");
            for m in memories {
                prompt.push_str(&format!(
                    "- [{}] {}\n",
                    m["key"].as_str().unwrap_or(""),
                    m["content"].as_str().unwrap_or("")
                ));
            }
        }
    }

    prompt.push_str(
        "\n【执行要求】\n\
         1. 请调用本机已挂载的 bzemp_* 工具完成 Windows 桌面与浏览器操作；优先使用结构化通道（winget / CDP / UIA+SoM）。\n\
         2. 每完成关键里程碑必须调用 bzemp_task_checkpoint 落盘进度（task_id 已给出）。\n\
         3. 如遇人机验证（CAPTCHA/滑块/Turnstile）、扫码登录、2FA 或支付确认，严禁尝试自动绕过或破解，必须立即调用 bzemp_request_human_takeover 交由真人在桌面完成。\n\
         4. 如遇 Tier 2 审批拦截返回 approval_required，立即停止重试并向用户清晰汇报待批事项。\n",
    );
    Ok(prompt)
}
