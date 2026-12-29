use anyhow::Result;

/// 精简页面文本、交互元素与只读 HITL 观测信号（仅提示 AI 主动转人工接管，绝不自动交互验证）。
pub const READ_DOM_JS: &str = r#"(() => {
    const title = document.title || '';
    const url = location.href || '';
    const text = (document.body ? document.body.innerText : '').slice(0, 8000);
    const interactive = Array.from(document.querySelectorAll('a,button,input,textarea,select,[role="button"]'))
      .slice(0, 60)
      .map((el, i) => ({
        idx: i + 1,
        tag: el.tagName.toLowerCase(),
        type: el.getAttribute('type') || '',
        text: (el.innerText || el.getAttribute('aria-label') || el.getAttribute('placeholder') || '').trim().slice(0, 80),
        id: el.id || '',
        name: el.getAttribute('name') || ''
      }));
    const low = (url + ' ' + title + ' ' + text.slice(0, 1500)).toLowerCase();
    const has_captcha_frame = !!document.querySelector('iframe[src*="recaptcha"],iframe[src*="hcaptcha"],iframe[src*="turnstile"],iframe[src*="captcha"]');
    const hitl_signals = {
      has_password_input: !!document.querySelector('input[type="password"]'),
      has_captcha_signal: has_captcha_frame || /verify you are human|人机验证|安全验证|滑动验证|captcha/.test(low),
      has_qr_or_otp_signal: /扫码登录|二维码登录|短信验证码|two-factor|2fa|verification code/.test(low),
      has_payment_signal: /checkout\.stripe|cashier\.alipay|pay\.weixin|确认支付|立即付款|confirm payment/.test(low)
    };
    return JSON.stringify({ title, url, text, interactive, hitl_signals });
})()"#;

pub fn click_selector_js(selector: &str) -> Result<String> {
    let sel_json = serde_json::to_string(selector)?;
    Ok(format!(
        r#"(() => {{
            const el = document.querySelector({sel_json});
            if (!el) return JSON.stringify({{ok:false, error:'未找到元素'}});
            el.scrollIntoView({{block:'center'}});
            el.click();
            return JSON.stringify({{ok:true, tag:el.tagName.toLowerCase()}});
        }})()"#
    ))
}

pub fn type_selector_js(selector: &str, text: &str) -> Result<String> {
    let sel_json = serde_json::to_string(selector)?;
    let text_json = serde_json::to_string(text)?;
    Ok(format!(
        r#"(() => {{
            const el = document.querySelector({sel_json});
            if (!el) return JSON.stringify({{ok:false, error:'未找到输入框'}});
            el.focus();
            const val = {text_json};
            if ('value' in el) {{
                const proto = el.tagName === 'TEXTAREA' ? window.HTMLTextAreaElement.prototype : window.HTMLInputElement.prototype;
                const desc = proto && Object.getOwnPropertyDescriptor(proto, 'value');
                if (desc && desc.set) {{ desc.set.call(el, val); }} else {{ el.value = val; }}
            }} else {{
                el.innerText = val;
            }}
            el.dispatchEvent(new Event('input', {{bubbles:true}}));
            el.dispatchEvent(new Event('change', {{bubbles:true}}));
            return JSON.stringify({{ok:true, len:val.length}});
        }})()"#
    ))
}

pub fn scroll_page_js(delta_y: i32) -> String {
    format!(
        "(() => {{ window.scrollBy(0, {delta_y}); return JSON.stringify({{ok:true, scrollY:window.scrollY}}); }})()"
    )
}

pub fn check_selector_exists_js(selector: &str) -> Result<String> {
    let sel_json = serde_json::to_string(selector)?;
    Ok(format!("Boolean(document.querySelector({sel_json}))"))
}
