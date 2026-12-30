use super::placement::{Area, Rect, Size, snap};
use std::cell::Cell;
use tauri::WebviewWindow;
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{
            GetCursorPos, GetWindowRect, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOVING,
        },
    },
};

/// The point inside the window the user took hold of, and the window's size at that time.
#[derive(Clone, Copy)]
struct Grab {
    x: i32,
    y: i32,
    size: Size,
}

thread_local! {
    static GRAB: Cell<Option<Grab>> = const { Cell::new(None) };
}

/// Makes the window stick to the edges of the screen while it is dragged.
pub fn attach(widget: &WebviewWindow) {
    if let Ok(hwnd) = widget.hwnd() {
        let _ = unsafe { SetWindowSubclass(hwnd, Some(window_proc), 1, 0) };
    }
}

/// Where the window would be without snapping. Counted from the cursor, because Windows counts from
/// the corrected position and the window would drift away from the cursor.
fn free_position(cursor: (i32, i32), grab: Grab, size: Size) -> (i32, i32) {
    // The width changes only with the scale of the monitor. The height also follows the content.
    let inside = |at: i32| at * size.width / grab.size.width.max(1);
    (cursor.0 - inside(grab.x), cursor.1 - inside(grab.y))
}

fn size(rect: &RECT) -> Size {
    Size {
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
    }
}

unsafe fn cursor() -> Option<POINT> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok().map(|_| at)
}

unsafe fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok().map(|_| rect)
}

unsafe fn grab(hwnd: HWND) -> Option<Grab> {
    unsafe {
        let rect = window_rect(hwnd)?;
        let at = cursor()?;
        Some(Grab {
            x: at.x - rect.left,
            y: at.y - rect.top,
            size: size(&rect),
        })
    }
}

unsafe fn area_at(point: POINT) -> Option<Area> {
    unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info).ok().ok()?;
        let (mut dpi, mut y) = (0, 0);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y).ok()?;
        let work = info.rcWork;
        Some(Area {
            rect: Rect {
                left: work.left,
                top: work.top,
                right: work.right,
                bottom: work.bottom,
            },
            reach: (20 * dpi as i32 + 48) / 96,
        })
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_ENTERSIZEMOVE => GRAB.set(grab(hwnd)),
            WM_EXITSIZEMOVE => GRAB.set(None),
            WM_MOVING => {
                if let Some(grab) = GRAB.get()
                    && let Some(cursor) = cursor()
                    && let Some(area) = area_at(cursor)
                    && let Some(now) = window_rect(hwnd)
                {
                    // Not the size in `lparam`: that one is from before a resize during the drag.
                    let size = size(&now);
                    let (x, y) = snap(free_position((cursor.x, cursor.y), grab, size), size, area);
                    *(lparam.0 as *mut RECT) = RECT {
                        left: x,
                        top: y,
                        right: x + size.width,
                        bottom: y + size.height,
                    };
                    return LRESULT(1);
                }
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRAB: Grab = Grab {
        x: 400,
        y: 50,
        size: Size {
            width: 454,
            height: 240,
        },
    };

    #[test]
    fn grabbed_point_stays_under_cursor() {
        assert_eq!(free_position((1000, 500), GRAB, GRAB.size), (600, 450));
    }

    // Dragging to a monitor with another scale resizes the window on the way.
    #[test]
    fn grab_scales_with_window() {
        let half = Size {
            width: 227,
            height: 120,
        };
        assert_eq!(free_position((1000, 500), GRAB, half), (800, 475));
    }

    #[test]
    fn taller_content_does_not_move_the_grab() {
        let taller = Size {
            height: 480,
            ..GRAB.size
        };
        assert_eq!(free_position((1000, 500), GRAB, taller), (600, 450));
    }
}
