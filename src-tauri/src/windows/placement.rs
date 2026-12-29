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

/// The left end of the taskbar if the mini window fits there, otherwise the widest gap.
pub fn available_gap(bar: Rect, controls: &[Rect], dpi: u32) -> Option<Rect> {
    let mut spans: Vec<_> = controls
        .iter()
        .filter(|r| r.width() > 0 && r.bottom > bar.top && r.top < bar.bottom)
        .map(|r| (r.left.max(bar.left), r.right.min(bar.right)))
        .filter(|(a, b)| a < b)
        .collect();
    if spans.is_empty() {
        return None;
    }
    spans.sort_unstable();
    let mut end = bar.left;
    let mut best = Rect::default();
    for (left, right) in spans.into_iter().chain([(bar.right, bar.right)]) {
        let gap = Rect {
            left: end,
            right: left,
            ..bar
        };
        if end == bar.left {
            if gap.width() >= 74 * dpi as i32 / 96 {
                return Some(gap);
            }
        } else if gap.width() > best.width() {
            best = gap;
        }
        end = end.max(right);
    }
    (best.width() > 0).then_some(best)
}

pub fn place_mini(bar: Rect, monitor: Rect, available: Rect, dpi: u32) -> Option<Rect> {
    if dpi == 0 || !monitor.contains(bar) || !bar.contains(available) || bar.width() <= bar.height()
    {
        return None;
    }
    let scale = |n: i32| (n * dpi as i32 + 48) / 96;
    let height = scale(36);
    if available.width() < scale(58) || available.height() < height {
        return None;
    }
    let (width, right) = if available.width() >= scale(104) {
        (scale(96), available.right - scale(4))
    } else {
        // Clock-sized text needs more than the usual 58px gap, so use the blank padding inside the
        // buttons on both sides, up to 6px each.
        let width = scale(70);
        let overlap = (width - available.width()).max(0) / 2;
        (width, available.right + overlap)
    };
    let right = if available.left == bar.left {
        bar.left + scale(4) + width
    } else {
        right
    };
    let top = available.top + (available.height() - height) / 2;
    Some(Rect {
        left: right - width,
        top,
        right,
        bottom: top + height,
    })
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
        let gap = rect(-460, 1020, -180, 1080);
        for dpi in [120, 144] {
            let placed = place_mini(bar, monitor, gap, dpi).unwrap();
            assert!(placed.left >= gap.left && placed.right <= gap.right);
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
    fn hidden_or_no_space() {
        let monitor = rect(0, 0, 1920, 1080);
        let bar = rect(0, 1032, 1920, 1080);
        assert!(place_mini(bar, monitor, rect(0, 1032, 40, 1080), 96).is_none());
        assert!(place_mini(rect(0, 1079, 1920, 1127), monitor, bar, 96).is_none());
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
    fn left_end_first() {
        let bar = rect(0, 1392, 2560, 1440);
        let place = |start: i32, end: i32| {
            let controls = [rect(start, 1392, end, 1440), rect(2054, 1392, 2560, 1440)];
            let gap = available_gap(bar, &controls, 96)?;
            place_mini(bar, bar, gap, 96).map(|m| (m.left, m.right))
        };
        // Wider gaps on the right do not matter once the left end fits.
        assert_eq!(place(300, 1500), Some((4, 100)));
        assert_eq!(place(74, 1900), Some((4, 74)));
        // A full taskbar leaves 31px on the left and 58px on the right.
        assert_eq!(place(31, 1996), Some((1990, 2060)));
        assert_eq!(place(73, 1990), Some((1987, 2057)));
    }
    #[test]
    fn gap_avoids_buttons() {
        let bar = rect(0, 1392, 2560, 1440);
        let controls = [rect(0, 1392, 1770, 1440), rect(2047, 1392, 2560, 1440)];
        let gap = available_gap(bar, &controls, 96).unwrap();
        assert_eq!((gap.left, gap.right), (1770, 2047));
        assert!(available_gap(bar, &[], 96).is_none());
        let narrow = rect(1989, 1392, 2047, 1440);
        let mini = place_mini(bar, rect(0, 0, 2560, 1440), narrow, 96).unwrap();
        assert_eq!((mini.left, mini.right), (1983, 2053));
        let mini = place_mini(
            bar,
            rect(0, 0, 2560, 1440),
            rect(1900, 1392, 1990, 1440),
            96,
        );
        assert_eq!(mini.map(|m| (m.left, m.right)), Some((1920, 1990)));
    }
}
