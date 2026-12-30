/// 编译期嵌入零外部依赖模块化前端静态资源（配合严格 CSP 禁内联脚本）。
pub fn resolve_asset(route: &str) -> Option<(&'static str, &'static [u8])> {
    match route {
        "/" => Some(("text/html; charset=utf-8", include_bytes!("../../assets/index.html"))),
        "/assets/style.css" => Some(("text/css; charset=utf-8", include_bytes!("../../assets/style.css"))),
        "/assets/api.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/api.js"))),
        "/assets/main.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/main.js"))),
        "/assets/views/tasks.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/views/tasks.js"))),
        "/assets/views/governance.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/views/governance.js"))),
        "/assets/views/desktop.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/views/desktop.js"))),
        "/assets/views/vault_memory.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/views/vault_memory.js"))),
        "/assets/views/brain_input.js" => Some(("application/javascript; charset=utf-8", include_bytes!("../../assets/views/brain_input.js"))),
        _ => None,
    }
}
