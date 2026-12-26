//! How large a custom task pane is, as Excel 16.0.20729.20116 answers it (dc-3s093; measured at 100 % scaling).
//!
//! A docked pane has one size of its own, its depth: the width at the left or right, the height at the top or bottom. It
//! keeps that when it goes to another edge. The other side is as long as the window has room. A floating pane has two
//! sizes of its own.

/// `MsoCTPDockPosition`.
pub(crate) const DOCK_LEFT: i32 = 0;
pub(crate) const DOCK_TOP: i32 = 1;
pub(crate) const DOCK_RIGHT: i32 = 2;
pub(crate) const DOCK_BOTTOM: i32 = 3;
pub(crate) const DOCK_FLOATING: i32 = 4;

/// The depth of a pane that is shown without one.
const FIRST: i32 = 216;
const FIRST_FLOATING: (i32, i32) = (216, 242);
const LEAST: i32 = 80;

/// Where a pane is. `dock` is `MsoCTPDockPosition` and `restrict` `MsoCTPDockPositionRestrict`.
///
/// `width` is the depth of a pane at the left or right, `height` that of one at the top or bottom, 0 before it has one. The
/// other is not the pane's to say then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanePlace {
    pub visible: bool,
    pub dock: i32,
    pub restrict: i32,
    pub width: i32,
    pub height: i32,
}

/// A place, and what the pane keeps of the ones before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sized {
    pub place: PanePlace,
    depth: i32,
    floating: (i32, i32),
    /// It has been shown.
    laid_out: bool,
}

/// Its width, or its height, follows the window and can't be set.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Follows;

impl Sized {
    /// Excel's own start: docked right, not shown, without a size.
    pub fn new() -> Self {
        let place = PanePlace { visible: false, dock: DOCK_RIGHT, restrict: 0, width: 0, height: FIRST_FLOATING.1 };
        Self { place, depth: 0, floating: FIRST_FLOATING, laid_out: false }
    }

    fn flat(&self) -> bool {
        matches!(self.place.dock, DOCK_TOP | DOCK_BOTTOM)
    }

    fn floats(&self) -> bool {
        self.place.dock == DOCK_FLOATING
    }

    /// `Width` and `Height`, where the window has `room` for a pane.
    pub fn size(&self, room: Option<(i32, i32)>) -> (i32, i32) {
        let (width, height) = room.filter(|_| self.laid_out).unwrap_or_default();
        if self.floats() {
            self.floating
        } else if self.flat() {
            (width, self.depth)
        } else {
            (self.depth, height)
        }
    }

    pub fn show(&mut self, visible: bool) {
        self.place.visible = visible;
        if visible {
            self.laid_out = true;
            if self.depth == 0 {
                self.depth = FIRST;
            }
        }
        self.settle();
    }

    pub fn dock(&mut self, dock: i32) {
        self.place.dock = dock;
        self.settle();
    }

    /// `screen` is how wide the screen is.
    pub fn set_width(&mut self, width: i32, screen: Option<i32>) -> Result<(), Follows> {
        if self.floats() {
            self.floating.0 = width.max(0);
        } else if self.flat() {
            return Err(Follows);
        } else {
            // Excel answers 976 in windows from 584 to 1,920 wide, on a screen 1,920 wide. The control is then 960 wide.
            // That this is half the screen and a frame of 16 is a guess from that one screen.
            let most = screen.map_or(i32::MAX, |screen| (screen / 2 + 16).max(LEAST));
            self.depth = width.clamp(LEAST, most);
        }
        self.settle();
        Ok(())
    }

    pub fn set_height(&mut self, height: i32) -> Result<(), Follows> {
        if self.floats() {
            self.floating.1 = height.max(0);
        } else if self.flat() {
            self.depth = height.max(0);
        } else {
            return Err(Follows);
        }
        self.settle();
        Ok(())
    }

    /// The person put it at `place`.
    pub fn put(&mut self, place: PanePlace) {
        self.place = place;
        if self.floats() {
            self.floating = (place.width, place.height);
        } else {
            self.depth = if self.flat() { place.height } else { place.width };
        }
        self.show(place.visible);
    }

    fn settle(&mut self) {
        self.place.width = if self.floats() { self.floating.0 } else { self.depth };
        self.place.height = if self.flat() { self.depth } else { self.floating.1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The PC's file pane-sizes-excel.txt, in its order. Its window was 1,397 by 683.
    #[test]
    fn dc_3s093_a_pane_has_the_sizes_that_excel_gives_it() {
        let (room, screen) = (Some((1397, 683)), Some(1920));
        let mut pane = Sized::new();
        assert_eq!((pane.size(room), pane.place.visible, pane.place.dock), ((0, 0), false, DOCK_RIGHT));
        pane.show(true);
        assert_eq!(pane.size(room), (216, 683));
        for (set, width) in [(200, 200), (400, 400), (50, 80), (0, 80), (-5, 80), (300, 300)] {
            pane.set_width(set, screen).unwrap();
            assert_eq!(pane.size(room), (width, 683));
        }
        pane.set_width(5000, screen).unwrap();
        assert_eq!(pane.size(room).0, 976);
        pane.set_width(5000, screen).unwrap();
        assert_eq!(pane.size(Some((784, 683))).0, 976);
        assert_eq!(pane.set_height(200), Err(Follows));
        pane.dock(DOCK_LEFT);
        pane.set_width(350, screen).unwrap();
        assert_eq!(pane.set_height(180), Err(Follows));
        pane.dock(DOCK_TOP);
        assert_eq!(pane.size(room), (1397, 350));
        assert_eq!(pane.set_width(350, screen), Err(Follows));
        pane.set_height(180).unwrap();
        assert_eq!(pane.size(room), (1397, 180));
        pane.dock(DOCK_RIGHT);
        assert_eq!(pane.size(room), (180, 683));
        pane.set_width(350, screen).unwrap();
        pane.dock(DOCK_BOTTOM);
        assert_eq!(pane.size(room), (1397, 350));
        assert_eq!(pane.place.height, 350);
        pane.set_height(180).unwrap();
        pane.dock(DOCK_FLOATING);
        assert_eq!(pane.size(room), (216, 242));
        pane.set_width(350, screen).unwrap();
        assert_eq!(pane.size(room), (350, 242));
        pane.set_height(180).unwrap();
        pane.show(false);
        pane.set_width(250, screen).unwrap();
        assert_eq!(pane.size(room), (250, 180));
        assert_eq!(pane.place, PanePlace { visible: false, dock: DOCK_FLOATING, restrict: 0, width: 250, height: 180 });
    }

    #[test]
    fn a_width_set_before_the_pane_is_shown_stays_and_so_does_the_persons() {
        let mut pane = Sized::new();
        pane.set_width(320, Some(1920)).unwrap();
        pane.show(true);
        assert_eq!(pane.size(Some((1397, 683))), (320, 683));
        pane.put(PanePlace { width: 410, ..pane.place });
        assert_eq!(pane.size(None), (410, 0));
        pane.dock(DOCK_TOP);
        pane.put(PanePlace { width: 0, height: 120, ..pane.place });
        assert_eq!(pane.size(Some((900, 500))), (900, 120));
        pane.put(PanePlace { width: 410, height: 120, dock: DOCK_RIGHT, ..pane.place });
        pane.dock(DOCK_FLOATING);
        pane.put(PanePlace { width: 300, height: 200, ..pane.place });
        pane.dock(DOCK_RIGHT);
        assert_eq!(pane.size(Some((900, 500))), (410, 500));
    }
}
