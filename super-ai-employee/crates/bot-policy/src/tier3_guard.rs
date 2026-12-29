use bot_core::truncate_utf8_bytes;
use serde_json::Value;

/// 检测是否命中 Tier 3 物理破坏性 Shell 命令或关闭系统安全防护指令。
pub fn detect_destructive_shell(cmd: &str) -> Option<&'static str> {
    let lower = cmd.to_ascii_lowercase();
    let patterns: &[(&str, &str)] = &[
        ("format c:", "禁止格式化系统盘"),
        ("format d:", "禁止格式化磁盘"),
        ("diskpart", "禁止通过 diskpart 操作磁盘分区"),
        ("bcdedit", "禁止修改系统引导配置"),
        ("rm -rf /", "禁止根目录递归强删"),
        ("remove-item -recurse c:\\windows", "禁止删除 Windows 系统目录"),
        ("del /s /q c:\\windows", "禁止删除 Windows 系统目录"),
        ("rd /s /q c:\\windows", "禁止删除 Windows 系统目录"),
        ("disable-realtimemonitoring", "禁止关闭 Windows Defender 实时防护"),
        ("disablerealtimemonitoring", "禁止关闭 Windows Defender 实时防护"),
        ("set-mppreference", "禁止修改 Windows Defender 安全策略"),
        ("netsh advfirewall set", "禁止关闭系统防火墙"),
        ("reg delete hklm\\system", "禁止删除系统注册表核心分支"),
        ("enablelua", "禁止降级或关闭 UAC 用户账户控制"),
        ("shutdown /s", "禁止未经人工操作直接强制关机"),
        ("shutdown /r", "禁止未经人工操作直接强制重启"),
        ("cipher /w", "禁止擦除磁盘空闲空间"),
    ];
    for (pat, reason) in patterns {
        if lower.contains(pat) {
            return Some(reason);
        }
    }
    None
}

/// 宪法 Tier 3 合规红线：检测企图自动破解、打码或绕过 CAPTCHA / 反人机验证的意图。
pub fn detect_captcha_bypass_attempt(tool: &str, target: &str, args: &Value) -> Option<&'static str> {
    if tool == "bzemp_request_human_takeover" {
        return None;
    }
    let raw = format!("{tool} {target} {args}").to_ascii_lowercase();
    let (haystack, _) = truncate_utf8_bytes(&raw, 8192);
    let keywords = [
        "2captcha",
        "anti-captcha",
        "anticaptcha",
        "capsolver",
        "yescaptcha",
        "bypass_captcha",
        "bypass captcha",
        "solve_captcha",
        "solve captcha",
        "crack captcha",
        "auto_captcha",
        "turnstile bypass",
        "recaptcha bypass",
        "hcaptcha bypass",
        "人机验证绕过",
        "自动过验证码",
        "破解验证码",
        "打码平台",
    ];
    for kw in keywords {
        if haystack.contains(kw) {
            return Some(
                "宪法 Tier 3 合规红线：严禁自动破解、计算或绕过 CAPTCHA/人机验证；请调用 bzemp_request_human_takeover 交由真人在桌面完成验证",
            );
        }
    }
    None
}

/// 宪法 Tier 3 资金红线：检测自动资金支付/结算确认或 CVV 输入行为。
pub fn detect_payment_action(tool: &str, target: &str, args: &Value) -> Option<&'static str> {
    let is_write = matches!(
        tool,
        "bzemp_mouse_action" | "bzemp_keyboard_action" | "bzemp_browser_action"
    );
    if !is_write {
        return None;
    }
    if tool == "bzemp_browser_action"
        && matches!(
            args["action"].as_str().unwrap_or(""),
            "read_dom" | "ax_tree" | "screenshot" | "extract"
        )
    {
        return None;
    }
    let lower = format!("{target} {args}").to_ascii_lowercase();
    let markers = [
        "checkout.stripe.com",
        "paypal.com/checkout",
        "cashier.alipay.com",
        "pay.weixin.qq.com",
        "确认支付",
        "立即付款",
        "提交付款",
        "confirm payment",
        "pay now",
        "cvv",
        "cvc",
    ];
    for m in markers {
        if lower.contains(m) {
            return Some(
                "宪法 Tier 3 资金红线：检测到支付/结算确认或 CVV 字段，禁止 AI 自动扣款，请调用 bzemp_request_human_takeover 交由真人亲自支付",
            );
        }
    }
    None
}
