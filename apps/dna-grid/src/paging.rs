//! Worksheet paging uses the visible body of the worksheet, beyond its pinned headings and panes.
use calc_skin::{
    WorkbookId, WorksheetGeometry,
    grid::{Area, Direction, Key},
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
}

pub(super) fn projected(session: Session, at: Key) -> Area {
    let viewport = session.local::<Paging>().current.get();
    viewport
        .filter(|page| {
            session
                .stamp()
                .is_some_and(|stamp| stamp.workbook == page.workbook)
                && (page.stationary == Some(at)
                    || at.cell().is_some_and(|cell| {
                        page.area.area().is_some_and(|area| area.contains(cell))
                    }))
        })
        .map_or_else(|| super::page_of(at), |page| page.area)
}

pub(super) fn restore(session: Session, area: Area) {
    let viewport = session.local::<Paging>();
    if let Some(page) = viewport
        .pending
        .get_untracked()
        .filter(|page| page.area == area)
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
    pan(session, axis, forward, Distance::Band)
}

fn pan(session: Session, axis: Axis, forward: bool, distance: Distance) -> Result<(), String> {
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
    let Area(first, last) = projected(session, at);
    let model = session.local::<Paging>();
    let matches = |page: &Page| page.workbook == workbook && page.area == Area(first, last);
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
                bands.project(grid.client_height(), heading, top, at.2, forward, distance)
            else {
                return Ok(());
            };
            (
                Area(key(start, first.3), key(end, last.3)),
                (left, residual),
                key(next, at.3),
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
                bands.project(grid.client_width(), heading, left, at.3, forward, distance)
            else {
                return Ok(());
            };
            (
                Area(key(first.2, start), key(last.2, end)),
                (residual, top),
                key(at.2, next),
            )
        }
    };
    let locked = session.scroll_lock();
    let page = Page {
        workbook,
        area,
        scroll,
        stationary: locked.then_some(at),
    };
    if area != Area(first, last) {
        model.pending.set(Some(page));
    } else {
        model.pending.set(None);
        page.apply(&grid);
    }
    model.current.set(Some(page));
    if !locked {
        super::select_cell_or_merge(session, target, &geometry.merges);
    }
    Ok(())
}

pub(super) fn commands(view: &calc_skin::ViewId, session: Session) -> [ViewCommand; 4] {
    [
        ("grid.page-down", "Page Down", "PageDown", Axis::Row, true),
        ("grid.page-up", "Page Up", "PageUp", Axis::Row, false),
        (
            "grid.page-right",
            "Page Right",
            "Alt+PageDown",
            Axis::Column,
            true,
        ),
        (
            "grid.page-left",
            "Page Left",
            "Alt+PageUp",
            Axis::Column,
            false,
        ),
    ]
    .map(|(id, label, chord, axis, forward)| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            pan(session, axis, forward, Distance::Viewport)
        })
        .when("mode:ready")
    })
}
