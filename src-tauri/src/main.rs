#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activity;
mod engine;
mod router;
mod rpc;
mod speech;
mod store;
mod voice;
use anyhow::{Context, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle as App, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
static MENU_REQUESTED: AtomicBool = AtomicBool::new(false);
static EXPANDING: AtomicBool = AtomicBool::new(false);
const EXIT_FOR_UPDATE: &str = "--exit-for-update=";
const VOICE_PREVIEW: &str = "--voice-preview";
const ORB_SIZE: f64 = 86.;
fn dock(a: &App, reset: bool) -> Result<()> {
    if speech::orb_home(a).is_some() {
        return Ok(());
    }
    let orb = a.get_webview_window("main").context("小球不可用")?;
    let screen = orb.primary_monitor()?.context("没有可用屏幕")?;
    let area = screen.work_area();
    let scale = screen.scale_factor();
    let side = (ORB_SIZE * scale).round() as u32;
    orb.set_size(PhysicalSize::new(side, side))?;
    let size = orb.outer_size()?;
    let saved = store::home().join("position.json");
    let mut pos = (
        area.position.x + area.size.width as i32 - size.width as i32 - 12,
        area.position.y + area.size.height as i32 - size.height as i32 - 12,
    );
    if !reset {
        if let Some((x, y)) = std::fs::read(&saved)
            .ok()
            .and_then(|b| serde_json::from_slice::<(i32, i32)>(&b).ok())
        {
            for m in orb.available_monitors()? {
                let r = m.work_area();
                if x >= r.position.x - 8
                    && y >= r.position.y - 8
                    && x + size.width as i32 <= r.position.x + r.size.width as i32 + 8
                    && y + size.height as i32 <= r.position.y + r.size.height as i32 + 8
                {
                    pos = (x, y);
                    break;
                }
            }
        }
    }
    orb.set_position(PhysicalPosition::new(pos.0, pos.1))?;
    orb.show()?;
    Ok(())
}
fn expand(a: &App) -> Result<()> {
    let orb = a.get_webview_window("main").context("小球不可用")?;
    let panel = if let Some(w) = a.get_webview_window("panel") {
        w
    } else {
        WebviewWindowBuilder::new(a, "panel", WebviewUrl::App("index.html".into()))
            .title("Luna · 对话")
            .transparent(true)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .shadow(false)
            .visible(false)
            .inner_size(416., 578.)
            .resizable(false)
            .build()?
    };
    let m = orb
        .current_monitor()?
        .or(orb.primary_monitor()?)
        .context("没有可用屏幕")?;
    let r = m.work_area();
    let d = m.scale_factor();
    let home = speech::orb_home(a);
    let (p, size) = home.unwrap_or((orb.outer_position()?, orb.outer_size()?));
    let w = ((424. * d) as u32).min(r.size.width);
    // Keep the Windows IME toolbar clear of the composer at the lower screen edge.
    let margin = ((92. * d) as u32).min(r.size.height.saturating_sub((475. * d) as u32));
    // Reserve room for the transparent top inset in main.conversation.
    // Keep the composer at the same distance from the bottom on short screens.
    let h = ((628. * d) as u32).min(r.size.height - margin);
    let x = (p.x + size.width as i32 - w as i32)
        .clamp(r.position.x, r.position.x + (r.size.width - w) as i32);
    let y = (p.y + size.height as i32 - h as i32).clamp(
        r.position.y,
        r.position.y + (r.size.height - h - margin) as i32,
    );
    panel.set_position(PhysicalPosition::new(x, y))?;
    panel.set_size(PhysicalSize::new(w, h))?;
    panel.show()?;
    panel.set_focus()?;
    if home.is_none() {
        orb.hide()?;
        let _ = orb.emit("panel-close", ());
    }
    let _ = panel.emit("panel-open", ());
    Ok(())
}
fn collapse(a: &App) -> Result<()> {
    if let Some(w) = a.get_webview_window("panel") {
        w.hide()?;
        let _ = w.emit("panel-close", ());
    }
    if speech::orb_home(a).is_some() {
        return Ok(());
    }
    if let Some(w) = a.get_webview_window("main") {
        w.show()?;
        let _ = w.emit("panel-open", ());
    }
    Ok(())
}
fn toggle(a: &App) {
    let a = a.clone();
    if EXPANDING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let _ = if a
            .get_webview_window("panel")
            .is_some_and(|p| p.is_visible().unwrap_or(false))
        {
            collapse(&a)
        } else {
            expand(&a)
        };
        EXPANDING.store(false, Ordering::SeqCst);
    });
}
// Empty areas of the chat should not block mouse input to the user's desktop.
// WebView coordinates are CSS pixels. GDI regions must be in physical pixels.
#[tauri::command]
fn chat_region(
    window: tauri::WebviewWindow,
    rects: Vec<[f64; 4]>,
    scale: f64,
) -> Result<(), String> {
    use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    if window.label() != "panel" || rects.len() > 128 {
        return Ok(());
    }
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let scale = scale.clamp(0.25, 8.0);
    // SetWindowRgn owns the region only when the call succeeds.
    unsafe {
        // Tao hides the title bar via WM_NCCALCSIZE, but the native style still
        // contains WS_CAPTION. A region change can make Windows paint that frame.
        // Strip these bits only on our transparent, nonresizable chat window.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let clean = (style & !WS_OVERLAPPEDWINDOW) | WS_POPUP;
        let clean_ex = ex & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME);
        if style != clean || ex != clean_ex {
            SetWindowLongPtrW(hwnd, GWL_STYLE, clean as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, clean_ex as isize);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
        }
        if rects.is_empty() {
            SetWindowRgn(hwnd, std::ptr::null_mut(), 1);
            return Ok(());
        }
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_null() {
            return Err("无法创建窗口区域".into());
        }
        for rect in rects {
            let [l, t, r, b] = rect.map(|val| (val * scale).round() as i32);
            let area = CreateRectRgn(l, t, r, b);
            if !area.is_null() {
                CombineRgn(region, region, area, RGN_OR);
                DeleteObject(area);
            }
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
            return Err("窗口区域未更新".into());
        }
    }
    Ok(())
}
#[tauri::command]
fn take_menu() -> bool {
    MENU_REQUESTED.swap(false, Ordering::SeqCst)
}
fn manage_panel(a: &App) {
    MENU_REQUESTED.store(true, Ordering::SeqCst);
    let a = a.clone();
    tauri::async_runtime::spawn(async move {
        let _ = expand(&a);
    });
}
#[tauri::command]
async fn window_action(
    app: App,
    window: tauri::WebviewWindow,
    action: String,
) -> Result<(), String> {
    let run = || -> Result<()> {
        match action.as_str() {
            "toggle" => toggle(&app),
            "hide" => collapse(&app)?,
            "menu" => manage_panel(&app),
            "drag" => window.start_dragging()?,
            "quit" => app.exit(0),
            "dock" => {
                collapse(&app)?;
                dock(&app, true)?
            }
            _ => {}
        }
        Ok(())
    };
    run().map_err(|e| e.to_string())
}
fn main() {
    let _ = std::fs::create_dir_all(store::home());
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(pid) = args.iter().find_map(|s| s.strip_prefix(EXIT_FOR_UPDATE)) {
                if pid.parse::<u32>().ok() == Some(std::process::id()) {
                    tauri::async_runtime::spawn(engine::exit_for_update(app.clone()));
                }
                return;
            }
            if args.iter().any(|arg| arg == VOICE_PREVIEW) {
                let _ = speech::speech_action(app.clone(), "preview");
                return;
            }
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = expand(&a);
            });
        }))
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, e| {
                    if e.state == ShortcutState::Pressed {
                        if shortcut.key == tauri_plugin_global_shortcut::Code::KeyM {
                            let _ = speech::speech_action(app.clone(), "stop");
                        } else {
                            toggle(app)
                        }
                    }
                })
                .build(),
        )
        .manage(engine::Shared::default())
        .manage(speech::Service::default())
        .invoke_handler(tauri::generate_handler![
            engine::api,
            speech::speech_status,
            speech::speech_action,
            speech::speech_project,
            speech::speech_stage,
            window_action,
            chat_region,
            take_menu
        ])
        .setup(|app| {
            // The updater's target may have closed before the signal arrived.
            if std::env::args_os()
                .skip(1)
                .any(|s| s.to_string_lossy().starts_with(EXIT_FOR_UPDATE))
            {
                app.handle().exit(0);
                return Ok(());
            }
            let open = MenuItem::with_id(
                app,
                "toggle",
                "展开 / 收起    Ctrl+Shift+Space",
                true,
                None::<&str>,
            )?;
            let manage = MenuItem::with_id(app, "manage", "对话、任务与设置", true, None::<&str>)?;
            speech::start(app.handle().clone());
            let mic = CheckMenuItem::with_id(
                app,
                "mic",
                "本地语音唤醒",
                true,
                speech::enabled(app.handle()),
                None::<&str>,
            )?;
            app.manage(mic.clone());
            let demo = MenuItem::with_id(app, "demo", "预览语音对话", true, None::<&str>)?;
            let end =
                MenuItem::with_id(app, "end", "结束语音    Ctrl+Shift+M", true, None::<&str>)?;
            let reset = MenuItem::with_id(app, "dock", "回到屏幕右下角", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出 Luna", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &manage, &mic, &demo, &end, &reset, &quit])?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Luna 桌面助理")
                .menu(&menu)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "toggle" => toggle(app),
                    "manage" => manage_panel(app),
                    "mic" => {
                        let action = if speech::enabled(app) {
                            "disable"
                        } else {
                            "enable"
                        };
                        let _ = speech::speech_action(app.clone(), action);
                    }
                    "demo" => {
                        let _ = speech::speech_action(app.clone(), "preview");
                    }
                    "end" => {
                        let _ = speech::speech_action(app.clone(), "stop");
                    }
                    "dock" => {
                        let _ = collapse(app);
                        let _ = dock(app, true);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            let _ = app.global_shortcut().register("Ctrl+Shift+Space");
            dock(app.handle(), false)?;
            if std::env::args_os().any(|arg| arg == VOICE_PREVIEW) {
                let _ = speech::speech_action(app.handle().clone(), "preview");
            }
            let a = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let _ = engine::init(a).await;
            });
            Ok(())
        })
        .on_window_event(|w, ev| match ev {
            tauri::WindowEvent::CloseRequested { api, .. }
                if w.label() == "main" || w.label() == "panel" =>
            {
                api.prevent_close();
                let _ = collapse(w.app_handle());
            }
            tauri::WindowEvent::Moved(p)
                if w.label() == "main" && speech::orb_home(w.app_handle()).is_none() =>
            {
                let _ = std::fs::write(
                    store::home().join("position.json"),
                    format!("[{},{}]", p.x, p.y),
                );
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("无法启动 Luna");
}
