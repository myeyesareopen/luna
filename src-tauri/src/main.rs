#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod activity;
mod codex;
mod engine;
mod foreground;
mod local_link;
mod preferences;
mod router;
mod speech;
mod store;
mod voice;
use anyhow::{Context, Result};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle as App, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
    WebviewWindowBuilder,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
static MENU_REQUESTED: Mutex<Option<&'static str>> = Mutex::new(None);
static EXPANDING: AtomicBool = AtomicBool::new(false);
const EXIT_FOR_UPDATE: &str = "--exit-for-update=";
const VOICE_PREVIEW: &str = "--voice-preview";
const ORB_SIZE: f64 = 86.;
// Leave space for the card shadows outside the visible layout, but inside
// the native window frame. Match the panel padding in style.css.
const SHADOW_SPACE: f64 = 8.;
const FRAME_INSET: f64 = 10.;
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
fn expand(a: &App, target: Option<foreground::Target>) -> Result<()> {
    let orb = a.get_webview_window("main").context("小球不可用")?;
    // The first webview can request its initial snapshot during build().
    engine::set_panel_target(a, target);
    let panel = if let Some(w) = a.get_webview_window("panel") {
        w
    } else {
        WebviewWindowBuilder::new(a, "panel", WebviewUrl::App("index.html".into()))
            .title(preferences::translate(
                &preferences::current(a).locale,
                "Luna · 对话",
            ))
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
    let extra = (SHADOW_SPACE * d).round() as u32;
    let w = ((424. * d) as u32 + 2 * extra).min(r.size.width);
    // Keep the Windows IME toolbar clear of the composer at the lower screen edge.
    let margin = ((92. * d) as u32).min(r.size.height.saturating_sub((475. * d) as u32));
    // Reserve room for the transparent top inset in main.conversation.
    // Keep the composer at the same distance from the bottom on short screens.
    let h = ((628. * d) as u32 + extra).min(r.size.height - margin);
    let x = (p.x + size.width as i32 + extra as i32 - w as i32)
        .clamp(r.position.x, r.position.x + (r.size.width - w) as i32);
    let y = (p.y + size.height as i32 + extra as i32 - h as i32).clamp(
        r.position.y,
        r.position.y + (r.size.height - h - margin.saturating_sub(extra)) as i32,
    );
    panel.set_position(PhysicalPosition::new(x, y))?;
    panel.set_size(PhysicalSize::new(w, h))?;
    // Tao's visibility flag change rewrites GWL_STYLE, restoring WS_CAPTION
    // and resetting the region before the first WebView frame. Toggle only
    // native visibility for this popup, in both directions.
    set_panel_visible(&panel, true)?;
    if home.is_none() {
        orb.hide()?;
        let _ = orb.emit("panel-close", ());
    }
    let _ = panel.emit("panel-open", ());
    Ok(())
}
fn collapse(a: &App) -> Result<()> {
    engine::set_panel_target(a, None);
    if let Some(w) = a.get_webview_window("panel") {
        set_panel_visible(&w, false)?;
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
fn toggle(a: &App, clicked: bool) {
    let a = a.clone();
    if EXPANDING.swap(true, Ordering::SeqCst) {
        return;
    }
    let target = foreground::panel_wake(clicked);
    tauri::async_runtime::spawn(async move {
        let _ = if a
            .get_webview_window("panel")
            .is_some_and(|p| p.is_visible().unwrap_or(false))
        {
            collapse(&a)
        } else {
            expand(&a, target)
        };
        EXPANDING.store(false, Ordering::SeqCst);
    });
}
fn set_panel_visible(panel: &tauri::WebviewWindow, show: bool) -> Result<()> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, SetForegroundWindow, ShowWindow, SW_HIDE, SW_SHOW,
    };
    let hwnd = panel.hwnd()?.0;
    if !show {
        unsafe { ShowWindow(hwnd, SW_HIDE) };
        return Ok(());
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        // Keep the frame hidden until the first layout is ready.
        apply_panel_region(panel, PanelRegion::Opening)?;
        unsafe { ShowWindow(hwnd, SW_SHOW) };
    }
    unsafe { SetForegroundWindow(hwnd) };
    Ok(())
}

#[derive(Clone, Copy)]
enum PanelRegion {
    Opening,
    Conversation,
    Management,
}

#[tauri::command]
fn chat_region(window: tauri::WebviewWindow, conversation: bool) -> Result<(), String> {
    if window.label() != "panel" {
        return Ok(());
    }
    let layout = if conversation {
        PanelRegion::Conversation
    } else {
        PanelRegion::Management
    };
    apply_panel_region(&window, layout).map_err(|e| e.to_string())
}

// One continuous hit region. Transparent pixels between messages must still
// receive wheel input. Only the native window frame is excluded.
fn panel_bounds(layout: PanelRegion, width: i32, height: i32, scale: f64) -> [i32; 4] {
    let inset = (FRAME_INSET * scale).ceil() as i32;
    let top = match layout {
        PanelRegion::Opening => return [0; 4],
        PanelRegion::Conversation => (40. * scale).ceil() as i32,
        PanelRegion::Management => inset,
    };
    [
        inset,
        top,
        (width - inset).max(inset),
        (height - inset).max(top),
    ]
}

fn apply_panel_region(window: &tauri::WebviewWindow, layout: PanelRegion) -> Result<()> {
    use windows_sys::Win32::{Graphics::Gdi::*, UI::WindowsAndMessaging::*};
    let hwnd = window.hwnd()?.0;
    // Measure the frame in native pixels independently of WebView zoom. A
    // stripped WS_CAPTION can still leave painted pixels along all four edges.
    let scale = window.scale_factor()?;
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
        let mut client = windows_sys::Win32::Foundation::RECT::default();
        if GetClientRect(hwnd, &mut client) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let [left, top, right, bottom] = panel_bounds(layout, client.right, client.bottom, scale);
        let region = CreateRectRgn(left, top, right, bottom);
        if region.is_null() {
            anyhow::bail!("无法创建窗口区域");
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
            anyhow::bail!("窗口区域未更新");
        }
    }
    Ok(())
}

#[cfg(test)]
mod panel_tests {
    use super::*;

    #[test]
    fn opening_is_hidden_and_chat_has_one_continuous_scrollport() {
        assert_eq!(panel_bounds(PanelRegion::Opening, 660, 954, 1.5), [0; 4]);
        assert_eq!(
            panel_bounds(PanelRegion::Conversation, 660, 954, 1.5),
            [15, 60, 645, 939]
        );
        assert_eq!(
            panel_bounds(PanelRegion::Management, 660, 954, 1.5),
            [15, 15, 645, 939]
        );
    }

    #[test]
    fn chat_preserves_gutters_and_excludes_native_frame_at_each_scale() {
        for dpi in [1.0_f64, 1.25, 1.5, 1.75, 2.0] {
            let w = (440. * dpi) as i32;
            let h = (636. * dpi) as i32;
            let [l, t, r, b] = panel_bounds(PanelRegion::Conversation, w, h, dpi);
            assert!((10. * dpi..18. * dpi).contains(&(l as f64)));
            assert_eq!(w - r, l);
            assert_eq!(h - b, l);
            assert_eq!(t as f64, 40. * dpi);
        }
    }
}
#[tauri::command]
fn take_menu() -> Option<&'static str> {
    MENU_REQUESTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
}
fn manage_panel(a: &App, page: &'static str) {
    *MENU_REQUESTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
    let a = a.clone();
    tauri::async_runtime::spawn(async move {
        let _ = expand(&a, None);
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
            "toggle" => toggle(&app, window.label() == "main"),
            "hide" => collapse(&app)?,
            "menu" => manage_panel(&app, "overview"),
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
struct TrayLabels(Vec<(MenuItem<tauri::Wry>, &'static str)>);

fn localize_tray(app: &App, lang: &str) -> Result<()> {
    for (item, key) in &app.state::<TrayLabels>().0 {
        item.set_text(preferences::translate(lang, key))?;
    }
    app.state::<CheckMenuItem<tauri::Wry>>()
        .set_text(preferences::translate(lang, "本地语音唤醒"))?;
    if let Some(tray) = app.tray_by_id("luna") {
        tray.set_tooltip(Some(preferences::translate(lang, "Luna 桌面助理")))?;
    }
    if let Some(panel) = app.get_webview_window("panel") {
        panel.set_title(preferences::translate(lang, "Luna · 对话"))?;
    }
    Ok(())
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
                let _ = expand(&a, foreground::Target::current());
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
                            toggle(app, false)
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
            let orb = app.get_webview_window("main").context("小球不可用")?;
            foreground::watch_orb(orb.hwnd()?.0)?;
            let settings = preferences::load(app.handle())?;
            tauri::async_runtime::spawn_blocking(codex::office::prepare);
            let lang = settings.locale.clone();
            app.manage(preferences::Shared::new(settings));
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
            let cleanup = MenuItem::with_id(app, "cleanup", "清理历史对话", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "退出 Luna", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[&open, &manage, &cleanup, &mic, &demo, &end, &reset, &quit],
            )?;
            app.manage(TrayLabels(vec![
                (open, "展开 / 收起    Ctrl+Shift+Space"),
                (manage, "对话、任务与设置"),
                (cleanup, "清理历史对话"),
                (demo, "预览语音对话"),
                (end, "结束语音    Ctrl+Shift+M"),
                (reset, "回到屏幕右下角"),
                (quit, "退出 Luna"),
            ]));
            TrayIconBuilder::with_id("luna")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Luna 桌面助理")
                .menu(&menu)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "toggle" => toggle(app, false),
                    "manage" => manage_panel(app, "overview"),
                    "cleanup" => manage_panel(app, "cleanup"),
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
            localize_tray(app.handle(), &lang)?;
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
