#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod providers;
mod sources;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, STYLESTRUCT,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_NCDESTROY,
            WM_STYLECHANGING, WS_CAPTION, WS_EX_WINDOWEDGE, WS_SYSMENU,
        },
    },
};

// Tao rebuilds both style words on show/hide, even for undecorated windows.
fn frameless_style(index: i32, style: u32) -> u32 {
    match index {
        GWL_STYLE => style & !(WS_CAPTION | WS_SYSMENU),
        GWL_EXSTYLE => style & !WS_EX_WINDOWEDGE,
        _ => style,
    }
}

unsafe extern "system" fn keep_frameless(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_STYLECHANGING && lp != 0 {
        // Windows supplies a writable STYLESTRUCT for this synchronous message.
        let change = &mut *(lp as *mut STYLESTRUCT);
        change.styleNew = frameless_style(wp as i32, change.styleNew);
    } else if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(keep_frameless), id);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

fn install_frameless(hwnd: HWND) -> std::io::Result<()> {
    // Called on the owning UI thread before the first show.
    unsafe {
        if SetWindowSubclass(hwnd, Some(keep_frameless), 1, 0) == 0 {
            return Err(std::io::Error::other("Pencere çerçevesi ayarlanamadı"));
        }
        for index in [GWL_STYLE, GWL_EXSTYLE] {
            let style = GetWindowLongW(hwnd, index) as u32;
            SetWindowLongW(hwnd, index, frameless_style(index, style) as i32);
        }
        if SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        ) == 0
        {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

// Match the card radius at the actual physical window size.
fn round_glass(w: &WebviewWindow, width: u32, height: u32, scale: f64) {
    if let Ok(hwnd) = w.hwnd() {
        let diameter = (44.0 * scale).round() as i32;
        unsafe {
            let region = CreateRoundRectRgn(
                0,
                0,
                width as i32 + 1,
                height as i32 + 1,
                diameter,
                diameter,
            );
            // Windows owns the region only when SetWindowRgn succeeds.
            if !region.is_null() && SetWindowRgn(hwnd.0, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    }
}

#[derive(Default)]
struct Binding(Mutex<Option<Shortcut>>);

fn parse_shortcut(key: &str) -> Result<Shortcut, String> {
    let shortcut = key
        .parse::<Shortcut>()
        .map_err(|_| "Bu tuş desteklenmiyor.")?;
    let function_key = key
        .rsplit('+')
        .next()
        .and_then(|k| k.strip_prefix('F'))
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    if !function_key
        && !shortcut
            .mods
            .intersects(Modifiers::ALT | Modifiers::CONTROL | Modifiers::SUPER)
    {
        return Err("Ctrl, Alt veya Win ile birlikte bir tuşa bas.".into());
    }
    Ok(shortcut)
}

#[tauri::command]
async fn shortcut(app: AppHandle, key: String) -> Result<(), String> {
    let next = parse_shortcut(&key)?;
    let state = app.state::<Binding>();
    let mut old = state.0.lock().unwrap();
    if *old == Some(next) {
        return Ok(());
    }
    let manager = app.global_shortcut();
    // Keep the working shortcut if Windows rejects the new combination.
    manager
        .register(next)
        .map_err(|_| "Bu kısayol kullanımda veya desteklenmiyor. Başka bir kısayol seç.")?;
    if let Some(previous) = *old {
        if manager.unregister(previous).is_err() {
            let _ = manager.unregister(next);
            return Err("Eski kısayol kaldırılamadı.".into());
        }
    }
    *old = Some(next);
    Ok(())
}

#[test]
fn shortcuts() {
    for key in [
        "Alt+Q",
        "Ctrl+Shift+Space",
        "Alt+Shift+P",
        "Super+Digit8",
        "Ctrl+ArrowUp",
        "F9",
    ] {
        assert!(parse_shortcut(key).is_ok(), "{key}");
    }
    for key in ["Ctrl", "Shift+A", "Space", "Q", "Alt+Invalid"] {
        assert!(parse_shortcut(key).is_err(), "{key}");
    }
}

#[test]
fn outside_clicks() {
    assert!(blur_dismisses(true, false));
    assert!(!blur_dismisses(true, true));
    assert!(!blur_dismisses(false, false));
    assert!(!blur_dismisses(false, true));
}

#[tauri::command]
fn startup(app: AppHandle, enabled: Option<bool>) -> Result<bool, String> {
    let auto = app.autolaunch();
    if let Some(enable) = enabled {
        (if enable {
            auto.enable()
        } else {
            auto.disable()
        })
        .map_err(|e| e.to_string())?;
    }
    auto.is_enabled().map_err(|e| e.to_string())
}

fn monitor(w: &WebviewWindow, at_cursor: bool) -> Option<tauri::Monitor> {
    if at_cursor {
        if let Ok(pos) = w.cursor_position() {
            if let Ok(Some(m)) = w.monitor_from_point(pos.x, pos.y) {
                return Some(m);
            }
        }
    }
    w.current_monitor()
        .ok()
        .flatten()
        .or_else(|| w.primary_monitor().ok().flatten())
}
fn layout(w: &WebviewWindow, height: f64, reset: bool) {
    if let Some(m) = monitor(w, reset) {
        let area = m.work_area();
        let d = m.scale_factor();
        let width = ((652. * d) as u32).min(area.size.width);
        let h = ((height.clamp(120., 960.) * d).ceil() as u32).min(area.size.height);
        let left = area.position.x;
        let top = area.position.y;
        let mut x = left + ((area.size.width - width) / 2) as i32;
        let mut y = top + (area.size.height as f64 * 0.375 - 66. * d) as i32;
        if !reset {
            if let Ok(pos) = w.outer_position() {
                x = pos.x;
                y = pos.y;
            }
        }
        x = x.clamp(left, left + (area.size.width - width) as i32);
        y = y.clamp(top, top + (area.size.height - h) as i32);
        let _ = w.set_position(PhysicalPosition::new(x, y));
        let _ = w.set_size(PhysicalSize::new(width, h));
        if reset {
            round_glass(w, width, h, d);
        }
        let _ = w.emit("limit", (area.size.height as f64 / d).floor());
    }
}
#[tauri::command]
async fn fit(window: WebviewWindow, height: f64) {
    layout(&window, height, false)
}

// The native file picker takes focus from the window too, so it must not be
// mistaken for a click outside the app.
#[derive(Default)]
struct FileDialog(AtomicBool);

#[tauri::command]
fn file_dialog(state: tauri::State<FileDialog>, open: bool) {
    state.0.store(open, Ordering::Relaxed);
}

fn blur_dismisses(visible: bool, dialog_open: bool) -> bool {
    visible && !dialog_open
}
fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let h = w
            .inner_size()
            .map(|s| s.height as f64 / w.scale_factor().unwrap_or(1.))
            .unwrap_or(244.);
        layout(&w, h, true);
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("focus-input", ());
    }
}
#[tauri::command]
fn ready(app: AppHandle) {
    if !std::env::args().any(|s| s == "--silent") {
        open(&app)
    }
}
fn dismiss(w: &WebviewWindow) {
    let _ = w.emit("clear", ());
    let _ = w.hide();
}
#[tauri::command]
fn hide(window: WebviewWindow) {
    dismiss(&window)
}
struct TrayLabels(MenuItem<tauri::Wry>, MenuItem<tauri::Wry>);

#[tauri::command]
fn display_language() -> Option<String> {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    let len = unsafe {
        LCIDToLocaleName(
            GetUserDefaultUILanguage() as u32,
            buf.as_mut_ptr(),
            buf.len() as i32,
            0,
        )
    };
    if len <= 1 {
        return None;
    }
    String::from_utf16(&buf[..len as usize - 1]).ok()
}

#[tauri::command]
async fn tray_labels(app: AppHandle, show: String, quit: String) -> Result<(), String> {
    let items = app.state::<TrayLabels>();
    items
        .0
        .set_text(show)
        .and_then(|_| items.1.set_text(quit))
        .map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| open(app)))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--silent")
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _, evt| {
                    if evt.state() == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            if w.is_visible().unwrap_or(false) {
                                dismiss(&w)
                            } else {
                                open(app)
                            }
                        }
                    }
                })
                .build(),
        )
        .manage(Binding::default())
        .manage(FileDialog::default())
        .manage(providers::Active::default())
        .manage(providers::quick::Warm::default())
        .setup(|app| {
            if let Some(main) = app.get_webview_window("main") {
                install_frameless(main.hwnd()?.0)?;
            }
            let show = MenuItem::with_id(app, "show", "Pırıltı’yı aç", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "exit", "Çıkış", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            app.manage(TrayLabels(show, quit));
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Pırıltı")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "show" => open(app),
                    "exit" => app.exit(0),
                    _ => (),
                })
                .on_tray_icon_event(|t, e| {
                    if matches!(
                        e,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        open(t.app_handle())
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|w, event| {
            if let tauri::WindowEvent::Resized(size) = event {
                if let Some(window) = w.get_webview_window("main") {
                    round_glass(
                        &window,
                        size.width,
                        size.height,
                        w.scale_factor().unwrap_or(1.),
                    );
                }
            }
            if let tauri::WindowEvent::Focused(false) = event {
                if let Some(window) = w.get_webview_window("main") {
                    let dialog_open = w.app_handle().state::<FileDialog>().0.load(Ordering::Relaxed);
                    if blur_dismisses(w.is_visible().unwrap_or(false), dialog_open) {
                        dismiss(&window)
                    }
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(w) = w.get_webview_window("main") {
                    dismiss(&w)
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            display_language,
            tray_labels,
            ready,
            fit,
            file_dialog,
            hide,
            shortcut,
            startup,
            sources::open_source,
            providers::installed,
            providers::models,
            providers::default_model,
            providers::api::api_catalog,
            providers::api::api_base,
            providers::api::api_set_key,
            providers::api::api_remove_key,
            providers::quota::usage,
            providers::quick::prepare_codex,
            providers::ask,
            providers::cancel
        ])
        .run(tauri::generate_context!())
        .expect("Pırıltı başlatılamadı");
}
