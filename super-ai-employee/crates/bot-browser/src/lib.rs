pub mod actions;
pub mod cdp;
pub mod detect;
pub mod dom_scripts;
pub mod session;

pub use actions::{execute_browser_action, pick_tab, validate_nav_url};
pub use cdp::cdp_call;
pub use detect::detect_browser_binary;
pub use session::{
    close_tab, ensure_browser_session, list_tabs, new_tab, probe_cdp_version, BrowserTab,
    DEFAULT_CDP_PORT,
};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::{net::TcpListener, thread};
    use tungstenite::{accept, Message};

    #[test]
    fn nav_url_protocol_guard_and_cdp_websocket_roundtrip() {
        assert!(validate_nav_url("https://example.com").is_ok());
        assert!(validate_nav_url("HTTPS://EXAMPLE.COM/path").is_ok());
        assert!(validate_nav_url("about:blank").is_ok());
        assert!(validate_nav_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_nav_url("javascript:alert(1)").is_err());
        assert!(validate_nav_url("https://example.com\r\nX-Inject: 1").is_err());
        // new_tab 同样强制校验协议白名单，无需启动浏览器即可拦截非法协议
        assert!(new_tab(9222, Some("file:///C:/Windows/win.ini")).is_err());
        assert!(new_tab(9222, Some("javascript:alert(1)")).is_err());

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = accept(stream).unwrap();
            if let Ok(Message::Text(txt)) = ws.read() {
                let req: Value = serde_json::from_str(&txt).unwrap();
                let resp = json!({"id": req["id"], "result": {"frameId": "FRAME_99"}});
                ws.send(Message::Text(resp.to_string().into())).unwrap();
            }
        });
        let ws_url = format!("ws://127.0.0.1:{port}/devtools/page/1");
        let res = cdp_call(&ws_url, "Page.navigate", json!({"url": "https://example.com"})).unwrap();
        assert_eq!(res["frameId"], "FRAME_99");
        server.join().unwrap();
    }
}
