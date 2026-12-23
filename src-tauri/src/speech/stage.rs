use anyhow::{Context, Result};
use serde::Serialize;
use tauri::{AppHandle as App, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};

#[derive(Clone, Copy, Serialize)]
pub struct Origin {
    x: f64,
    y: f64,
    side: f64,
}

pub fn prepare(app: &App) -> Result<WebviewWindow> {
    if let Some(window) = app.get_webview_window("speech") {
        return Ok(window);
    }
    let stage = WebviewWindowBuilder::new(app, "speech", WebviewUrl::App("index.html".into()))
        .title("Luna · 语音")
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .always_on_top(true)
        .visible(false)
        .build()?;
    stage.set_ignore_cursor_events(true)?;
    Ok(stage)
}

fn show(window: &WebviewWindow) -> Result<()> {
    // Keep the user's editor or the conversation panel in the foreground.
    unsafe {
        ShowWindow(window.hwnd()?.0, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

pub fn enter(app: &App) -> Result<Origin> {
    let orb = app.get_webview_window("main").context("小球不可用")?;
    let display = orb
        .current_monitor()?
        .or(orb.primary_monitor()?)
        .context("屏幕不可用")?;
    let corner = display.position();
    let size = display.size();
    let p = orb.outer_position()?;
    let side = orb.outer_size()?.width as f64;
    let stage = prepare(app)?;
    stage.set_position(*corner)?;
    stage.set_size(*size)?;
    stage.set_ignore_cursor_events(true)?;
    show(&stage)?;
    orb.hide()?;
    let _ = app.global_shortcut().register("Ctrl+Shift+M");
    let _ = orb.emit("panel-close", ());
    // Ratios stay correct across mixed-DPI displays and negative desktop coordinates.
    Ok(Origin {
        x: ((p.x - corner.x) as f64 + side * 0.5) / size.width as f64,
        y: ((p.y - corner.y) as f64 + side * 0.5) / size.height as f64,
        side: side / size.width.min(size.height) as f64,
    })
}

pub fn leave(app: &App) {
    let _ = app.global_shortcut().unregister("Ctrl+Shift+M");
    if let Some(stage) = app.get_webview_window("speech") {
        let _ = stage.hide();
    }
    if !app
        .get_webview_window("panel")
        .is_some_and(|p| p.is_visible().unwrap_or(false))
    {
        if let Some(orb) = app.get_webview_window("main") {
            let _ = show(&orb);
            let _ = orb.emit("panel-open", ());
        }
    }
}
