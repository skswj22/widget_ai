use super::setup::{Place, settings_place};
use crate::claude::link::{self, LinkPaths, LinkState};
use crate::ui::{
    Mini,
    placement::{Area, Edges, Rect, Side, Size, edges, place, place_popup},
};
use crate::usage::model::Tool;
use ::windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path, path::PathBuf, sync::Mutex, time::Duration};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow, Window, WindowEvent, Wry,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
};

/// The taskbar widget follows Windows instead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modes {
    pub desktop: bool,
    pub taskbar: bool,
    pub position: Option<(i32, i32)>,
    pub edges: Edges,
    /// The chosen tools in display order. `None` until the first run is finished.
    pub tools: Option<Vec<Tool>>,
    pub theme: Theme,
    /// Whether each tool is also read its own faster way. `None` until `adopt_link`.
    pub fast: Option<bool>,
    /// Keeps the desktop widget above other windows.
    pub pinned: bool,
}
/// What is on, for the buttons above the cards.
#[derive(Clone, Serialize)]
pub(super) struct Widgets {
    desktop: bool,
    taskbar: bool,
    pinned: bool,
}
impl From<&Modes> for Widgets {
    fn from(modes: &Modes) -> Self {
        Self {
            desktop: modes.desktop,
            taskbar: modes.taskbar,
            pinned: modes.pinned,
        }
    }
}
impl Default for Modes {
    fn default() -> Self {
        Self {
            desktop: true,
            taskbar: true,
            position: None,
            edges: (None, None),
            tools: None,
            theme: Theme::Dark,
            fast: None,
            pinned: false,
        }
    }
}
impl Modes {
    /// Versions before 1.4.0 had only the link to Claude, so whoever had it on keeps it on.
    fn adopt_link(&mut self, linked: bool) {
        self.fast.get_or_insert(linked);
    }
    /// Claude's faster way changes its settings, so only people who show Claude get that.
    fn wants_link(&self) -> bool {
        let claude = self
            .tools
            .as_ref()
            .is_some_and(|t| t.contains(&Tool::Claude));
        self.fast == Some(true) && claude
    }
    /// Whether anything is on screen. The taskbar widget waits until the tools are chosen.
    fn shown(&self) -> bool {
        self.desktop || (self.taskbar && self.tools.is_some())
    }
    /// Drops an edit that would leave nothing to click on.
    fn edit(&mut self, edit: impl FnOnce(&mut Self)) {
        let before = self.clone();
        edit(self);
        if !self.shown() {
            *self = before;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    FocusDesktop,
    OpenPopup,
    ClosePopup,
}

pub fn on_mini_click(desktop_visible: bool, popup_visible: bool, activated: bool) -> Action {
    if popup_visible {
        Action::ClosePopup
    } else if desktop_visible && activated {
        Action::FocusDesktop
    } else {
        Action::OpenPopup
    }
}

/// The area the window overlaps most, or the first one if its monitor is gone.
fn nearest((x, y): (i32, i32), size: Size, areas: &[Area]) -> Option<Area> {
    let overlap = |area: &&Area| {
        let a = area.rect;
        let w = a.right.min(x + size.width) - a.left.max(x);
        let h = a.bottom.min(y + size.height) - a.top.max(y);
        i64::from(w.max(0)) * i64::from(h.max(0))
    };
    // max_by_key keeps the last of equal items, so reverse to prefer the first area.
    areas.iter().rev().max_by_key(overlap).copied()
}

/// Keeps the window on its snapped sides, or at least on screen. New windows go to the lower right.
pub fn restore_position(
    saved: Option<(i32, i32)>,
    edges: Edges,
    size: Size,
    areas: &[Area],
) -> Option<(i32, i32)> {
    let Some(at) = saved else {
        let corner = (Some(Side::Far), Some(Side::Far));
        let area = *areas.first()?;
        return Some(place(
            (area.rect.right, area.rect.bottom),
            corner,
            size,
            area,
        ));
    };
    Some(place(at, edges, size, nearest(at, size, areas)?))
}

fn location() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("widget_ai/modes.json"))
}

/// Drops repeats. `None` when nothing is left to show.
pub(super) fn clean(tools: Vec<Tool>) -> Option<Vec<Tool>> {
    let mut kept = Vec::new();
    for tool in tools {
        if !kept.contains(&tool) {
            kept.push(tool);
        }
    }
    (!kept.is_empty()).then_some(kept)
}

/// Either file means the widget has been used before, so people who update are not asked.
fn load(path: &Path, limits: &Path) -> Modes {
    let data = fs::read(path).ok();
    let used = data.is_some() || limits.exists();
    let mut modes: Modes = data
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    modes.tools = modes
        .tools
        .and_then(clean)
        .or_else(|| used.then(|| Tool::ALL.to_vec()));
    // Versions before 1.3.0 could save both as off, and then never showed anything again.
    modes.desktop |= !modes.taskbar;
    modes
}

fn save(path: &Path, modes: &Modes) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut temp, modes)?;
    temp.persist(path)?;
    Ok(())
}

#[derive(Default)]
struct Current {
    modes: Modes,
    saved: Modes,
    // Where the app itself last put the desktop widget. Such moves are not the user's choice.
    placed: Option<(i32, i32)>,
    // The screens at that time. Windows moves windows by itself when they change.
    areas: Vec<Area>,
}
impl Current {
    fn needs_save(&self) -> bool {
        self.modes.tools.is_some() && self.modes != self.saved
    }
}
/// Has no default on purpose: the windows ask for the modes before `start` runs.
pub struct Shared(Mutex<Current>);
impl Shared {
    pub fn load() -> Self {
        match location().zip(crate::claude::statusline::location()) {
            Some((path, limits)) => Self::open(&path, &limits),
            None => Self(Mutex::default()),
        }
    }
    fn open(path: &Path, limits: &Path) -> Self {
        let modes = load(path, limits);
        Self(Mutex::new(Current {
            saved: modes.clone(),
            modes,
            placed: None,
            areas: Vec::new(),
        }))
    }
    pub(super) fn modes(&self) -> Modes {
        self.0.lock().unwrap().modes.clone()
    }
    pub fn fast(&self) -> bool {
        self.modes().fast == Some(true)
    }
    fn flush(&self) {
        let mut current = self.0.lock().unwrap();
        if current.needs_save()
            && location().is_some_and(|path| save(&path, &current.modes).is_ok())
        {
            current.saved = current.modes.clone();
        }
    }
}

struct Controls {
    desktop: CheckMenuItem<Wry>,
    taskbar: CheckMenuItem<Wry>,
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let modes = app.state::<Shared>().modes();
    crate::usage::refresh::choose(app, modes.tools.clone().unwrap_or_default());
    let desktop = CheckMenuItem::with_id(
        app,
        "desktop",
        "바탕화면 위젯",
        true,
        modes.desktop,
        None::<&str>,
    )?;
    let taskbar = CheckMenuItem::with_id(
        app,
        "taskbar",
        "작업표시줄 위젯",
        true,
        modes.taskbar,
        None::<&str>,
    )?;
    // Moves a link made by an older install in another folder over to this one.
    let _ = LinkPaths::current().and_then(|paths| link::adopt_existing(&paths));
    let shared = app.state::<Shared>();
    shared.0.lock().unwrap().modes.adopt_link(linked());
    let settings = MenuItem::with_id(app, "settings", "설정...", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let line = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&desktop, &taskbar, &line, &settings, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("AI 사용량")
        .menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Controls { desktop, taskbar });
    if let Some(widget) = app.get_webview_window("widget") {
        crate::ui::magnet::attach(&widget);
    }
    apply(app);
    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            // Dragging reports every step, so write at most once a second.
            std::thread::sleep(Duration::from_secs(1));
            handle.state::<Shared>().flush();
        }
    });
    Ok(())
}

fn apply(app: &AppHandle) {
    let modes = app.state::<Shared>().modes();
    app.state::<Mini>()
        .set_visible(modes.taskbar && modes.tools.is_some());
    let _ = app.emit("widgets-changed", Widgets::from(&modes));
    if let Some(controls) = app.try_state::<Controls>() {
        let _ = controls.desktop.set_checked(modes.desktop);
        let _ = controls.taskbar.set_checked(modes.taskbar);
    }
    if let Some(widget) = app.get_webview_window("widget") {
        let _ = widget.set_always_on_top(modes.pinned);
        if modes.desktop {
            place_desktop(&widget);
            let _ = widget.show();
        } else {
            let _ = widget.hide();
        }
    }
    if !modes.taskbar {
        hide_popup(app);
    }
}

pub(super) fn change(app: &AppHandle, edit: impl FnOnce(&mut Modes)) {
    app.state::<Shared>().0.lock().unwrap().modes.edit(edit);
    apply(app);
}

#[tauri::command]
pub fn set_theme(app: AppHandle, theme: Theme) {
    app.state::<Shared>().0.lock().unwrap().modes.theme = theme;
    let _ = app.emit("theme-changed", theme);
}

fn link_checked(state: io::Result<LinkState>) -> bool {
    matches!(state, Ok(LinkState::Managed | LinkState::Legacy))
}

fn linked() -> bool {
    link_checked(LinkPaths::current().and_then(|paths| link::inspect(&paths)))
}

#[tauri::command(async)]
pub fn set_fast(app: AppHandle, enabled: bool) {
    app.state::<Shared>().0.lock().unwrap().modes.fast = Some(enabled);
    sync_link(&app);
}

/// The other tools stay fast when linking Claude fails.
pub(super) fn sync_link(app: &AppHandle) {
    let wanted = app.state::<Shared>().modes().wants_link();
    if wanted != linked() {
        set_link(wanted);
    }
}

fn set_link(enabled: bool) {
    let result = LinkPaths::current().and_then(|paths| match link::adopt_existing(&paths)? {
        LinkState::Conflict => Ok(LinkState::Conflict),
        _ => link::set_enabled(&paths, enabled),
    });
    let problem = match result {
        Ok(LinkState::Conflict) => Some(
            "Claude 설정의 상태줄이 다른 방식으로 widget-statusline.exe를 사용하고 있어 변경하지 않았습니다. settings.json의 statusLine을 직접 수정하고 빠른 조회를 해제한 뒤 다시 켜십시오.".into(),
        ),
        Err(error) => Some(format!("Claude 설정을 변경하지 못했습니다.\n\n{error}")),
        Ok(_) => None,
    };
    if let Some(text) = problem {
        // The switch answers without waiting for the user to close the message.
        std::thread::spawn(move || alert(&text));
    }
}

fn alert(text: &str) {
    use ::windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW},
        core::{HSTRING, w},
    };
    let style = MB_OK | MB_ICONINFORMATION;
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("빠른 조회"), style) };
}

pub fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "desktop" => change(app, |m| m.desktop = !m.desktop),
        "taskbar" => change(app, |m| m.taskbar = !m.taskbar),
        "pinned" => change(app, |m| m.pinned = !m.pinned),
        "settings" => open_settings(app),
        "quit" => {
            app.state::<Shared>().flush();
            app.exit(0)
        }
        _ => {}
    }
}

fn size(window: &WebviewWindow) -> Option<Size> {
    let size = window.outer_size().ok()?;
    Some(Size {
        width: size.width as i32,
        height: size.height as i32,
    })
}

/// Work areas of all monitors, the primary one first.
fn work_areas(window: &WebviewWindow) -> Vec<Area> {
    let mut monitors = window.available_monitors().unwrap_or_default();
    // The primary monitor always starts at the origin.
    monitors.sort_by_key(|m| (m.position().x, m.position().y) != (0, 0));
    monitors
        .iter()
        .map(|m| {
            let area = m.work_area();
            Area {
                rect: Rect {
                    left: area.position.x,
                    top: area.position.y,
                    right: area.position.x + area.size.width as i32,
                    bottom: area.position.y + area.size.height as i32,
                },
                reach: (16. * m.scale_factor()).round() as i32,
            }
        })
        .collect()
}

fn place_desktop(widget: &WebviewWindow) {
    let shared = widget.state::<Shared>();
    let areas = work_areas(widget);
    let modes = shared.modes();
    let Some(next) =
        size(widget).and_then(|size| restore_position(modes.position, modes.edges, size, &areas))
    else {
        return;
    };
    // Release the lock first: moving the window reports back to on_window_event.
    {
        let mut current = shared.0.lock().unwrap();
        current.placed = Some(next);
        current.areas = areas;
    }
    let _ = widget.set_position(PhysicalPosition::new(next.0, next.1));
}

fn anchor_popup(popup: &WebviewWindow) {
    let Some(size) = size(popup) else {
        return;
    };
    let place = match popup.state::<Mini>().bounds() {
        Some((anchor, area)) => {
            let r = place_popup(anchor, area, size);
            Some((r.left, r.top))
        }
        // The settings can open while the taskbar widget is off.
        None => restore_position(None, (None, None), size, &work_areas(popup)),
    };
    if let Some((x, y)) = place {
        let _ = popup.set_position(PhysicalPosition::new(x, y));
    }
}

fn show_popup(popup: &WebviewWindow) {
    anchor_popup(popup);
    let _ = popup.show();
    activate(popup);
}

/// Runs on the main thread, after the user starts the app again.
pub fn show(app: &AppHandle) {
    let desktop = app.state::<Shared>().modes().desktop;
    let label = if desktop { "widget" } else { "popup" };
    if let Some(window) = app.get_webview_window(label) {
        if desktop {
            activate(&window);
        } else {
            show_popup(&window);
        }
    }
}

fn open_settings(app: &AppHandle) {
    let (Some(widget), Some(popup)) = (
        app.get_webview_window("widget"),
        app.get_webview_window("popup"),
    ) else {
        return;
    };
    let visible = |window: &WebviewWindow| window.is_visible().unwrap_or(false);
    let target = match settings_place(visible(&widget), visible(&popup)) {
        Place::Widget => {
            activate(&widget);
            widget
        }
        Place::Popup => {
            show_popup(&popup);
            popup
        }
    };
    let _ = app.emit_to(target.label(), "open-settings", ());
}

fn activate(window: &WebviewWindow) -> bool {
    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let _ = window.unminimize();
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        GetForegroundWindow() == hwnd
    }
}

fn hide_popup(app: &AppHandle) {
    if let Some(popup) = app.get_webview_window("popup")
        && popup.is_visible().unwrap_or(false)
    {
        let _ = popup.hide();
        let _ = app.emit_to("popup", "popup-closed", ());
    }
}

/// Runs on the main thread, after the user clicks the taskbar window.
pub fn mini_click(app: &AppHandle) {
    let (Some(widget), Some(popup)) = (
        app.get_webview_window("widget"),
        app.get_webview_window("popup"),
    ) else {
        return;
    };
    let popup_visible = popup.is_visible().unwrap_or(false);
    let desktop_visible = widget.is_visible().unwrap_or(false);
    let activated = !popup_visible && desktop_visible && activate(&widget);
    match on_mini_click(desktop_visible, popup_visible, activated) {
        Action::FocusDesktop => {}
        Action::ClosePopup => hide_popup(app),
        Action::OpenPopup => show_popup(&popup),
    }
}

#[tauri::command]
pub fn close_popup(app: AppHandle) {
    hide_popup(&app)
}

/// The buttons above the cards. All but the pin are also in the menu of the tray icon.
#[tauri::command]
pub fn menu(app: AppHandle, id: String) {
    on_menu(&app, &id)
}

/// Opens the project page in the default browser. The address is fixed, so the page cannot open others.
#[tauri::command(async)]
pub fn open_repo() {
    use ::windows::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::{PCWSTR, w},
    };
    let page = w!("https://github.com/skswj22/widget_ai");
    let none = PCWSTR::null();
    unsafe { ShellExecuteW(None, w!("open"), page, none, none, SW_SHOWNORMAL) };
}

pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    let Some(view) = app.get_webview_window(window.label()) else {
        return;
    };
    match (window.label(), event) {
        ("widget", WindowEvent::Moved(_)) => {
            if view.is_minimized().unwrap_or(true) || !view.is_visible().unwrap_or(false) {
                return;
            }
            // Read the live position: a queued event may carry one from before the restore.
            let Ok(now) = view.outer_position().map(|p| (p.x, p.y)) else {
                return;
            };
            let shared = app.state::<Shared>();
            let areas = work_areas(&view);
            // Another resolution or a removed monitor, not the user: go back to the snapped sides.
            if shared.0.lock().unwrap().areas != areas {
                return place_desktop(&view);
            }
            // From where the window really is, so a drag cancelled with Esc is right too.
            let snapped =
                size(&view).and_then(|size| Some(edges(now, size, nearest(now, size, &areas)?)));
            let mut current = shared.0.lock().unwrap();
            if current.placed != Some(now) {
                current.placed = None;
                current.modes.position = Some(now);
                current.modes.edges = snapped.unwrap_or_default();
            }
        }
        // Details are taller than the summary. Keep both inside the screen.
        ("widget", WindowEvent::Resized(_)) => {
            if !view.is_minimized().unwrap_or(true) {
                place_desktop(&view)
            }
        }
        ("widget", WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            change(app, |m| m.desktop = false);
        }
        ("popup", WindowEvent::Resized(_)) => anchor_popup(&view),
        ("popup", WindowEvent::CloseRequested { api, .. }) => {
            api.prevent_close();
            hide_popup(app);
        }
        // Focus also moves between the window and its webview, so ask Windows who is in front.
        ("popup", WindowEvent::Focused(false))
            if view
                .hwnd()
                .is_ok_and(|hwnd| unsafe { GetForegroundWindow() } != hwnd) =>
        {
            hide_popup(app)
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: Size = Size {
        width: 454,
        height: 240,
    };
    const FREE: Edges = (None, None);
    const MAIN: Area = Area {
        rect: Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        },
        reach: 25,
    };
    const LEFT: Area = Area {
        rect: Rect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        },
        reach: 25,
    };

    #[test]
    fn menu_failed_write() {
        assert!(!link_checked(Err(io::ErrorKind::PermissionDenied.into())));
        assert!(!link_checked(Ok(LinkState::Conflict)));
    }

    #[test]
    fn menu_refresh() {
        assert!(link_checked(Ok(LinkState::Legacy)));
        assert!(link_checked(Ok(LinkState::Managed)));
        assert!(!link_checked(Ok(LinkState::Off)));
    }
    #[test]
    fn click_routes() {
        assert_eq!(on_mini_click(true, false, true), Action::FocusDesktop);
        assert_eq!(on_mini_click(true, false, false), Action::OpenPopup);
        assert_eq!(on_mini_click(false, false, false), Action::OpenPopup);
        for desktop in [true, false] {
            assert_eq!(on_mini_click(desktop, true, false), Action::ClosePopup);
        }
    }
    #[test]
    fn restore_keeps_window_on_screen() {
        let both = [MAIN, LEFT];
        let saved = Some((-1000, 300));
        assert_eq!(restore_position(saved, FREE, SIZE, &both), saved);
        assert_eq!(restore_position(saved, FREE, SIZE, &[MAIN]), Some((0, 300)));
        let low = Some((1800, 1000));
        assert_eq!(restore_position(low, FREE, SIZE, &both), Some((1466, 792)));
        assert_eq!(restore_position(None, FREE, SIZE, &both), Some((1466, 792)));
        assert_eq!(restore_position(saved, FREE, SIZE, &[]), None);
    }
    #[test]
    fn restore_keeps_snapped_side() {
        let area = Area {
            rect: Rect {
                left: 0,
                top: 0,
                right: 1000,
                bottom: 800,
            },
            reach: 25,
        };
        let size = |height| Size { width: 200, height };
        let corner = (Some(Side::Far), Some(Side::Far));
        let place = |saved, height| restore_position(saved, corner, size(height), &[area]);
        let saved = Some((800, 700));
        assert_eq!(place(saved, 100), saved);
        assert_eq!(place(saved, 300), Some((800, 500)));
        assert_eq!(place(saved, 900), Some((800, 0)));
        assert_eq!(place(Some((5000, 5000)), 100), saved);
        // Saved by 1.2.0, which kept a space of 16px.
        assert_eq!(place(Some((784, 684)), 100), saved);
        assert_eq!(restore_position(None, FREE, size(100), &[area]), saved);
    }
    #[test]
    fn modes_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("widget_ai/modes.json");
        let limits = dir.path().join("widget_ai/claude-limits.json");
        assert_eq!(load(&path, &limits), Modes::default());
        let modes = Modes {
            desktop: false,
            taskbar: true,
            position: Some((-20, 40)),
            edges: (Some(Side::Near), None),
            tools: Some(vec![Tool::Agy, Tool::Codex]),
            theme: Theme::Light,
            fast: Some(true),
            pinned: true,
        };
        save(&path, &modes).unwrap();
        assert_eq!(load(&path, &limits), modes);
    }
    #[test]
    fn tools_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let (path, limits) = (dir.path().join("modes.json"), dir.path().join("limits"));
        let tools = |text: &str| {
            fs::write(&path, text).unwrap();
            load(&path, &limits).tools
        };
        let all = Some(Tool::ALL.to_vec());
        // Files from 1.0.0, and any that cannot be used, keep showing everything.
        assert_eq!(
            tools(r#"{"desktop":true,"taskbar":false,"position":[1,2]}"#),
            all
        );
        assert_eq!(tools(r#"{"tools":[]}"#), all);
        assert_eq!(tools("bad"), all);
        assert_eq!(
            tools(r#"{"tools":["claude","codex"]}"#),
            Some(vec![Tool::Claude, Tool::Codex])
        );
        assert_eq!(
            tools(r#"{"tools":["claude","claude"]}"#),
            Some(vec![Tool::Claude])
        );
        fs::write(&path, r#"{"position":[1782,1129],"tools":["codex"]}"#).unwrap();
        let old = load(&path, &limits);
        assert_eq!((old.position, old.edges), (Some((1782, 1129)), FREE));
        assert_eq!(old.theme, Theme::Dark);
        assert!(!old.pinned);
        fs::remove_file(&path).unwrap();
        assert_eq!(load(&path, &limits).tools, None);
        fs::write(&limits, "{}").unwrap();
        assert_eq!(load(&path, &limits).tools, all);
    }
    #[test]
    fn last_widget_stays() {
        let shown = Modes {
            tools: Some(vec![Tool::Agy]),
            ..Modes::default()
        };
        let mut modes = shown.clone();
        modes.edit(|m| m.taskbar = false);
        assert!(!modes.taskbar);
        modes.edit(|m| m.desktop = false);
        assert!(modes.desktop);
        let mut modes = shown;
        modes.edit(|m| m.desktop = false);
        assert!(!modes.desktop);
        modes.edit(|m| m.taskbar = false);
        assert!(modes.taskbar);
    }
    #[test]
    fn fast_starts_from_old_link() {
        let old: Modes = serde_json::from_str(r#"{"tools":["claude"]}"#).unwrap();
        for linked in [true, false] {
            let mut modes = old.clone();
            modes.adopt_link(linked);
            assert_eq!(modes.fast, Some(linked));
            // Later runs keep the user's choice, whatever happened to the link.
            modes.adopt_link(!linked);
            assert_eq!(modes.fast, Some(linked));
        }
    }
    #[test]
    fn only_chosen_claude_is_linked() {
        let wants = |tools: Option<Vec<Tool>>, fast| {
            let modes = Modes {
                tools,
                fast,
                ..Modes::default()
            };
            modes.wants_link()
        };
        assert!(wants(Some(vec![Tool::Codex, Tool::Claude]), Some(true)));
        assert!(!wants(Some(vec![Tool::Codex]), Some(true)));
        assert!(!wants(Some(vec![Tool::Claude]), Some(false)));
        assert!(!wants(Some(vec![Tool::Claude]), None));
        assert!(!wants(None, Some(true)));
    }
    // The taskbar widget stays hidden until the tools are chosen.
    #[test]
    fn first_run_keeps_desktop() {
        let mut modes = Modes::default();
        modes.edit(|m| m.desktop = false);
        assert!(modes.desktop);
    }
    #[test]
    fn hidden_modes_open_desktop() {
        let dir = tempfile::tempdir().unwrap();
        let (path, limits) = (dir.path().join("modes.json"), dir.path().join("limits"));
        let text = r#"{"desktop":false,"taskbar":false,"position":[1,2],"tools":["agy"]}"#;
        fs::write(&path, text).unwrap();
        let expected = Modes {
            taskbar: false,
            position: Some((1, 2)),
            tools: Some(vec![Tool::Agy]),
            ..Modes::default()
        };
        assert_eq!(load(&path, &limits), expected);
    }
    // The windows load their page before `start` runs, so an empty state would ask again.
    #[test]
    fn shared_starts_with_saved_modes() {
        let dir = tempfile::tempdir().unwrap();
        let (path, limits) = (dir.path().join("modes.json"), dir.path().join("limits"));
        fs::write(&path, r#"{"desktop":false,"tools":["agy"]}"#).unwrap();
        let shared = Shared::open(&path, &limits);
        assert_eq!(shared.modes().tools, Some(vec![Tool::Agy]));
        assert!(!shared.modes().desktop);
        assert!(!shared.0.lock().unwrap().needs_save());
    }
    #[test]
    fn first_run_is_not_saved() {
        let mut current = Current::default();
        current.modes.position = Some((5, 5));
        assert!(!current.needs_save());
        current.modes.tools = Some(vec![Tool::Claude]);
        assert!(current.needs_save());
        current.saved = current.modes.clone();
        assert!(!current.needs_save());
    }
}
