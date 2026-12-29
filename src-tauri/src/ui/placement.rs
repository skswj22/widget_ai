#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[derive(Clone, Copy, Debug)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn width(self) -> i32 {
        self.right - self.left
    }
    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(self, other: Rect) -> bool {
        other.left >= self.left
            && other.right <= self.right
            && other.top >= self.top
            && other.bottom <= self.bottom
    }
}

/// Fixed beside the notification area, whose left edge is `tray`. A full taskbar leaves 58px there,
/// so the window also covers 6px of blank padding inside the buttons on both sides.
pub fn place_mini(bar: Rect, monitor: Rect, tray: i32, dpi: u32) -> Option<Rect> {
    let scale = |n: i32| (n * dpi as i32 + 48) / 96;
    let height = scale(36);
    let right = tray + scale(6);
    let top = bar.top + (bar.height() - height) / 2;
    let mini = Rect {
        left: right - scale(70),
        top,
        right,
        bottom: top + height,
    };
    (dpi > 0 && monitor.contains(bar) && bar.contains(mini)).then_some(mini)
}

// The desktop also spans the monitor, but the taskbar stays in front of it.
pub fn is_fullscreen(front: Rect, monitor: Rect, class: &str) -> bool {
    front.contains(monitor) && !matches!(class, "Progman" | "WorkerW")
}

pub fn place_popup(anchor: Rect, work_area: Rect, size: Size) -> Rect {
    let w = size.width.min(work_area.width()).max(0);
    let h = size.height.min(work_area.height()).max(0);
    let left = (anchor.right - w).clamp(work_area.left, work_area.right - w);
    let top = if anchor.top >= work_area.bottom {
        work_area.bottom - h
    } else {
        work_area.top
    };
    Rect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

#[derive(Default)]
pub struct Placement(Option<Rect>);
impl Placement {
    pub fn update(&mut self, next: Option<Rect>) -> bool {
        if self.0 == next {
            return false;
        }
        self.0 = next;
        true
    }
    pub fn invalidate(&mut self) {
        self.0 = None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }
    #[test]
    fn placement_scaled_secondary() {
        let monitor = rect(-1920, 0, 0, 1080);
        let bar = rect(-1920, 1020, 0, 1080);
        for dpi in [120, 144] {
            let placed = place_mini(bar, monitor, -180, dpi).unwrap();
            assert!(placed.right > -180 && placed.width() > 70);
            let popup = place_popup(
                placed,
                rect(-1920, 0, 0, 1020),
                Size {
                    width: 600,
                    height: 500,
                },
            );
            assert!(popup.right <= 0 && popup.bottom <= 1020);
        }
    }
    #[test]
    fn hidden_taskbar() {
        let monitor = rect(0, 0, 1920, 1080);
        assert!(place_mini(rect(0, 1079, 1920, 1127), monitor, 1500, 96).is_none());
    }
    #[test]
    fn hidden_behind_fullscreen() {
        let monitor = rect(0, 0, 1920, 1080);
        assert!(is_fullscreen(monitor, monitor, "Chrome_WidgetWin_1"));
        assert!(!is_fullscreen(monitor, monitor, "WorkerW"));
        assert!(!is_fullscreen(rect(-8, -8, 1928, 1040), monitor, "Notepad"));
        assert!(!is_fullscreen(rect(1920, 0, 3840, 1080), monitor, "mpv"));
    }
    #[test]
    fn explorer_restart() {
        let mut state = Placement::default();
        let next = rect(0, 0, 100, 48);
        assert!(state.update(Some(next)));
        assert!(!state.update(Some(next)));
        state.invalidate();
        assert!(state.update(Some(next)));
        assert!(!state.update(Some(next)));
    }
    #[test]
    fn fixed_beside_tray() {
        let bar = rect(0, 1392, 2560, 1440);
        let place = |tray| place_mini(bar, bar, tray, 96);
        assert_eq!(place(2054), Some(rect(1990, 1398, 2060, 1434)));
        assert_eq!(place(2150), Some(rect(2086, 1398, 2156, 1434)));
        assert!(place(0).is_none());
    }
}
