pub mod codec;
pub mod dispatcher;
pub mod locator;
pub mod transport;
pub mod watcher;

pub use codec::DispatchResult;
pub use dispatcher::{
    dispatch_or_continue, list_projects_and_models, status, DispatchRequest, TransportMode,
};
pub use locator::default_bin;
pub use watcher::{
    active_desktop_sessions, wait_desktop_session_idle, wait_project_sessions_free, ActivityWatch,
    WaitIdleOutcome,
};

#[cfg(test)]
mod tests {
    use super::*;
    use bot_core::gen_id;
    use serde_json::json;
    use std::{fs, path::Path, thread, time::Duration};

    #[cfg(not(target_os = "windows"))]
    fn write_fake_mcp_bin(dir: &Path) -> String {
        use std::os::unix::fs::PermissionsExt;
        let fake = dir.join("fake-monkeyai-mcp.sh");
        let script = r#"#!/bin/sh
while IFS= read -r line; do
  case "$line" in
    *initialize*protocolVersion*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-03-26","capabilities":{"tools":{}}}}'
      ;;
    *monkeyai_list_projects*)
      printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{\"projects\":[{\"id\":\"p1\",\"name\":\"桌面员工\"}]}"}]}}'
      ;;
    *monkeyai_list_models*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"models\":[{\"id\":\"m1\",\"name\":\"deepseek\"}]}"}]}}'
      ;;
    *monkeyai_run_task*)
      printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"isError":true,"content":[{"type":"text","text":"delivered: true\nsession_id: sess-512k\n\n--- output ---\nNative instruction delivered but history exceeded 512 KiB"}]}}'
      ;;
    *monkeyai_status*)
      printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{\"desktop_sessions\":[{\"session_id\":\"sess-512k\",\"status\":\"idle\",\"updated_at\":\"2026-12-29T08:00:00Z\"}]}"}]}}'
      ;;
  esac
done
"#;
        fs::write(&fake, script).unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();
        fake.to_string_lossy().to_string()
    }

    #[cfg(target_os = "windows")]
    fn write_fake_mcp_bin(dir: &Path) -> String {
        let ps1 = dir.join("fake-monkeyai-mcp.ps1");
        let ps_code = "\u{FEFF}[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)\r\n\
while ($null -ne ($line = [Console]::In.ReadLine())) {\r\n\
  if ($line -like '*initialize*protocolVersion*') {\r\n\
    [Console]::Out.WriteLine('{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2025-03-26\",\"capabilities\":{\"tools\":{}}}}')\r\n\
  } elseif ($line -like '*monkeyai_list_projects*') {\r\n\
    [Console]::Out.WriteLine('{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"projects\\\":[{\\\"id\\\":\\\"p1\\\",\\\"name\\\":\\\"\\u684c\\u9762\\u5458\\u5de5\\\"}]}\"}]}}')\r\n\
  } elseif ($line -like '*monkeyai_list_models*') {\r\n\
    [Console]::Out.WriteLine('{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"models\\\":[{\\\"id\\\":\\\"m1\\\",\\\"name\\\":\\\"deepseek\\\"}]}\"}]}}')\r\n\
  } elseif ($line -like '*monkeyai_run_task*') {\r\n\
    [Console]::Out.WriteLine('{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"isError\":true,\"content\":[{\"type\":\"text\",\"text\":\"delivered: true\\nsession_id: sess-512k\\n\\n--- output ---\\nNative instruction delivered but history exceeded 512 KiB\"}]}}')\r\n\
  } elseif ($line -like '*monkeyai_status*') {\r\n\
    [Console]::Out.WriteLine('{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"desktop_sessions\\\":[{\\\"session_id\\\":\\\"sess-512k\\\",\\\"status\\\":\\\"idle\\\",\\\"updated_at\\\":\\\"2026-12-29T08:00:00Z\\\"}]}\"}]}}')\r\n\
  }\r\n\
  [Console]::Out.Flush()\r\n\
}\r\n";
        fs::write(&ps1, ps_code).unwrap();
        let cmd = dir.join("fake-monkeyai-mcp.cmd");
        let bat = "@echo off\r\npowershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"%~dp0fake-monkeyai-mcp.ps1\"\r\n";
        fs::write(&cmd, bat).unwrap();
        cmd.to_string_lossy().to_string()
    }

    #[test]
    fn ndjson_client_batch_and_512k_receipt_fallback_poll() {
        let dir = std::env::temp_dir().join(format!("bot_baizhi_{}", gen_id("t")));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let bin = write_fake_mcp_bin(&dir);

        let (projs, models) = list_projects_and_models(&bin).unwrap();
        assert_eq!(projs["projects"][0]["id"], "p1");
        assert_eq!(models["models"][0]["name"], "deepseek");

        let disp = dispatch_or_continue(&DispatchRequest {
            bin: &bin,
            transport: TransportMode::DesktopNative,
            project_id: Some("p1"),
            project_name: None,
            reuse_session_id: None,
            cwd: None,
            model: Some("m1"),
            prompt: "执行桌面任务",
            context: "测试",
            timeout_secs: 60,
        })
        .unwrap();
        assert_eq!(disp.session_id, "sess-512k");
        assert!(disp.receipt_fallback && disp.hit_512k_limit);

        std::env::set_var("BZ_EMP_POLL_MS", "20");
        assert_eq!(
            wait_desktop_session_idle(&bin, None, "sess-512k", 10, 60).unwrap(),
            WaitIdleOutcome::Idle
        );

        // 验证并发防重派守卫：当桌面会话已 idle 时应立即放行不阻塞
        assert_eq!(
            wait_project_sessions_free(&bin, None, None, None, 2).unwrap(),
            0
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn activity_watch_detects_stall_without_resetting_clock() {
        let mut watch = ActivityWatch::default();
        let sess = json!({"status": "running", "updated_at": "non-iso-stamp-1"});
        assert_eq!(watch.observe(&sess, 1), None);
        thread::sleep(Duration::from_millis(550));
        assert_eq!(watch.observe(&sess, 1), None);
        thread::sleep(Duration::from_millis(550));
        assert!(matches!(
            watch.observe(&sess, 1),
            Some(WaitIdleOutcome::Stalled { .. })
        ));
    }
}
