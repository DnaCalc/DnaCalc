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
    /// The window a scroll moved ([`follow`]): it is put under the scroll position the person has
    /// reached by the time it is drawn, before the frame is painted.
    follow: bool,
    /// `area` is the window itself, not a page to fill out to the grid's size.
    exact: bool,
}

impl Page {
    fn painted_scroll(self) -> (i32, i32) {
        (self.scroll.0.round() as i32, self.scroll.1.round() as i32)
    }

    fn apply(self, session: Session, grid: &HtmlElement) {
        align_pinned_rows(grid);
        let (left, top) = self.painted_scroll();
        lay(session, grid, Some((f64::from(left), f64::from(top))));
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
    /// The window the grid's table shows now (the next one may still be loading).
    shown: RwSignal<Option<(WorkbookId, Area)>>,
    /// Where the scrolling body's top left is on the sheet, in painted pixels from the first
    /// scrolling column and row: what the scroll bars show.
    offset: RwSignal<(f64, f64)>,
    /// How far the scroll bars reach, in the same pixels: past the scroll position by a few
    /// windows, so a scroll can always go on (Excel's bars grow as the window moves down).
    extent: RwSignal<(f64, f64)>,
    /// The cells Zoom to Selection shows once the sheet is drawn at the zoom it chose.
    fitting: RwSignal<Option<(Area, u32)>>,
    /// When the window that follows a scroll was asked for (ms).
    followed: RwSignal<f64>,
    /// When the body last jumped to rows or columns that were not drawn (ms).
    jumped: RwSignal<f64>,
    /// The empty space before the drawn window in the scrolling body (columns, rows), as last laid.
    space: RwSignal<(f64, f64)>,
    /// The sheet offset where the browser's own scroll range begins (columns, rows).
    range: RwSignal<(f64, f64)>,
}

/// The part of the sheet the browser can scroll over by itself, in pixels on each axis. A whole sheet is longer
/// than a browser's layout can hold at a high zoom, and positions far down a very long body lose their fractions.
pub(super) const RANGE: f64 = 2_000_000.0;

/// The element that holds the drawn window, which stands in the scrolling body at its own place on the sheet.
fn window_element(grid: &HtmlElement) -> Option<HtmlElement> {
    grid.query_selector(".dna-sheet-window").ok().flatten()?.dyn_into().ok()
}

/// How far the body is scrolled past the start of the drawn window.
pub(super) fn window_scroll(session: Session, grid: &HtmlElement) -> (f64, f64) {
    let (left, top) = session.mounted::<Paging>().space.get_untracked();
    (f64::from(grid.scroll_left()) - left, f64::from(grid.scroll_top()) - top)
}

/// The sheet offset where the browser's own scroll range begins (columns, rows).
pub(super) fn range(session: Session) -> RwSignal<(f64, f64)> {
    session.mounted::<Paging>().range
}

/// The empty space before the drawn window in the scrolling body (columns, rows).
pub(super) fn space(session: Session) -> RwSignal<(f64, f64)> {
    session.mounted::<Paging>().space
}

/// Another sheet is drawn in the grid, to point at: from its first cell, at the start of the body.
pub(super) fn set_aside(session: Session) {
    let model = session.mounted::<Paging>();
    model.shown.set(None);
    model.space.set((0.0, 0.0));
    model.range.set((0.0, 0.0));
}

/// The window is drawn again after another sheet stood in the grid: back to the scroll it had.
pub(super) fn return_to(session: Session, grid: &HtmlElement, scroll: (f64, f64)) {
    lay(session, grid, Some(scroll));
}

/// Where the browser's scroll range begins on one axis, for a window that starts at `start` and is scrolled to
/// `at`: where it began before while that still holds both, so that the scroll position stays as it is.
fn range_start(before: f64, start: f64, at: f64) -> f64 {
    if before <= start && at - before <= 0.75 * RANGE {
        before
    } else {
        (start - 0.25 * RANGE).max(0.0).round()
    }
}

/// Stands the drawn window at its place on the sheet and scrolls the body to `scroll` past the window's start, or
/// leaves it at the place on the sheet that a scroll still going on has reached. A scroll within the browser's range finds its position unchanged: setting it would end the browser's own
/// smooth scrolling (dc-necv1's window moved to the top of the body each time, which did).
fn lay(session: Session, grid: &HtmlElement, scroll: Option<(f64, f64)>) {
    let model = session.mounted::<Paging>();
    let Some(position) = Position::read(session) else { return };
    let start = (position.column_start(position.columns.first), position.row_start(position.rows.first));
    let range = model.range.get_untracked();
    let scroll = scroll.unwrap_or_else(|| (
        range.0 + f64::from(grid.scroll_left()) - start.0,
        range.1 + f64::from(grid.scroll_top()) - start.1,
    ));
    let range = (
        range_start(range.0, start.0, start.0 + scroll.0),
        range_start(range.1, start.1, start.1 + scroll.1),
    );
    let space = (start.0 - range.0, start.1 - range.1);
    if space != model.space.get_untracked() {
        // The view sets these too, a moment later. What reads the layout before then finds the window in its place.
        if let Some(window) = window_element(grid) {
            let _ = window.style().set_property("margin-inline-start", &format!("{}px", space.0));
            let _ = window.style().set_property("margin-block-start", &format!("{}px", space.1));
        }
        model.space.set(space);
    }
    if range != model.range.get_untracked() {
        model.range.set(range);
    }
    let (left, top) = (space.0 + scroll.0, space.1 + scroll.1);
    if (left - f64::from(grid.scroll_left())).abs() >= 1.0 {
        grid.set_scroll_left(left.round() as i32);
    }
    if (top - f64::from(grid.scroll_top())).abs() >= 1.0 {
        grid.set_scroll_top(top.round() as i32);
    }
}

/// The window a page shows on this grid.
fn window_of(session: Session, page: Page) -> Area {
    if page.exact { page.area } else { fill_viewport(session, page.area) }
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
    let viewport = session.mounted::<Paging>().current.get();
    let paged = viewport
        .filter(|page| workbook == Some(page.workbook) && (page.stationary == Some(at) || holds(page.area, at)))
        .map(|page| window_of(session, page));
    let drawn = || {
        session.mounted::<Drawn>().0.get_value()
            .filter(|(shown, area)| workbook == Some(*shown) && holds(*area, at))
            .map(|(_, area)| area)
    };
    paged.or_else(drawn).unwrap_or_else(|| fill_viewport(session, super::page_of(at)))
}

/// [`projected`], recorded as the window drawn.
pub(super) fn draw(session: Session, at: Key) -> Area {
    let area = projected(session, at);
    if let Some(stamp) = session.stamp() {
        session.mounted::<Drawn>().0.set_value(Some((stamp.workbook, area)));
    }
    area
}

/// Extends `area` from its first cell over the grid's client size, as Excel's window shows every
/// row and column that fits (Windows, 2026-12-11: a 1280 px window stopped at column R and left its
/// last row blank), within the cells one page request may ask for.
fn fill_viewport(session: Session, area: Area) -> Area {
    let size = session.mounted::<super::GridViewport>().0.get();
    match session.worksheet_geometry() {
        Live::Ready(answer) => fill(area, &answer.body, size),
        _ => area,
    }
}

/// [`fill_viewport`] for a grid of this client size.
pub(super) fn fill(area: Area, geometry: &WorksheetGeometry, (width, height): (i32, i32)) -> Area {
    let Area(first, last) = area;
    let measures = super::display_metrics(geometry);
    let scale = super::column_display_scale(geometry.show_formulas);
    // Beyond the window, a scroll has room to move natively while the next window loads
    // ([`follow`]): one more window of rows and half a window of columns. Every redraw builds
    // the whole table, so the margin stays small.
    let rows = measures.row_at(measures.row_start(first.2) + 2.0 * f64::from(height.max(0)), super::LAST_ROW);
    let columns = measures.col_at(measures.col_start(first.3) + 1.5 * f64::from(width.max(0)) / scale, super::LAST_COLUMN);
    let (mut last_row, mut last_column) = (last.2.max(rows), last.3.max(columns));
    let budget = super::GRID_BUDGET.cells;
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
    let viewport = session.mounted::<Paging>();
    if let Some(page) = viewport
        .pending
        .get_untracked()
        .filter(|page| window_of(session, *page) == area)
    {
        if page.follow {
            // After the new table is in the page and before anything else happens or is painted.
            queue_microtask(move || {
                if viewport.pending.try_get_untracked().flatten() != Some(page) {
                    return;
                }
                let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() else { return };
                align_pinned_rows(&grid);
                lay(session, &grid, None);
                viewport.pending.try_set(None);
            });
            return;
        }
        let arrive = move || {
            if viewport.pending.try_get_untracked().flatten() != Some(page)
                || !session
                    .stamp()
                    .is_some_and(|stamp| stamp.workbook == page.workbook)
            {
                return;
            }
            if let Some(grid) = session
                .mounted::<super::autofit::GridElement>()
                .0
                .get_untracked()
            {
                page.apply(session, &grid);
                viewport.pending.try_set(None);
                follow(session);
                scrolled(session);
            }
        };
        if page.exact {
            queue_microtask(arrive);
        } else {
            // The grid may be on its way into the page still.
            request_animation_frame(arrive);
        }
        return;
    }
    // The window drawn or its bands' sizes changed under the same scroll.
    queue_microtask(move || {
        if viewport.pending.try_get_untracked().flatten().is_none()
            && let Some(grid) = session.mounted::<super::autofit::GridElement>().0.try_get_untracked().flatten()
        {
            align_pinned_rows(&grid);
            lay(session, &grid, Some(window_scroll(session, &grid)));
        }
    });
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
pub(super) fn measure_rows(grid: &HtmlElement, geometry: &WorksheetGeometry, measures: &mut GridMetrics) {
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
        measures.rows = measures.rows.like(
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
        .mounted::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open the worksheet grid first.")?;
    let drawn = projected(session, at);
    let Area(first, last) = drawn;
    let model = session.mounted::<Paging>();
    let matches = |page: &Page| page.workbook == workbook && window_of(session, *page) == drawn;
    let pending = model.pending.get_untracked().filter(matches);
    let (left, top) = pending.map_or_else(
        || {
            let (left, top) = window_scroll(session, &grid);
            let (left, top) = (left.round() as i32, top.round() as i32);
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
        super::display_metrics(&geometry);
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
        follow: false,
        exact: true,
    };
    // Rows and columns the grid has already drawn are scrolled to at once; others are drawn first, those in view
    // before the ones around them.
    let page = match Position::read(session).filter(|position| position.shown == drawn && pending.is_none()) {
        Some(position) => position.landing(page),
        None => page,
    };
    if window_of(session, page) != drawn {
        model.jumped.set(now());
        model.pending.set(Some(page));
    } else {
        model.pending.set(None);
        page.apply(session, &grid);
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

/// One axis of the scrolling body, in painted pixels from the sheet's first band.
#[derive(Clone, Copy)]
struct Span {
    /// The first band the drawn window shows past the frozen ones, and its last band.
    first: u32,
    last: u32,
    /// The first scrolling band: after the frozen panes.
    first_scrolling: u32,
    /// Where the body's top (or left) edge is, and how much of the sheet the body shows.
    offset: f64,
    available: f64,
    /// What the heading and the frozen bands take before it, which grows with the zoom.
    before: f64,
}

/// The scroll position of the drawn window: each axis's [`Span`], with the measures it was taken in.
struct Position {
    at: Key,
    workbook: WorkbookId,
    measures: GridMetrics,
    column_scale: f64,
    shown: Area,
    rows: Span,
    columns: Span,
}

impl Position {
    /// Where `area` starts and ends in the scrolling body (column, row).
    fn edges(&self, area: Area) -> ((f64, f64), (f64, f64)) {
        let Area(first, last) = area;
        let start = (
            self.column_start(first.3.max(self.columns.first_scrolling)),
            self.row_start(first.2.max(self.rows.first_scrolling)),
        );
        (start, (self.column_start(last.3 + 1), self.row_start(last.2 + 1)))
    }

    fn read(session: Session) -> Option<Self> {
        let at = session.active()?;
        let workbook = session.stamp()?.workbook;
        let Live::Ready(answer) = session.worksheet_geometry() else { return None };
        let geometry = answer.body;
        let grid = session.mounted::<super::autofit::GridElement>().0.get_untracked()?;
        let (shown_workbook, shown) = session.mounted::<Paging>().shown.get_untracked()?;
        if shown_workbook != workbook || (shown.0.0, shown.0.1) != (at.0, at.1) {
            return None;
        }
        let mut measures = super::display_metrics(&geometry);
        measure_rows(&grid, &geometry, &mut measures);
        let column_scale = super::column_display_scale(geometry.show_formulas);
        let element = |selector| grid.query_selector(selector).ok().flatten()?.dyn_into::<HtmlElement>().ok();
        let heading_height = element("thead").map_or(measures.header_h, |head| f64::from(head.offset_height()));
        let heading_width = element("tbody th").map_or(measures.header_w, |head| f64::from(head.offset_width()));
        let Area(first, last) = shown;
        let frozen_rows = geometry.frozen_rows.min(super::PAGE_ROWS);
        let frozen_columns = geometry.frozen_columns.min(super::PAGE_COLUMNS);
        let span = |first: u32, last: u32, frozen: u32, scroll: f64, client: i32, heading: f64, start: &dyn Fn(u32) -> f64| {
            let first_scrolling = frozen + 1;
            let before = heading + start(first_scrolling) - start(1);
            Span {
                first: first.max(first_scrolling),
                last,
                first_scrolling,
                offset: start(first.max(first_scrolling)) - start(first_scrolling) + scroll.max(0.0),
                available: (f64::from(client) - before).max(1.0),
                before,
            }
        };
        let (left, top) = window_scroll(session, &grid);
        let rows = span(first.2, last.2, frozen_rows, top, grid.client_height(), heading_height,
            &|row| measures.row_start(row));
        let columns = span(first.3, last.3, frozen_columns, left, grid.client_width(), heading_width,
            &|column| measures.col_start(column) * column_scale);
        Some(Self { at, workbook, measures, column_scale, shown, rows, columns })
    }

    fn row_start(&self, row: u32) -> f64 {
        self.measures.row_start(row) - self.measures.row_start(self.rows.first_scrolling)
    }

    fn column_start(&self, column: u32) -> f64 {
        (self.measures.col_start(column) - self.measures.col_start(self.columns.first_scrolling)) * self.column_scale
    }

    fn row_at(&self, offset: f64) -> u32 {
        let origin = self.measures.row_start(self.rows.first_scrolling);
        self.measures.row_at(origin + offset.max(0.0), super::LAST_ROW).max(self.rows.first_scrolling)
    }

    fn column_at(&self, offset: f64) -> u32 {
        let origin = self.measures.col_start(self.columns.first_scrolling);
        self.measures.col_at(origin + offset.max(0.0) / self.column_scale, super::LAST_COLUMN)
            .max(self.columns.first_scrolling)
    }

    /// The scroll bars' reach, as the furthest offset: two windows past the body and never short
    /// of the drawn window, within the sheet.
    fn extent(&self) -> (f64, f64) {
        let reach = |span: Span, end: f64, sheet: f64| {
            (span.offset + 2.0 * span.available).max(end - span.available).min(sheet - span.available).max(0.0)
        };
        (
            reach(self.columns, self.column_start(self.columns.last + 1), self.column_start(super::LAST_COLUMN + 1)),
            reach(self.rows, self.row_start(self.rows.last + 1), self.row_start(super::LAST_ROW + 1)),
        )
    }

    /// The rows and columns to draw for a body at `offset`: those in view, and `around` (columns, rows) of what is in
    /// view on each side, so a scroll has room while the next window loads. A frozen pane's bands are drawn anyway.
    fn window(&self, offset: (f64, f64), around: (f64, f64)) -> Area {
        let (width, height) = (self.columns.available, self.rows.available);
        let within = |(x, y): (f64, f64)| {
            let row = |at: f64| self.row_at(at);
            let column = |at: f64| self.column_at(at);
            // The first scrolling band starts the sheet's own first window, which holds the frozen panes as well.
            let start = |band: u32, first_scrolling: u32| if band <= first_scrolling { 1 } else { band };
            let top = start(row(offset.1 - y * height) / STEP * STEP, self.rows.first_scrolling);
            let bottom = (row(offset.1 + (1.0 + y) * height).div_ceil(STEP) * STEP).min(super::LAST_ROW);
            let left = start(column(offset.0 - x * width), self.columns.first_scrolling);
            let right = column(offset.0 + (1.0 + x) * width);
            Area(Key(self.at.0, self.at.1, top, left), Key(self.at.0, self.at.1, bottom, right))
        };
        let cells = |Area(first, last): Area| u64::from(last.2 - first.2 + 1) * u64::from(last.3 - first.3 + 1);
        // A very large screen, or a very small zoom, has less room around it than one request may ask for.
        [1.0, 0.5, 0.2].into_iter().map(|part| within((around.0 * part, around.1 * part)))
            .find(|&area| cells(area) <= super::GRID_BUDGET.cells)
            .unwrap_or_else(|| {
                let mut area = within((0.0, 0.0));
                let columns = u64::from(area.1.3 - area.0.3 + 1);
                area.1.2 = area.1.2.min(area.0.2 + (super::GRID_BUDGET.cells / columns).max(1) as u32 - 1);
                area
            })
    }

    /// The scrolling cells in view, those cut off at the far edges included.
    fn in_view(&self) -> Area {
        let last_row = self.row_at(self.rows.offset + self.rows.available - 1.0);
        let last_column = self.column_at(self.columns.offset + self.columns.available - 1.0);
        Area(
            Key(self.at.0, self.at.1, self.row_at(self.rows.offset), self.column_at(self.columns.offset)),
            Key(self.at.0, self.at.1, last_row, last_column),
        )
    }

    /// Whether the drawn window holds everything in view at `offset`.
    fn holds(&self, offset: (f64, f64)) -> bool {
        let axis = |span: Span, at: f64, start: f64, end: f64, sheet: f64| {
            at >= start && (at + span.available <= end || end >= sheet)
        };
        axis(self.columns, offset.0, self.column_start(self.columns.first), self.column_start(self.columns.last + 1),
            self.column_start(super::LAST_COLUMN + 1))
            && axis(self.rows, offset.1, self.row_start(self.rows.first), self.row_start(self.rows.last + 1),
                self.row_start(super::LAST_ROW + 1))
    }

    /// `page` moved onto the drawn window where that already holds it, else onto a window of what it has in view.
    fn landing(&self, page: Page) -> Page {
        let first = page.area.0;
        let offset = (
            self.column_start(first.3.max(self.columns.first_scrolling)) + page.scroll.0,
            self.row_start(first.2.max(self.rows.first_scrolling)) + page.scroll.1,
        );
        let area = if self.holds(offset) { self.shown } else {
            let mut area = self.window(offset, (0.0, 0.0));
            // Rows that move under the same columns keep them, so that only rows are drawn.
            if self.holds((offset.0, self.rows.offset)) {
                (area.0.3, area.1.3) = (self.shown.0.3, self.shown.1.3);
            }
            area
        };
        Page { area, scroll: self.scroll_in(area, offset), exact: true, ..page }
    }

    /// How far a body at `offset` is scrolled past the start of the window `area`.
    fn scroll_in(&self, area: Area, offset: (f64, f64)) -> (f64, f64) {
        (
            offset.0 - self.column_start(area.0.3.max(self.columns.first_scrolling)),
            offset.1 - self.row_start(area.0.2.max(self.rows.first_scrolling)),
        )
    }

    /// Moves the drawn window along with a scroll that goes on by itself. The rows already drawn stay as they are,
    /// and [`restore`] stands the new window at its place before the frame is painted.
    fn follow(&self, session: Session, offset: (f64, f64), columns: bool) {
        let model = session.mounted::<Paging>();
        let mut area = self.window(offset, AROUND);
        if !columns {
            (area.0.3, area.1.3) = (self.shown.0.3, self.shown.1.3);
        }
        if area == self.shown {
            return;
        }
        let page = Page { workbook: self.workbook, area, scroll: self.scroll_in(area, offset),
            stationary: Some(self.at), follow: true, exact: true };
        model.followed.set(now());
        model.pending.set(Some(page));
        model.current.set(Some(page));
    }

    /// Puts the body at `offset`, wherever that is on the sheet.
    fn jump(&self, session: Session, offset: (f64, f64)) {
        let model = session.mounted::<Paging>();
        let page = self.landing(Page { workbook: self.workbook, area: self.shown,
            scroll: self.scroll_in(self.shown, offset), stationary: Some(self.at), follow: false, exact: true });
        model.current.set(Some(page));
        if page.area == self.shown {
            model.pending.set(None);
            if let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() {
                page.apply(session, &grid);
            }
        } else {
            model.jumped.set(now());
            model.pending.set(Some(page));
        }
    }
}

/// Windows start and end at whole steps of rows, so that slow scrolling does not ask for one row at a time.
const STEP: u32 = 4;
/// What is drawn beyond the view on each side (columns, rows), as a part of the view.
const AROUND: (f64, f64) = (0.25, 0.6);
/// The window moves when less than this is left on a side.
const LEAST: (f64, f64) = (0.1, 0.5);
/// How long (ms) after a jump only what is in view is drawn: the next one of a held key or a dragged scroll bar
/// would leave the rows around it unused.
const JUMP_MS: f64 = 100.0;

pub(super) fn now() -> f64 {
    leptos::web_sys::window().and_then(|window| window.performance()).map_or(0.0, |clock| clock.now())
}

/// The table the grid has just drawn, for [`follow`].
pub(super) fn shown(session: Session, area: Area) {
    if let Some(stamp) = session.stamp() {
        let shown = session.mounted::<Paging>().shown;
        if shown.get_untracked() != Some((stamp.workbook, area)) {
            shown.set(Some((stamp.workbook, area)));
        }
    }
}

/// A scroll of the grid (wheel, touchpad, keys, scroll bar): the scroll bars follow it, and when
/// it nears an edge of the drawn window the window moves with it by a few rows, so a scroll never stops at the
/// edge of what is drawn (dc-necv1). The active cell stays where it is, as in Excel.
pub(super) fn follow(session: Session) {
    let model = session.mounted::<Paging>();
    let Some(position) = Position::read(session) else { return };
    let offset = (position.columns.offset, position.rows.offset);
    model.offset.set(offset);
    model.extent.set(position.extent());
    if let Some(page) = model.pending.get_untracked() {
        // The next window is loading; the position reached meanwhile is kept for it. One that
        // has not come in a second will not (the grid was resized meanwhile): it is dropped.
        let stale = page.follow && now() - model.followed.get_untracked() > 1000.0;
        if !stale {
            return;
        }
        model.pending.set(None);
    }
    if now() - model.jumped.get_untracked() < JUMP_MS && position.holds(offset) {
        // [`scrolled`] comes back here when the jumping has stopped.
        return;
    }
    let near = |span: Span, start: &dyn Fn(u32) -> f64, limit: u32, margin: f64| {
        let before = span.offset - start(span.first);
        let after = start(span.last + 1) - (span.offset + span.available);
        (after < margin * span.available && span.last < limit)
            || (before < margin * span.available && span.first > span.first_scrolling)
    };
    let rows = near(position.rows, &|row| position.row_start(row), super::LAST_ROW, LEAST.1);
    let columns = near(position.columns, &|column| position.column_start(column), super::LAST_COLUMN, LEAST.0);
    if rows || columns {
        position.follow(session, offset, columns);
    }
}

/// The scroll bars' position and reach, in painted pixels (columns, rows).
pub(super) fn scroll_bars(session: Session) -> (RwSignal<(f64, f64)>, RwSignal<(f64, f64)>) {
    let model = session.mounted::<Paging>();
    (model.offset, model.extent)
}

/// The first scrolling row or column where the scroll bars stand, which can be ahead of the window drawn.
pub(super) fn first_band(session: Session, rows: bool) -> Option<String> {
    let position = Position::read(session)?;
    let (column, row) = session.mounted::<Paging>().offset.get_untracked();
    // A band shown by less than half a pixel counts as passed.
    Some(if rows {
        format!("Row {}", position.row_at(row + 0.5))
    } else {
        format!("Column {}", calc_skin::address::column_letters(position.column_at(column + 0.5)))
    })
}

/// A scroll bar moved to `offset` on its axis: the window there is drawn.
pub(super) fn scroll_to(session: Session, rows: bool, offset: f64) {
    let Some(position) = Position::read(session) else { return };
    let current = (position.columns.offset, position.rows.offset);
    let target = if rows { (current.0, offset) } else { (offset, current.1) };
    let model = session.mounted::<Paging>();
    model.offset.set(target);
    model.extent.set(position.extent());
    position.jump(session, target);
}

pub(super) fn commands(view: &dna_kit::view::Scope, session: Session) -> [ViewCommand; 8] {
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
    let model = session.mounted::<Paging>();
    if let Some(handle) = model.settling.get_untracked() {
        handle.clear();
    }
    let handle = leptos::leptos_dom::helpers::set_timeout_with_handle(
        move || {
            model.settling.try_set(None);
            follow(session);
            report_settled(session);
        },
        std::time::Duration::from_millis(SETTLE_MS),
    )
    .ok();
    model.settling.set(handle);
}

/// The cells the worksheet window shows now.
pub(super) fn in_view(session: Session) -> Option<Area> {
    Some(Position::read(session)?.in_view())
}

/// How many times larger `area` could be drawn in the window.
pub(super) fn room_for(session: Session, area: Area) -> Option<f64> {
    let position = Position::read(session)?;
    let ((left, top), (right, bottom)) = position.edges(area);
    let room = |span: Span, size: f64| (span.available + span.before) / (size + span.before);
    Some(room(position.columns, right - left).min(room(position.rows, bottom - top)))
        .filter(|fit| fit.is_finite() && *fit > 0.0)
}

/// Scrolls to the first cell of `area` once the sheet is drawn at `percent`.
pub(super) fn show_at_zoom(session: Session, area: Area, percent: u16) {
    session.mounted::<Paging>().fitting.set(Some((area, u32::from(percent))));
    show_fitted(session);
}

/// The sheet was drawn: scrolls to the cells that waited for this zoom.
pub(super) fn show_fitted(session: Session) {
    let fitting = session.mounted::<Paging>().fitting;
    let Some((area, percent)) = fitting.get_untracked() else { return };
    let drawn = matches!(untrack(|| session.worksheet_geometry()), Live::Ready(answer) if u32::from(answer.body.zoom) == percent);
    if drawn {
        fitting.set(None);
        request_animation_frame(move || {
            let Some(position) = Position::read(session) else { return };
            let target = position.edges(area).0;
            let model = session.mounted::<Paging>();
            model.offset.set(target);
            model.extent.set(position.extent());
            position.jump(session, target);
        });
    }
}

/// Tells the runtime where the settled scroll left the top left cell of the active sheet.
fn report_settled(session: Session) {
    let Some(at) = session.active() else { return; };
    let Live::Ready(answer) = session.worksheet_geometry() else { return; };
    let geometry = answer.body;
    let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() else { return; };
    let shown = session.mounted::<Paging>().shown.get_untracked()
        .filter(|(workbook, area)| session.stamp().is_some_and(|stamp| stamp.workbook == *workbook)
            && (area.0.0, area.0.1) == (at.0, at.1))
        .map(|(_, area)| area);
    let Area(first, _) = shown.unwrap_or_else(|| projected(session, at));
    let mut measures = super::display_metrics(&geometry);
    measure_rows(&grid, &geometry, &mut measures);
    let (row, column) = settled_top_left(
        &measures,
        super::column_display_scale(geometry.show_formulas),
        (first.2, first.3),
        window_scroll(session, &grid),
        (geometry.frozen_rows.min(super::PAGE_ROWS), geometry.frozen_columns.min(super::PAGE_COLUMNS)),
    );
    session.report_scroll(Sheet(at.0, at.1), row, column);
}

/// After a reload the runtime still has the window: asks where it was scrolled on the active sheet, once per workbook
/// sheet, and shows the window there (HOST_LAYERS 8.2 acceptance 4).
pub(super) fn restore_from_runtime(session: Session) {
    let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else { return; };
    let sheet = Sheet(at.0, at.1);
    let model = session.mounted::<Paging>();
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
        follow: false,
        exact: false,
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

    /// A body of 10 columns and 20 rows of the default size, over the drawn window, scrolled to `offset`.
    fn position(shown: Area, offset: (f64, f64)) -> Position {
        let measures = GridMetrics::default();
        let span = |first, last, offset, available| Span { first, last, first_scrolling: 1, offset, available, before: 0.0 };
        Position {
            at: Key(1, 1, 1, 1),
            workbook: WorkbookId::default(),
            column_scale: 1.0,
            shown,
            rows: span(shown.0.2, shown.1.2, offset.1, 20.0 * measures.row_height),
            columns: span(shown.0.3, shown.1.3, offset.0, 10.0 * measures.width(1)),
            measures,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_window_reaches_past_the_view_in_whole_steps_and_stays_on_the_sheet() {
        let shown = Area(Key(1, 1, 1, 1), Key(1, 1, 40, 20));
        let at = |row: u32| {
            let still = position(shown, (0.0, 0.0));
            position(shown, (0.0, still.row_start(row))).window((0.0, still.row_start(row)), AROUND)
        };
        assert_eq!((at(1).0.2, at(1).0.3), (1, 1));
        let middle = at(1000);
        // Twelve rows before the first row in view, and as many after the last one, rounded out.
        assert!((985..=988).contains(&middle.0.2) && (1031..=1036).contains(&middle.1.2), "{middle:?}");
        assert_eq!((middle.0.2 % STEP, middle.1.2 % STEP), (0, 0));
        assert_eq!(at(super::super::LAST_ROW - 5).1.2, super::super::LAST_ROW);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_landing_keeps_the_window_that_holds_the_view_and_the_place_on_the_sheet() {
        let shown = Area(Key(1, 1, 100, 1), Key(1, 1, 160, 20));
        let here = position(shown, (0.0, 99.0 * GridMetrics::default().row_height));
        let page = |row: u32, extra: f64| Page {
            area: Area(Key(1, 1, row, 1), Key(1, 1, row + 35, 18)), scroll: (0.0, extra),
            ..restored_window(row, 1, None, (1, 1), WorkbookId::default())
        };
        let near = here.landing(page(110, 5.0));
        assert_eq!((near.area, near.scroll), (shown, (0.0, here.row_start(110) - here.row_start(100) + 5.0)));
        // Rows alone move: the columns stay, so that no row has to be drawn again for them.
        let far = here.landing(page(500, 5.0));
        assert_eq!((far.area.0.3, far.area.1.3), (1, 20));
        assert!(far.area.0.2 <= 500 && far.area.1.2 >= 520);
        assert_eq!(here.row_start(far.area.0.2) + far.scroll.1, here.row_start(500) + 5.0);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_scroll_range_stays_while_it_holds_the_window() {
        assert_eq!(range_start(0.0, 50_000.0, 50_400.0), 0.0);
        // Far down the sheet the browser's range begins later, with room to scroll back in it.
        let moved = range_start(0.0, 20_000_000.0, 20_000_100.0);
        assert_eq!(moved, 20_000_000.0 - 0.25 * RANGE);
        assert_eq!(range_start(moved, 20_100_000.0, 20_100_100.0), moved);
        // A window before the range takes the range with it.
        assert_eq!(range_start(moved, 1000.0, 1000.0), 0.0);
    }
}
