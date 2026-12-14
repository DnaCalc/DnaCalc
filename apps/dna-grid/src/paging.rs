//! Worksheet paging uses the visible body of the worksheet, beyond its pinned headings and panes.
use calc_skin::{
    WorkbookId, WorksheetGeometry,
    grid::{Area, Direction, Key, Sheet},
    metrics::{GridMetrics, Sizes},
};
use dna_kit::{Live, Session, ViewCommand};
use leptos::{
    leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast,
    web_sys::HtmlElement,
};

#[derive(Clone, Copy, PartialEq)]
struct Page {
    workbook: WorkbookId,
    area: Area,
    scroll: (f64, f64),
    stationary: Option<Key>,
}

impl Page {
    fn painted_scroll(self) -> (i32, i32) {
        (self.scroll.0.round() as i32, self.scroll.1.round() as i32)
    }

    fn apply(self, grid: &HtmlElement) {
        align_pinned_rows(grid);
        let (left, top) = self.painted_scroll();
        grid.set_scroll_left(left);
        grid.set_scroll_top(top);
    }
}

#[derive(Clone, Copy, Default)]
struct Paging {
    current: RwSignal<Option<Page>>,
    pending: RwSignal<Option<Page>>,
    /// The timer of the scroll report waiting for the scroll to settle.
    settling: RwSignal<Option<leptos::leptos_dom::helpers::TimeoutHandle>>,
    /// The sheet whose window the runtime was last asked about: a reload asks once per workbook sheet.
    asked: RwSignal<Option<(WorkbookId, Sheet)>>,
}

/// The window the grid last drew, with its workbook: a cell still inside it keeps it.
#[derive(Clone, Copy, Default)]
struct Drawn(StoredValue<Option<(WorkbookId, Area)>>);

fn holds(area: Area, at: Key) -> bool {
    at.cell().is_some_and(|cell| area.area().is_some_and(|area| area.contains(cell)))
}

/// The window the grid shows for the active cell `at`: the page the last paging key or the
/// restored scroll chose, else the window already drawn while it holds `at`, else the page of `at`;
/// each filled out to the grid's size. Paging, scroll reports and Freeze Panes read the same one.
pub(super) fn projected(session: Session, at: Key) -> Area {
    let workbook = session.stamp().map(|stamp| stamp.workbook);
    let viewport = session.local::<Paging>().current.get();
    let paged = viewport
        .filter(|page| workbook == Some(page.workbook) && (page.stationary == Some(at) || holds(page.area, at)))
        .map(|page| page.area);
    let drawn = || {
        session.local::<Drawn>().0.get_value()
            .filter(|(shown, area)| workbook == Some(*shown) && holds(*area, at))
            .map(|(_, area)| area)
    };
    fill_viewport(session, paged.or_else(drawn).unwrap_or_else(|| super::page_of(at)))
}

/// [`projected`], recorded as the window drawn.
pub(super) fn draw(session: Session, at: Key) -> Area {
    let area = projected(session, at);
    if let Some(stamp) = session.stamp() {
        session.local::<Drawn>().0.set_value(Some((stamp.workbook, area)));
    }
    area
}

/// Extends `area` from its first cell over the grid's client size, as Excel's window shows every
/// row and column that fits (Windows, 2026-12-11: a 1280 px window stopped at column R and left its
/// last row blank), within the cells one page request may ask for.
fn fill_viewport(session: Session, area: Area) -> Area {
    let Area(first, last) = area;
    let (width, height) = session.local::<super::GridViewport>().0.get();
    let Live::Ready(answer) = session.worksheet_geometry() else {
        return area;
    };
    let geometry = answer.body;
    let measures = super::worksheet_metrics(&geometry).scaled(super::worksheet_display_zoom(geometry.zoom));
    let scale = super::column_display_scale(geometry.show_formulas);
    let rows = measures.row_at(measures.row_start(first.2) + f64::from(height.max(0)), super::LAST_ROW);
    let columns = measures.col_at(measures.col_start(first.3) + f64::from(width.max(0)) / scale, super::LAST_COLUMN);
    let (mut last_row, mut last_column) = (last.2.max(rows), last.3.max(columns));
    let budget = dna_kit::PAGE_BUDGET.cells;
    let span = |first: u32, last: u32| u64::from(last - first + 1);
    if span(first.2, last_row) * span(first.3, last_column) > budget {
        let fit = (budget / span(first.3, last_column)).max(1) as u32;
        last_row = last.2.max(first.2 + fit - 1).min(last_row);
    }
    if span(first.2, last_row) * span(first.3, last_column) > budget {
        let fit = (budget / span(first.2, last_row)).max(1) as u32;
        last_column = last.3.max(first.3 + fit - 1).min(last_column);
    }
    Area(first, Key(last.0, last.1, last_row, last_column))
}

pub(super) fn restore(session: Session, area: Area) {
    let viewport = session.local::<Paging>();
    if let Some(page) = viewport
        .pending
        .get_untracked()
        .filter(|page| fill_viewport(session, page.area) == area)
    {
        request_animation_frame(move || {
            if viewport.pending.try_get_untracked().flatten() != Some(page)
                || !session
                    .stamp()
                    .is_some_and(|stamp| stamp.workbook == page.workbook)
            {
                return;
            }
            if let Some(grid) = session
                .local::<super::autofit::GridElement>()
                .0
                .get_untracked()
            {
                page.apply(&grid);
                viewport.pending.try_set(None);
            }
        });
    }
}

fn align_pinned_rows(grid: &HtmlElement) {
    let Some(head) = grid.query_selector("thead").ok().flatten() else {
        return;
    };
    let mut top = head.get_bounding_client_rect().height();
    let mut row = grid
        .query_selector("tbody")
        .ok()
        .flatten()
        .and_then(|body| body.first_element_child());
    while let Some(element) = row {
        let mut cell = element.first_element_child();
        if !cell
            .as_ref()
            .is_some_and(|cell| cell.matches(".dna-frozen-row").unwrap_or(false))
        {
            break;
        }
        let inset = format!("{top}px");
        while let Some(child) = cell {
            if let Some(cell) = child.dyn_ref::<HtmlElement>() {
                let _ = cell.style().set_property("inset-block-start", &inset);
            }
            cell = child.next_element_sibling();
        }
        top += element.get_bounding_client_rect().height();
        row = element.next_element_sibling();
    }
}

#[derive(Clone, Copy)]
enum Axis {
    Row,
    Column,
}

#[derive(Clone, Copy)]
enum Distance {
    Band,
    Viewport,
}

#[derive(Clone, Copy)]
struct BandMeasurement<'a> {
    axis: Axis,
    measures: &'a GridMetrics,
    column_scale: f64,
    first: u32,
    freeze: u32,
    limit: u32,
    initial_bands: u32,
}

impl BandMeasurement<'_> {
    fn start(self, band: u32) -> f64 {
        match self.axis {
            Axis::Row => self.measures.row_start(band),
            Axis::Column => self.measures.col_start(band) * self.column_scale,
        }
    }

    fn at(self, offset: f64) -> u32 {
        match self.axis {
            Axis::Row => self.measures.row_at(offset, self.limit),
            Axis::Column => self.measures.col_at(offset / self.column_scale, self.limit),
        }
    }

    fn visible(self, band: u32, forward: bool) -> u32 {
        match self.axis {
            Axis::Row => self.measures.visible_row(band, forward, self.limit),
            Axis::Column => self.measures.visible_col(band, forward, self.limit),
        }
    }

    fn project(
        self,
        client: i32,
        heading: i32,
        offset: f64,
        active: u32,
        forward: bool,
        distance: Distance,
    ) -> Option<(u32, u32, f64, u32)> {
        let first_scrolling = self.freeze.saturating_add(1).min(self.limit);
        let origin = self.start(first_scrolling);
        let available = f64::from(client.saturating_sub(heading)) - origin;
        if available < 1.0 {
            return None;
        }
        let maximum = (self.start(self.limit + 1) - available).max(origin);
        let current = (self.start(self.first.max(first_scrolling)) + offset).clamp(origin, maximum);
        let before = self.at(current).max(first_scrolling);
        let desired = match distance {
            Distance::Viewport => current + if forward { available } else { -available },
            Distance::Band => {
                let neighbor = if forward {
                    before.saturating_add(1)
                } else {
                    before.saturating_sub(1)
                };
                self.start(self.visible(neighbor.clamp(first_scrolling, self.limit), forward))
            }
        }
        .clamp(origin, maximum);
        let first = self.at(desired).max(first_scrolling);
        let last = first
            .saturating_add(self.initial_bands - 1)
            .max(self.at(desired + available))
            .min(self.limit);
        let relative = self.start(active) - self.start(before);
        let active = self.at(self.start(first) + relative).clamp(first, last);
        let active = self.visible(active, forward).clamp(first, last);
        let residual = desired - self.start(first);
        Some((first, last, residual, active))
    }
}

/// The browser can raise a short row to the line height of its cells. Use the
/// painted minimum for paging, with the workbook's taller and hidden bands intact.
fn measure_rows(grid: &HtmlElement, geometry: &WorksheetGeometry, measures: &mut GridMetrics) {
    let mut row = grid
        .query_selector("tbody")
        .ok()
        .flatten()
        .and_then(|body| body.first_element_child());
    let mut minimum = f64::INFINITY;
    while let Some(element) = row {
        let index = element
            .get_attribute("aria-rowindex")
            .and_then(|index| index.parse::<u32>().ok());
        if index.is_some_and(|index| measures.height(index) == measures.row_height) {
            minimum = minimum.min(element.get_bounding_client_rect().height());
        }
        row = element.next_element_sibling();
    }
    if minimum.is_finite() && minimum > measures.row_height {
        measures.rows = Sizes::new(
            minimum,
            geometry.rows.iter().map(|&(index, _, _)| {
                let authored = measures.height(index);
                let displayed = if authored == 0.0 {
                    authored
                } else {
                    authored.max(minimum)
                };
                (index, displayed)
            }),
        );
        measures.row_height = minimum;
    }
}

pub(super) fn scroll_band(session: Session, direction: Direction) -> Result<(), String> {
    let (axis, forward) = match direction {
        Direction::Up => (Axis::Row, false),
        Direction::Down => (Axis::Row, true),
        Direction::Left => (Axis::Column, false),
        Direction::Right => (Axis::Column, true),
    };
    pan(session, axis, forward, Distance::Band, false)
}

fn pan(session: Session, axis: Axis, forward: bool, distance: Distance, extend: bool) -> Result<(), String> {
    let at = session.active().ok_or("Select a worksheet cell first.")?;
    let workbook = session
        .stamp()
        .ok_or("The workbook is unavailable.")?
        .workbook;
    let geometry = match session.worksheet_geometry() {
        Live::Ready(answer) => answer.body,
        Live::Refused(reason) => {
            session.refuse(reason);
            return Ok(());
        }
        _ => return Err("The worksheet geometry is still loading.".into()),
    };
    let grid = session
        .local::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open the worksheet grid first.")?;
    let drawn = projected(session, at);
    let Area(first, last) = drawn;
    let model = session.local::<Paging>();
    let matches = |page: &Page| page.workbook == workbook && fill_viewport(session, page.area) == drawn;
    let pending = model.pending.get_untracked().filter(matches);
    let (left, top) = pending.map_or_else(
        || {
            let (left, top) = (grid.scroll_left(), grid.scroll_top());
            model.current.get_untracked().filter(matches).map_or(
                (f64::from(left), f64::from(top)),
                |page| {
                    // Keep the logical subpixel offset across keys until the user scrolls.
                    let (expected_left, expected_top) = page.painted_scroll();
                    (
                        if left == expected_left {
                            page.scroll.0
                        } else {
                            f64::from(left)
                        },
                        if top == expected_top {
                            page.scroll.1
                        } else {
                            f64::from(top)
                        },
                    )
                },
            )
        },
        |page| page.scroll,
    );
    let mut measures =
        super::worksheet_metrics(&geometry).scaled(super::worksheet_display_zoom(geometry.zoom));
    measure_rows(&grid, &geometry, &mut measures);
    let lookup_heading = |selector| {
        grid.query_selector(selector)
            .ok()
            .flatten()?
            .dyn_into::<HtmlElement>()
            .ok()
    };
    let key = |row, column| Key(at.0, at.1, row, column);
    let column_scale = super::column_display_scale(geometry.show_formulas);

    // Keep the active anchor fixed while paging the free corner. A merge can
    // have expanded the selection on either axis since the last page key.
    let locked = session.scroll_lock();
    let adding = session.adding_selection();
    let cursor = if locked || !extend {
        at
    } else if adding {
        super::added_corner(session, at)
    } else {
        match super::selected_areas(session).as_slice() {
            [area] => area.opposite(at),
            _ => at,
        }
    };
    let (area, scroll, target) = match axis {
        Axis::Row => {
            let bands = BandMeasurement {
                axis,
                measures: &measures,
                column_scale,
                first: first.2,
                freeze: geometry.frozen_rows.min(super::PAGE_ROWS),
                limit: super::LAST_ROW,
                initial_bands: super::PAGE_ROWS,
            };
            let heading = lookup_heading("thead")
                .map_or(measures.header_h.round() as i32, |head| {
                    head.offset_height()
                });
            let Some((start, end, residual, next)) =
                bands.project(grid.client_height(), heading, top, cursor.2, forward, distance)
            else {
                return Ok(());
            };
            (
                Area(key(start, first.3), key(end, last.3)),
                (left, residual),
                key(next, cursor.3),
            )
        }
        Axis::Column => {
            let bands = BandMeasurement {
                axis,
                measures: &measures,
                column_scale,
                first: first.3,
                freeze: geometry.frozen_columns.min(super::PAGE_COLUMNS),
                limit: super::LAST_COLUMN,
                initial_bands: super::PAGE_COLUMNS,
            };
            let heading = lookup_heading("tbody th")
                .map_or(measures.header_w.round() as i32, |head| head.offset_width());
            let Some((start, end, residual, next)) =
                bands.project(grid.client_width(), heading, left, cursor.3, forward, distance)
            else {
                return Ok(());
            };
            (
                Area(key(first.2, start), key(last.2, end)),
                (residual, top),
                key(cursor.2, next),
            )
        }
    };
    let page = Page {
        workbook,
        area,
        scroll,
        stationary: (locked || extend).then_some(at),
    };
    if fill_viewport(session, area) != drawn {
        model.pending.set(Some(page));
    } else {
        model.pending.set(None);
        page.apply(&grid);
    }
    model.current.set(Some(page));
    if !locked {
        if adding {
            super::move_added_range(session, at, |range| {
                if extend {
                    range.cursor = target;
                } else {
                    range.land(target, &geometry.merges);
                }
            });
        } else if extend {
            super::select_range(session, at, target);
        } else {
            super::select_cell_or_merge(session, target, &geometry.merges);
        }
    }
    Ok(())
}

pub(super) fn commands(view: &calc_skin::ViewId, session: Session) -> [ViewCommand; 8] {
    [
        ("grid.page-down", "Page Down", "PageDown", Axis::Row, true, false),
        ("grid.page-up", "Page Up", "PageUp", Axis::Row, false, false),
        ("grid.page-right", "Page Right", "Alt+PageDown", Axis::Column, true, false),
        ("grid.page-left", "Page Left", "Alt+PageUp", Axis::Column, false, false),
        ("grid.extend-page-down", "Extend down one page", "Shift+PageDown", Axis::Row, true, true),
        ("grid.extend-page-up", "Extend up one page", "Shift+PageUp", Axis::Row, false, true),
        ("grid.extend-page-right", "Extend right one page", "Alt+Shift+PageDown", Axis::Column, true, true),
        ("grid.extend-page-left", "Extend left one page", "Alt+Shift+PageUp", Axis::Column, false, true),
    ]
    .map(|(id, label, chord, axis, forward, extend)| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            pan(session, axis, forward, Distance::Viewport, extend || session.extending_selection())
        })
        .when("mode:ready")
    })
}

/// How long a scroll must rest before its top left cell is reported to the runtime (not once per scroll event).
const SETTLE_MS: u64 = 150;

/// A scroll of the grid: the report of its settled top left cell waits for the scrolling to rest.
pub(super) fn scrolled(session: Session) {
    let model = session.local::<Paging>();
    if let Some(handle) = model.settling.get_untracked() {
        handle.clear();
    }
    let handle = leptos::leptos_dom::helpers::set_timeout_with_handle(
        move || {
            model.settling.try_set(None);
            report_settled(session);
        },
        std::time::Duration::from_millis(SETTLE_MS),
    )
    .ok();
    model.settling.set(handle);
}

/// Tells the runtime where the settled scroll left the top left cell of the active sheet.
fn report_settled(session: Session) {
    let Some(at) = session.active() else { return; };
    let Live::Ready(answer) = session.worksheet_geometry() else { return; };
    let geometry = answer.body;
    let Some(grid) = session.local::<super::autofit::GridElement>().0.get_untracked() else { return; };
    let Area(first, _) = projected(session, at);
    let mut measures = super::worksheet_metrics(&geometry).scaled(super::worksheet_display_zoom(geometry.zoom));
    measure_rows(&grid, &geometry, &mut measures);
    let (row, column) = settled_top_left(
        &measures,
        super::column_display_scale(geometry.show_formulas),
        (first.2, first.3),
        (f64::from(grid.scroll_left()), f64::from(grid.scroll_top())),
        (geometry.frozen_rows.min(super::PAGE_ROWS), geometry.frozen_columns.min(super::PAGE_COLUMNS)),
    );
    session.report_scroll(Sheet(at.0, at.1), row, column);
}

/// After a reload the runtime still has the window: asks where it was scrolled on the active sheet, once per workbook
/// sheet, and shows the window there (HOST_LAYERS 8.2 acceptance 4).
pub(super) fn restore_from_runtime(session: Session) {
    let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else { return; };
    let sheet = Sheet(at.0, at.1);
    let model = session.local::<Paging>();
    if model.asked.get_untracked() == Some((stamp.workbook, sheet)) {
        return;
    }
    model.asked.set(Some((stamp.workbook, sheet)));
    session.ask_scroll(sheet, move |answer| {
        let Some((row, column, _zoom)) = answer else { return; };
        if (row, column) == (1, 1) || session.stamp().is_none_or(|now| now.workbook != stamp.workbook) {
            return;
        }
        let page = restored_window(row, column, session.active(), (sheet.0, sheet.1), stamp.workbook);
        model.pending.set(Some(page));
        model.current.set(Some(page));
    });
}

/// The first scrolling cell (row, column; 1-based) a settled scroll leaves at the top left of the grid body: the
/// window starts at `first` and is scrolled `scroll` pixels, so the cell is the band at that offset, never inside the
/// frozen panes (HOST_LAYERS 5.7: the runtime keeps this cell as the window's scroll).
pub(super) fn settled_top_left(
    measures: &GridMetrics,
    column_scale: f64,
    first: (u32, u32),
    scroll: (f64, f64),
    frozen: (u32, u32),
) -> (u32, u32) {
    let row = measures.row_at(measures.row_start(first.0) + scroll.1, super::LAST_ROW);
    let column = measures.col_at(
        (measures.col_start(first.1) * column_scale + scroll.0) / column_scale,
        super::LAST_COLUMN,
    );
    (
        row.max(frozen.0.saturating_add(1)).min(super::LAST_ROW),
        column.max(frozen.1.saturating_add(1)).min(super::LAST_COLUMN),
    )
}

/// The window the grid shows to put the runtime's remembered top left cell back at the corner of the body: it starts
/// at that cell with no residual scroll, and a page worth of rows and columns.
fn restored_window(row: u32, column: u32, active: Option<Key>, sheet: (u32, u32), workbook: WorkbookId) -> Page {
    let row = row.clamp(1, super::LAST_ROW);
    let column = column.clamp(1, super::LAST_COLUMN);
    let key = |row, column| Key(sheet.0, sheet.1, row, column);
    Page {
        workbook,
        area: Area(
            key(row, column),
            key(
                row.saturating_add(super::PAGE_ROWS - 1).min(super::LAST_ROW),
                column.saturating_add(super::PAGE_COLUMNS - 1).min(super::LAST_COLUMN),
            ),
        ),
        scroll: (0.0, 0.0),
        stationary: active,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_settled_scroll_names_the_first_scrolling_cell_and_never_a_frozen_one() {
        let measures = GridMetrics::default();
        // The window starts at row 37, column 19; 44 px down is two 22 px rows, 160 px right is two 80 px columns.
        assert_eq!(settled_top_left(&measures, 1.0, (37, 19), (160.0, 44.0), (0, 0)), (39, 21));
        // Column widths scale with the display factor of formulas shown; offsets are in painted pixels.
        assert_eq!(settled_top_left(&measures, 2.0, (37, 19), (320.0, 44.0), (0, 0)), (39, 21));
        // Frozen rows and columns are not scrolling cells.
        assert_eq!(settled_top_left(&measures, 1.0, (1, 1), (0.0, 0.0), (3, 2)), (4, 3));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_restored_window_starts_at_the_remembered_cell() {
        let page = restored_window(500, 40, Some(Key(1, 1, 3, 3)), (1, 1), WorkbookId::default());
        assert_eq!(page.area, Area(Key(1, 1, 500, 40), Key(1, 1, 535, 57)));
        assert_eq!(page.scroll, (0.0, 0.0));
        assert_eq!(page.stationary, Some(Key(1, 1, 3, 3)));
    }
}
