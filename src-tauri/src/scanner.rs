use crate::db::{compute_frecency, AppDb};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::{ImageBuffer, Rgba};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use walkdir::WalkDir;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::Shell::{ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub target: String,
    /// "system" | "shortcut" | "uwp" | "custom"
    pub launch_kind: String,
    pub category: String,
    pub icon: Option<String>,
    pub clicks: i64,
    pub last_used: i64,
    pub pinned: bool,
    pub hidden: bool,
    pub score: f64,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Convert a Win32 HICON into a base64 PNG data URI
unsafe fn hicon_to_data_url(hicon: HICON) -> Option<String> {
    if hicon.is_null() {
        return None;
    }
    let mut icon_info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut icon_info) == 0 {
        return None;
    }

    let hbm_color = icon_info.hbmColor;
    let hbm_mask = icon_info.hbmMask;
    let target_bm = if !hbm_color.is_null() { hbm_color } else { hbm_mask };

    let mut bm: BITMAP = std::mem::zeroed();
    let got_obj = GetObjectW(
        target_bm as _,
        std::mem::size_of::<BITMAP>() as i32,
        &mut bm as *mut _ as *mut _,
    );
    if got_obj == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
        if !hbm_color.is_null() {
            DeleteObject(hbm_color as _);
        }
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask as _);
        }
        return None;
    }

    let w = bm.bmWidth as u32;
    let h = bm.bmHeight as u32;
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w as i32;
    bmi.bmiHeader.biHeight = -(h as i32); // top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let hdc = CreateCompatibleDC(std::ptr::null_mut());
    let lines = GetDIBits(
        hdc,
        target_bm,
        0,
        h,
        pixels.as_mut_ptr() as *mut _,
        &mut bmi,
        DIB_RGB_COLORS,
    );
    DeleteDC(hdc);
    if !hbm_color.is_null() {
        DeleteObject(hbm_color as _);
    }
    if !hbm_mask.is_null() {
        DeleteObject(hbm_mask as _);
    }

    if lines == 0 {
        return None;
    }

    // BGRA -> RGBA, handle fully-zero alpha fallback
    let mut any_alpha = false;
    for chunk in pixels.chunks_exact_mut(4) {
        chunk.swap(0, 2);
        if chunk[3] != 0 {
            any_alpha = true;
        }
    }
    if !any_alpha {
        for chunk in pixels.chunks_exact_mut(4) {
            if chunk[0] != 0 || chunk[1] != 0 || chunk[2] != 0 {
                chunk[3] = 255;
            }
        }
    }

    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w, h, pixels)?;
    let mut png_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut png_bytes);
    if img.write_to(&mut cursor, image::ImageFormat::Png).is_err() {
        return None;
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png_bytes)))
}

pub fn extract_file_icon(path: &str) -> Option<String> {
    unsafe {
        let wide = to_wide(path);
        let mut shfi: SHFILEINFOW = std::mem::zeroed();
        let res = SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if res == 0 || shfi.hIcon.is_null() {
            return None;
        }
        let data = hicon_to_data_url(shfi.hIcon);
        DestroyIcon(shfi.hIcon);
        data
    }
}

pub fn extract_dll_icon(dll_path: &str, index: i32) -> Option<String> {
    unsafe {
        let wide = to_wide(dll_path);
        let mut large: HICON = std::ptr::null_mut();
        let count = ExtractIconExW(wide.as_ptr(), index, &mut large, std::ptr::null_mut(), 1);
        if count == 0 || large.is_null() {
            return None;
        }
        let data = hicon_to_data_url(large);
        DestroyIcon(large);
        data
    }
}

fn is_noise_shortcut(name: &str) -> bool {
    let lower = name.to_lowercase();
    const NOISE: &[&str] = &[
        "uninstall",
        "卸载",
        "readme",
        "help",
        "documentation",
        "website",
        "license",
        "manual",
        "release notes",
        "帮助",
        "说明",
        "官网",
    ];
    NOISE.iter().any(|k| lower.contains(k))
}

fn infer_category(name: &str, path_hint: &str) -> String {
    let s = format!("{} {}", name.to_lowercase(), path_hint.to_lowercase());
    if s.contains("code")
        || s.contains("studio")
        || s.contains("git")
        || s.contains("python")
        || s.contains("node")
        || s.contains("terminal")
        || s.contains("powershell")
        || s.contains("cmd")
        || s.contains("docker")
        || s.contains("idea")
        || s.contains("jetbrains")
        || s.contains("cursor")
    {
        return "开发".to_string();
    }
    if s.contains("steam")
        || s.contains("epic")
        || s.contains("xbox")
        || s.contains("game")
        || s.contains("游戏")
        || s.contains("鸣潮")
        || s.contains("原神")
        || s.contains("wegame")
        || s.contains("battle.net")
        || s.contains("riot")
    {
        return "游戏".to_string();
    }
    if s.contains("wechat")
        || s.contains("微信")
        || s.contains("qq")
        || s.contains("discord")
        || s.contains("telegram")
        || s.contains("feishu")
        || s.contains("飞书")
        || s.contains("dingtalk")
        || s.contains("钉钉")
        || s.contains("chrome")
        || s.contains("edge")
        || s.contains("firefox")
        || s.contains("browser")
    {
        return "常用".to_string();
    }
    "应用".to_string()
}

fn builtin_system_entries() -> Vec<(String, String, String, String, Option<String>)> {
    let sys32 = std::env::var("SystemRoot")
        .map(|r| format!("{}\\System32", r))
        .unwrap_or_else(|_| "C:\\Windows\\System32".to_string());
    let imageres = format!("{}\\imageres.dll", sys32);
    let shell32 = format!("{}\\shell32.dll", sys32);

    vec![
        (
            "sys::recycle_bin".into(),
            "回收站".into(),
            "shell:RecycleBinFolder".into(),
            "系统".into(),
            extract_dll_icon(&imageres, 49).or_else(|| extract_dll_icon(&shell32, 31)),
        ),
        (
            "sys::this_pc".into(),
            "此电脑".into(),
            "shell:MyComputerFolder".into(),
            "系统".into(),
            extract_dll_icon(&imageres, 104).or_else(|| extract_dll_icon(&shell32, 15)),
        ),
        (
            "sys::settings".into(),
            "Windows 设置".into(),
            "ms-settings:".into(),
            "系统".into(),
            extract_dll_icon(&imageres, 109).or_else(|| extract_dll_icon(&shell32, 21)),
        ),
        (
            "sys::control_panel".into(),
            "控制面板".into(),
            "control.exe".into(),
            "系统".into(),
            extract_dll_icon(&shell32, 21),
        ),
        (
            "sys::taskmgr".into(),
            "任务管理器".into(),
            format!("{}\\taskmgr.exe", sys32),
            "系统".into(),
            extract_file_icon(&format!("{}\\taskmgr.exe", sys32)),
        ),
        (
            "sys::powershell".into(),
            "PowerShell 终端".into(),
            "powershell.exe".into(),
            "开发".into(),
            extract_file_icon(&format!("{}\\WindowsPowerShell\\v1.0\\powershell.exe", sys32)),
        ),
        (
            "sys::notepad".into(),
            "记事本".into(),
            format!("{}\\notepad.exe", sys32),
            "系统".into(),
            extract_file_icon(&format!("{}\\notepad.exe", sys32)),
        ),
        (
            "sys::calc".into(),
            "计算器".into(),
            "calc.exe".into(),
            "系统".into(),
            extract_file_icon(&format!("{}\\calc.exe", sys32)),
        ),
    ]
}

#[derive(Deserialize)]
struct StartAppRow {
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "AppID")]
    app_id: Option<String>,
}

fn scan_uwp_start_apps() -> Vec<(String, String)> {
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-StartApps | Select-Object Name, AppID | ConvertTo-Json -Compress",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let rows: Vec<StartAppRow> = if trimmed.starts_with('[') {
        serde_json::from_str(trimmed).unwrap_or_default()
    } else if let Ok(single) = serde_json::from_str::<StartAppRow>(trimmed) {
        vec![single]
    } else {
        Vec::new()
    };

    rows.into_iter()
        .filter_map(|r| {
            let name = r.name?.trim().to_string();
            let app_id = r.app_id?.trim().to_string();
            if name.is_empty() || app_id.is_empty() || is_noise_shortcut(&name) {
                return None;
            }
            // Only keep genuine UWP/Store/AUMID entries (those containing '!' or Microsoft Store style)
            if app_id.contains('!') {
                Some((name, app_id))
            } else {
                None
            }
        })
        .collect()
}

pub fn scan_all_apps(db: &AppDb) -> Vec<AppEntry> {
    let stats = db.all_stats();
    let mut entries: Vec<AppEntry> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();

    // 1. Built-in Windows System Entries (Recycle Bin, This PC, Settings, Control Panel, etc.)
    for (id, name, target, category, icon) in builtin_system_entries() {
        seen_names.insert(name.to_lowercase());
        let st = stats.get(&id);
        let clicks = st.map(|s| s.clicks).unwrap_or(0);
        let last_used = st.map(|s| s.last_used).unwrap_or(0);
        let pinned = st.map(|s| s.pinned).unwrap_or(false);
        let hidden = st.map(|s| s.hidden).unwrap_or(false);
        entries.push(AppEntry {
            id,
            name,
            target,
            launch_kind: "system".into(),
            category,
            icon,
            clicks,
            last_used,
            pinned,
            hidden,
            score: compute_frecency(clicks, last_used, pinned) + 2.0,
        });
    }

    // 2. Custom user-added apps
    for (id, name, target) in db.list_custom_apps() {
        seen_names.insert(name.to_lowercase());
        let st = stats.get(&id);
        let clicks = st.map(|s| s.clicks).unwrap_or(0);
        let last_used = st.map(|s| s.last_used).unwrap_or(0);
        let pinned = st.map(|s| s.pinned).unwrap_or(false);
        let hidden = st.map(|s| s.hidden).unwrap_or(false);
        let icon = extract_file_icon(&target);
        entries.push(AppEntry {
            id,
            name,
            target,
            launch_kind: "custom".into(),
            category: "自定义".into(),
            icon,
            clicks,
            last_used,
            pinned,
            hidden,
            score: compute_frecency(clicks, last_used, pinned) + 1.0,
        });
    }

    // 3. Scan Start Menu (All Users + Current User) & Desktop (Current + Public)
    let mut scan_roots: Vec<PathBuf> = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        scan_roots.push(PathBuf::from(pd).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        scan_roots.push(PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Ok(up) = std::env::var("USERPROFILE") {
        scan_roots.push(PathBuf::from(up).join("Desktop"));
    }
    scan_roots.push(PathBuf::from("C:\\Users\\Public\\Desktop"));

    for root in scan_roots {
        if !root.exists() {
            continue;
        }
        for entry in WalkDir::new(&root).max_depth(4).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext != "lnk" && ext != "url" && ext != "exe" {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = stem.trim().to_string();
            if name.is_empty() || is_noise_shortcut(&name) {
                continue;
            }
            let key_name = name.to_lowercase();
            if seen_names.contains(&key_name) {
                continue;
            }
            seen_names.insert(key_name);

            let path_str = path.to_string_lossy().to_string();
            let id = format!("lnk::{}", path_str.to_lowercase());
            let st = stats.get(&id);
            let clicks = st.map(|s| s.clicks).unwrap_or(0);
            let last_used = st.map(|s| s.last_used).unwrap_or(0);
            let pinned = st.map(|s| s.pinned).unwrap_or(false);
            let hidden = st.map(|s| s.hidden).unwrap_or(false);
            let icon = extract_file_icon(&path_str);
            let category = infer_category(&name, &path_str);

            entries.push(AppEntry {
                id,
                name,
                target: path_str,
                launch_kind: "shortcut".into(),
                category,
                icon,
                clicks,
                last_used,
                pinned,
                hidden,
                score: compute_frecency(clicks, last_used, pinned),
            });
        }
    }

    // 4. UWP / Microsoft Store apps (Photos, Store, Xbox, Terminal, Snipping Tool, etc.)
    let sys_icon_fallback = extract_dll_icon("C:\\Windows\\System32\\imageres.dll", 11);
    let mut uwp_dedup: HashMap<String, String> = HashMap::new();
    for (name, app_id) in scan_uwp_start_apps() {
        let lower = name.to_lowercase();
        if seen_names.contains(&lower) || uwp_dedup.contains_key(&lower) {
            continue;
        }
        uwp_dedup.insert(lower, app_id.clone());
        let id = format!("uwp::{}", app_id.to_lowercase());
        let st = stats.get(&id);
        let clicks = st.map(|s| s.clicks).unwrap_or(0);
        let last_used = st.map(|s| s.last_used).unwrap_or(0);
        let pinned = st.map(|s| s.pinned).unwrap_or(false);
        let hidden = st.map(|s| s.hidden).unwrap_or(false);
        let category = infer_category(&name, &app_id);

        entries.push(AppEntry {
            id,
            name,
            target: app_id,
            launch_kind: "uwp".into(),
            category,
            icon: sys_icon_fallback.clone(),
            clicks,
            last_used,
            pinned,
            hidden,
            score: compute_frecency(clicks, last_used, pinned) - 0.5,
        });
    }

    // Sort by Frecency score DESC, then alphabetical
    entries.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    entries
}

pub fn launch_app(target: &str, launch_kind: &str, as_admin: bool) -> Result<(), String> {
    if launch_kind == "uwp" {
        Command::new("explorer.exe")
            .arg(format!("shell:AppsFolder\\{}", target))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    if target.starts_with("shell:") || target.starts_with("ms-settings:") {
        Command::new("explorer.exe")
            .arg(target)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    if as_admin {
        let escaped = target.replace('\'', "''");
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                &format!("Start-Process -FilePath '{}' -Verb RunAs", escaped),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    // Standard Windows Shell launch via cmd /C start "" "<target>"
    Command::new("cmd.exe")
        .args(["/C", "start", "", target])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if p.exists() {
        Command::new("explorer.exe")
            .arg(format!("/select,{}", path))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
