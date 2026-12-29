use serde::{Deserialize, Serialize};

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

/// Left and top are `Near`, right and bottom are `Far`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Near,
    Far,
}
/// The sides a window is snapped to: horizontal, then vertical.
pub type Edges = (Option<Side>, Option<Side>);

/// Where windows may go on one monitor, and the space a snapped window keeps from its edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub rect: Rect,
    pub gap: i32,
}
impl Area {
    fn axes(self, size: Size) -> (Axis, Axis) {
        let Rect {
            left,
            top,
            right,
            bottom,
        } = self.rect;
        (
            Axis::new(left, right, size.width, self.gap),
            Axis::new(top, bottom, size.height, self.gap),
        )
    }
}

/// The positions a window can take along one direction.
struct Axis {
    low: i32,
    high: i32,
    /// `None` when there is no room to keep the space on both sides.
    snapped: Option<(i32, i32)>,
    gap: i32,
}
impl Axis {
    fn new(start: i32, end: i32, length: i32, gap: i32) -> Self {
        let (low, high) = (start, end - length);
        let snapped = (high - gap >= low + gap).then_some((low + gap, high - gap));
        Self {
            low,
            high,
            snapped,
            gap,
        }
    }
    fn clamp(&self, at: i32) -> i32 {
        at.min(self.high).max(self.low)
    }
    /// Past an edge the distance is negative, so the window stays snapped instead of leaving.
    fn snap(&self, at: i32) -> i32 {
        let Some((first, last)) = self.snapped else {
            return self.clamp(at);
        };
        let (near, far) = (at - first, last - at);
        if far <= self.gap && far <= near {
            last
        } else if near <= self.gap {
            first
        } else {
            at
        }
    }
    fn side(&self, at: i32) -> Option<Side> {
        let (first, last) = self.snapped?;
        if at == last {
            Some(Side::Far)
        } else {
            (at == first).then_some(Side::Near)
        }
    }
    fn place(&self, at: i32, side: Option<Side>) -> i32 {
        match (side, self.snapped) {
            (Some(Side::Near), Some((first, _))) => first,
            (Some(Side::Far), Some((_, last))) => last,
            _ => self.clamp(at),
        }
    }
}

/// Where a window dragged to `free` goes.
pub fn snap(free: (i32, i32), size: Size, area: Area) -> (i32, i32) {
    let (x, y) = area.axes(size);
    (x.snap(free.0), y.snap(free.1))
}

pub fn edges(at: (i32, i32), size: Size, area: Area) -> Edges {
    let (x, y) = area.axes(size);
    (x.side(at.0), y.side(at.1))
}

/// Puts a window back on its snapped sides, or just inside the area.
pub fn place(at: (i32, i32), edges: Edges, size: Size, area: Area) -> (i32, i32) {
    let (x, y) = area.axes(size);
    (x.place(at.0, edges.0), y.place(at.1, edges.1))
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
    const SIZE: Size = Size {
        width: 200,
        height: 100,
    };
    fn area(width: i32) -> Area {
        Area {
            rect: rect(0, 0, width, 800),
            gap: 16,
        }
    }
    #[test]
    fn snaps_to_every_edge() {
        for (free, snapped) in [
            ((32, 300), (16, 300)),
            ((33, 300), (33, 300)),
            ((768, 300), (784, 300)),
            ((767, 300), (767, 300)),
            ((400, 32), (400, 16)),
            ((400, 668), (400, 684)),
            ((30, 670), (16, 684)),
        ] {
            assert_eq!(snap(free, SIZE, area(1000)), snapped, "{free:?}");
        }
    }
    #[test]
    fn stays_inside_past_the_edge() {
        assert_eq!(snap((-500, 300), SIZE, area(1000)), (16, 300));
        assert_eq!(snap((2000, 2000), SIZE, area(1000)), (784, 684));
    }
    #[test]
    fn tight_area() {
        let x = |free, width| snap((free, 300), SIZE, area(width)).0;
        assert_eq!([x(15, 240), x(20, 240), x(25, 240)], [16, 24, 24]);
        assert_eq!([x(-5, 210), x(5, 210), x(30, 210)], [0, 5, 10]);
        assert_eq!([x(-60, 150), x(40, 150)], [0, 0]);
    }
    #[test]
    fn edges_come_from_position() {
        let at = |x, y, width| edges((x, y), SIZE, area(width));
        assert_eq!(at(784, 684, 1000), (Some(Side::Far), Some(Side::Far)));
        assert_eq!(at(16, 300, 1000), (Some(Side::Near), None));
        assert_eq!(at(783, 300, 1000), (None, None));
        assert_eq!(at(16, 300, 210), (None, None));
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
