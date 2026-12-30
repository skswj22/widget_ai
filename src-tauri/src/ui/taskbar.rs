use super::placement::{Placement, Rect, is_fullscreen, place_mini};
use crate::usage::{model::Tool, refresh::Snapshot};
use std::{
    cell::RefCell,
    mem::size_of,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Manager};
use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Registry::*},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{Result, w},
};

/// The first two chosen tools and how much of their 5-hour limit is used.
type Rows = [Option<(Tool, Option<f64>)>; 2];

#[derive(Default, Clone)]
pub struct Mini {
    data: Arc<Mutex<Rows>>,
    visible: Arc<AtomicBool>,
    bounds: Arc<Mutex<Option<(Rect, Rect)>>>,
}
impl Mini {
    pub fn set_visible(&self, show: bool) {
        self.visible.store(show, Ordering::Relaxed)
    }
    pub fn bounds(&self) -> Option<(Rect, Rect)> {
        *self.bounds.lock().unwrap()
    }
    pub fn update_mini(&self, snapshot: &Snapshot) {
        let mut data = self.data.lock().unwrap();
        for (index, value) in data.iter_mut().enumerate() {
            *value = snapshot
                .readings
                .get(index)
                .map(|r| (r.tool, r.five.map(|v| v.used)));
        }
    }
}

fn row(data: Option<(Tool, Option<f64>)>) -> (&'static str, String) {
    let Some((tool, used)) = data else {
        return ("-", String::new());
    };
    let label = match tool {
        Tool::Codex => "Codex",
        Tool::Claude => "Claude",
        // "Antigravity" does not fit.
        Tool::Agy => "agy",
    };
    (label, percent(used))
}

fn percent(used: Option<f64>) -> String {
    used.map_or_else(|| "—".into(), |v| format!("{}%", v.round()))
}

struct WindowState {
    app: AppHandle,
    mini: Mini,
    placement: Placement,
    restart: u32,
}

thread_local! {
    static STATE:RefCell<Option<WindowState>>=const {RefCell::new(None)};
}

fn rect(r: RECT) -> Rect {
    Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn locate() -> Option<(Rect, Rect)> {
    unsafe {
        let tray = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        if !IsWindowVisible(tray).as_bool() {
            return None;
        }
        let mut bar = RECT::default();
        GetWindowRect(tray, &mut bar).ok()?;
        let bar = rect(bar);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST), &mut info)
            .ok()
            .ok()?;
        let front = GetForegroundWindow();
        let mut area = RECT::default();
        let mut class = [0u16; 32];
        let length = GetClassNameW(front, &mut class) as usize;
        if GetWindowRect(front, &mut area).is_ok()
            && is_fullscreen(
                rect(area),
                rect(info.rcMonitor),
                &String::from_utf16_lossy(&class[..length]),
            )
        {
            return None;
        }
        let notify = FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), None).ok()?;
        let mut edge = RECT::default();
        GetWindowRect(notify, &mut edge).ok()?;
        let mini = place_mini(bar, rect(info.rcMonitor), edge.left, GetDpiForWindow(tray))?;
        Some((mini, rect(info.rcWork)))
    }
}

fn reposition(hwnd: HWND, reset: bool) {
    let Some(visible) = STATE.with_borrow(|state| {
        state
            .as_ref()
            .map(|s| s.mini.visible.load(Ordering::Relaxed))
    }) else {
        return;
    };
    let next = if visible { locate() } else { None };
    let Some((next, changed, values)) = STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        *state.mini.bounds.lock().unwrap() = next;
        if reset {
            state.placement.invalidate()
        }
        let changed = state.placement.update(next.map(|p| p.0));
        let values = *state.mini.data.lock().unwrap();
        Some((next, changed, values))
    }) else {
        return;
    };
    unsafe {
        if let Some((r, _)) = next {
            // Activating the taskbar raises it above this window. Menus may still cover it.
            let center = POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            };
            let behind = FindWindowW(w!("Shell_TrayWnd"), None)
                .is_ok_and(|tray| GetAncestor(WindowFromPoint(center), GA_ROOT) == tray);
            if changed || !IsWindowVisible(hwnd).as_bool() || behind {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    r.left,
                    r.top,
                    r.width(),
                    r.height(),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            draw(hwnd, r.width(), r.height(), values);
        } else if IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

// Pastel green, 0xAARRGGBB.
const ACCENT: u32 = 0xff8e_e6c0;

fn light_taskbar() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
        .is_ok()
            && value == 1
    }
}

/// Turns white-on-black text into premultiplied ARGB. Alpha never reaches 0, because Windows
/// passes clicks on fully transparent pixels to the taskbar.
fn text_pixel(pixel: u32, light: bool) -> u32 {
    let coverage = (pixel & 0xff).max(1);
    let color = if light || coverage == 1 { 0 } else { coverage };
    (coverage << 24) | (color * 0x01_0101)
}

/// The color of a number that needs attention, and whether its underline is solid.
fn warning(used: Option<f64>, light: bool) -> Option<(u32, bool)> {
    let solid = used? > 90.;
    let color = match (solid, light) {
        _ if used? <= 80. => return None,
        (false, false) => 0xffff_b347,
        (false, true) => 0xffa9_4c00,
        (true, false) => 0xffff_626e,
        (true, true) => 0xffc9_163c,
    };
    Some((color, solid))
}

/// A number in the warning color on a solid background, as the taskbar behind it may be any color.
struct Mark {
    color: u32,
    solid: bool,
    /// The background.
    area: Rect,
    /// The underline.
    line: Rect,
    /// The length of a dot.
    dot: i32,
}

impl Mark {
    /// The new pixel at this place, where the white-on-black text covers `pixel`.
    fn pixel(&self, x: i32, y: i32, pixel: u32, light: bool) -> Option<u32> {
        let inside = |r: &Rect| (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y);
        if !inside(&self.area) {
            return None;
        }
        if inside(&self.line) && (self.solid || (x - self.line.left) / self.dot % 2 == 0) {
            return Some(self.color);
        }
        let back = if light { 0xffff_ffff } else { 0xff15_1515u32 };
        let covered = pixel & 0xff;
        let mix = |shift: u32| {
            let [from, to] = [back, self.color].map(|c| c >> shift & 0xff);
            ((from * (255 - covered) + to * covered + 127) / 255) << shift
        };
        Some(0xff00_0000 | mix(16) | mix(8) | mix(0))
    }
}

fn draw(hwnd: HWND, width: i32, height: i32, data: Rows) {
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    paint(width, height, dpi, data, light_taskbar(), |dc, _| unsafe {
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            None,
            Some(&SIZE {
                cx: width,
                cy: height,
            }),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            }),
            ULW_ALPHA,
        );
    });
}

/// Hands the finished picture to `show`, as premultiplied 0xAARRGGBB pixels from the top left.
fn paint(
    width: i32,
    height: i32,
    dpi: i32,
    data: Rows,
    light: bool,
    show: impl FnOnce(HDC, &[u32]),
) {
    unsafe {
        let rows = data.map(row);
        // "Claude 100%" barely fits.
        let tight = rows.iter().any(|r| r.0 == "Claude" && r.1 == "100%");
        let left = if tight { 4 } else { 6 };
        let scale = |n: i32| (n * dpi + 48) / 96;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return;
        };
        let dc = CreateCompatibleDC(None);
        let old_bitmap = SelectObject(dc, bitmap.into());
        let font = CreateFontW(
            -scale(12),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            // ClearType needs an opaque background.
            ANTIALIASED_QUALITY,
            DEFAULT_PITCH.0 as u32,
            // The Windows 11 interface font.
            w!("Segoe UI Variable Text"),
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xffffff));
        let mut metrics = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut metrics);
        let mut marks = Vec::new();
        for (index, (label, value)) in rows.iter().enumerate() {
            let warned = data[index].and_then(|(_, used)| warning(used, light));
            let index = index as i32;
            let mut area = RECT {
                left: scale(left),
                top: index * height / 2,
                right: width - scale(2),
                bottom: (index + 1) * height / 2,
            };
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP;
            for (text, side) in [(*label, DT_LEFT), (value.as_str(), DT_RIGHT)] {
                let mut text: Vec<_> = text.encode_utf16().collect();
                // DrawTextW reads the pointer even at length 0, and an empty Vec has no valid one.
                if !text.is_empty() {
                    DrawTextW(dc, &mut text, &mut area, flags | side);
                }
                let Some((color, solid)) = warned.filter(|_| side == DT_RIGHT) else {
                    continue;
                };
                let mut size = SIZE::default();
                let _ = GetTextExtentPoint32W(dc, &text, &mut size);
                let base =
                    area.top + (area.bottom - area.top - metrics.tmHeight) / 2 + metrics.tmAscent;
                let left = area.right - size.cx;
                marks.push(Mark {
                    color,
                    solid,
                    area: Rect {
                        left: left - scale(2),
                        top: (base - scale(11)).max(area.top),
                        right: width,
                        bottom: (base + scale(4)).min(area.bottom),
                    },
                    line: Rect {
                        left,
                        top: base + scale(2),
                        right: area.right,
                        bottom: base + scale(2) + scale(1),
                    },
                    dot: scale(1),
                });
            }
        }
        let _ = GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        let inset = scale(2);
        for (i, pixel) in pixels.iter_mut().enumerate() {
            let (x, y) = (i as i32 % width, i as i32 / width);
            *pixel = if x < scale(2) && y >= inset && y < height - inset {
                ACCENT
            } else {
                let marked = marks.iter().find_map(|m| m.pixel(x, y, *pixel, light));
                marked.unwrap_or_else(|| text_pixel(*pixel, light))
            };
        }
        show(dc, pixels);
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
    }
}

fn on_main(run: fn(&AppHandle)) {
    let app = STATE.with_borrow(|state| state.as_ref().map(|s| s.app.clone()));
    if let Some(app) = app {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || run(&handle));
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let restart = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| message == s.restart));
    if restart || message == WM_DISPLAYCHANGE || message == WM_DPICHANGED {
        reposition(hwnd, true);
        return LRESULT(0);
    }
    match message {
        WM_TIMER => reposition(hwnd, false),
        WM_LBUTTONUP | WM_RBUTTONUP => on_main(crate::ui::modes::mini_click),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

pub fn start(app: AppHandle) {
    let mini = app.state::<Mini>().inner().clone();
    std::thread::spawn(move || {
        // The native window is owned by this message-loop thread.
        let _ = run(app, mini);
        STATE.set(None);
    });
}

fn run(app: AppHandle, mini: Mini) -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = w!("WidgetAiMini");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_HAND)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class,
            w!("AI 사용량 미니"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        STATE.set(Some(WindowState {
            app,
            mini,
            placement: Placement::default(),
            restart: RegisterWindowMessageW(w!("TaskbarCreated")),
        }));
        SetTimer(Some(hwnd), 1, 1500, None);
        reposition(hwnd, false);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::model::{Limit, Reading};
    #[test]
    fn transparent_but_clickable() {
        assert_eq!(text_pixel(0, false), 0x0100_0000);
        assert_eq!(text_pixel(0, true), 0x0100_0000);
        assert_eq!(text_pixel(0x80_8080, false), 0x8080_8080);
        assert_eq!(text_pixel(0xff_ffff, true), 0xff00_0000);
    }
    #[test]
    fn warning_levels() {
        let shown =
            |light| [Some(80.), Some(80.4), Some(90.), Some(90.1), None].map(|v| warning(v, light));
        let (high, full) = (Some((0xffff_b347, false)), Some((0xffff_626e, true)));
        assert_eq!(shown(false), [None, high, high, full, None]);
        let (high, full) = (Some((0xffa9_4c00, false)), Some((0xffc9_163c, true)));
        assert_eq!(shown(true), [None, high, high, full, None]);
    }
    #[test]
    fn warning_paint() {
        for dpi in [96, 120, 144, 192] {
            for (light, back) in [(false, 0xff15_1515u32), (true, 0xffff_ffff)] {
                let scale = |n: i32| (n * dpi + 48) / 96;
                let (width, height) = (scale(72), scale(36));
                let picture = |first: f64, second: f64| {
                    let mut out = Vec::new();
                    let rows = [
                        Some((Tool::Claude, Some(first))),
                        Some((Tool::Codex, Some(second))),
                    ];
                    paint(width, height, dpi, rows, light, |_, pixels| {
                        out = pixels.to_vec()
                    });
                    assert!(out.iter().all(|p| p >> 24 != 0));
                    out
                };
                // Rows and columns of the opaque part, right of the green line.
                let block = |pixels: &[u32], rows: std::ops::Range<i32>| {
                    let at = |x: i32, y: i32| pixels[(y * width + x) as usize];
                    let solid = |x: i32, y: i32| at(x, y) >> 24 == 255 && at(x, y) == back;
                    let found: Vec<_> = rows
                        .flat_map(|y| (scale(3)..width).map(move |x| (x, y)))
                        .filter(|(x, y)| solid(*x, *y))
                        .collect();
                    let xs = found.iter().map(|p| p.0);
                    let ys = found.iter().map(|p| p.1);
                    Some((xs.clone().min()?, xs.max()?, ys.clone().min()?, ys.max()?))
                };
                let half = height / 2;
                let calm = picture(50., 60.);
                let hot = picture(100., 85.);
                let one = picture(95., 50.);
                assert_eq!(block(&calm, 0..height), None, "{dpi}");
                assert_eq!(block(&one, half..height), None, "{dpi}");
                for (rows, used) in [(0..half, 100.), (half..height, 85.)] {
                    let (color, solid) = warning(Some(used), light).unwrap();
                    let (left, right, top, bottom) = block(&hot, rows.clone()).unwrap();
                    assert_eq!(right, width - 1, "{dpi}");
                    assert!(top >= rows.start && bottom < rows.end, "{dpi}");
                    for (x, y) in [(left, top), (right, top), (left, bottom), (right, bottom)] {
                        assert_eq!(hot[(y * width + x) as usize], back, "{dpi} {x} {y}");
                    }
                    // The underline is the lowest line in the warning color.
                    let line = (top..=bottom)
                        .rev()
                        .find(|y| (left..=right).any(|x| hot[(y * width + x) as usize] == color))
                        .unwrap();
                    let colored = (left..=right)
                        .filter(|x| hot[(line * width + x) as usize] == color)
                        .count() as i32;
                    let span = right - left + 1 - 2 * scale(2);
                    if solid {
                        assert_eq!(colored, span, "{dpi}");
                    } else {
                        assert!(
                            colored > span / 3 && colored < span * 2 / 3 + 1,
                            "{dpi} {colored}/{span}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn unknown_is_dash_not_zero() {
        let mini = Mini::default();
        let shown = |mini: &Mini| mini.data.lock().unwrap().map(|data| row(data).1);
        let mut codex = Reading::empty(Tool::Codex);
        codex.five = Some(Limit {
            used: 0.,
            reset_at: None,
        });
        mini.update_mini(&Snapshot {
            revision: 1,
            readings: vec![codex, Reading::empty(Tool::Claude)],
        });
        assert_eq!(shown(&mini), ["0%", "—"]);
        assert_eq!(
            [3.6, 0.4, 94.5].map(|v| percent(Some(v))),
            ["4%", "0%", "95%"]
        );
    }
    #[test]
    fn rows_follow_order() {
        let shown = |readings: Vec<Reading>| {
            let mini = Mini::default();
            mini.update_mini(&Snapshot {
                revision: 1,
                readings,
            });
            let rows = mini.data.lock().unwrap().map(row);
            rows.map(|(label, value)| format!("{label} {value}"))
        };
        let used = |tool, used| {
            let mut reading = Reading::empty(tool);
            reading.five = Some(Limit {
                used,
                reset_at: None,
            });
            reading
        };
        assert_eq!(shown(vec![used(Tool::Agy, 3.6)]), ["agy 4%", "- "]);
        assert_eq!(
            shown(vec![used(Tool::Claude, 99.5), Reading::empty(Tool::Codex)]),
            ["Claude 100%", "Codex —"]
        );
        assert_eq!(
            shown(vec![
                used(Tool::Codex, 1.),
                used(Tool::Agy, 2.),
                used(Tool::Claude, 3.)
            ]),
            ["Codex 1%", "agy 2%"]
        );
    }
}
