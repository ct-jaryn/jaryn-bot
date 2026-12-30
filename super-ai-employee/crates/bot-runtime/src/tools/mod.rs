mod baizhi;
mod browser;
mod desktop;
mod hitl;
mod memory;
mod software;
mod task;
mod vault;

use crate::pipeline::ToolPipeline;

/// 装配全部 18 个受控 `bzemp_*` 工具到统一的 `ToolPipeline`。
pub fn build_default_pipeline() -> ToolPipeline {
    let mut pipe = ToolPipeline::new();
    desktop::register(&mut pipe);
    browser::register(&mut pipe);
    software::register(&mut pipe);
    vault::register(&mut pipe);
    task::register(&mut pipe);
    memory::register(&mut pipe);
    hitl::register(&mut pipe);
    baizhi::register(&mut pipe);
    pipe
}
