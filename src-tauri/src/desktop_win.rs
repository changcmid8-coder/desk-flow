use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetWindowLongPtrW, SendMessageTimeoutW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, GWL_EXSTYLE,
    GWLP_HWNDPARENT, HWND_BOTTOM, SMTO_NORMAL, SPI_GETDESKWALLPAPER, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub is_primary: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: i32,
    pub work_height: i32,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _lprect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam as *mut Vec<MonitorInfo>);
    let mut info: MONITORINFOEXW = std::mem::zeroed();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _ as *mut _) != 0 {
        let rc = info.monitorInfo.rcMonitor;
        let work = info.monitorInfo.rcWork;
        let is_primary = (info.monitorInfo.dwFlags & 1) != 0;
        let len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let dev_name = OsString::from_wide(&info.szDevice[..len])
            .to_string_lossy()
            .to_string();
        let idx = list.len();
        list.push(MonitorInfo {
            index: idx,
            name: if is_primary {
                format!("主显示器 ({})", dev_name.trim_start_matches("\\\\.\\"))
            } else {
                format!("副屏 {} ({})", idx + 1, dev_name.trim_start_matches("\\\\.\\"))
            },
            is_primary,
            x: rc.left,
            y: rc.top,
            width: rc.right - rc.left,
            height: rc.bottom - rc.top,
            work_x: work.left,
            work_y: work.top,
            work_width: work.right - work.left,
            work_height: work.bottom - work.top,
        });
    }
    1
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    let mut list: Vec<MonitorInfo> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(monitor_enum_proc),
            &mut list as *mut Vec<MonitorInfo> as LPARAM,
        );
    }
    // Sort so primary monitor is always index 0
    list.sort_by(|a, b| b.is_primary.cmp(&a.is_primary).then(a.x.cmp(&b.x)));
    for (i, m) in list.iter_mut().enumerate() {
        m.index = i;
    }
    list
}

unsafe extern "system" fn find_defview_enum(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let target = &mut *(lparam as *mut HWND);
    let defview_cls = to_wide("SHELLDLL_DefView");
    let defview = FindWindowExW(hwnd, std::ptr::null_mut(), defview_cls.as_ptr(), std::ptr::null());
    if !defview.is_null() {
        *target = defview;
        return 0; // stop enumeration
    }
    1
}

/// Finds the SHELLDLL_DefView window hosting Windows desktop icons
fn find_shell_defview() -> HWND {
    unsafe {
        let progman_cls = to_wide("Progman");
        let progman = FindWindowW(progman_cls.as_ptr(), std::ptr::null());
        if !progman.is_null() {
            let defview_cls = to_wide("SHELLDLL_DefView");
            let defview = FindWindowExW(
                progman,
                std::ptr::null_mut(),
                defview_cls.as_ptr(),
                std::ptr::null(),
            );
            if !defview.is_null() {
                return defview;
            }
        }
        let mut found: HWND = std::ptr::null_mut();
        EnumWindows(
            Some(find_defview_enum),
            &mut found as *mut HWND as LPARAM,
        );
        found
    }
}

/// Show or hide native Windows desktop icons (SysListView32)
pub fn set_desktop_icons_visible(visible: bool) -> bool {
    unsafe {
        let defview = find_shell_defview();
        if defview.is_null() {
            return false;
        }
        let listview_cls = to_wide("SysListView32");
        let listview = FindWindowExW(
            defview,
            std::ptr::null_mut(),
            listview_cls.as_ptr(),
            std::ptr::null(),
        );
        if listview.is_null() {
            return false;
        }
        ShowWindow(listview, if visible { SW_SHOW } else { SW_HIDE });
        true
    }
}

/// Attach window to the Windows desktop layer on the chosen monitor (or all monitors if index == 999)
pub fn attach_to_desktop(hwnd_val: isize, monitor_index: usize) -> Result<String, String> {
    let monitors = list_monitors();
    if monitors.is_empty() {
        return Err("No monitors detected".to_string());
    }

    let (x, y, w, h, desc) = if monitor_index == 999 && monitors.len() > 1 {
        // Span all monitors' combined work area
        let min_x = monitors.iter().map(|m| m.work_x).min().unwrap_or(0);
        let min_y = monitors.iter().map(|m| m.work_y).min().unwrap_or(0);
        let max_r = monitors
            .iter()
            .map(|m| m.work_x + m.work_width)
            .max()
            .unwrap_or(1920);
        let max_b = monitors
            .iter()
            .map(|m| m.work_y + m.work_height)
            .max()
            .unwrap_or(1040);
        (min_x, min_y, max_r - min_x, max_b - min_y, "跨全部显示器".to_string())
    } else {
        let m = monitors
            .get(monitor_index)
            .or_else(|| monitors.first())
            .unwrap();
        (m.work_x, m.work_y, m.work_width, m.work_height, m.name.clone())
    };

    unsafe {
        let hwnd = hwnd_val as HWND;
        let progman_cls = to_wide("Progman");
        let progman = FindWindowW(progman_cls.as_ptr(), std::ptr::null());

        if !progman.is_null() {
            // Wake Progman desktop worker layer gently
            let mut _result: usize = 0;
            SendMessageTimeoutW(progman, 0x052C, 0, 0, SMTO_NORMAL, 500, &mut _result);
            // Set Progman as owner so window survives Win+D (Show Desktop) while keeping WebView2 interactive!
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman as isize);
        }

        // Hide from Alt+Tab & taskbar
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex = (ex_style | (WS_EX_TOOLWINDOW as isize)) & !(WS_EX_APPWINDOW as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);

        // Place strictly at bottom of Z-order covering the selected monitor work area
        SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    Ok(desc)
}

pub fn send_to_bottom(hwnd_val: isize) {
    unsafe {
        let hwnd = hwnd_val as HWND;
        SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Read and optionally pre-blur the current Windows desktop wallpaper image as a lightweight JPEG data URI.
/// Pre-blurring in Rust eliminates expensive per-frame CSS software blur repaints in WebView2.
pub fn get_desktop_wallpaper_data_url(blur_px: f32) -> Option<String> {
    let mut buf = [0u16; 520];
    let mut path_opt: Option<PathBuf> = None;

    unsafe {
        if SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            buf.as_mut_ptr() as *mut _,
            0,
        ) != 0
        {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = OsString::from_wide(&buf[..len]).to_string_lossy().to_string();
            let p = PathBuf::from(&s);
            if p.is_file() {
                path_opt = Some(p);
            }
        }
    }

    if path_opt.is_none() {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let cached = PathBuf::from(appdata)
                .join("Microsoft\\Windows\\Themes\\TranscodedWallpaper");
            if cached.is_file() {
                path_opt = Some(cached);
            }
        }
    }

    let path = path_opt?;
    let bytes = std::fs::read(&path).ok()?;
    if bytes.is_empty() {
        return None;
    }

    if let Ok(img) = image::load_from_memory(&bytes) {
        let resized = if img.width() > 1440 || img.height() > 900 {
            img.thumbnail(1440, 900)
        } else {
            img
        };
        let mut rgb = resized.to_rgb8();
        if blur_px > 0.2 {
            rgb = image::imageops::fast_blur(&rgb, blur_px.min(18.0));
        }
        let mut out = Vec::new();
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 80);
        if encoder.encode_image(&rgb).is_ok() {
            return Some(format!("data:image/jpeg;base64,{}", STANDARD.encode(out)));
        }
    }

    let mime = if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    };

    Some(format!("data:{};base64,{}", mime, STANDARD.encode(bytes)))
}
