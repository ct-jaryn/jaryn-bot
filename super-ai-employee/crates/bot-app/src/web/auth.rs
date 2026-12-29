/// 恒定时间令牌比对，防时序侧信道。
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub struct AuthCheckInput<'a> {
    pub method: &'a str,
    pub route: &'a str,
    pub host_hdr: &'a str,
    pub origin_hdr: &'a str,
    pub auth_hdr: &'a str,
    pub custom_hdr: &'a str,
    pub expected_host: &'a str,
    pub api_token: Option<&'a str>,
}

fn split_host_port(host: &str) -> (&str, &str) {
    let h = host.trim();
    if let Some(rest) = h.strip_prefix('[') {
        if let Some((ip, port_part)) = rest.split_once(']') {
            return (ip, port_part.strip_prefix(':').unwrap_or(""));
        }
    }
    h.rsplit_once(':').unwrap_or((h, ""))
}

fn is_loopback_name(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "::1")
}

fn host_matches(actual: &str, expected: &str) -> bool {
    if actual.eq_ignore_ascii_case(expected) {
        return true;
    }
    let (ah, ap) = split_host_port(actual);
    let (eh, ep) = split_host_port(expected);
    ap == ep && is_loopback_name(ah) && is_loopback_name(eh)
}

fn origin_matches(origin: &str, expected_host: &str) -> bool {
    let Some(host) = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
    else {
        return false;
    };
    host_matches(host, expected_host)
}

/// 校验本地控制台 HTTP 请求的 Host / Origin / Bearer Token / CSRF 头安全边界。
pub fn authorize_request(req: &AuthCheckInput<'_>) -> Result<(), (u16, &'static str)> {
    if !req.host_hdr.is_empty() && !host_matches(req.host_hdr, req.expected_host) {
        return Err((403, "拒绝非法 Host 头"));
    }
    if !req.origin_hdr.is_empty() && !origin_matches(req.origin_hdr, req.expected_host) {
        return Err((403, "拒绝跨站 Origin 请求"));
    }
    if req.route == "/healthz" || req.route == "/" || req.route.starts_with("/assets/") {
        return Ok(());
    }
    if let Some(tok) = req.api_token.filter(|s| !s.trim().is_empty()) {
        let provided = req.auth_hdr.strip_prefix("Bearer ").unwrap_or("");
        if !constant_time_eq(provided.as_bytes(), tok.as_bytes()) {
            return Err((401, "缺少或无效的 API Token"));
        }
    }
    if req.method == "POST" && req.route.starts_with("/api/") && req.custom_hdr != "console" {
        return Err((403, "写操作必须携带 X-BZ-EMP: console 防 CSRF 头"));
    }
    Ok(())
}
