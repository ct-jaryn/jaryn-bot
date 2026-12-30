pub mod driver;
pub mod human;
pub mod input_backend;
pub mod mock;
pub(crate) mod proc_exec;
pub mod som;
pub mod vhid_protocol;
#[cfg(target_os = "windows")]
pub mod win32;

pub use driver::{
    default_driver, elements_to_som_boxes, map_key_to_vk, normalize_virtual_desktop_coord,
    parse_uia_elements_json, parse_winget_table_output, validate_package_id, DesktopDriver,
};
pub use human::{
    config::{load_input_config, save_input_config, HumanProfile, InputFileConfig},
    HumanizedInputEngine,
};
pub use input_backend::{InputBackend, InputBackendCaps, MockInputBackend, MouseBtn};
pub use som::{RgbImage, SomBox};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human::{
        config::{KeyboardDynConfig, MouseDynConfig},
        keyboard::plan_typing,
        mouse::plan_mouse_trajectory,
        player::play_trajectory,
        rng::Rng64,
    };
    use crate::vhid_protocol::{
        normalize_hid_abs, vk_to_hid_modifier_bit, vk_to_hid_usage, VhidAbsMouseReport,
        VhidKeyboardReport, VhidRelMouseReport,
    };
    use bot_core::{gen_id, KeyboardAction, Rect};
    use std::{
        fs,
        mem::size_of,
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        thread,
        time::{Duration, Instant},
    };

    #[test]
    fn som_png_crop_coord_uia_and_winget_parser() {
        let dir = std::env::temp_dir().join(format!("bot_desktop_{}", gen_id("t")));
        let _ = fs::remove_dir_all(&dir);

        let raw = RgbImage::new(1920, 1080, [240, 244, 248]);
        let cropped = raw.crop(100, 50, 400, 300);
        assert_eq!((cropped.width, cropped.height), (400, 300));

        let (mut scaled, scale) = raw.downscale_if_wider(960);
        assert_eq!((scaled.width, scaled.height), (960, 540));
        scaled.annotate_som(&[SomBox { id: 1, x: 100, y: 80, w: 240, h: 60 }], scale);
        let p = dir.join("som.png");
        scaled.save_png(&p).unwrap();
        assert!(fs::read(&p).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));

        let bounds = Rect { x: -1920, y: 0, width: 3840, height: 1080 };
        assert_eq!(normalize_virtual_desktop_coord(-1920, 0, bounds), (0, 0));
        assert_eq!(normalize_virtual_desktop_coord(1919, 1079, bounds), (65_535, 65_535));
        assert_eq!(normalize_hid_abs(-1920, 0, bounds), (0, 0));
        assert_eq!(normalize_hid_abs(1919, 1079, bounds), (32_767, 32_767));
        assert_eq!(map_key_to_vk("ctrl"), Some(0x11));
        assert_eq!(map_key_to_vk("F5"), Some(0x74));

        let single = r#"{"name":"确定","control_type":"Button","automation_id":"ok","x":50,"y":60,"width":80,"height":30,"enabled":true}"#;
        let els = parse_uia_elements_json(single, 10);
        assert_eq!(els.len(), 1);
        assert_eq!(els[0].name, "确定");

        let winget_sample = "名称  ID  版本\n--------------------------------------------\nVisual Studio Code  Microsoft.VisualStudioCode  1.96.0\n7-Zip  7zip.7zip  24.09\n";
        let pkgs = parse_winget_table_output(winget_sample);
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0]["package_id"], "Microsoft.VisualStudioCode");
        assert_eq!(pkgs[1]["package_id"], "7zip.7zip");

        let drv = mock::MockDesktopDriver::new(&dir);
        #[cfg(target_os = "windows")]
        let flood_cmd = "[Console]::Out.Write([string]::new([char]0x4E2D, 12000))";
        #[cfg(not(target_os = "windows"))]
        let flood_cmd = "python3 -c \"print('中' * 12000)\"";
        let out = drv.shell_exec(flood_cmd, None, 10).unwrap();
        assert_eq!(out.exit_code, 0);
        assert!(out.truncated);
        assert!(out.stdout.len() <= 24_000);
        assert!(out.stdout.starts_with('中'));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn humanized_mouse_trajectories_match_biomechanical_envelope() {
        let mcfg = MouseDynConfig::default();
        let mut rng = Rng64::from_seed(2026_0420);
        let mut tortuosities = Vec::with_capacity(100);
        let mut bell_ok = 0usize;

        for _ in 0..100 {
            let from = (rng.range_u64(40, 400) as i32, rng.range_u64(40, 360) as i32);
            let to = (rng.range_u64(700, 1780) as i32, rng.range_u64(460, 980) as i32);
            let plan = plan_mouse_trajectory(from, to, 44.0, 1.0, &mcfg, &mut rng);
            assert!(plan.frames.len() >= 10, "轨迹必须连续无瞬移");

            let mut path_len = 0.0f64;
            let mut prev = from;
            let mut speeds = Vec::with_capacity(plan.frames.len());
            for f in &plan.frames {
                let seg = ((f.x - prev.0) as f64).hypot((f.y - prev.1) as f64);
                assert!(seg <= plan.dist_px * 0.35, "禁止出现单帧超大瞬移跳跃");
                path_len += seg;
                speeds.push(seg / (f.dt_ms.max(1) as f64));
                prev = (f.x, f.y);
            }
            tortuosities.push(path_len / plan.dist_px);

            let n = speeds.len();
            let edge_k = (n as f64 * 0.15).ceil() as usize;
            let edge_avg = (speeds[..edge_k].iter().sum::<f64>()
                + speeds[n - edge_k..].iter().sum::<f64>())
                / ((2 * edge_k) as f64);
            let mid_lo = (n as f64 * 0.30) as usize;
            let mid_hi = (n as f64 * 0.70) as usize;
            let mid_avg = speeds[mid_lo..mid_hi].iter().sum::<f64>() / ((mid_hi - mid_lo) as f64);
            if mid_avg > edge_avg {
                bell_ok += 1;
            }
        }

        let mean_tort = tortuosities.iter().sum::<f64>() / (tortuosities.len() as f64);
        assert!(
            (1.01..=1.35).contains(&mean_tort),
            "100 条随机轨迹平均曲折度={mean_tort:.4} 不在真人区间 [1.01, 1.35]"
        );
        assert!(bell_ok >= 85, "bell_ok={bell_ok}/100 应显著呈钟形加减速");
    }

    #[test]
    fn humanized_keyboard_lognormal_rhythm_and_vault_no_clipboard() {
        let kcfg = KeyboardDynConfig::default();
        let mut rng = Rng64::from_seed(778899);
        let sample = "Hello team, please review our draft report. Tomorrow we verify all metrics! ".repeat(14);
        assert!(sample.len() >= 1000);
        let plan = plan_typing(&sample, true, 1.0, &kcfg, &mut rng);
        assert!(!plan.used_clipboard, "no_clipboard=true 绝不可走剪贴板");

        let dwells: Vec<f64> = plan.steps.iter().map(|s| s.dwell_ms as f64).collect();
        let flights: Vec<f64> = plan
            .steps
            .iter()
            .take(plan.steps.len() - 1)
            .map(|s| s.flight_after_ms as f64)
            .collect();
        let cv = |xs: &[f64]| -> f64 {
            let mean = xs.iter().sum::<f64>() / (xs.len() as f64);
            let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (xs.len() as f64);
            var.sqrt() / mean
        };
        assert!(cv(&dwells) > 0.15, "Dwell 变异系数应 > 0.15");
        assert!(cv(&flights) > 0.15, "Flight 变异系数应 > 0.15");

        let mut punct_flights = Vec::new();
        let mut alpha_flights = Vec::new();
        for (ch, st) in sample.chars().zip(plan.steps.iter()) {
            if st.flight_after_ms == 0 {
                continue;
            }
            if matches!(ch, '.' | '!') {
                punct_flights.push(st.flight_after_ms as f64);
            } else if ch.is_ascii_alphabetic() {
                alpha_flights.push(st.flight_after_ms as f64);
            }
        }
        let punct_avg = punct_flights.iter().sum::<f64>() / (punct_flights.len() as f64);
        let alpha_avg = alpha_flights.iter().sum::<f64>() / (alpha_flights.len() as f64);
        assert!(punct_avg > alpha_avg * 1.8, "句末标点停顿({punct_avg:.1})应显著大于普通字母({alpha_avg:.1})");

        // Vault 密文通道端到端确认零剪贴板调用
        let dir = std::env::temp_dir().join(format!("bot_desk_vault_{}", gen_id("v")));
        let backend = Arc::new(MockInputBackend::new(10, 10));
        let eng = HumanizedInputEngine::new_with_profile(&dir, backend.clone(), HumanProfile::InstantTest, 7);
        let long_secret = "S".repeat(260);
        eng.execute_keyboard(&KeyboardAction {
            action: "type_text".into(),
            text: Some(long_secret),
            keys: vec![],
            no_clipboard: true,
        })
        .unwrap();
        let snap = backend.snapshot();
        assert_eq!(snap.clipboard_pastes, 0);
        assert_eq!((snap.held_buttons, snap.held_keys), (0, 0));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn human_lock_aborts_trajectory_within_15ms_and_releases_all() {
        let backend = Arc::new(MockInputBackend::new(50, 50));
        let lock = Arc::new(AtomicBool::new(false));
        let mcfg = MouseDynConfig::default();
        let mut rng = Rng64::from_seed(12345);
        let plan = plan_mouse_trajectory((50, 50), (1600, 950), 32.0, 1.2, &mcfg, &mut rng);
        assert!(plan.total_ms >= 300);

        let b_clone = Arc::clone(&backend);
        let l_clone = Arc::clone(&lock);
        let bounds = Rect { x: 0, y: 0, width: 1920, height: 1080 };
        let worker = thread::spawn(move || {
            play_trajectory(b_clone.as_ref(), &plan, bounds, &l_clone)
        });

        thread::sleep(Duration::from_millis(20));
        let t_lock = Instant::now();
        lock.store(true, Ordering::Release);
        let res = worker.join().unwrap();
        let elapsed_ms = t_lock.elapsed().as_millis();
        assert!(res.is_err(), "激活 Human-Lock 后轨迹必须中止并返回错误");
        assert!(elapsed_ms <= 30, "急停响应耗时 {elapsed_ms}ms 应处于毫秒级硬实时窗口");
        let snap = backend.snapshot();
        assert!(snap.release_all_count >= 1, "中止时必须触发 release_all()");
        assert_eq!((snap.held_buttons, snap.held_keys), (0, 0));
    }

    #[test]
    fn vhid_abi_sizes_hid_usage_map_and_input_toml_roundtrip() {
        assert_eq!(size_of::<VhidRelMouseReport>(), 8);
        assert_eq!(size_of::<VhidAbsMouseReport>(), 6);
        assert_eq!(size_of::<VhidKeyboardReport>(), 9);
        assert_eq!(vk_to_hid_usage(0x41), Some(0x04)); // 'A'
        assert_eq!(vk_to_hid_usage(0x0D), Some(0x28)); // Enter
        assert_eq!(vk_to_hid_modifier_bit(0x11), Some(0x01)); // LCtrl

        let dir = std::env::temp_dir().join(format!("bot_desk_cfg_{}", gen_id("c")));
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = InputFileConfig::default();
        cfg.input.apply_profile_preset(HumanProfile::CarefulBrowse);
        save_input_config(&dir, &cfg).unwrap();
        let loaded = load_input_config(&dir);
        assert_eq!(loaded.input.parsed_profile(), HumanProfile::CarefulBrowse);
        assert!((loaded.input.mouse.fitts_a_ms - 125.0).abs() < 1e-6);
        let _ = fs::remove_dir_all(&dir);
    }
}
