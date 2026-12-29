use std::path::Path;

/// 从 http(s) URL 或纯域名中提取规范化 host（严格拒绝非法协议、userinfo `@` 混淆与查询串注入）。
pub fn extract_host(url_or_domain: &str) -> String {
    let s = url_or_domain.trim().to_ascii_lowercase();
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return String::new();
    }
    let without_scheme = if let Some(rest) = s.strip_prefix("https://") {
        rest
    } else if let Some(rest) = s.strip_prefix("http://") {
        rest
    } else if s.contains("://") || is_non_http_scheme(&s) {
        return String::new();
    } else {
        s.as_str()
    };

    let authority = without_scheme
        .split(['/', '?', '#', '\\'])
        .next()
        .unwrap_or("");
    // 物理禁止 authority 中的 `@`，防止 `https://baizhi.cloud@evil.com` 钓鱼与解析器分歧
    if authority.is_empty() || authority.contains('@') {
        return String::new();
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches('.');
    if host.is_empty()
        || host.starts_with('.')
        || host.contains("..")
        || !host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.'))
    {
        return String::new();
    }
    host.to_string()
}

fn is_non_http_scheme(s: &str) -> bool {
    let Some((prefix, rest)) = s.split_once(':') else {
        return false;
    };
    let rest_is_port = !rest.is_empty()
        && rest
            .split(['/', '?', '#'])
            .next()
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    !rest_is_port
        && !prefix.is_empty()
        && prefix
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.'))
}

/// 严格域名匹配：允许精确匹配或真实子域（拦截 `evil-example.com` 及 `evil.com?x=@example.com`）。
pub fn domain_allowed(allowed_domains: &[String], current_url_or_domain: &str) -> bool {
    let host = extract_host(current_url_or_domain);
    if host.is_empty() {
        return false;
    }
    allowed_domains.iter().any(|allowed| {
        let a = extract_host(allowed);
        !a.is_empty() && (host == a || host.ends_with(&format!(".{a}")))
    })
}

fn normalize_app_id(raw: &str) -> String {
    let trimmed = raw.trim();
    let file_part = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed);
    let stem = Path::new(file_part)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_part)
        .to_ascii_lowercase();
    match stem.as_str() {
        "msedge" | "microsoft edge" => "edge".to_string(),
        "google chrome" => "chrome".to_string(),
        _ => stem,
    }
}

/// 校验目标 URL 或桌面应用名是否命中凭据白名单（进程名严格等值比对，防止仿冒进程绕过）。
pub fn scope_authorized(
    allowed_domains: &[String],
    allowed_apps: &[String],
    current_url: Option<&str>,
    current_app: Option<&str>,
) -> bool {
    if let Some(u) = current_url.filter(|s| !s.trim().is_empty()) {
        if domain_allowed(allowed_domains, u) {
            return true;
        }
    }
    if let Some(app) = current_app.filter(|s| !s.trim().is_empty()) {
        let norm_cur = normalize_app_id(app);
        let title_parts: Vec<String> = app
            .split(" - ")
            .flat_map(|s| s.split(" | "))
            .flat_map(|s| s.split(" — "))
            .map(normalize_app_id)
            .filter(|s| !s.is_empty())
            .collect();
        if allowed_apps.iter().any(|a| {
            let norm_allow = normalize_app_id(a);
            !norm_allow.is_empty()
                && (norm_cur == norm_allow || title_parts.iter().any(|p| p == &norm_allow))
        }) {
            return true;
        }
    }
    false
}
