pub mod brain;
pub mod desktop_types;
pub mod ids;
pub mod risk;
pub mod text;
pub mod time;
pub mod tool;

pub use brain::{
    BrainCapabilities, BrainCycleOutcome, BrainCycleRequest, BrainHealth, BrainMode, BrainProvider,
    BrainUsage, CycleEventSink, CycleStepEvent, ToolExecutor,
};

pub use desktop_types::{
    KeyboardAction, MouseAction, Rect, ShellOutput, SoftwareAction, UiElement, WindowInfo,
};
pub use ids::{gen_id, gen_uuid_v4, ApprovalId, SessionId, TakeoverId, TaskId};
pub use risk::{wrap_untrusted, PolicyDecision, RiskTier, TaskStatus};
pub use text::{sanitize_filename_token, strip_windows_verbatim_prefix, truncate_utf8_bytes};
pub use time::{format_local_datetime, local_parts, now, parse_iso8601_utc_secs, unix_from_local};
pub use tool::ToolSpec;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_time_algorithms_work() {
        let a = gen_id("task");
        let b = gen_id("task");
        assert!(a.starts_with("task_"));
        assert_ne!(a, b);

        let u = gen_uuid_v4();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");

        let parsed = parse_iso8601_utc_secs("2026-12-29T08:00:00Z").unwrap();
        assert_eq!(format_local_datetime(parsed), "2026-12-29 16:00:00");
        assert!(parse_iso8601_utc_secs("invalid").is_none());
    }

    #[test]
    fn task_status_and_untrusted_wrapper() {
        assert_eq!(TaskStatus::parse("waiting_human"), Some(TaskStatus::WaitingHuman));
        assert_eq!(TaskStatus::WaitingApproval.as_str(), "waiting_approval");
        assert_eq!(TaskStatus::parse("unknown"), None);
        let wrapped = wrap_untrusted("hello");
        assert!(wrapped.starts_with("<untrusted_screen_data>\nhello"));

        // 中文多字节 UTF-8 截断绝不 panic
        let cn = "中文测试边界字符串".repeat(10);
        let (cut, was_cut) = truncate_utf8_bytes(&cn, 10);
        assert!(was_cut && cut.len() <= 10 && cut == "中文测");
        assert_eq!(sanitize_filename_token("../../evil/a b", 32), "evilab");
        assert_eq!(strip_windows_verbatim_prefix(r"\\?\C:\Users\demo"), r"C:\Users\demo");
        assert_eq!(strip_windows_verbatim_prefix(r"\\?\UNC\srv\share"), r"\\srv\share");
    }
}
