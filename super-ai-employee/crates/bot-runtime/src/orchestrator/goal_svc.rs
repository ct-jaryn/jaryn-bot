use anyhow::Result;
use bot_store::{
    repo::{
        self,
        goals::{NewGoalNode, NewReflection},
    },
    Store,
};
use serde_json::{json, Value};

/// 根据任务类别幂等初始化跨天不断链目标树 (`GoalGraph`)。
pub fn init_goal_graph(store: &Store, task_id: &str, category: &str, goal: &str) -> Result<Value> {
    let conn = store.open()?;
    let existing = repo::goals::list_nodes_by_task(&conn, task_id)?;
    if !existing.is_empty() {
        drop(conn);
        return build_graph_json(store, task_id, existing);
    }

    let templates: Vec<(&str, &str, &str)> = match category {
        "account_ops" => vec![
            ("research", "采集同领域公开热点与历史互动风格", "沉淀 3-5 条选题洞察与配图参考"),
            ("plan", "制定本期发布排期与内容大纲", "产出结构化标题/正文结构并核验平台规范"),
            ("draft", "在授权创作后台填写草稿并截图留存", "草稿已保存且画面无排版错乱"),
            ("publish", "提交 Tier 2 人工审批并完成合规发布", "获得审批放行并记录发布链接"),
            ("review", "发布后复盘互动数据并写入反思", "更新 L3 风格记忆与下期策略调整"),
        ],
        "browser_research" => vec![
            ("research", "启动员工浏览器按站点清单结构化采集公开信息", "完成目标站点 DOM/正文读取"),
            ("plan", "交叉核验信息并去重提炼核心结论", "关键事实带来源链接"),
            ("draft", "汇总撰写结构化中文调研报告", "报告落盘至任务工作区"),
            ("review", "核验交付完整性并沉淀长期记忆", "检查点完结并写入摘要"),
        ],
        "software_install" => vec![
            ("research", "查询本机已安装版本与官方 winget 包 ID", "确认准确官方包 ID"),
            ("publish", "提交 Tier 2 审批后静默安装软件", "安装返回码为 0 且无弹窗遗留"),
            ("review", "核验软件版本号与主窗口启动状态", "截屏校验成功并记录避坑经验"),
        ],
        _ => vec![
            ("plan", "拆解任务目标并确认所需桌面/浏览器工具", "明确关键检查点与风险分级"),
            ("draft", "按 OODA 闭环执行核心步骤并落盘阶段检查点", "达成任务主体目标"),
            ("review", "验收输出成果并沉淀情景与事实记忆", "目标达成且无残留锁"),
        ],
    };

    for (idx, (phase, obj, acc)) in templates.into_iter().enumerate() {
        let objective = if idx == 0 {
            format!("{obj}（总目标：{}）", goal.chars().take(60).collect::<String>())
        } else {
            obj.to_string()
        };
        repo::goals::insert_node(
            &conn,
            &NewGoalNode {
                task_id,
                parent_id: "",
                phase_kind: phase,
                objective: &objective,
                acceptance: acc,
                status: if idx == 0 { "active" } else { "pending" },
                cadence_json: "{}",
                next_wake_at: 0,
            },
        )?;
    }
    let nodes = repo::goals::list_nodes_by_task(&conn, task_id)?;
    drop(conn);
    build_graph_json(store, task_id, nodes)
}

pub fn get_goal_graph(store: &Store, task_id: &str) -> Result<Value> {
    let conn = store.open()?;
    let nodes = repo::goals::list_nodes_by_task(&conn, task_id)?;
    drop(conn);
    build_graph_json(store, task_id, nodes)
}

/// 推进当前活跃子目标，记录一次反思并在完成后自动点亮下一个 `pending` 节点。
pub fn advance_active_node(
    store: &Store,
    task_id: &str,
    observed: &str,
    completed_round: bool,
) -> Result<Value> {
    let conn = store.open()?;
    let nodes = repo::goals::list_nodes_by_task(&conn, task_id)?;
    let Some(active_idx) = nodes.iter().position(|n| n["status"] == "active") else {
        drop(conn);
        return build_graph_json(store, task_id, nodes);
    };
    let cur = &nodes[active_idx];
    let cur_id = cur["id"].as_str().unwrap_or("");
    let retry = cur["retry_count"].as_i64().unwrap_or(0);
    let summary_json = json!({"last_observed": observed.chars().take(240).collect::<String>()}).to_string();

    if completed_round {
        repo::goals::update_node_state(&conn, cur_id, "done", retry, 0, &summary_json)?;
        if let Some(next_node) = nodes.iter().skip(active_idx + 1).find(|n| n["status"] == "pending") {
            let nid = next_node["id"].as_str().unwrap_or("");
            repo::goals::update_node_state(&conn, nid, "active", 0, 0, "{}")?;
        }
    } else {
        repo::goals::update_node_state(&conn, cur_id, "active", retry, 0, &summary_json)?;
    }

    let _ = repo::goals::insert_reflection(
        &conn,
        &NewReflection {
            task_id,
            node_id: cur_id,
            observed_outcome: &observed.chars().take(240).collect::<String>(),
            gap_analysis: if completed_round { "本阶段子目标已达验收条件" } else { "仍在推进中，保留断点继续" },
            next_adjustment: if completed_round { "进入下一阶段子目标" } else { "下一轮从最新检查点续跑" },
            metrics_json: &json!({"completed_round": completed_round}).to_string(),
        },
    );
    let updated = repo::goals::list_nodes_by_task(&conn, task_id)?;
    drop(conn);
    build_graph_json(store, task_id, updated)
}

/// 生成供大脑派单提示词注入的当前目标树与最近反思上下文。
pub fn format_goal_graph_prompt(store: &Store, task_id: &str) -> String {
    let Ok(conn) = store.open() else {
        return String::new();
    };
    let nodes = repo::goals::list_nodes_by_task(&conn, task_id).unwrap_or_default();
    if nodes.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n【GoalGraph 跨天目标树进度】\n");
    for (i, n) in nodes.iter().enumerate() {
        out.push_str(&format!(
            "{}. [{}|{}] {} (验收: {})\n",
            i + 1,
            n["status"].as_str().unwrap_or("pending"),
            n["phase_kind"].as_str().unwrap_or(""),
            n["objective"].as_str().unwrap_or(""),
            n["acceptance"].as_str().unwrap_or("")
        ));
    }
    if let Ok(refs) = repo::goals::list_reflections(&conn, task_id, 2) {
        if !refs.is_empty() {
            out.push_str("最近反思与策略微调：\n");
            for r in refs {
                out.push_str(&format!(
                    "- 观察: {} | 调整: {}\n",
                    r["observed_outcome"].as_str().unwrap_or(""),
                    r["next_adjustment"].as_str().unwrap_or("")
                ));
            }
        }
    }
    out
}

fn build_graph_json(store: &Store, task_id: &str, nodes: Vec<Value>) -> Result<Value> {
    let conn = store.open()?;
    let reflections = repo::goals::list_reflections(&conn, task_id, 10)?;
    let active_node = nodes.iter().find(|n| n["status"] == "active").cloned();
    Ok(json!({
        "task_id": task_id,
        "nodes": nodes,
        "active_node": active_node,
        "reflections": reflections
    }))
}
