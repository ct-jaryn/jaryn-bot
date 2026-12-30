use super::{config::KeyboardDynConfig, rng::Rng64};
use crate::driver::map_key_to_vk;

#[derive(Clone, Debug)]
pub enum KeyAtom {
    VkChar { vk: u16, shift: bool },
    UnicodeChar(char),
    PasteChunk(String),
}

#[derive(Clone, Debug)]
pub struct KeyStep {
    pub atom: KeyAtom,
    pub pre_shift_ms: u64,
    pub dwell_ms: u64,
    pub post_shift_ms: u64,
    pub flight_after_ms: u64,
}

#[derive(Clone, Debug)]
pub struct TypingPlan {
    pub steps: Vec<KeyStep>,
    pub used_clipboard: bool,
    pub total_ms: u64,
}

/// 规划自然击键时间序列：对数正态 Dwell/Flight、双字母微调、标点/句末/思考停顿、CJK 2–5 字短语节拍。
/// 当 `no_clipboard = true`（Vault 密文盲填）时绝对禁止剪贴板且不注入回删纠错。
pub fn plan_typing(
    text: &str,
    no_clipboard: bool,
    pace: f64,
    cfg: &KeyboardDynConfig,
    rng: &mut Rng64,
) -> TypingPlan {
    let chars: Vec<char> = text.chars().collect();
    if !no_clipboard
        && cfg.allow_long_paste_above_chars > 0
        && (chars.len() > cfg.allow_long_paste_above_chars || text.contains('\n'))
    {
        return TypingPlan {
            steps: vec![KeyStep {
                atom: KeyAtom::PasteChunk(text.to_string()),
                pre_shift_ms: 0,
                dwell_ms: 0,
                post_shift_ms: 0,
                flight_after_ms: 0,
            }],
            used_clipboard: true,
            total_ms: 0,
        };
    }

    let steps = build_char_steps(&chars, pace, cfg, rng);
    let total_ms = steps
        .iter()
        .map(|s| s.pre_shift_ms + s.dwell_ms + s.post_shift_ms + s.flight_after_ms)
        .sum();
    TypingPlan { steps, used_clipboard: false, total_ms }
}

fn build_char_steps(
    chars: &[char],
    pace: f64,
    cfg: &KeyboardDynConfig,
    rng: &mut Rng64,
) -> Vec<KeyStep> {
    let mut steps = Vec::with_capacity(chars.len());
    let mut prev_char: Option<char> = None;
    let mut next_think = rng.range_usize(cfg.thinking_pause_every_chars[0].max(10), cfg.thinking_pause_every_chars[1].max(20));
    let mut cjk_run = 0usize;
    let mut cjk_lim = rng.range_usize(cfg.cjk_chunk_chars_range[0].max(2), cfg.cjk_chunk_chars_range[1].max(2));

    for (idx, &ch) in chars.iter().enumerate() {
        let (atom, need_shift) = classify_char(ch);
        let dwell = sample_dwell_ms(pace, cfg, rng);
        let pre_shift = if need_shift && pace > 0.0 { rng.range_u64(18, 52) } else { 0 };
        let post_shift = if need_shift && pace > 0.0 { rng.range_u64(15, 45) } else { 0 };
        let mut flight = sample_flight_ms(prev_char, ch, pace, cfg, rng);

        if is_cjk(ch) {
            cjk_run += 1;
            if cjk_run >= cjk_lim && pace > 0.0 {
                flight += rng.range_u64(180, 520);
                cjk_run = 0;
                cjk_lim = rng.range_usize(cfg.cjk_chunk_chars_range[0].max(2), cfg.cjk_chunk_chars_range[1].max(2));
            }
        } else {
            cjk_run = 0;
        }
        if idx + 1 == next_think && pace > 0.0 {
            flight += rng.range_u64(cfg.thinking_pause_ms_range[0], cfg.thinking_pause_ms_range[1]);
            next_think += rng.range_usize(cfg.thinking_pause_every_chars[0].max(10), cfg.thinking_pause_every_chars[1].max(20));
        }
        if idx + 1 == chars.len() {
            flight = 0;
        }
        steps.push(KeyStep { atom, pre_shift_ms: pre_shift, dwell_ms: dwell, post_shift_ms: post_shift, flight_after_ms: flight });
        prev_char = Some(ch);
    }
    steps
}

fn classify_char(ch: char) -> (KeyAtom, bool) {
    if ch.is_ascii_lowercase() {
        let vk = (ch as u8 - b'a' + 0x41) as u16;
        return (KeyAtom::VkChar { vk, shift: false }, false);
    }
    if ch.is_ascii_uppercase() {
        let vk = (ch as u8 - b'A' + 0x41) as u16;
        return (KeyAtom::VkChar { vk, shift: true }, true);
    }
    if ch.is_ascii_digit() {
        return (KeyAtom::VkChar { vk: ch as u16, shift: false }, false);
    }
    if ch == ' ' {
        return (KeyAtom::VkChar { vk: 0x20, shift: false }, false);
    }
    if ch == '\n' {
        return (KeyAtom::VkChar { vk: 0x0D, shift: false }, false);
    }
    (KeyAtom::UnicodeChar(ch), false)
}

fn sample_dwell_ms(pace: f64, cfg: &KeyboardDynConfig, rng: &mut Rng64) -> u64 {
    if pace <= 0.0 || cfg.dwell_median_ms <= 0.0 {
        return 0;
    }
    (rng.log_normal(cfg.dwell_median_ms * pace, cfg.dwell_sigma).round() as u64).clamp(24, 240)
}

fn sample_flight_ms(
    prev: Option<char>,
    ch: char,
    pace: f64,
    cfg: &KeyboardDynConfig,
    rng: &mut Rng64,
) -> u64 {
    if pace <= 0.0 || cfg.flight_median_ms <= 0.0 {
        return 0;
    }
    let mut base = rng.log_normal(cfg.flight_median_ms * pace, cfg.flight_sigma);
    if let Some(p) = prev {
        if is_left_hand(p) != is_left_hand(ch) && p.is_ascii_alphabetic() && ch.is_ascii_alphabetic() {
            base *= 0.86;
        } else if p == ch {
            base *= 1.15;
        }
    }
    let extra = if matches!(ch, '.' | '!' | '?' | '。' | '！' | '？' | '\n') {
        rng.range_u64(cfg.sentence_pause_ms_range[0], cfg.sentence_pause_ms_range[1]) as f64 * pace
    } else if matches!(ch, ',' | ';' | ':' | '，' | '；' | '：' | '、') {
        rng.range_u64(cfg.punctuation_pause_ms_range[0], cfg.punctuation_pause_ms_range[1]) as f64 * pace
    } else {
        0.0
    };
    ((base + extra).round() as u64).clamp(20, 2600)
}

fn is_left_hand(ch: char) -> bool {
    matches!(
        ch.to_ascii_lowercase(),
        'q' | 'w' | 'e' | 'r' | 't' | 'a' | 's' | 'd' | 'f' | 'g' | 'z' | 'x' | 'c' | 'v' | 'b'
    )
}

fn is_cjk(ch: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&ch) || ('\u{3400}'..='\u{4DBF}').contains(&ch)
}

/// 规划组合快捷键自然按压（修饰键前置错开 -> 主键按压驻留 -> 逆序错开释放）。
pub fn resolve_hotkey_vks(keys: &[String]) -> anyhow::Result<Vec<u16>> {
    anyhow::ensure!(!keys.is_empty(), "keys 不能为空");
    let mut vks = Vec::with_capacity(keys.len());
    for k in keys {
        let vk = map_key_to_vk(k).ok_or_else(|| anyhow::anyhow!("未知虚拟键名：{k}"))?;
        vks.push(vk);
    }
    Ok(vks)
}
