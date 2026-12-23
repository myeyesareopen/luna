use super::Service;
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle as App, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOZORDER, SWP_SHOWWINDOW,
};

type Bounds = (PhysicalPosition<i32>, PhysicalSize<u32>);

#[derive(Clone, Copy, Serialize)]
pub struct Origin {
    pub id: u64,
    x: f64,
    y: f64,
    side: f64,
}

pub(super) struct Flight {
    id: u64,
    home: Bounds,
    screen: Bounds,
    landed: bool,
}

// Windows can enforce a wider minimum tracking rectangle on a frameless
// window. The CSS button is a square centered in the client area.
fn origin(id: u64, client: Bounds, screen: Bounds, scale: f64) -> Origin {
    let (p, area) = client;
    let (corner, size) = screen;
    let side = (area.width.min(area.height) as f64).min(crate::ORB_SIZE * scale);
    Origin {
        id,
        x: ((p.x - corner.x) as f64 + area.width as f64 * 0.5) / size.width as f64,
        y: ((p.y - corner.y) as f64 + area.height as f64 * 0.5) / size.height as f64,
        side: side / size.width.min(size.height) as f64,
    }
}

pub fn home(app: &App) -> Option<Bounds> {
    let service = app.try_state::<Service>()?;
    let flight = service.flight.lock().unwrap();
    flight.as_ref().map(|f| f.home)
}

pub fn enter(app: &App) -> Result<Origin> {
    let orb = app.get_webview_window("main").context("小球不可用")?;
    let display = orb
        .current_monitor()?
        .or(orb.primary_monitor()?)
        .context("屏幕不可用")?;
    let screen = (*display.position(), *display.size());
    let home = (orb.outer_position()?, orb.outer_size()?);
    let id = crate::store::now();
    let start = origin(
        id,
        (orb.inner_position()?, orb.inner_size()?),
        screen,
        orb.scale_factor()?,
    );
    // Keep the original webview, canvas, GPU buffers and particle clock alive.
    // The frontend prepares the start transform before requesting the larger bounds.
    orb.set_ignore_cursor_events(true)?;
    *app.state::<Service>().flight.lock().unwrap() = Some(Flight {
        id,
        home,
        screen,
        landed: false,
    });
    let _ = app.global_shortcut().register("Ctrl+Shift+M");
    Ok(start)
}

fn place(orb: &WebviewWindow, (p, size): Bounds, show: bool) -> Result<()> {
    // Move and resize atomically. An intermediate window at the old x/y would
    // display the orb on the wrong side of the screen for a frame.
    let flags =
        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS | if show { SWP_SHOWWINDOW } else { 0 };
    let ok = unsafe {
        SetWindowPos(
            orb.hwnd()?.0,
            std::ptr::null_mut(),
            p.x,
            p.y,
            size.width as i32,
            size.height as i32,
            flags,
        )
    };
    ensure!(ok != 0, "语音动画窗口调整失败");
    Ok(())
}

pub(super) fn ready(orb: &WebviewWindow, id: u64) -> Result<()> {
    let service = orb.state::<Service>();
    let screen = {
        let flight = service.flight.lock().unwrap();
        flight
            .as_ref()
            .filter(|f| f.id == id && !f.landed)
            .context("语音动画已结束")?
            .screen
    };
    place(orb, screen, true)
}

pub fn leave(app: &App) {
    let service = app.state::<Service>();
    // Wait for the actual last painted frame, with a fallback for webview failure.
    let home = {
        let (flight, _) = service
            .landing
            .wait_timeout_while(
                service.flight.lock().unwrap(),
                Duration::from_millis(1800),
                |f| f.as_ref().is_some_and(|f| !f.landed),
            )
            .unwrap();
        flight.as_ref().map(|f| f.home)
    };
    let _ = app.global_shortcut().unregister("Ctrl+Shift+M");
    if let (Some(orb), Some(home)) = (app.get_webview_window("main"), home) {
        let panel = app
            .get_webview_window("panel")
            .is_some_and(|p| p.is_visible().unwrap_or(false));
        if panel {
            let _ = orb.hide();
        }
        if place(&orb, home, !panel).is_err() {
            let _ = orb.set_size(home.1);
            let _ = orb.set_position(home.0);
        }
        let _ = orb.set_ignore_cursor_events(false);
        let _ = orb.emit(if panel { "panel-close" } else { "panel-open" }, ());
    }
    *service.flight.lock().unwrap() = None;
}

pub(super) fn landed(service: &Service, id: u64) {
    let mut flight = service.flight.lock().unwrap();
    if let Some(f) = flight.as_mut().filter(|f| f.id == id) {
        f.landed = true;
        service.landing.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn square_canvas_in_wide_window_on_scaled_monitor() {
        let screen = (PhysicalPosition::new(0, 0), PhysicalSize::new(3840, 2160));
        let client = (
            PhysicalPosition::new(3507, 1874),
            PhysicalSize::new(202, 129),
        );
        let o = origin(1, client, screen, 1.5);
        assert!((o.side * 2160. - 129.).abs() < 0.001);
        assert!((o.x * 3840. - 3608.).abs() < 0.001);
        assert!((o.y * 2160. - 1938.5).abs() < 0.001);
    }

    #[test]
    fn secondary_portrait_display_uses_its_own_origin() {
        let screen = (
            PhysicalPosition::new(-1440, -200),
            PhysicalSize::new(1440, 2560),
        );
        let client = (
            PhysicalPosition::new(-1270, 20),
            PhysicalSize::new(168, 108),
        );
        let o = origin(2, client, screen, 1.25);
        assert!((o.side * 1440. - 107.5).abs() < 0.001);
        assert!((o.x * 1440. - 254.).abs() < 0.001);
        assert!((o.y * 2560. - 274.).abs() < 0.001);
    }
}
