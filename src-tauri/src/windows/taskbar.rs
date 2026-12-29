use super::placement::{Placement, Rect, available_gap, is_fullscreen, place_mini};
use crate::refresh::Snapshot;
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
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::{Com::*, LibraryLoader::GetModuleHandleW},
        UI::{Accessibility::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::{Result, w},
};

#[derive(Default, Clone)]
pub struct Mini {
    data: Arc<Mutex<[Option<f64>; 2]>>,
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
                .and_then(|r| r.five)
                .map(|v| v.used);
        }
    }
}

// Never empty: DrawTextW reads the pointer even at length 0, and an empty Vec has no valid one.
fn percent(used: Option<f64>) -> String {
    used.map_or_else(|| "—".into(), |v| format!("{}%", (v * 10.0).round() / 10.0))
}

struct WindowState {
    app: AppHandle,
    mini: Mini,
    automation: IUIAutomation,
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

fn locate(automation: &IUIAutomation) -> Option<(Rect, Rect)> {
    // UI Automation supplies physical control bounds, including the notification area.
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
        let parent = automation.ElementFromHandle(tray).ok()?;
        let items = parent
            .FindAll(
                TreeScope_Descendants,
                &automation.CreateTrueCondition().ok()?,
            )
            .ok()?;
        let mut controls = Vec::new();
        let mut buttons = 0;
        for i in 0..items.Length().ok()? {
            let item = items.GetElement(i).ok()?;
            let kind = item.CurrentControlType().ok()?;
            if kind == UIA_ButtonControlTypeId {
                buttons += 1
            }
            if kind == UIA_PaneControlTypeId && item.CurrentClassName().ok()? != "TrayNotifyWnd" {
                continue;
            }
            let bounds = rect(item.CurrentBoundingRectangle().ok()?);
            if bounds.width() > 0 && bounds.height() > 0 {
                controls.push(bounds)
            }
        }
        if buttons < 2 {
            return None;
        }
        let available = available_gap(bar, &controls)?;
        let mini = place_mini(bar, rect(info.rcMonitor), available, GetDpiForWindow(tray))?;
        Some((mini, rect(info.rcWork)))
    }
}

fn reposition(hwnd: HWND, reset: bool) {
    // UI Automation can pump Windows messages. Release the thread-local borrow before calling COM.
    let Some((visible, automation)) = STATE.with_borrow(|state| {
        state
            .as_ref()
            .map(|s| (s.mini.visible.load(Ordering::Relaxed), s.automation.clone()))
    }) else {
        return;
    };
    let next = if visible { locate(&automation) } else { None };
    let Some((next, changed)) = STATE.with_borrow_mut(|state| {
        let state = state.as_mut()?;
        *state.mini.bounds.lock().unwrap() = next;
        if reset {
            state.placement.invalidate()
        }
        let changed = state.placement.update(next.map(|p| p.0));
        Some((next, changed))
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
            let _ = InvalidateRect(Some(hwnd), None, false);
        } else if IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn paint(hwnd: HWND) {
    let values = STATE
        .with_borrow(|state| state.as_ref().map(|s| *s.mini.data.lock().unwrap()))
        .unwrap_or_default();
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut paint);
        let mut bounds = RECT::default();
        let _ = GetClientRect(hwnd, &mut bounds);
        let background = CreateSolidBrush(COLORREF(0x171717));
        FillRect(dc, &bounds, background);
        let _ = DeleteObject(background.into());
        let compact = bounds.right < (GetDpiForWindow(hwnd) * 80 / 96) as i32;
        let font_size = if compact { 10 } else { 13 };
        let margin = if compact { 1 } else { 6 };
        let font = CreateFontW(
            -((GetDpiForWindow(hwnd) * font_size / 96) as i32),
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            DEFAULT_PITCH.0 as u32,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xffffff));
        let height = bounds.bottom / 2;
        for (index, label) in ["Codex", "Claude"].iter().enumerate() {
            let mut row = RECT {
                left: margin,
                top: index as i32 * height,
                right: bounds.right - margin,
                bottom: (index as i32 + 1) * height,
            };
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
            DrawTextW(
                dc,
                &mut label.encode_utf16().collect::<Vec<_>>(),
                &mut row,
                flags | DT_LEFT,
            );
            DrawTextW(
                dc,
                &mut percent(values[index]).encode_utf16().collect::<Vec<_>>(),
                &mut row,
                flags | DT_RIGHT,
            );
        }
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(hwnd, &paint);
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
        WM_PAINT => paint(hwnd),
        WM_LBUTTONUP => on_main(crate::modes::mini_click),
        WM_RBUTTONUP => on_main(crate::modes::mini_menu),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}

pub fn start(app: AppHandle) {
    let mini = app.state::<Mini>().inner().clone();
    std::thread::spawn(move || {
        // The COM interface and native window are owned by this message-loop thread.
        unsafe {
            if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                return;
            }
            let _ = run(app, mini);
            STATE.set(None);
            CoUninitialize();
        }
    });
}

fn run(app: AppHandle, mini: Mini) -> Result<()> {
    unsafe {
        let automation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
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
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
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
            automation,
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
    use crate::{
        model::{Limit, Reading, Tool},
        refresh::Snapshot,
    };
    #[test]
    fn unknown_is_dash_not_zero() {
        let mini = Mini::default();
        let shown = |mini: &Mini| mini.data.lock().unwrap().map(percent);
        assert_eq!(shown(&mini), ["—", "—"]);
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
    }
}
