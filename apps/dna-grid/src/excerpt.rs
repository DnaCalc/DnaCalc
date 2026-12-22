//! A worksheet shown for reading, whichever sheet the window is on. It has its own scroll position and window
//! of cells, selects nothing and changes nothing. Scrolling near an edge of the window drawn moves the window.

use calc_skin::WorksheetGeometry;
use calc_skin::grid::{Area, Key, Sheet};
use leptos::{prelude::*, web_sys::HtmlDivElement};

use super::{LAST_COLUMN, LAST_ROW, PAGE_COLUMNS, PAGE_ROWS, paging};

#[derive(Clone, Copy)]
pub(super) struct Excerpt {
    pub(super) sheet: Signal<Option<Sheet>>,
    /// The first row and column of the window.
    first: RwSignal<(u32, u32)>,
    pub(super) size: RwSignal<(i32, i32)>,
    /// The window in the page's table, which can be behind `first` while cells load.
    drawn: StoredValue<Option<Area>>,
    /// How far the sheet is scrolled past its first band, in painted pixels (columns, rows).
    offset: StoredValue<(f64, f64)>,
}

impl Excerpt {
    pub(super) fn new(sheet: Signal<Option<Sheet>>) -> Self {
        Self {
            sheet,
            first: RwSignal::new((1, 1)),
            size: RwSignal::new((0, 0)),
            drawn: StoredValue::new(None),
            offset: StoredValue::new((0.0, 0.0)),
        }
    }

    /// The cells to read: what fits, and room to scroll on while the next ones load.
    pub(super) fn window(self, geometry: Option<&WorksheetGeometry>) -> Option<Area> {
        let Sheet(slot, generation) = self.sheet.get()?;
        let (row, column) = self.first.get();
        let area = Area(
            Key(slot, generation, row, column),
            Key(slot, generation, (row + PAGE_ROWS - 1).min(LAST_ROW), (column + PAGE_COLUMNS - 1).min(LAST_COLUMN)),
        );
        Some(geometry.map_or(area, |geometry| paging::fill(area, geometry, self.size.get())))
    }

    /// The table shows `area` now. A new window goes under the place the person has scrolled to, before the
    /// frame is painted.
    pub(super) fn shown(self, area: Area, geometry: &WorksheetGeometry, grid: NodeRef<leptos::html::Div>) {
        let before = self.drawn.get_value();
        self.drawn.set_value(Some(area));
        if before.is_none_or(|before| before.0 == area.0) {
            return;
        }
        let geometry = geometry.clone();
        queue_microtask(move || {
            let Some(grid) = grid.try_get_untracked().flatten() else { return };
            let Some((x, y)) = self.offset.try_get_value() else { return };
            let axes = Axes::of(&grid, &geometry, area);
            grid.set_scroll_left((x - axes.columns.before).round() as i32);
            grid.set_scroll_top((y - axes.rows.before).round() as i32);
        });
    }

    pub(super) fn scrolled(self, grid: &HtmlDivElement, geometry: &WorksheetGeometry) {
        let Some(area) = self.drawn.get_value() else { return };
        let axes = Axes::of(grid, geometry, area);
        let x = axes.columns.before + f64::from(grid.scroll_left().max(0));
        let y = axes.rows.before + f64::from(grid.scroll_top().max(0));
        self.offset.set_value((x, y));
        let (width, height) = (f64::from(grid.client_width()), f64::from(grid.client_height()));
        if !axes.rows.near_an_edge(y, height, 0.25) && !axes.columns.near_an_edge(x, width, 0.1) {
            return;
        }
        self.surround(&axes, (x, y), (width, height));
    }

    /// Asks for the window around the body at this place. False when it is the window already asked for.
    fn surround(self, axes: &Axes, (x, y): (f64, f64), (width, height): (f64, f64)) -> bool {
        let next = (axes.row_at(y - 0.5 * height), axes.column_at(x - 0.25 * width));
        let moves = self.first.get_untracked() != next;
        if moves {
            self.first.set(next);
        }
        moves
    }

    /// Scrolls by a key: a cell, a screen, or to the start of the sheet. False for a key that does not scroll.
    pub(super) fn key(self, key: &str, ctrl: bool, grid: &HtmlDivElement, geometry: &WorksheetGeometry) -> bool {
        let Some(area) = self.drawn.get_value() else { return false };
        let axes = Axes::of(grid, geometry, area);
        let (width, height) = (f64::from(grid.client_width()), f64::from(grid.client_height()));
        let (x, y) = self.offset.get_value();
        let screen = (height - axes.pinned).max(axes.measures.row_height);
        let to = match (key, ctrl) {
            ("PageDown", false) => (x, y + screen),
            ("PageUp", false) => (x, y - screen),
            ("ArrowDown", false) => (x, y + axes.measures.row_height),
            ("ArrowUp", false) => (x, y - axes.measures.row_height),
            ("ArrowRight", false) => (x + axes.measures.col_width, y),
            ("ArrowLeft", false) => (x - axes.measures.col_width, y),
            ("Home", true) => (0.0, 0.0),
            ("Home", false) => (0.0, y),
            _ => return false,
        };
        let to = (
            to.0.clamp(0.0, (axes.columns.end - width).max(0.0)),
            to.1.clamp(0.0, (axes.rows.end - height).max(0.0)),
        );
        self.offset.set_value(to);
        // A window that has yet to come goes under the new place when it is drawn.
        if !self.surround(&axes, to, (width, height)) && self.drawn.get_value().is_some_and(|area| (area.0.2, area.0.3) == self.first.get_untracked()) {
            grid.set_scroll_left((to.0 - axes.columns.before).round() as i32);
            grid.set_scroll_top((to.1 - axes.rows.before).round() as i32);
        }
        true
    }
}

/// One axis of the window drawn, in painted pixels from the first band that scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    before: f64,
    after: f64,
    /// Where the sheet ends.
    end: f64,
}

impl Span {
    /// Whether a body of this size at `offset` is within `margin` of itself from an edge that has more past it.
    fn near_an_edge(self, offset: f64, size: f64, margin: f64) -> bool {
        (self.before > 0.0 && offset - self.before < margin * size)
            || (self.after < self.end && self.after - (offset + size) < margin * size)
    }
}

struct Axes {
    measures: calc_skin::metrics::GridMetrics,
    column_scale: f64,
    /// The first row and column that scroll, after the frozen panes.
    scrolling: (u32, u32),
    /// The height of the headings and the frozen rows.
    pinned: f64,
    rows: Span,
    columns: Span,
}

impl Axes {
    fn of(grid: &HtmlDivElement, geometry: &WorksheetGeometry, area: Area) -> Self {
        let mut measures = super::display_metrics(geometry);
        paging::measure_rows(grid, geometry, &mut measures);
        Self::measured(measures, geometry, area)
    }

    fn measured(measures: calc_skin::metrics::GridMetrics, geometry: &WorksheetGeometry, Area(first, last): Area) -> Self {
        let column_scale = super::column_display_scale(geometry.show_formulas);
        let scrolling = (geometry.frozen_rows.min(PAGE_ROWS) + 1, geometry.frozen_columns.min(PAGE_COLUMNS) + 1);
        let row = |row| measures.row_start(row) - measures.row_start(scrolling.0);
        let column = |column| (measures.col_start(column) - measures.col_start(scrolling.1)) * column_scale;
        let rows = Span { before: row(first.2.max(scrolling.0)), after: row(last.2 + 1), end: row(LAST_ROW + 1) };
        let columns = Span { before: column(first.3.max(scrolling.1)), after: column(last.3 + 1), end: column(LAST_COLUMN + 1) };
        let pinned = measures.header_h + measures.row_start(scrolling.0) - measures.row_start(1);
        Self { measures, column_scale, scrolling, pinned, rows, columns }
    }

    fn row_at(&self, offset: f64) -> u32 {
        first_band(self.scrolling.0, offset, |offset| {
            self.measures.row_at(self.measures.row_start(self.scrolling.0) + offset, LAST_ROW)
        })
    }

    fn column_at(&self, offset: f64) -> u32 {
        first_band(self.scrolling.1, offset, |offset| {
            self.measures.col_at(self.measures.col_start(self.scrolling.1) + offset / self.column_scale, LAST_COLUMN)
        })
    }
}

/// The band at `offset`. At the start of what scrolls the window begins with the frozen panes, at 1.
fn first_band(scrolling: u32, offset: f64, at: impl Fn(f64) -> u32) -> u32 {
    if offset <= 0.0 { 1 } else { at(offset).max(scrolling) }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_aj4f3__the_window_moves_near_its_own_edges_and_not_at_the_sheets() {
        let geometry: WorksheetGeometry = serde_json::from_value(serde_json::json!({
            "rows": [], "columns": [], "default_row_height": 15.0, "default_column_width": 8.43, "default_digit_px": 7.0,
            "merges": [], "frozen_rows": 2, "frozen_columns": 0, "zoom": 100, "show_grid_lines": null,
        })).unwrap();
        let measures = super::super::display_metrics(&geometry);
        let height = measures.row_height;
        let axes = |first, last| Axes::measured(measures.clone(), &geometry, Area(Key(1, 1, first, 1), Key(1, 1, last, 18)));
        // From the top: nothing lies before, and the end of the window is near only at its own end.
        let top = axes(1, 40);
        assert_eq!((top.rows.before, top.rows.after), (0.0, 38.0 * height));
        assert!(!top.rows.near_an_edge(0.0, 10.0 * height, 0.25));
        assert!(top.rows.near_an_edge(26.0 * height, 10.0 * height, 0.25));
        // Further down there is an edge above as well.
        let middle = axes(43, 80);
        assert_eq!(middle.rows.before, 40.0 * height);
        assert!(middle.rows.near_an_edge(41.0 * height, 10.0 * height, 0.25));
        assert!(!middle.rows.near_an_edge(50.0 * height, 10.0 * height, 0.25));
        let bottom = axes(LAST_ROW - 40, LAST_ROW);
        assert!(!bottom.rows.near_an_edge(bottom.rows.end - 10.0 * height, 10.0 * height, 0.25));
        // The first window holds the frozen rows; a later one starts at a row that scrolls.
        assert_eq!((top.row_at(-5.0), top.row_at(0.5 * height), top.row_at(10.0 * height)), (1, 3, 13));
    }
}
