mod db;
mod desktop_win;
mod folders;
mod scanner;
mod sysmon;

use db::{AppDb, FolderPortal, ItemStat, UserSettings};
use desktop_win::MonitorInfo;
use folders::{FsEntry, SubfolderHit};
use scanner::AppEntry;
use sysmon::{SysMonState, SystemMetrics};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, RunEvent, State, WindowEvent};

struct AppState {
    db: AppDb,
    sysmon: SysMonState,
    icons_hidden: Arc<AtomicBool>,
}

#[tauri::command]
fn get_system_metrics(state: State<'_, AppState>) -> SystemMetrics {
    state.sysmon.snapshot()
}

#[tauri::command]
fn get_monitors() -> Vec<MonitorInfo> {
    desktop_win::list_monitors()
}

#[tauri::command]
fn get_desktop_wallpaper(blur_px: Option<f32>) -> Option<String> {
    desktop_win::get_desktop_wallpaper_data_url(blur_px.unwrap_or(4.0))
}

#[tauri::command]
fn attach_monitor(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    monitor_index: usize,
) -> Result<String, String> {
    let mut settings = state.db.load_settings();
    settings.monitor_index = monitor_index;
    let _ = state.db.save_settings(&settings);

    if let Some(win) = app.get_webview_window("main") {
        if let Ok(hwnd) = win.hwnd() {
            return desktop_win::attach_to_desktop(hwnd.0 as isize, monitor_index);
        }
    }
    Err("Main window unavailable".to_string())
}

#[tauri::command]
fn set_native_desktop_icons(
    state: State<'_, AppState>,
    visible: bool,
) -> Result<bool, String> {
    let ok = desktop_win::set_desktop_icons_visible(visible);
    state.icons_hidden.store(!visible, Ordering::SeqCst);
    let mut settings = state.db.load_settings();
    settings.hide_desktop_icons = !visible;
    let _ = state.db.save_settings(&settings);
    Ok(ok)
}

#[tauri::command]
fn scan_apps(state: State<'_, AppState>) -> Vec<AppEntry> {
    scanner::scan_all_apps(&state.db)
}

#[tauri::command]
fn launch_app_entry(
    state: State<'_, AppState>,
    id: String,
    target: String,
    launch_kind: String,
    as_admin: bool,
) -> Result<ItemStat, String> {
    scanner::launch_app(&target, &launch_kind, as_admin)?;
    state.db.record_click(&id, "app")
}

#[tauri::command]
fn toggle_pin_item(
    state: State<'_, AppState>,
    id: String,
    kind: String,
) -> Result<bool, String> {
    state.db.toggle_pin(&id, &kind)
}

#[tauri::command]
fn hide_app_entry(
    state: State<'_, AppState>,
    id: String,
    hidden: bool,
) -> Result<(), String> {
    state.db.set_hidden(&id, "app", hidden)
}

#[tauri::command]
fn add_custom_app(
    state: State<'_, AppState>,
    name: String,
    target: String,
) -> Result<(), String> {
    state.db.add_custom_app(&name, &target)
}

#[tauri::command]
fn reveal_item(path: String) -> Result<(), String> {
    scanner::reveal_in_explorer(&path)
}

#[tauri::command]
fn get_portals(state: State<'_, AppState>) -> Vec<FolderPortal> {
    state.db.list_portals()
}

#[tauri::command]
fn add_portal(
    state: State<'_, AppState>,
    path: String,
    label: String,
) -> Result<FolderPortal, String> {
    state.db.add_portal(&path, &label)
}

#[tauri::command]
fn remove_portal(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.remove_portal(&id)
}

#[tauri::command]
fn list_dir(path: String, max_items: Option<usize>) -> Result<Vec<FsEntry>, String> {
    folders::list_directory(&path, max_items.unwrap_or(40))
}

#[tauri::command]
fn open_folder(state: State<'_, AppState>, path: String, is_dir: bool) -> Result<(), String> {
    folders::open_folder_or_file(&path)?;
    if is_dir {
        let _ = state.db.record_click(&path, "folder");
    }
    Ok(())
}

#[tauri::command]
fn open_terminal(state: State<'_, AppState>, path: String) -> Result<(), String> {
    folders::open_in_terminal(&path)?;
    let _ = state.db.record_click(&path, "folder");
    Ok(())
}

#[tauri::command]
fn open_vscode(state: State<'_, AppState>, path: String) -> Result<(), String> {
    folders::open_in_vscode(&path)?;
    let _ = state.db.record_click(&path, "folder");
    Ok(())
}

#[tauri::command]
fn search_dirs(state: State<'_, AppState>, query: String) -> Vec<SubfolderHit> {
    let portals = state.db.list_portals();
    let roots: Vec<(String, String)> = portals
        .into_iter()
        .map(|p| (p.path, p.label))
        .collect();
    folders::search_subfolders(&roots, &query, 18)
}

#[tauri::command]
fn get_top_folders(state: State<'_, AppState>) -> Vec<ItemStat> {
    state.db.top_folders(10)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> UserSettings {
    state.db.load_settings()
}

#[tauri::command]
fn update_settings(
    state: State<'_, AppState>,
    settings: UserSettings,
) -> Result<(), String> {
    state.db.save_settings(&settings)
}

pub fn run() {
    let db = AppDb::open().expect("Failed to open DeskFlow SQLite DB");
    let initial_settings = db.load_settings();
    let icons_hidden = Arc::new(AtomicBool::new(initial_settings.hide_desktop_icons));
    let icons_hidden_for_tray = icons_hidden.clone();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState {
            db,
            sysmon: SysMonState::new(),
            icons_hidden: icons_hidden.clone(),
        })
        .invoke_handler(tauri::generate_handler![
            get_monitors,
            get_desktop_wallpaper,
            get_system_metrics,
            attach_monitor,
            set_native_desktop_icons,
            scan_apps,
            launch_app_entry,
            toggle_pin_item,
            hide_app_entry,
            add_custom_app,
            reveal_item,
            get_portals,
            add_portal,
            remove_portal,
            list_dir,
            open_folder,
            open_terminal,
            open_vscode,
            search_dirs,
            get_top_folders,
            get_settings,
            update_settings,
        ])
        .setup(move |app| {
            // Attach main window to desktop bottom layer on saved monitor
            if let Some(win) = app.get_webview_window("main") {
                if let Ok(hwnd) = win.hwnd() {
                    let _ = desktop_win::attach_to_desktop(
                        hwnd.0 as isize,
                        initial_settings.monitor_index,
                    );
                }
            }

            if initial_settings.hide_desktop_icons {
                desktop_win::set_desktop_icons_visible(false);
            }

            // Build System Tray Menu
            let reattach = MenuItem::with_id(app, "reattach", "重新贴合桌面底层", true, None::<&str>)?;
            let toggle_icons = MenuItem::with_id(
                app,
                "toggle_icons",
                "显示 / 隐藏原生桌面图标",
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(
                app,
                "quit",
                "退出 DeskFlow（恢复原桌面图标）",
                true,
                None::<&str>,
            )?;
            let menu = Menu::with_items(app, &[&reattach, &toggle_icons, &quit])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("DeskFlow · 桌面智能启动台")
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "reattach" => {
                        let st = app.state::<AppState>();
                        let s = st.db.load_settings();
                        if let Some(w) = app.get_webview_window("main") {
                            if let Ok(hwnd) = w.hwnd() {
                                let _ = desktop_win::attach_to_desktop(
                                    hwnd.0 as isize,
                                    s.monitor_index,
                                );
                            }
                        }
                    }
                    "toggle_icons" => {
                        let currently_hidden = icons_hidden_for_tray.load(Ordering::SeqCst);
                        desktop_win::set_desktop_icons_visible(currently_hidden);
                        icons_hidden_for_tray.store(!currently_hidden, Ordering::SeqCst);
                    }
                    "quit" => {
                        desktop_win::set_desktop_icons_visible(true);
                        app.exit(0);
                    }
                    _ => {}
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(false) = event {
                if let Ok(hwnd) = window.hwnd() {
                    desktop_win::send_to_bottom(hwnd.0 as isize);
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building DeskFlow");

    app.run(|_app_handle, event| {
        if let RunEvent::Exit = event {
            // Always restore native desktop icons on exit
            desktop_win::set_desktop_icons_visible(true);
        }
    });
}
