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
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub id: u64,
    above: bool,
    caption_shift: f64,
}

pub(super) struct Flight {
    id: u64,
    home: Bounds,
    active: Bounds,
    landed: bool,
}

// Add identical physical margins to opposite sides. The center stays fixed
// even on fractional DPI displays and when Windows enforces a wide minimum.
fn active_bounds((pos, size): Bounds, scale: f64) -> Bounds {
    let pad = |logical: f64, current: u32| {
        ((logical * scale).ceil() as u32)
            .saturating_sub(current)
            .div_ceil(2)
    };
    let dx = pad(256., size.width);
    let dy = pad(216., size.height);
    (
        PhysicalPosition::new(pos.x - dx as i32, pos.y - dy as i32),
        PhysicalSize::new(size.width + 2 * dx, size.height + 2 * dy),
    )
}

// Only the caption moves inward at the edges. Allow for its 152px maximum
// width and a little space between the text and the edge of the work area.
fn origin(id: u64, (p, size): Bounds, (corner, work): Bounds, scale: f64) -> Origin {
    let x = ((p.x - corner.x) as f64 + size.width as f64 * 0.5) / scale;
    let y = ((p.y - corner.y) as f64 + size.height as f64 * 0.5) / scale;
    let width = work.width as f64 / scale;
    let below = work.height as f64 / scale - y;
    let margin = 82_f64.min(width * 0.5);
    Origin {
        id,
        above: below < 104. && y > below,
        caption_shift: (x.clamp(margin, width - margin) - x).clamp(-46., 46.),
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
    let work = display.work_area();
    let home = (orb.outer_position()?, orb.outer_size()?);
    let id = crate::store::now();
    let scale = orb.scale_factor()?;
    let start = origin(id, home, (work.position, work.size), scale);
    // Keep the original webview, canvas, GPU buffers and particle clock alive.
    orb.set_ignore_cursor_events(true)?;
    *app.state::<Service>().flight.lock().unwrap() = Some(Flight {
        id,
        home,
        active: active_bounds(home, scale),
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
    let active = {
        let flight = service.flight.lock().unwrap();
        flight
            .as_ref()
            .filter(|f| f.id == id && !f.landed)
            .context("语音动画已结束")?
            .active
    };
    place(orb, active, true)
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
    fn active_window_keeps_exact_center_at_fractional_scales() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (x, y, w, h) in [
                (3516, 1934, 202, 129),
                (-1270, -200, 168, 108),
                (0, 0, 87, 87),
            ] {
                let home = (PhysicalPosition::new(x, y), PhysicalSize::new(w, h));
                let (p, size) = active_bounds(home, scale);
                assert_eq!(2 * p.x + size.width as i32, 2 * x + w as i32);
                assert_eq!(2 * p.y + size.height as i32, 2 * y + h as i32);
                assert!(size.width as f64 <= 256. * scale + 2.);
                assert!(size.height as f64 <= 216. * scale + 2.);
            }
        }
    }
    #[test]
    fn caption_avoids_taskbar_and_monitor_edges() {
        let work = (PhysicalPosition::new(0, 0), PhysicalSize::new(3840, 2100));
        let home = (
            PhysicalPosition::new(3516, 1934),
            PhysicalSize::new(202, 129),
        );
        let o = origin(1, home, work, 1.5);
        assert!(o.above);
        assert_eq!(o.caption_shift, 0.);
        let secondary = (
            PhysicalPosition::new(-1440, -200),
            PhysicalSize::new(1440, 2560),
        );
        for (x, sign) in [(-1440, 1.), (-168, -1.)] {
            let o = origin(
                2,
                (PhysicalPosition::new(x, -200), PhysicalSize::new(168, 108)),
                secondary,
                1.25,
            );
            assert!(!o.above);
            assert!(o.caption_shift * sign > 0.);
        }
    }
}
