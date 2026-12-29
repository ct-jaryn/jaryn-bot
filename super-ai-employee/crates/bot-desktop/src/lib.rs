pub mod driver;
pub mod mock;
pub(crate) mod proc_exec;
pub mod som;
#[cfg(target_os = "windows")]
pub mod win32;

pub use driver::{
    default_driver, elements_to_som_boxes, map_key_to_vk, normalize_virtual_desktop_coord,
    parse_uia_elements_json, parse_winget_table_output, validate_package_id, DesktopDriver,
};
pub use som::{RgbImage, SomBox};

#[cfg(test)]
mod tests {
    use super::*;
    use bot_core::{gen_id, Rect};
    use std::fs;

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

        // 验证大体积中文输出无管道死锁、无 UTF-8 截断 panic
        let drv = mock::MockDesktopDriver::new(&dir);
        #[cfg(target_os = "windows")]
        let flood_cmd = {
            fs::create_dir_all(&dir).unwrap();
            let ps1 = dir.join("flood.ps1");
            fs::write(
                &ps1,
                "\u{FEFF}[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)\r\n\
                 [Console]::Out.Write(([string]::new([char]0x4E2D, 12000)))\r\n",
            )
            .unwrap();
            format!("powershell -NoProfile -ExecutionPolicy Bypass -File \"{}\"", ps1.display())
        };
        #[cfg(not(target_os = "windows"))]
        let flood_cmd = "python3 -c \"print('中' * 12000)\"".to_string();
        let out = drv.shell_exec(&flood_cmd, None, 10).unwrap();
        assert_eq!(out.exit_code, 0);
        assert!(out.truncated);
        assert!(out.stdout.len() <= 24_000);
        assert!(out.stdout.starts_with('中'));

        let _ = fs::remove_dir_all(&dir);
    }
}
