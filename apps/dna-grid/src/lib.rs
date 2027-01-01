//! Bounded spreadsheet viewport shared by workbook views.
//!
//! The grid is given the session and nothing else. It keeps its own watches: the cells of the
//! page that holds the active cell, any leading frozen bands, and the geometry of that cell's
//! sheet. It handles no key:
//! its motion and its edit keys are commands ([`commands`]) the keymap resolves.

use calc_skin::grid::{Area, Direction, Key, Sheet};
use css_text::CssText;
use calc_skin::{metrics::GridMetrics, worksheet_metrics};
use calc_skin::{
    Batch, CellFormatting, CellWindow, Change, Interest, LimitedKey,
    InventoryItem, InventoryKind, ModelChange, Provenance, RawValue, Refusal, Selection,
    SheetBoundary, SourceRef, SpillExtent, Stamp, TableInfo, Target, UnderlineStyle, WorkbookId, WorksheetGeometry,
    address, query,
};
use dna_formula_ui::formula_field::{
    FormulaAssist, PointBand, PointClick, PointedCellReference, TextBinding,
};
use dna_kit::{addin_menus, edits::{self, Rule, batch as model_batch, format_batch, selection_unchanged}};
use dna_kit::totals;
use dna_skin_runtime::movement::{
    LAST_COLUMN, LAST_ROW, Walk, column_selection_rows, containing_table, contains_cell, merge_at, next_cell, rectangle,
    row_selection_columns, shift_corner, step,
};
use dna_kit::{EditSurface, InputMode, Invocation, Live, Session, ViewCommand, commands::{CommandId, StateBinding}, dialogs::protection, charts::ActiveChart, sparklines::ActiveSparkline};
use leptos::{leptos_dom::helpers::request_animation_frame, prelude::*, wasm_bindgen::JsCast, web_sys::HtmlElement};
use std::collections::BTreeMap;
use std::time::Duration;

mod alignment;
mod autofit;
mod border_pen;
mod borders;
mod cell_icons;
mod css_text;
mod autosum;
mod axis_resize;
mod cell_menu;
mod clear;
mod places;
mod styles;
mod tables;
mod charts;
mod chart_buttons;
mod chart_parts;
mod chart_ranges;
mod checkboxes;
mod reviews;
mod column_completion;
mod column_entries;
mod filter_list;
mod filter_menu;
mod pivot_rules;
mod edge_scroll;
mod edit_cell;
mod excerpt;
mod fill_handle;
mod formatting;
mod grid_text;
mod headings;
mod fitting;
mod focus_cell;
mod invalid_circles;
mod form_controls;
mod slicers;
mod live_controls;
mod object_arrange;
mod object_drag;
mod object_draw;
mod object_select;
mod object_menu;
mod objects;
mod open_notes;
mod outline;
mod paging;
mod painted;
mod pinch;
mod pivot_detail;
mod pivot_design;
mod pivot_fields;
mod pivot_frame;
mod pivot_item_menu;
mod pivot_menu;
mod point_edge;
mod comments_pane;
mod navigation_pane;
mod watch_pane;
mod point_marks;
mod preferences;
pub mod printing;
mod range_drag;
mod range_drop;
mod rows;
mod worksheet_menu;
#[cfg(test)]
mod shared_commands;
mod selection_layer;
mod selection_pane;
mod hyperlinks;
mod ink;
mod merged;
mod scrollbars;
mod sparkline;
mod sparkline_commands;
pub mod stage;
mod text_pieces;
mod trace;

const PAGE_ROWS: u32 = 36;
const PAGE_COLUMNS: u32 = 18;
/// The rows of one block of cells read ([`VisibleWorksheet::held_rows`]).
const HELD_ROWS: u32 = 32;
/// The rows of one block of the layers over the cells ([`objects`], [`selection_layer`]).
const LAYER_ROWS: u32 = 64;
/// The cells one window of the grid may ask for: all in view on a large screen at a very small zoom.
const GRID_BUDGET: calc_skin::Budget = calc_skin::Budget { cells: 262_144, bytes: 32 * 1024 * 1024, millis: 2_000, ..dna_kit::PAGE_BUDGET };
/// The cells the table can hold: the visible body and a window's margin on each axis at any usual zoom. A window with
/// more has no margin, and only the picture shows its cells ([`paging::draws_large`]).
const TABLE_CELLS: u64 = 16_384;

#[derive(Clone, Copy, Default)]
struct ViewportScroll {
    scrolled: RwSignal<bool>,
    reveal_active: RwSignal<Option<Key>>,
}

/// Scrolls the active cell `at` into view, wherever the window has been scrolled to since.
fn reveal(session: Session, at: Key) {
    paging::release(session, at);
    session.mounted::<ViewportScroll>().reveal_active.set(Some(at));
}

#[derive(Clone, Copy)]
struct PointViewport {
    workbook: WorkbookId,
    sheet: Sheet,
    left: f64,
    top: f64,
}

#[derive(Clone)]
struct AdditionalRange {
    previous: Vec<Area>,
    anchor: Key,
    cursor: Key,
}

impl AdditionalRange {
    // Landing on a covered corner selects the merge. A subsequent turn
    // must start at its active cell, just as in single-range navigation.
    fn land(&mut self, at: Key, merges: &[Area]) {
        self.anchor = merge_at(merges, at).map_or(at, |area| area.0);
        self.cursor = self.anchor;
    }
}

/// The drawn cell under a pointer event.
struct CellHit {
    key: Key,
    /// The cells it is drawn over, more than one for a merged area.
    drawn: Area,
    merge: Option<Area>,
    link: Option<calc_skin::CellHyperlink>,
    /// The event is on the cell's checkbox.
    on_checkbox: bool,
    /// The event is on the button of a PivotTable's label: whether that shows the items under it.
    on_button: Option<bool>,
    element: leptos::web_sys::Element,
}

#[derive(Clone, Copy, Default)]
struct AddSelection(RwSignal<Option<AdditionalRange>>);

/// The worksheet grid's client size in CSS pixels, as its resize observer last measured it.
#[derive(Clone, Copy, Default)]
struct GridViewport(RwSignal<(i32, i32)>);

#[derive(Clone)]
struct SelectionDrag {
    anchor: Key,
    previous: Option<Vec<Area>>,
    subtract_from: Option<Key>,
}

/// A press of the mouse on a cell. The selection moves as the button goes down, as in Excel, and the click that
/// follows does only what a click does besides. After an entry that is still on its way the selection waits for it.
#[derive(Clone, Copy)]
struct Press {
    /// Tells this press from a later one.
    serial: u64,
    key: Key,
    /// The press was on the cell's filter arrow. The selection can put an arrow where there was none.
    on_arrow: bool,
    /// The selection has moved to the cell.
    selected: bool,
    /// Where the pointer has gone since, while the selection waits.
    to: Key,
}

/// The button that selects cells or headings is down: the sheet does not scroll under the pointer until it is let go.
#[derive(Clone, Copy, Default)]
struct SelectingHeld(RwSignal<bool>);

/// What a drag that points for a formula began on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pointing {
    Cells,
    Rows,
    Columns,
}

#[derive(Clone)]
struct HeadingDrag {
    sheet: Sheet,
    rows: bool,
    anchor: u32,
    toggle: Option<HeadingToggle>,
}

#[derive(Clone)]
struct HeadingToggle {
    active: Key,
    areas: Vec<Area>,
    subtract: bool,
}

#[derive(Clone, Copy, Default)]
struct HeadingDragState {
    current: RwSignal<Option<HeadingDrag>>,
    moved: RwSignal<bool>,
    /// The press has selected the heading, so the click that follows does not.
    pressed: RwSignal<bool>,
}

/// The Selection Pane's placement in the shared workbook shell.
pub fn selection_dock() -> dna_kit::view::DockSpec {
    selection_pane::spec()
}

/// The page of the sheet that holds `at`: the area the grid watches and draws.
pub fn page_of(at: Key) -> Area {
    let Key(sheet, generation, row, column) = at;
    let row = ((row.max(1) - 1) / PAGE_ROWS) * PAGE_ROWS + 1;
    let column = ((column.max(1) - 1) / PAGE_COLUMNS) * PAGE_COLUMNS + 1;
    Area(
        Key(sheet, generation, row, column),
        Key(
            sheet,
            generation,
            (row + PAGE_ROWS - 1).min(LAST_ROW),
            (column + PAGE_COLUMNS - 1).min(LAST_COLUMN),
        ),
    )
}

/// The sheet's rows and columns as the zoomed window draws them. Excel gives each one a whole number of pixels
/// (a 30 pixel row takes 23 at 75%), so grid lines and borders stay sharp. The headings round by their own rule.
fn display_metrics(geometry: &calc_skin::WorksheetGeometry) -> calc_skin::metrics::GridMetrics {
    let zoom = worksheet_display_zoom(geometry.zoom);
    let whole = worksheet_metrics(geometry);
    let plain = whole.scaled(zoom);
    calc_skin::metrics::GridMetrics { header_w: plain.header_w, header_h: plain.header_h, ..whole.scaled_for_display(zoom, 1.) }
}

/// What was dragged stays where it was let go until the sheet shows what the workbook made of it. A refused change lets
/// it go back.
fn settle_drags(session: Session) {
    Effect::new(move |_| if !session.change_on_its_way() {
        object_drag::settle(session);
        open_notes::settle(session);
        chart_parts::settle(session);
        chart_ranges::settle(session);
    });
}

fn worksheet_display_zoom(zoom: u16) -> f64 {
    if zoom == 0 { 1.0 } else { f64::from(zoom) / 100.0 }
}

fn column_display_scale(show_formulas: bool) -> f64 {
    if show_formulas { 2.0 } else { 1.0 }
}

fn select_cell_or_merge(session: Session, at: Key, merges: &[Area]) -> Key {
    if let Some(area) = merge_at(merges, at) {
        select_areas(session, area.0, vec![area]);
        area.0
    } else {
        session.select_cell(at);
        at
    }
}

/// What a double click on a cell does when no macro has done something else: the details of a PivotTable, the cells its
/// formula reads, or editing at `caret`.
fn double_clicked(session: Session, key: Key, caret: Option<(String, u32)>) {
    if session.mode() != InputMode::Ready {
        return;
    }
    if matches!(session.worksheet_geometry(), Live::Ready(geometry) if pivot_detail::covers(&geometry.body.pivot_tables, key)) {
        pivot_detail::show(session, key);
    } else if !preferences::direct_editing(session).enabled() {
        let _ = session.run(&Invocation {
            command: CommandId::new("grid.select-direct-precedents"),
            args: serde_json::json!(key),
        });
    } else if let Some((displayed, offset)) = caret {
        session.begin_edit_at_caret(key, displayed, offset);
    } else {
        session.begin_edit(key, None);
    }
}

fn selected_areas(session: Session) -> Vec<Area> {
    match session.selection().map(|selection| selection.target) {
        Some(SourceRef::Cells { areas, .. }) => areas,
        _ => Vec::new(),
    }
}

fn range_batch(
    session: Session,
    label: &str,
    refusal: &str,
    change: impl FnOnce(Area) -> ModelChange,
) -> Result<Batch, String> {
    let areas = selected_areas(session);
    let ([selected], Some(stamp)) = (areas.as_slice(), session.stamp()) else {
        return Err(refusal.into());
    };
    Ok(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(label.into()),
        changes: vec![Change::Model(change(*selected))],
    })
}

/// The format of a command that gives one number format.
fn number_format_of(id: &str) -> CellFormatting {
    match edits::rule(id) {
        Some(Rule::Format(format)) => format,
        _ => unreachable!("{id} gives no number format"),
    }
}

fn rgb_css([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

fn selection_rectangle(session: Session, anchor: Key, to: Key) -> Area {
    let mut area = rectangle(anchor, to);
    if let Live::Ready(answer) = untrack(|| session.worksheet_geometry())
        && let Some(target) = area.area()
    {
        let merges = answer.body.merges.iter().filter_map(|merge| merge.area());
        area = Area::of(calc_skin::grid::expand_for_merges(target, merges));
    }
    area
}

fn select_range(session: Session, anchor: Key, to: Key) {
    select_areas(session, anchor, vec![selection_rectangle(session, anchor, to)]);
}

fn select_areas(session: Session, active: Key, areas: Vec<Area>) {
    session.select(Selection {
        seq: 0,
        target: SourceRef::Cells { sheet: Sheet(active.0, active.1), areas },
        active: Some(active),
        grouped: Vec::new(),
        item: None,
    });
}

fn subtract_selection(session: Session, active: Key, previous: &[Area], removed: Area) {
    let Some(removed) = removed.area() else { return };
    let remaining: Vec<Area> = previous.iter()
        .filter_map(|area| area.area())
        .flat_map(|area| area.subtract(removed))
        .map(Area::of)
        .collect();
    let Some(first) = remaining.first() else {
        // A worksheet always has an active cell. Preserve the original selection here.
        select_areas(session, active, previous.to_vec());
        return;
    };
    let active = if contains_cell(&remaining, active) { active } else { first.0 };
    select_areas(session, active, remaining);
}

/// Look for the stroke on the outside of the selected rectangle at the pointer.
fn selected_border(session: Session, drawn: Area, event: &leptos::ev::MouseEvent) -> Option<Direction> {
    // On a Mac Cmd is the key that copies what is dragged. Alt, which takes the drag to another sheet's tab, can be held
    // before the press or come after it.
    if !matches!(event.button(), 0 | 2) || event.meta_key() && !dna_kit::mac::on_mac()
        || session.mode() != InputMode::Ready
    {
        return None;
    }
    let areas = selected_areas(session);
    let [selected] = areas.as_slice() else { return None; };
    if !contains_cell(&areas, drawn.0) {
        return None;
    }
    // A merged cell can span several rows and columns, or be split at a
    // frozen pane. Hit-test only the outside edges painted on this piece.
    let (top, bottom, left, right) = merged::edges(*selected, drawn);
    let target = event.target()?.dyn_into::<leptos::web_sys::Element>().ok()?;
    if target.closest("[data-dnacalc=fill-handle]").ok()?.is_some() {
        return None;
    }
    let bounds = target.closest("td[data-cell]").ok()??.get_bounding_client_rect();
    let x = f64::from(event.client_x());
    let y = f64::from(event.client_y());
    [
        (top, y - bounds.top(), Direction::Up),
        (bottom, bounds.bottom() - y, Direction::Down),
        (left, x - bounds.left(), Direction::Left),
        (right, bounds.right() - x, Direction::Right),
    ].into_iter()
        .filter(|(on_border, distance, _)| *on_border && (0.0..=3.0).contains(distance))
        .min_by(|left, right| left.1.total_cmp(&right.1))
        .map(|(_, _, direction)| direction)
}

/// The cell of `sheet` under the pointer, or the nearest one to it.
fn pointer_cell(session: Session, event: &leptos::ev::PointerEvent, sheet: Sheet) -> Option<Key> {
    let grid = session.mounted::<autofit::GridElement>().0.get_untracked()?;
    pointer_hit(&grid, event, sheet).map(|(key, _)| key).or_else(|| nearest_cell(session, event, sheet))
}

fn nearest_cell(session: Session, event: &leptos::ev::PointerEvent, sheet: Sheet) -> Option<Key> {
    let place = (f64::from(event.client_x()), f64::from(event.client_y()));
    paging::nearest_cell(session, place).map(|at| Key(sheet.0, sheet.1, at.2, at.3)).or_else(|| {
        // Another sheet stands in the grid, to point at: what is drawn of it.
        let grid = session.mounted::<autofit::GridElement>().0.get_untracked()?;
        let ((left, right), (top, bottom)) = paging::cells_box(&grid)?;
        cell_at(&grid, (place.0.min(right - 1.0).max(left + 1.0), place.1.min(bottom - 1.0).max(top + 1.0)), sheet)
            .map(|(key, _)| key)
    })
}

fn pointer_hit(
    viewport: &leptos::web_sys::Element,
    event: &leptos::ev::PointerEvent,
    sheet: Sheet,
) -> Option<(Key, leptos::web_sys::Element)> {
    cell_at(viewport, (f64::from(event.client_x()), f64::from(event.client_y())), sheet)
}

fn cell_at(viewport: &leptos::web_sys::Element, (x, y): (f64, f64), sheet: Sheet) -> Option<(Key, leptos::web_sys::Element)> {
    let (x, y) = (x as f32, y as f32);
    let covering_cell = |element: leptos::web_sys::Element| {
        let cell = element.closest("td[data-cell]").ok()??;
        let bounds = cell.get_bounding_client_rect();
        let (x, y) = (f64::from(x), f64::from(y));
        (viewport.contains(Some(&cell))
            && bounds.left() <= x && x < bounds.right()
            && bounds.top() <= y && y < bounds.bottom()).then_some(cell)
    };
    let document = document();
    let cell = document.element_from_point(x, y).and_then(covering_cell).or_else(|| {
        // An in-cell editor can extend over a neighbor while keeping its original cell as ancestor.
        document.elements_from_point(x, y).iter()
            .filter_map(|element| element.dyn_into::<leptos::web_sys::Element>().ok())
            .find_map(covering_cell)
    })?;
    let row = cell.parent_element()?.get_attribute("aria-rowindex")?.parse().ok()?;
    let column = cell.get_attribute("aria-colindex")?.parse().ok()?;
    Some((Key(sheet.0, sheet.1, row, column), cell))
}

fn data_edge_command(direction: Direction, extend: bool) -> &'static str {
    match (direction, extend) {
        (Direction::Up, false) => "grid.data-edge-up",
        (Direction::Down, false) => "grid.data-edge-down",
        (Direction::Left, false) => "grid.data-edge-left",
        (Direction::Right, false) => "grid.data-edge-right",
        (Direction::Up, true) => "grid.extend-edge-up",
        (Direction::Down, true) => "grid.extend-edge-down",
        (Direction::Left, true) => "grid.extend-edge-left",
        (Direction::Right, true) => "grid.extend-edge-right",
    }
}

fn extend_selection(session: Session, at: Key) {
    session.mounted::<AddSelection>().0.set(None);
    let sheet = Sheet(at.0, at.1);
    let mut areas = match session.selection().map(|selection| selection.target) {
        Some(SourceRef::Cells { sheet: selected, areas }) if selected == sheet => areas,
        _ => Vec::new(),
    };
    let added = selection_rectangle(session, at, at);
    if covers_area(&areas, added) {
        if !session.adding_selection() {
            subtract_selection(session, session.active().unwrap_or(at), &areas, added);
            return;
        }
    } else {
        let Some(next) = add_disjoint_rectangle(session, areas, added) else { return };
        areas = next;
    }
    select_areas(session, added.0, areas);
}

fn move_added_range(session: Session, active: Key, update: impl FnOnce(&mut AdditionalRange)) {
    let pending = session.mounted::<AddSelection>().0;
    let mut range = pending.get_untracked().filter(|range| range.anchor == active)
        .unwrap_or_else(|| AdditionalRange {
            previous: selected_areas(session),
            anchor: active,
            cursor: active,
        });
    update(&mut range);
    let next = selection_rectangle(session, range.anchor, range.cursor);
    let Some(areas) = add_disjoint_rectangle(session, range.previous.clone(), next) else {
        return;
    };
    let anchor = range.anchor;
    pending.set(Some(range));
    select_areas(session, anchor, areas);
}

fn add_selection_step(session: Session, active: Key, direction: Direction, layout: &GridMetrics, merges: &[Area], extend: bool) {
    move_added_range(session, active, |range| {
        if extend {
            // A merge away from the cursor may have expanded the added rectangle.
            // Shift its visible edge just as for a single selection.
            let selected = selection_rectangle(session, range.anchor, range.cursor);
            range.cursor = shift_corner(selected, range.anchor, direction, layout, merges);
        } else {
            range.land(next_cell(range.cursor, direction, layout, merges), merges);
        }
    });
}

// A delayed navigation reply must still belong to this added range.
fn add_selection_query<Q: query::Query>(
    session: Session,
    active: Key,
    extend: bool,
    request: Q,
    destination: impl FnOnce(Result<Q::Answer, Refusal>) -> Result<Key, Refusal> + 'static,
) -> Result<(), String> {
    let geometry = match session.worksheet_geometry() {
        Live::Ready(answer) => answer.body,
        Live::Refused(reason) => {
            session.refuse(reason);
            return Ok(());
        }
        _ => return Err("The worksheet is still loading.".into()),
    };
    let stamp = session.stamp().ok_or("The worksheet is still loading.")?;
    let view = session.view();
    let selection = session.selection();
    session.ask_once(request, move |answer| {
        if !session.adding_selection() || session.view() != view || session.mode() != InputMode::Ready
            || session.stamp() != Some(stamp) || session.selection() != selection
        {
            return;
        }
        let result = match answer {
            Ok(found) if found.stamp == stamp && found.coverage == calc_skin::Coverage::Complete => Ok(found.body),
            Ok(_) => return,
            Err(reason) => Err(reason),
        };
        let to = match destination(result) {
            Ok(to) => to,
            Err(reason) => return session.refuse(reason),
        };
        move_added_range(session, active, |range| {
            if extend {
                range.cursor = to;
            } else {
                range.land(to, &geometry.merges);
            }
        });
    });
    Ok(())
}

fn added_corner(session: Session, active: Key) -> Key {
    let cursor = session.mounted::<AddSelection>().0.with_untracked(|pending| {
        pending.as_ref().filter(|range| range.anchor == active).map_or(active, |range| range.cursor)
    });
    selection_rectangle(session, active, cursor).opposite(active)
}

fn add_selection_edge(session: Session, active: Key, direction: Direction, extend: bool) -> Result<(), String> {
    // Match single-area navigation. Shift starts at the free corner of
    // the expanded rectangle. Ctrl+Arrow alone starts at the active cell.
    let at = if extend { added_corner(session, active) } else { active };
    add_selection_query(session, active, extend, query::DataEdgeFrom { at, direction }, std::convert::identity)
}

fn add_selection_boundary(session: Session, destination: SheetBoundary, extend: bool) -> Result<(), String> {
    let active = session.active().ok_or("No cell is selected.")?;
    if destination == SheetBoundary::UsedEnd {
        let request = query::SpecialCellsOf {
            areas: vec![Area(active, active)], active, kind: calc_skin::SpecialCells::LastCell,
        };
        return add_selection_query(session, active, extend, request, move |result| match result {
            Ok(found) => Ok(found.active),
            // Go To Special finds nothing on an empty sheet. Ctrl+End still targets A1.
            Err(Refusal::Excel { reason }) if reason == "No cells were found." => Ok(Key(active.0, active.1, 1, 1)),
            Err(reason) => Err(reason),
        });
    }
    let geometry = match session.worksheet_geometry() {
        Live::Ready(answer) => answer.body,
        Live::Refused(reason) => {
            session.refuse(reason);
            return Ok(());
        }
        _ => return Err("The worksheet is still loading.".into()),
    };
    move_added_range(session, active, |range| {
        // Keep the free corner's row when extending, just as Shift+Arrow
        // does. Home alone starts a new rectangle on the cursor's row.
        if extend {
            range.cursor = selection_rectangle(session, range.anchor, range.cursor).opposite(range.anchor);
        }
        let (row, column) = geometry.home();
        range.cursor.3 = column;
        if destination == SheetBoundary::SheetStart {
            range.cursor.2 = row;
        }
        if !extend {
            range.land(range.cursor, &geometry.merges);
        }
    });
    Ok(())
}

fn add_disjoint_rectangle(session: Session, mut areas: Vec<Area>, next: Area) -> Option<Vec<Area>> {
    let grid = next.area().expect("the rectangle is within the worksheet");
    let mut existing = areas.iter().filter_map(|area| area.area());
    if existing.clone().any(|area| area.contains(grid.first()) && area.contains(grid.last())) {
        return Some(areas);
    }
    if existing.any(|area| area.intersection(grid).is_some()) {
        refuse_selection(session, "Adding an overlapping worksheet range");
        return None;
    }
    areas.push(next);
    Some(areas)
}

fn refuse_selection(session: Session, what: &str) {
    session.refuse(Refusal::NotModelled { owner: "dc-s2xup".into(), what: what.into() });
}

fn visible_bands(first: u32, last: u32, frozen: u32) -> Vec<(u32, u32)> {
    if frozen == 0 {
        vec![(first, last)]
    } else if first <= frozen + 1 {
        vec![(1, last.max(frozen))]
    } else {
        vec![(1, frozen), (first, last)]
    }
}

fn scroll_delta(start: f64, end: f64, visible_start: f64, visible_end: f64) -> i32 {
    if start < visible_start {
        (start - visible_start).floor() as i32
    } else if end > visible_end {
        (end - visible_end).min(start - visible_start).ceil() as i32
    } else {
        0
    }
}

fn offset_within(mut element: HtmlElement, container: &HtmlElement) -> Option<(f64, f64)> {
    let (mut left, mut top) = (0.0, 0.0);
    loop {
        left += f64::from(element.offset_left());
        top += f64::from(element.offset_top());
        let parent = element.offset_parent()?;
        if parent.is_same_node(Some(container.as_ref())) {
            return Some((left, top));
        }
        element = parent.dyn_into().ok()?;
    }
}

#[derive(Clone, Copy)]
struct TabRun {
    workbook: calc_skin::WorkbookId,
    current: Key,
    start_column: u32,
}

/// `stamp` is the workbook's newest revision, which the page may not show yet after an entry.
fn walk_on(direction: Walk, session: Session, stamp: Option<Stamp>, tab_run: StoredValue<Option<TabRun>>, layout: &GridMetrics, merges: &[Area]) {
    if let Some(mut selection) = session.selection() {
        if direction.in_selection(&mut selection, layout, merges) {
            tab_run.set_value(None);
            session.select(selection);
        } else if protection::selecting_limited(session) {
            tab_run.set_value(None);
            session.navigate(Target::LimitedKey(match direction {
                Walk::Down => LimitedKey::Enter,
                Walk::Up => LimitedKey::BackEnter,
                Walk::Right => LimitedKey::Tab,
                Walk::Left => LimitedKey::BackTab,
            }));
        } else if matches!(direction, Walk::Right) && selection.active.is_some_and(|at| tables::next_row(session, stamp, at, layout)) {
            tab_run.set_value(None);
        } else if let (Some(at), Some(stamp)) = (selection.active, stamp) {
            let workbook = stamp.workbook;
            let run = tab_run.get_value().filter(|run| (run.workbook, run.current) == (workbook, at));
            let start_column = run.map_or(at.3, |run| run.start_column);
            let horizontal = matches!(direction, Walk::Right | Walk::Left);
            let from = if horizontal { at } else { Key(at.0, at.1, at.2, start_column) };
            let destination = next_cell(from, direction.direction(), layout, merges);
            let current = select_cell_or_merge(session, destination, merges);
            tab_run.set_value(horizontal.then_some(TabRun { workbook, current, start_column }));
        }
    }
}

fn copy_from_above(session: Session, copy_value: bool) -> Result<(), String> {
    let (Some(at), Some(stamp)) = (session.active(), session.stamp()) else {
        return Err("No worksheet cell is selected.".into());
    };
    if at.2 == 1 {
        return Ok(());
    }
    let above = step(at, -1, 0);
    let view = session.view();
    let revision = |stamp: Stamp| (stamp.workbook, stamp.model);
    let current = move || session.active() == Some(at) && session.view() == view
        && matches!(session.mode(), InputMode::Ready | InputMode::Enter | InputMode::Edit)
        && session.stamp().map(revision) == Some(revision(stamp));
    if copy_value {
        session.ask_in_turn(query::Cells { interest: Interest::Area(Area(above, above)) }, move |result| {
            if !current() { return; }
            match result {
                Ok(answer) if revision(answer.stamp) == revision(stamp) => {
                    let Some(cell) = answer.body.cells.into_iter().find(|cell| cell.at == above) else { return; };
                    match cell.shown.provenance {
                        Provenance::Empty => {}
                        Provenance::Literal | Provenance::Calculated { .. } => {
                            let value = cell.shown.value;
                            if value != RawValue::Blank {
                                session.copy_into_edit(at, value.display(), Some(value));
                            }
                        }
                        Provenance::Refused { owner, reason } => session.refuse(Refusal::NotModelled { owner, what: reason }),
                        _ => session.refuse(Refusal::Invalid { reason: "Calculate the cell above before copying its value.".into() }),
                    }
                }
                Ok(_) => {}
                Err(reason) => session.refuse(reason),
            }
        });
    } else {
        session.ask_in_turn(query::Formula { at: above }, move |result| {
            if !current() { return; }
            match result {
                Ok(answer) if revision(answer.stamp) == revision(stamp) && !answer.body.input.is_empty() => {
                    session.copy_into_edit(at, answer.body.input, None);
                }
                Ok(_) => {}
                Err(reason) => session.refuse(reason),
            }
        });
    }
    Ok(())
}

/// Ctrl+; and Ctrl+Shift+:, in the cell or at the caret of the entry. Like a typed text it replaces what the cell held.
fn type_now(session: Session, time: bool) -> Result<(), String> {
    let at = session.active().ok_or("No worksheet cell is selected.")?;
    session.type_text_of(at, query::NowTextOf { time });
    Ok(())
}

/// The grid's commands for `view`, with the keys of the Excel profile. A view that mounts the
/// grid returns these from `View::commands`.
pub fn commands(view: &dna_kit::view::Scope, session: Session) -> Vec<ViewCommand> {
    let tab_run = StoredValue::new(None);
    let last_number_format = StoredValue::new(None::<(calc_skin::Stamp, &'static str)>);
    let axes = Memo::new(move |_| match session.worksheet_geometry() {
        Live::Ready(answer) => (worksheet_metrics(&answer.body), answer.body.merges),
        _ => (GridMetrics::default(), Vec::new()),
    });
    let select_bands = |id, label, chord, rows| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            let Some(mut selection) = session.selection() else {
                return Err("Select worksheet cells first.".into());
            };
            let SourceRef::Cells { areas, .. } = &mut selection.target else {
                return Err("Select worksheet cells first.".into());
            };
            let geometry = match session.worksheet_geometry() {
                Live::Ready(answer) => answer.body,
                Live::Refused(reason) => {
                    session.refuse(reason);
                    return Ok(());
                }
                _ => return Err("The worksheet is still loading.".into()),
            };
            if let [selected] = areas.as_mut_slice() {
                if rows {
                    let (first, last) = row_selection_columns(*selected, &geometry);
                    selected.0.3 = first;
                    selected.1.3 = last;
                } else {
                    let (first, last) = column_selection_rows(*selected, &geometry);
                    selected.0.2 = first;
                    selected.1.2 = last;
                    if let Some(active) = selection.active.as_mut() {
                        active.2 = active.2.clamp(first, last);
                    }
                }
            } else {
                let Some(&Area(at, _)) = areas.first() else {
                    return Err("Select worksheet cells first.".into());
                };
                if areas.iter().any(|area| containing_table(*area, &geometry).is_some()) {
                    refuse_selection(session, "Expanding multiple selections inside a table");
                    return Ok(());
                }
                // Project first so areas that share rows or columns never count a cell twice.
                *areas = dna_kit::dialogs::axis_size::area_bands(areas, rows).into_iter()
                    .map(|(first, last)| heading_area(at, rows, first, last))
                    .collect();
            }
            tab_run.set_value(None);
            session.mounted::<AddSelection>().0.set(None);
            session.select(selection);
            Ok(())
        })
        .when("mode:ready")
    };
    let navigation = |id, label, chord, direction, extend: bool, data_edge: bool| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            let anchor = session.active().ok_or("No cell is selected.")?;
            tab_run.set_value(None);
            if session.scroll_lock() && !extend && !data_edge {
                return paging::scroll_band(session, direction);
            }
            let to_edge = session.consume_end_mode() || data_edge;
            if session.adding_selection() {
                if to_edge {
                    return add_selection_edge(session, anchor, direction, extend);
                } else {
                    axes.with_untracked(|(layout, merges)| add_selection_step(session, anchor, direction, layout, merges, extend));
                }
                return Ok(());
            }
            let extend = extend || session.extending_selection();
            if to_edge {
                session.navigate(Target::DataEdge { direction, extend });
            } else if extend {
                let areas = selected_areas(session);
                let to = axes.with_untracked(|(layout, merges)| match areas.as_slice() {
                    [selected] => shift_corner(*selected, anchor, direction, layout, merges),
                    _ => next_cell(anchor, direction, layout, merges),
                });
                select_range(session, anchor, to);
            } else if protection::selecting_limited(session) {
                session.navigate(Target::LimitedKey(match direction {
                    Direction::Up => LimitedKey::Up,
                    Direction::Down => LimitedKey::Down,
                    Direction::Left => LimitedKey::Left,
                    Direction::Right => LimitedKey::Right,
                }));
            } else {
                axes.with_untracked(|(layout, merges)| {
                    let at = next_cell(anchor, direction, layout, merges);
                    select_cell_or_merge(session, at, merges);
                });
            }
            Ok(())
        })
        .when("mode:ready")
    };
    let boundary = |id, label, chord, destination, extend: bool| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            tab_run.set_value(None);
            let end = session.consume_end_mode();
            let destination = match (destination, end) {
                (SheetBoundary::RowStart, true) => SheetBoundary::UsedEnd,
                (destination, _) => destination,
            };
            if session.adding_selection() {
                return add_selection_boundary(session, destination, extend);
            }
            // The active cell can be there already, scrolled out of view: Excel shows it again.
            if !extend && let Some(at) = session.active() && let Live::Ready(answer) = session.worksheet_geometry()
                && let (row, column) = answer.body.home()
                && at.3 == column
                && match destination {
                    SheetBoundary::RowStart => true,
                    SheetBoundary::SheetStart => at.2 == row,
                    _ => false,
                }
            {
                reveal(session, at);
            }
            session.navigate(if extend || session.extending_selection() {
                Target::ExtendToBoundary(destination)
            } else {
                Target::Boundary(destination)
            });
            Ok(())
        })
        .when("mode:ready")
    };
    let cycle_areas = |id, label, chord, forward| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            let Some(mut selection) = session.selection() else { return Ok(()) };
            let (SourceRef::Cells { areas, .. }, Some(active)) = (&selection.target, selection.active.and_then(Key::cell))
            else {
                return Ok(());
            };
            if areas.len() < 2 {
                return Ok(());
            }
            let Some(current) = areas.iter().position(|area| area.area().is_some_and(|range| range.contains(active))) else {
                return Ok(());
            };
            let offset = if forward { 1 } else { areas.len() - 1 };
            selection.active = Some(areas[(current + offset) % areas.len()].0);
            tab_run.set_value(None);
            session.mounted::<AddSelection>().0.set(None);
            session.select(selection);
            Ok(())
        })
        .when("mode:ready")
    };
    let walk = |id, label, chord, direction: Walk| {
        ViewCommand::new(view, id, label, &[chord], move |_| {
            let advance = move |stamp| axes.with_untracked(|(layout, merges)| {
                walk_on(direction, session, stamp, tab_run, layout, merges);
            });
            if session.mode().editing() {
                if matches!(direction, Walk::Down) {
                    column_completion::accept(session);
                }
                let selection = session.selection();
                let view = session.view();
                session.commit_edit_then_with_stamp(move |stamp| {
                    if selection.is_some_and(|original| selection_unchanged(session, original)) && session.view() == view {
                        advance(Some(stamp));
                    }
                });
            } else if matches!(direction, Walk::Down) && session.consume_end_mode() {
                tab_run.set_value(None);
                session.navigate(Target::Boundary(SheetBoundary::RowEnd));
            } else if matches!(direction, Walk::Down) && !session.context().read_only
                && dna_kit::paste_special::paste_once(session)?
            {
                tab_run.set_value(None);
            } else {
                advance(session.stamp());
            }
            Ok(())
        })
        .when("!mode:key-tips && !mode:object")
        .in_editor()
    };
    let select = |id, label, chords: &[&'static str]| {
        let kind = edits::special_cells(id).expect("cells to select");
        ViewCommand::new(view, id, label, chords, move |_| {
            let active = session.active().ok_or("No worksheet cell is selected.")?;
            session.mounted::<AddSelection>().0.set(None);
            session.select_special(query::SpecialCellsOf { areas: selected_areas(session), active, kind });
            Ok(())
        })
        .when("mode:ready")
    };
    let select_related = |id, label, chords: &[&'static str]| {
        let kind = edits::special_cells(id).expect("cells to select");
        ViewCommand::new(view, id, label, chords, move |invocation| {
            let (active, areas) = if invocation.args.is_null() {
                let active = session.active().ok_or("No worksheet cell is selected.")?;
                (active, selected_areas(session))
            } else {
                let at = serde_json::from_value(invocation.args.clone())
                    .map_err(|_| "Choose a worksheet cell.")?;
                (at, vec![Area(at, at)])
            };
            session.mounted::<AddSelection>().0.set(None);
            session.select_special(query::SpecialCellsOf { areas, active, kind });
            Ok(())
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready")
    };
    let select_kind = |id, label| select_related(id, label, &[]);
    let total = |id, label, chords: &[&'static str]| {
        let function = totals::function(id).expect("a total");
        ViewCommand::new(view, id, label, chords, move |_| autosum::auto_sum(session, &selected_areas(session), function))
            .when("mode:ready && writable")
    };
    let edit = |id, label, chords: &[&'static str]| edits::command(view, session, id, label, chords);
    // Within a PivotTable they are its own Group and Ungroup.
    let outline = |id: &'static str, label: &'static str, chord, pivot: fn(Session) -> Result<(), String>| {
        ViewCommand::new(view, id, label, &[chord], move |invocation| {
            if pivot_menu::table(session).is_some() { pivot(session) } else { edits::run(session, id, label, &invocation.args) }
        })
        .when("mode:ready && writable")
    };
    let freeze = |id, label| {
        ViewCommand::new(view, id, label, &[], move |invocation| {
            let off_origin = session.active().map(|at| {
                let Area(first, _) = paging::projected(session, at);
                (first.2, first.3) != (1, 1) || session.mounted::<ViewportScroll>().scrolled.get_untracked()
            });
            edits::run_at(session, id, label, &invocation.args, off_origin)
        })
        .when("mode:ready && writable")
        .state(StateBinding::Freeze)
    };
    let autofit = |id, label: &'static str, rows| {
        ViewCommand::new(view, id, label, &[], move |invocation| {
            autofit::fit(session, rows, label, &invocation.args)
        })
            .args(dna_kit::commands::Args::Any)
            .when("mode:ready && writable")
    };
    let number_format = |id: &'static str, label: &'static str, chord| {
        let format = number_format_of(id);
        // The host puts its regional code in place of a shortcut's, so only a fixed code can be compared.
        let shown = format.number_format.clone().filter(|_| format.number_shortcut.is_none());
        ViewCommand::new(view, id, label, &[chord], move |_| {
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or(edits::TO_FORMAT)?;
            session.submit_then_with_stamp(format_batch(stamp, label, areas, format.clone()), move |accepted| {
                last_number_format.set_value(Some((accepted, id)));
            });
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::NumberFormat(shown.map(Into::into)))
    };
    let mut commands = vec![
        navigation("grid.move-down", "Move down", "ArrowDown", Direction::Down, false, false),
        navigation("grid.move-up", "Move up", "ArrowUp", Direction::Up, false, false),
        navigation("grid.move-left", "Move left", "ArrowLeft", Direction::Left, false, false),
        navigation("grid.move-right", "Move right", "ArrowRight", Direction::Right, false, false),
        cycle_areas("grid.next-area", "Move to the next selected area", "Ctrl+Alt+ArrowRight", true),
        cycle_areas("grid.previous-area", "Move to the previous selected area", "Ctrl+Alt+ArrowLeft", false),
        ViewCommand::new(view, "grid.extend-selection", "Extend Selection", &["F8"], move |_| {
            session.toggle_extend_selection();
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.add-selection-mode", "Add to Selection", &["Shift+F8"], move |_| {
            session.mounted::<AddSelection>().0.set(None);
            session.toggle_add_selection();
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.select-active-cell", "Select only the active cell", &["Shift+Backspace"], move |_| {
            let active = session.active().ok_or("No worksheet cell is selected.")?;
            session.mounted::<AddSelection>().0.set(None);
            axes.with_untracked(|(_, merges)| select_cell_or_merge(session, active, merges));
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.fill-handle", "Fill Handle", &[], move |invocation| {
            fill_handle::commit(session, invocation)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.move-range", "Move Selected Cells", &[], move |invocation| {
            range_drag::commit(session, invocation, false)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.copy-range", "Copy Selected Cells", &[], move |invocation| {
            range_drag::commit(session, invocation, true)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.insert-range", "Insert Selected Cells", &[], move |invocation| {
            range_drag::commit_insert(session, invocation)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.cell-dragging-on", "Enable Fill Handle and Cell Drag-and-Drop", &[], move |_| {
            preferences::cell_dragging(session).set(true);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.cell-dragging-off", "Disable Fill Handle and Cell Drag-and-Drop", &[], move |_| {
            fill_handle::cancel_active(session);
            range_drag::cancel_active(session);
            preferences::cell_dragging(session).set(false);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.overwrite-alerts-on", "Turn On Cell Overwrite Alerts", &[], move |_| {
            preferences::overwrite_alert(session).set(true);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.overwrite-alerts-off", "Turn Off Cell Overwrite Alerts", &[], move |_| {
            preferences::overwrite_alert(session).set(false);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.table-names-on", "Use Table Names in Formulas", &[], move |_| {
            preferences::table_names(session).set(true);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.table-names-off", "Turn Off Table Names in Formulas", &[], move |_| {
            preferences::table_names(session).set(false);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.generate-getpivotdata-on", "Generate GetPivotData", &[], move |_| {
            preferences::generate_getpivotdata(session).set(true);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.generate-getpivotdata-off", "Turn Off Generate GetPivotData", &[], move |_| {
            preferences::generate_getpivotdata(session).set(false);
            Ok(())
        })
        .when("mode:ready"),
        select_bands("grid.select-rows", "Select entire rows", "Shift+Space", true),
        select_bands("grid.select-columns", "Select entire columns", "Ctrl+Space", false),
        ViewCommand::new(view, "grid.select-heading", "Select Worksheet from Header", &[], move |invocation| {
            select_heading(session, &invocation.args)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready"),
        ViewCommand::new(view, "grid.toggle-checkbox", "Toggle Linked Worksheet Checkbox", &[], move |invocation| {
            objects::toggle_checkbox(session, invocation)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.select-object", "Select Worksheet Object", &[], move |invocation| {
            objects::select(session, invocation)
        })
            .args(dna_kit::commands::Args::Any)
        .when("!editing"),
        ViewCommand::new(view, "grid.first-object", "Select First Worksheet Object", &["Ctrl+Alt+5"], move |_| {
            objects::traverse(session, objects::Traversal::First)
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.next-object", "Select Next Worksheet Object", &["Tab"], move |_| {
            objects::traverse(session, objects::Traversal::Next)
        })
        .when("mode:object"),
        ViewCommand::new(view, "grid.previous-object", "Select Previous Worksheet Object", &["Shift+Tab"], move |_| {
            objects::traverse(session, objects::Traversal::Previous)
        })
        .when("mode:object"),
        ViewCommand::new(view, dna_kit::dialogs::go_to::SELECT_OBJECTS, "Select Worksheet Objects from Cells", &[], move |_| {
            objects::traverse(session, objects::Traversal::All)
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.select-all-objects", "Select All Worksheet Objects", &["Ctrl+a", "Ctrl+Shift+Space"], move |_| {
            objects::traverse(session, objects::Traversal::All)
        })
        .when("mode:object"),
        select("grid.select-all", "Select Region or Worksheet", &["Ctrl+a", "Ctrl+Shift+Space"]),
        select("grid.select-current-region", "Select the Current Region", &["Ctrl+Shift+*"]),
        select("grid.select-visible", "Visible Cells Only", &["Alt+;"]),
        ViewCommand::new(view, "grid.scroll-lock", "Scroll Lock", &["ScrollLock"], move |_| {
            session.toggle_scroll_lock();
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.end-mode", "End Mode", &["End"], move |_| {
            session.toggle_end_mode();
            Ok(())
        })
        .when("mode:ready"),
        boundary("grid.row-start", "Go to the start of the row", "Home", SheetBoundary::RowStart, false),
        boundary("grid.sheet-start", "Go to the start of the worksheet", "Ctrl+Home", SheetBoundary::SheetStart, false),
        boundary("grid.used-end", "Go to the last used cell", "Ctrl+End", SheetBoundary::UsedEnd, false),
        boundary("grid.extend-to-row-start", "Extend the selection to the start of the row", "Shift+Home", SheetBoundary::RowStart, true),
        boundary("grid.extend-to-sheet-start", "Extend the selection to the start of the worksheet", "Ctrl+Shift+Home", SheetBoundary::SheetStart, true),
        boundary("grid.extend-to-used-end", "Extend the selection to the last used cell", "Ctrl+Shift+End", SheetBoundary::UsedEnd, true),
        ViewCommand::new(view, "grid.reveal-active", "Scroll to the active cell", &["Ctrl+Backspace"], move |_| {
            reveal(session, session.active().ok_or("No worksheet cell is selected.")?);
            Ok(())
        }).when("mode:ready"),
        navigation(data_edge_command(Direction::Up, false), "Go to the data edge above", "Ctrl+ArrowUp", Direction::Up, false, true),
        navigation(data_edge_command(Direction::Down, false), "Go to the data edge below", "Ctrl+ArrowDown", Direction::Down, false, true),
        navigation(data_edge_command(Direction::Left, false), "Go to the data edge to the left", "Ctrl+ArrowLeft", Direction::Left, false, true),
        navigation(data_edge_command(Direction::Right, false), "Go to the data edge to the right", "Ctrl+ArrowRight", Direction::Right, false, true),
        navigation(data_edge_command(Direction::Up, true), "Extend to the data edge above", "Ctrl+Shift+ArrowUp", Direction::Up, true, true),
        navigation(data_edge_command(Direction::Down, true), "Extend to the data edge below", "Ctrl+Shift+ArrowDown", Direction::Down, true, true),
        navigation(data_edge_command(Direction::Left, true), "Extend to the data edge to the left", "Ctrl+Shift+ArrowLeft", Direction::Left, true, true),
        navigation(data_edge_command(Direction::Right, true), "Extend to the data edge to the right", "Ctrl+Shift+ArrowRight", Direction::Right, true, true),
        walk("grid.walk-down", "Commit and move down", "Enter", Walk::Down),
        walk("grid.walk-up", "Commit and move up", "Shift+Enter", Walk::Up),
        walk("grid.walk-right", "Commit and move right", "Tab", Walk::Right),
        walk("grid.walk-left", "Commit and move left", "Shift+Tab", Walk::Left),
        number_format("grid.format-general", "Apply General Format", "Ctrl+Shift+~"),
        number_format("grid.format-number", "Apply Number Format", "Ctrl+Shift+!"),
        number_format("grid.format-percentage", "Apply Percentage Format", "Ctrl+Shift+%"),
        number_format("grid.format-scientific", "Apply Scientific Format", "Ctrl+Shift+^"),
        number_format("grid.format-currency", "Apply Currency Format", "Ctrl+Shift+$"),
        number_format("grid.format-date", "Apply Date Format", "Ctrl+Shift+#"),
        number_format("grid.format-time", "Apply Time Format", "Ctrl+Shift+@"),
        edit("grid.wrap-text", "Wrap Text", &[]).state(StateBinding::Wrap),
        edit("grid.bold", "Bold", &["Ctrl+b", "Ctrl+2"]).state(StateBinding::Bold),
        edit("grid.italic", "Italic", &["Ctrl+i", "Ctrl+3"]).state(StateBinding::Italic),
        edit("grid.underline", "Underline", &["Ctrl+u", "Ctrl+4"]).state(StateBinding::Underline),
        edit("grid.strikethrough", "Strikethrough", &["Ctrl+5"]).state(StateBinding::Strikethrough),
        ViewCommand::new(view, "grid.commit-selection", "Enter in Selection", &["Ctrl+Enter"], move |_| {
            tab_run.set_value(None);
            session.commit_edit_selection();
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.commit-legacy-array", "Enter Array Formula", &["Ctrl+Shift+Enter"], move |_| {
            tab_run.set_value(None);
            session.commit_legacy_array();
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.cycle-corner", "Move to the next selection corner", &["Ctrl+."], move |_| {
            let mut selection = session.selection().ok_or("No worksheet cell is selected.")?;
            let (Some(active), SourceRef::Cells { areas, .. }) = (selection.active, &selection.target) else {
                return Err("No worksheet cell is selected.".into());
            };
            let [Area(first, last)] = areas.as_slice() else {
                refuse_selection(session, "Cycling corners of a multi-area selection");
                return Ok(());
            };
            if session.adding_selection() {
                refuse_selection(session, "Cycling corners in Add to Selection mode");
                return Ok(());
            }
            let corners = [
                *first,
                Key(first.0, first.1, first.2, last.3),
                *last,
                Key(first.0, first.1, last.2, first.3),
            ].map(|at| axes.with_untracked(|(_, merges)| merge_at(merges, at).map_or(at, |area| area.0)));
            let Some(position) = corners.iter().position(|&corner| corner == active) else {
                refuse_selection(session, "Cycling corners from inside a selection");
                return Ok(());
            };
            if let Some(next) = corners.into_iter().cycle().skip(position + 1).take(3).find(|&corner| corner != active) {
                tab_run.set_value(None);
                selection.active = Some(next);
                session.select(selection);
            }
            Ok(())
        }).when("mode:ready"),
        navigation("grid.extend-down", "Extend down", "Shift+ArrowDown", Direction::Down, true, false),
        navigation("grid.extend-up", "Extend up", "Shift+ArrowUp", Direction::Up, true, false),
        navigation("grid.extend-left", "Extend left", "Shift+ArrowLeft", Direction::Left, true, false),
        navigation("grid.extend-right", "Extend right", "Shift+ArrowRight", Direction::Right, true, false),
        edit("grid.fill-down", "Fill Down", &["Ctrl+D"]),
        edit("grid.fill-right", "Fill Right", &["Ctrl+R"]),
        edit("grid.fill-up", "Fill Up", &[]),
        edit("grid.fill-left", "Fill Left", &[]),
        edit("grid.flash-fill", "Flash Fill", &["Ctrl+E"]),
        edit("grid.all-borders", "All Borders", &[]),
        edit("grid.outline-border", "Outline Border", &["Ctrl+Shift+&"]),
        edit("grid.thick-outside-borders", "Thick Outside Borders", &[]),
        edit("grid.double-bottom-border", "Bottom Double Border", &[]),
        edit("grid.thick-bottom-border", "Thick Bottom Border", &[]),
        edit("grid.top-bottom-border", "Top and Bottom Border", &[]),
        edit("grid.top-thick-bottom-border", "Top and Thick Bottom Border", &[]),
        edit("grid.top-double-bottom-border", "Top and Double Bottom Border", &[]),
        edit("grid.no-border", "No Border", &["Ctrl+Shift+_"]),
        edit("grid.top-border", "Top Border", &[]),
        edit("grid.bottom-border", "Bottom Border", &[]),
        edit("grid.left-border", "Left Border", &[]),
        edit("grid.right-border", "Right Border", &[]),
        ViewCommand::new(view, "grid.add-selection", "Add cell to selection", &[], move |invocation| {
            let at = serde_json::from_value(invocation.args.clone()).map_err(|_| "Choose a worksheet cell.")?;
            tab_run.set_value(None);
            extend_selection(session, at);
            Ok(())
        })
            .args(dna_kit::commands::Args::Any).when("mode:ready"),
        edit("grid.clear-contents", "Clear Contents", &["Delete"]),
        outline("grid.group", "Group", "Alt+Shift+ArrowRight", pivot_item_menu::group),
        outline("grid.ungroup", "Ungroup", "Alt+Shift+ArrowLeft", pivot_item_menu::ungroup),
        edit("grid.show-detail", "Show Detail", &[]),
        edit("grid.hide-detail", "Hide Detail", &[]),
        edit("grid.hide-columns", "Hide Columns", &["Ctrl+0"]),
        edit("grid.hide-rows", "Hide Rows", &["Ctrl+9"]),
        edit("grid.unhide-rows", "Unhide Rows", &["Ctrl+Shift+("]),
        edit("grid.unhide-columns", "Unhide Columns", &["Ctrl+Shift+)"]),
        autofit("grid.autofit-columns", "AutoFit Column Width", false),
        autofit("grid.autofit-rows", "AutoFit Row Height", true),
        ViewCommand::new(view, "grid.resize-axis", "Resize a worksheet row or column", &[], move |invocation| {
            axis_resize::commit(session, invocation)
        })
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable"),
        edit("grid.toggle-gridlines", "Toggle Gridlines", &[]).state(StateBinding::Gridlines),
        edit("grid.toggle-headings", "Toggle Headings", &[]).state(StateBinding::Headings),
        edit("grid.view-normal", "Normal View", &[]),
        edit("grid.view-page-layout", "Page Layout View", &[]),
        edit("grid.view-page-break-preview", "Page Break Preview", &[]),
        edit("grid.toggle-outline-symbols", "Show or Hide Outline Symbols", &["Ctrl+8"]),
        edit("grid.toggle-formulas", "Show Formulas", &["Ctrl+`"]),
        edit("grid.zoom-in", "Zoom Worksheet In", &["Ctrl+Alt+=", "Ctrl+Alt++"]).state(StateBinding::Zoom),
        edit("grid.zoom-out", "Zoom Worksheet Out", &["Ctrl+Alt+-"]).state(StateBinding::Zoom),
        freeze("grid.freeze-panes", "Freeze or Unfreeze Panes"),
        freeze("grid.freeze-top-row", "Freeze Top Row"),
        freeze("grid.freeze-first-column", "Freeze First Column"),
        edit("grid.toggle-filter", "Toggle Filter", &["Ctrl+Shift+L"]),
        edit("grid.reapply-filter", "Reapply Filter", &["Ctrl+Alt+L"]),
        total("grid.auto-sum", "AutoSum", &["Alt+="]),
        total("grid.auto-average", "Average", &[]),
        total("grid.auto-count", "Count Numbers", &[]),
        total("grid.auto-max", "Max", &[]),
        total("grid.auto-min", "Min", &[]),
        select_kind("grid.select-formulas", "Select Formulas"),
        select_kind("grid.select-constants", "Select Constants"),
        select_related("grid.select-notes", "Select Cells with Notes", &["Ctrl+Shift+O"]),
        select_related("grid.select-array", "Select Current Array", &["Ctrl+/"]),
        select_related("grid.select-row-differences", "Select Row Differences", &["Ctrl+\\"]),
        select_related("grid.select-column-differences", "Select Column Differences", &["Ctrl+Shift+|"]),
        select_kind("grid.select-conditional-formats", "Select Conditional Formatting"),
        select_kind("grid.select-validation", "Select Data Validation"),
        edit("grid.insert-worksheet", "Insert Worksheet", &["Shift+F11", "Alt+Shift+F1"]),
        // The New Sheet button after the tabs puts the sheet after the active one.
        edit("grid.new-worksheet", "New Sheet", &[]),
        ViewCommand::new(view, "grid.edit-cell", "Edit the cell", &["F2"], move |_| {
            let at = session.active().ok_or("No cell is selected.")?;
            edit_cell::from_key(session, at);
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.in-cell-editing-off", "Turn Off Editing Directly in Cells", &[], move |_| {
            preferences::direct_editing(session).set(false);
            Ok(())
        })
        .when("mode:ready"),
        ViewCommand::new(view, "grid.in-cell-editing-on", "Turn On Editing Directly in Cells", &[], move |_| {
            preferences::direct_editing(session).set(true);
            Ok(())
        })
        .when("mode:ready"),
        select_related("grid.select-direct-precedents", "Select Direct Precedents", &["Ctrl+["]),
        select_related("grid.select-direct-dependents", "Select Direct Dependents", &["Ctrl+]"]),
        select_related("grid.select-all-precedents", "Select All Precedents", &["Ctrl+Shift+{", "Ctrl+Shift+["]),
        select_related("grid.select-all-dependents", "Select All Dependents", &["Ctrl+Shift+}", "Ctrl+Shift+]"]),
        ViewCommand::new(view, "grid.copy-formula-above", "Copy the formula from above", &["Ctrl+'"], move |_| {
            copy_from_above(session, false)
        })
        .when("!mode:key-tips && !mode:object && !mode:point && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.copy-value-above", "Copy the value from above", &["Ctrl+Shift+\"", "Ctrl+Shift+'"], move |_| {
            copy_from_above(session, true)
        })
        .when("!mode:key-tips && !mode:object && !mode:point && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.insert-date", "Enter today's date", &["Ctrl+;"], move |_| type_now(session, false))
            .when("!mode:key-tips && !mode:object && writable")
            .in_editor(),
        ViewCommand::new(view, "grid.insert-time", "Enter the time now", &["Ctrl+Shift+:"], move |_| type_now(session, true))
            .when("!mode:key-tips && !mode:object && writable")
            .in_editor(),
        ViewCommand::new(view, "grid.toggle-point-mode", "Toggle formula pointing", &["F2"], move |_| {
            session.toggle_point_mode();
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.insert-line-break", "Insert a line break", &["Alt+Enter"], move |_| {
            session.insert_draft_line_break();
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.toggle-overtype", "Toggle Overtype", &["Insert"], move |_| {
            session.toggle_overtype();
            Ok(())
        })
        .when("mode:edit && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.delete-line-end", "Delete to end of line", &["Ctrl+Delete"], move |_| {
            session.transform_draft(|text, start, end| {
                let end = if start == end {
                    end + text.encode_utf16().skip(end).take_while(|&unit| unit != u16::from(b'\n')).count()
                } else {
                    end
                };
                if start == end {
                    return None;
                }
                let (text, caret) = calc_skin::editor::replace_text(text, start, end, "");
                Some((text, caret, caret))
            });
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.repeat-number-format", "Repeat the last number format", &["F4"], move |_| {
            let Some(current) = session.stamp() else {
                return Ok(());
            };
            match last_number_format.get_value() {
                Some((applied, command)) if (applied.workbook, applied.model) == (current.workbook, current.model) => {
                    let _ = session.command(command);
                }
                _ if current.model != calc_skin::Revision(0) => session.refuse(Refusal::NotModelled {
                    owner: "dc-s2xup".into(),
                    what: "F4 Repeat for this worksheet edit".into(),
                }),
                _ => {}
            }
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.anchor-reference", "Cycle reference anchors", &["F4"], move |_| {
            session.transform_draft(dna_formula_ui::editor::cycle_anchors);
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.evaluate-selection", "Evaluate formula selection", &["F9"], move |_| {
            session.evaluate_draft_selection();
            Ok(())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.undo-bar-evaluation", "Undo Formula Bar evaluation", &["Ctrl+Z"], move |_| {
            session.undo_formula_bar_evaluation().then_some(())
                .ok_or_else(|| "The formula bar has no evaluated selection to restore.".into())
        })
        .when("editing && writable")
        .in_editor(),
        ViewCommand::new(view, "grid.clear-and-edit", "Clear and edit the cell", &["Backspace"], move |_| {
            let at = session.active().ok_or("No cell is selected.")?;
            session.begin_edit(at, Some(String::new()));
            Ok(())
        })
        .when("mode:ready && writable"),
    ];
    commands.extend(trace::commands(view, session));
    commands.extend(formatting::commands(view, session));
    commands.extend(clear::commands(view, session));
    commands.extend(styles::commands(view, session));
    commands.extend(tables::commands(view, session));
    commands.extend(sparkline_commands::commands(view, session));
    commands.extend(charts::commands(view, session));
    commands.extend(object_drag::commands(view, session));
    commands.extend(object_draw::commands(view, session));
    commands.extend(object_arrange::commands(view, session));
    commands.extend(reviews::commands(view, session));
    commands.push(comments_pane::command(view, session));
    commands.push(watch_pane::command(view, session));
    commands.push(navigation_pane::command(view, session));
    commands.extend(pivot_fields::commands(view, session));
    commands.extend(pivot_design::commands(view, session));
    commands.extend(pivot_menu::commands(view, session));
    commands.extend(checkboxes::commands(view, session));
    commands.push(reviews::show_all(view, session));
    commands.push(reviews::show_one(view, session));
    commands.extend(invalid_circles::commands(view, session));
    commands.push(focus_cell::command(view, session));
    commands.extend(border_pen::commands(view, session));
    commands.push(hyperlinks::command(view, session));
    commands.extend(fill_handle::menu_commands(view, session));
    commands.extend(range_drop::commands(view, session));
    commands.extend(column_entries::commands(view, session));
    commands.extend(paging::commands(view, session));
    commands.extend(selection_pane::commands(view, session));
    commands.extend(object_menu::commands(view, session));
    commands.push(object_select::command(view, session));
    commands.extend(cell_menu::commands(view, session));
    commands
}

/// Close a worksheet gesture through the shell's Escape command.
pub fn cancel_interaction(session: Session) -> bool {
    if axis_resize::cancel_active(session) || fill_handle::cancel_active(session)
        || range_drop::cancel(session) || range_drag::cancel_active(session) || object_drag::cancel(session) || chart_ranges::cancel(session) || chart_buttons::cancel(session) || chart_parts::cancel(session) || open_notes::cancel(session) || object_draw::cancel(session)
        || object_select::cancel(session)
        || column_entries::cancel(session) || object_menu::cancel(session)
        || cell_menu::escape(session) || border_pen::cancel(session)
    {
        return true;
    }
    let clipboard_cancelled = dna_kit::paste_special::cancel_clipboard(session);
    if clipboard_cancelled {
        session.cancel();
    }
    clipboard_cancelled
}

pub fn mount(session: Session) -> impl IntoView {
    mount_with_tints(session, || false)
}

pub fn mount_with_tints(
    session: Session,
    provenance_tints: impl Fn() -> bool + Send + 'static,
) -> impl IntoView {
    worksheet(session, Surface::Entry, provenance_tints)
}

/// The same worksheet surface for selecting sources without entering cells.
pub fn picker(session: Session) -> impl IntoView {
    worksheet(session, Surface::Picker, || false)
}

/// One sheet for reading, active or not. It stays live and leaves the window's selection alone.
pub fn excerpt(session: Session, sheet: Signal<Option<Sheet>>, provenance_tints: impl Fn() -> bool + Send + 'static) -> impl IntoView {
    worksheet(session, Surface::Excerpt(sheet), provenance_tints)
}

#[derive(Default, PartialEq)]
struct PointInventory {
    tables: Vec<TableInfo>,
    names: Vec<InventoryItem>,
}

fn point_inventory(session: Session) -> Memo<PointInventory> {
    let watch = session.following::<query::Inventory>();
    Memo::new(move |_| {
        let query = session.stamp().map(|_| query::Inventory {
            kinds: vec![InventoryKind::Tables, InventoryKind::NamedRanges],
        });
        let Live::Ready(answer) = watch.at(query) else { return PointInventory::default() };
        let mut inventory = PointInventory::default();
        for item in answer.body {
            match item {
                InventoryItem::Table(table) => inventory.tables.push(table),
                name @ InventoryItem::Name { .. } => inventory.names.push(name),
                _ => {}
            }
        }
        inventory
    })
}

#[derive(Clone, Copy)]
struct PointReferences {
    inventory: Memo<PointInventory>,
    spills: Memo<Vec<Area>>,
    worksheet: Memo<Option<VisibleWorksheet>>,
}

fn enable_worksheet_pointing(session: Session, assist: FormulaAssist, references: PointReferences) {
    let bridge = session.local::<dna_kit::formula_bar::FormulaBar>();
    assist.enable_worksheet_pointing_while(
        move || {
            if bridge.point_sheet().is_some() {
                (1, 1)
            } else {
                session.edit().map_or((1, 1), |draft| (draft.at.2, draft.at.3))
            }
        },
        Signal::derive(move || matches!(session.mode(), InputMode::Enter | InputMode::Point)),
        Signal::derive(move || session.mode().editing()),
        move || {
            if matches!(session.mode(), InputMode::Enter | InputMode::Edit) {
                session.start_pointing_from_draft();
            }
        },
    );
    assist.set_pointing_anywhere(Signal::derive(move || session.mode() == InputMode::Point));
    let use_table_names = preferences::table_names(session);
    let generate_getpivotdata = preferences::generate_getpivotdata(session);
    assist.set_pointing_cell_range(move |(top, left, bottom, right), click| {
        if bridge.point_span().is_some() {
            return None;
        }
        let at = session.edit()?.at;
        let Sheet(slot, generation) = bridge.point_sheet().unwrap_or(Sheet(at.0, at.1));
        let area = Area(Key(slot, generation, top, left), Key(slot, generation, bottom, right));
        let sheet_name = |sheet| session.summary()?.sheets.into_iter()
            .find(|entry| entry.sheet == sheet).map(|entry| entry.name);
        if click && area.0 == area.1 && generate_getpivotdata.enabled()
            && let Some(formula) = references.worksheet.with_untracked(|worksheet| {
                let (view, stamp) = worksheet.as_ref().zip(session.stamp())?;
                if view.stamp(session).model != stamp.model || view.window.stamp.workbook != stamp.workbook {
                    return None;
                }
                let cell = view.window.cells.iter().find(|cell| cell.at == area.0)?;
                dna_formula_ui::editor::pointed_pivot_reference(at, cell.pivot_reference.as_ref()?, sheet_name)
            })
        {
            return Some(PointedCellReference::Pivot(formula));
        }
        if references.spills.with_untracked(|spills| spills.contains(&area)) {
            return Some(PointedCellReference::Spill(format!("{}#", address::address(top, left))));
        }
        references.inventory.with_untracked(|inventory| {
            if use_table_names.enabled()
                && let Some(table) = dna_formula_ui::editor::pointed_table_reference(at, area, &inventory.tables)
            {
                return Some(PointedCellReference::Table(table));
            }
            let spelling = dna_formula_ui::editor::pointed_name_reference(
                at, area, &inventory.names, sheet_name,
            )?;
            Some(PointedCellReference::Name { spelling, area })
        })
    });
}

/// The percent sign Excel shows behind a number typed over a percent cell, from its first digit on. The workbook adds
/// it when the entry arrives, so it is not part of the draft's text.
fn automatic_percent(session: Session) -> Signal<Option<&'static str>> {
    let percent = Memo::new(move |_| {
        session.edit().is_some_and(|draft| draft.over && dna_formula_ui::editor::takes_percent_sign(&draft.text))
            && session.active_entry().is_some_and(|entry| entry.percent)
    });
    Signal::derive(move || percent.get().then_some("%"))
}

/// Makes the automatic percent sign part of the draft, behind the caret, as Excel's editor holds it from the start.
/// A deletion then takes the sign or a digit alone, and none comes back
/// (docs/research/formula-bar-2026-12-23/percent-delete.tsv).
fn keep_percent(session: Session, assist: FormulaAssist, shown: Signal<Option<&'static str>>) {
    let Some(draft) = session.edit().filter(|draft| draft.over) else { return };
    let caret = assist.selection();
    if let Some(sign) = shown.get_untracked() {
        let text = draft.text + sign;
        session.edit_completed_text(text.clone());
        assist.place(text, caret.1);
        if let Some(field) = assist.field.get_untracked().filter(|_| caret.0 != caret.1) {
            let _ = field.set_selection_range(caret.0 as u32, caret.1 as u32);
        }
    } else if draft.text.ends_with('%') {
        session.edit_completed_text(draft.text);
    }
}

fn formula_bar_pointing(
    session: Session,
    references: PointReferences,
    mounted_editor: RwSignal<Option<FormulaAssist>, LocalStorage>,
    point_viewport: StoredValue<Option<PointViewport>, LocalStorage>,
) -> FormulaAssist {
    let bridge = session.local::<dna_kit::formula_bar::FormulaBar>();
    let text = TextBinding::new(Signal::derive(move || session.entry()), move |text| {
        session.edit_text(text);
    });
    let mut assist = FormulaAssist::new(text);
    assist.field = bridge.field;
    let suffix = automatic_percent(session);
    Effect::new(move |_| bridge.set_suffix(suffix.get()));
    on_cleanup(move || bridge.set_suffix(None));
    enable_worksheet_pointing(session, assist, references);
    assist.set_pointing_sheet_names(move || {
        let sheets = session.summary()?.sheets;
        if let Some(span) = bridge.point_sheet_extent(&sheets) {
            return Some((span.first()?.name.clone(), Some(span.last()?.name.clone())));
        }
        let selected = bridge.point_sheet()?;
        sheets.into_iter().find(|sheet| sheet.sheet == selected).map(|sheet| (sheet.name, None))
    });
    let focused_cell = move || mounted_editor.get_untracked().filter(|cell| cell.has_focus());
    let grid = session.mounted::<autofit::GridElement>().0;
    let pick_sheet = move |move_focus: bool| {
        let cell = focused_cell();
        let can_pick = session.mode().editing() && cell.map_or_else(
            || assist.has_focus() && assist.can_pick_reference(),
            |cell| cell.can_pick_reference(),
        );
        if !move_focus || !can_pick {
            return can_pick;
        }
        if let Some(cell) = cell {
            if !cell.transfer_point_focus(assist) {
                return false;
            }
            session.move_draft_to_formula_bar();
        }
        if bridge.point_sheet().is_none()
            && let (Some(grid), Some(draft), Some(stamp)) = (grid.get_untracked(), session.edit(), session.stamp())
        {
            let (left, top) = paging::window_scroll(session, &grid);
            point_viewport.set_value(Some(PointViewport {
                workbook: stamp.workbook, sheet: Sheet(draft.at.0, draft.at.1), left, top,
            }));
        }
        true
    };
    Effect::new(move |_| {
        if session.edit().is_none() && !session.local::<dna_kit::range_pick::RangePick>().active()
            && (bridge.point_sheet().is_some() || bridge.point_span().is_some()) {
            bridge.show_point_sheet(None, None);
        }
    });
    // The caret of a long entry scrolls the window along with it. Once the entry is given up, its cell is what the
    // person looks at, and what a saved copy opens on.
    Effect::new(move |before: Option<Option<Key>>| {
        let open = session.edit().filter(|draft| draft.surface == EditSurface::Cell).map(|draft| draft.at);
        if let (None, Some(at)) = (open, before.flatten())
            && untrack(|| session.active()) == Some(at)
        {
            request_animation_frame(move || if untrack(|| session.edit().is_none() && session.active() == Some(at)) { paging::bring(session, at) });
        }
        open
    });
    Effect::new(move |previous: Option<Option<(Sheet, Sheet)>>| {
        let span = bridge.point_span();
        if previous != Some(span) && (span.is_some() || previous.flatten().is_some())
            && session.mode().editing() && assist.has_focus() && session.has_focus()
        {
            assist.refresh_pointed_reference();
        }
        span
    });
    let point_edge = point_edge::PointEdge::new(session, bridge);
    let point_key = move |input: &dna_kit::KeyInput| {
        if input.alt || input.meta || input.alt_graph || input.composing {
            return false;
        }
        let Some(editor) = focused_cell().or_else(|| assist.has_focus().then_some(assist)) else { return false };
        let arrow = dna_formula_ui::formula_field::point_arrow_direction(&input.key).is_some();
        if input.ctrl || arrow && untrack(|| session.end_mode()) && editor.can_pick_reference() {
            session.consume_end_mode();
            return point_edge.key(editor, input) || leave_entry_by_key(session, editor, input);
        }
        // Excel's other keys that point at a cell (16.0.20729, dc-kiafv).
        if session.mode() != InputMode::Edit && editor.can_pick_reference() {
            let page = || paging::in_view(session).map_or(1, |Area(first, last)| (last.2 - first.2).max(1));
            let pointed = match input.key.as_str() {
                "Home" => editor.point_from(input.shift, |(row, _)| (row, 1)),
                "PageDown" => editor.point_from(input.shift, |(row, column)| (row.saturating_add(page()), column)),
                "PageUp" => editor.point_from(input.shift, |(row, column)| (row.saturating_sub(page()), column)),
                "End" if !input.shift => {
                    session.toggle_end_mode();
                    true
                }
                _ => false,
            };
            if pointed {
                return true;
            }
        }
        if !assist.has_focus() {
            return false;
        }
        let picked = assist.point_arrow(&input.key, input.shift) || leave_entry_by_key(session, assist, input);
        if !picked && matches!(input.key.as_str(), "Home" | "End" | "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight") {
            session.start_caret_edit();
        }
        picked
    };
    // The formula bar is the window's. Of two worksheets side by side, the one with the focus serves it.
    let attach = move || {
        bridge.set_sheet_picker(pick_sheet);
        bridge.set_point_key(point_key);
    };
    if untrack(|| session.has_focus()) {
        attach();
    }
    Effect::new(move |before: Option<bool>| {
        let focused = session.has_focus();
        if focused && before == Some(false) {
            attach();
        }
        focused
    });
    on_cleanup(move || {
        if untrack(|| session.has_focus()) {
            bridge.clear_point_key();
            bridge.clear_sheet_picker();
        }
    });
    assist
}

#[derive(Clone, Copy)]
struct PointFields {
    cell: RwSignal<Option<FormulaAssist>, LocalStorage>,
    bar: Option<FormulaAssist>,
}

impl PointFields {
    fn pick(self, gesture: impl Fn(FormulaAssist) -> bool) -> bool {
        self.cell.get_untracked().is_some_and(&gesture) || self.bar.is_some_and(gesture)
    }
}

#[component]
fn InlineCellEditor(
    session: Session,
    references: PointReferences,
    mounted_editor: RwSignal<Option<FormulaAssist>, LocalStorage>,
    select_cell: impl Fn() + Copy + 'static,
) -> impl IntoView {
    let text = TextBinding::new(Signal::derive(move || session.entry()), move |text| {
        session.edit_text(text);
    });
    let assist = FormulaAssist::new(text);
    assist.use_part_keymap();
    assist.record_bound_edits();
    assist.edit_cell_entry();
    column_completion::attach(session, assist);
    let percent = automatic_percent(session);
    assist.set_automatic_suffix(percent);
    enable_worksheet_pointing(session, assist, references);
    let functions = dna_kit::functions::known_functions(session, move || calc_skin::drafts_formula(&session.entry()));
    dna_formula_ui::function_card::attach_functions(assist, functions);
    // After Enter the editor stays over its cell until the answer comes, and has nothing left to help with.
    assist.show_help_while(Signal::derive(move || session.edit().is_some() && !matches!(session.seam(), dna_kit::Seam::Queued | dna_kit::Seam::Previewing | dna_kit::Seam::Committing)));
    if let Some(draft) = untrack(|| session.edit()) {
        let at = draft.initial_caret.map_or(draft.text.encode_utf16().count(), |at| at as usize);
        assist.caret.set(at);
    }
    mounted_editor.set(Some(assist));
    // Over a cell that is not drawn the editor gets no slot. The keys then go into the draft without it.
    let edited = untrack(|| session.edit()).map(|draft| draft.at);
    set_timeout(move || if session.edit().map(|draft| draft.at) == edited { session.draft_took_keys() }, Duration::from_millis(500));
    on_cleanup(move || {
        mounted_editor.try_set(None);
    });
    // While the entry is on its way the worksheet has the keyboard already: text composed now is for the next cell, and this
    // field goes away with the answer, in the middle of a composition perhaps. A refused entry gets the keyboard back.
    let grid = session.mounted::<autofit::GridElement>().0;
    Effect::new(move |lent: Option<bool>| {
        let sent = matches!(session.seam(), dna_kit::Seam::Queued | dna_kit::Seam::Previewing | dna_kit::Seam::Committing);
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        if sent && assist.has_focus() && let Some(grid) = grid.get_untracked() {
            let _ = grid.focus_with_options(&options);
            return true;
        }
        if !sent && lent == Some(true) {
            take_back_keys(session, assist);
            return false;
        }
        lent.unwrap_or(false)
    });
    // Moving the focus raises this event again at once, so it is moved after the event.
    let focused = window_event_listener(leptos::ev::focusin, move |_| queue_microtask(move || take_back_keys(session, assist)));
    on_cleanup(move || focused.remove());
    let on_key = Callback::new(move |event: leptos::ev::KeyboardEvent| {
        if matches!(event.key().as_str(), "Backspace" | "Delete" | "F2") && !session.awaiting_input() {
            untrack(|| keep_percent(session, assist, percent));
        }
        // The browser would scroll the sheet away from the entry.
        if matches!(event.key().as_str(), "PageDown" | "PageUp") && !event.ctrl_key() && !event.meta_key() {
            event.prevent_default();
        }
        // After Enter the editor can still show the entry being committed. An arrow then belongs to
        // the worksheet and waits its turn with the other keys.
        if leave_entry_by_key(session, assist, &dna_kit::session::key_input(&event)) {
            event.prevent_default();
            event.stop_propagation();
        }
    });
    view! {
        <div class="dna-inline-editor" data-dna-editor="true"
            on:keydown:capture=move |event: leptos::ev::KeyboardEvent| {
                // While the entry is on its way, Undo is the worksheet's and no longer this field's.
                // Keys that point at a cell in a formula, before the field takes them for its caret.
                let points = matches!(event.key().as_str(), "Home" | "End" | "PageDown" | "PageUp")
                    || event.key().starts_with("Arrow") && untrack(|| session.end_mode());
                if points && !session.awaiting_input() && !assist.popup.with_untracked(dna_formula_ui::editor::Popup::is_open)
                    && assist.can_pick_reference()
                    && session.local::<dna_kit::formula_bar::FormulaBar>().point(&dna_kit::session::key_input(&event))
                {
                    event.prevent_default();
                    event.stop_propagation();
                    return;
                }
                let chord = (event.ctrl_key() || event.meta_key()) && !event.alt_key() && matches!(event.key().as_str(), "z" | "Z" | "y" | "Y");
                if chord && session.awaiting_input() && session.key(&dna_kit::session::key_input(&event), dna_kit::Focus::Stage) {
                    event.prevent_default();
                    event.stop_propagation();
                }
            }
            on:pointerdown=move |event: leptos::ev::PointerEvent| {
                event.stop_propagation();
                // Enter leaves the editor over its cell until the worker replies.
                // Record a press now, since the editor may unmount before click.
                if event.button() == 0 && session.defer_grid_click(select_cell) {
                    event.prevent_default();
                }
            }
            on:input=move |_| {
                // Typing after a pointed reference goes back to entering the formula (Excel's Point
                // mode lasts until the next character). Pointing writes the field without an input event.
                if session.mode() == InputMode::Point {
                    session.resume_entry_after_point();
                }
            }
            on:click=move |event| {
                event.stop_propagation();
                // A click inside the cell's own text moves its caret: Excel's Edit mode.
                untrack(|| keep_percent(session, assist, percent));
                session.start_caret_edit();
            }
            on:dblclick=|event| event.stop_propagation()>
            {assist.anchored_field(Signal::derive(Vec::new), Some(on_key), 1, "")}
        </div>
    }.into_any()
}

/// Excel's keys while text is typed over a cell: in Enter mode a key that moves on the sheet, and cannot point at a cell in a
/// formula, enters the draft and then moves, with Ctrl and Shift as well. In Edit mode these keys are the caret's, except that
/// Ctrl+Page Up and Ctrl+Page Down enter the draft and go to the next sheet, unless a formula waits for a reference at the caret.
fn leave_entry_by_key(session: Session, editor: FormulaAssist, input: &dna_kit::KeyInput) -> bool {
    let moves = matches!(input.key.as_str(),
        "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End" | "PageDown" | "PageUp");
    let next_sheet = input.ctrl && matches!(input.key.as_str(), "PageDown" | "PageUp");
    let leaves = match session.mode() {
        InputMode::Enter => moves,
        InputMode::Edit => next_sheet,
        _ => false,
    };
    if !leaves || input.alt || input.composing || session.awaiting_input()
        || editor.can_pick_reference()
    {
        return false;
    }
    let input = input.clone();
    session.commit_edit_then(move || { session.key(&input, dna_kit::Focus::Stage); });
    true
}

/// The one in-cell editor of a draft stays the same element for the whole draft. The worksheet
/// window redraws its table whenever a cell, the geometry or the window changes (a recalculation,
/// a reply to an earlier Enter), and each redraw gives the edited cell a new slot: the editor moves
/// into it with its text, caret and undo history, and keeps the keys. Rebuilding the editor in each
/// redraw sent the keys typed meanwhile to the document body and its caret to the end of the draft
/// (dc-kiafv). The first slot an editor reaches also takes the keys from the worksheet, at once
/// rather than a frame later, so a fast key after the one that opened the draft lands in it.
#[component]
fn EditorSlot(session: Session, mounted_editor: RwSignal<Option<FormulaAssist>, LocalStorage>) -> impl IntoView {
    let slot = NodeRef::<leptos::html::Span>::new();
    Effect::new(move |_| {
        let (Some(slot), Some(assist)) = (slot.get(), mounted_editor.get()) else { return };
        let Some(field) = assist.field.get_untracked() else { return };
        let Some(editor) = field.closest(".dna-inline-editor").ok().flatten() else { return };
        let first = editor.get_attribute("data-dna-slotted").is_none();
        let parent = editor.parent_element();
        if parent.as_ref().is_some_and(|parent| parent.is_same_node(Some(AsRef::<leptos::web_sys::Node>::as_ref(&slot)))) {
            return;
        }
        let (start, end) = (field.selection_start().ok().flatten(), field.selection_end().ok().flatten());
        let _ = slot.append_child(&editor);
        let _ = editor.set_attribute("data-dna-slotted", "true");
        if !session.edit().is_some_and(|draft| draft.surface == EditSurface::Cell) {
            return;
        }
        // Take the keys only from the worksheet itself (the page when a redraw removed the field),
        // never from the Formula Bar, a dialog or another field the person moved to.
        let lost = document().active_element().is_none_or(|element| {
            element.tag_name() == "BODY" || element.tag_name() == "HTML"
                || element.matches("[data-dnacalc=grid], .dna-book-stage").unwrap_or(false)
        });
        if !lost {
            session.draft_took_keys();
            return;
        }
        // A scroll that brings the edited cell back into the drawn window goes on where it is.
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(!first);
        let _ = field.focus_with_options(&options);
        if first {
            if let Some(draft) = session.edit().filter(|draft| draft.text != field.value()) {
                field.set_value(&draft.text);
            }
            let end = field.value().encode_utf16().count() as u32;
            let caret = session.edit().and_then(|draft| draft.initial_caret).unwrap_or(end).min(end);
            let _ = field.set_selection_range(caret, caret);
            assist.caret.set(caret as usize);
            session.editor_took_keys(field.clone().into());
        } else if let (Some(start), Some(end)) = (start, end) {
            let _ = field.set_selection_range(start, end);
        }
    });
    view! { <span class="dna-editor-slot" node_ref=slot></span> }
}

/// The worksheet got the keyboard while an entry is open in a cell, from a message that was closed for example: the entry's
/// editor takes it, with its caret where it was.
fn take_back_keys(session: Session, assist: FormulaAssist) {
    let on_grid = document().active_element().is_none_or(|active| active.matches("[data-dnacalc=grid], body").unwrap_or(false));
    if on_grid && !session.awaiting_input() && session.edit().is_some_and(|draft| draft.surface == EditSurface::Cell)
        && let Some(field) = assist.field.try_get_untracked().flatten().filter(|field| field.is_connected())
    {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = field.focus_with_options(&options);
    }
}

fn heading_area(at: Key, rows: bool, first: u32, last: u32) -> Area {
    let (first, last) = (first.min(last), first.max(last));
    if rows {
        Area(Key(at.0, at.1, first, 1), Key(at.0, at.1, last, LAST_COLUMN))
    } else {
        Area(Key(at.0, at.1, 1, first), Key(at.0, at.1, LAST_ROW, last))
    }
}

fn covers_area(areas: &[Area], next: Area) -> bool {
    next.area().is_some_and(|span| areas.iter().filter_map(|area| area.area()).any(|area| {
        area.contains(span.first()) && area.contains(span.last())
    }))
}

fn select_heading(session: Session, args: &serde_json::Value) -> Result<(), String> {
    let at = session.active().ok_or("No worksheet cell is selected.")?;
    let (heading, action, drag_end) = if args.is_null() {
        (None, "replace".to_owned(), None)
    } else {
        serde_json::from_value::<(Option<(bool, u32)>, String, Option<u32>)>(args.clone())
            .map_err(|_| "Choose a worksheet heading.")?
    };
    let edge = |index, origin, limit| match action.as_str() {
        "extend" => Ok(origin),
        "drag" => drag_end.filter(|index| (1..=limit).contains(index))
            .ok_or_else(|| "Choose the heading at the end of the drag.".to_owned()),
        _ => Ok(index),
    };
    let area = match heading {
        Some((true, row)) if (1..=LAST_ROW).contains(&row) => {
            heading_area(at, true, row, edge(row, at.2, LAST_ROW)?)
        }
        Some((false, column)) if (1..=LAST_COLUMN).contains(&column) => {
            heading_area(at, false, column, edge(column, at.3, LAST_COLUMN)?)
        }
        None if action == "replace" => Area(Key(at.0, at.1, 1, 1), Key(at.0, at.1, LAST_ROW, LAST_COLUMN)),
        _ => return Err("Choose a worksheet heading.".into()),
    };
    let active = if action == "drag" {
        match heading {
            Some((true, row)) if at.2 != row => Key(at.0, at.1, row, 1),
            Some((false, column)) if at.3 != column => Key(at.0, at.1, 1, column),
            _ => at,
        }
    } else if contains_cell(&[area], at) {
        at
    } else {
        area.0
    };
    session.mounted::<AddSelection>().0.set(None);
    if action == "drag"
        && let Some(original) = session.mounted::<HeadingDragState>().current.get_untracked()
            .filter(|drag| drag.sheet == Sheet(at.0, at.1) && Some((drag.rows, drag.anchor)) == heading)
            .and_then(|drag| drag.toggle)
    {
        if original.subtract {
            subtract_selection(session, original.active, &original.areas, area);
        } else if let Some(areas) = add_disjoint_rectangle(session, original.areas, area) {
            select_areas(session, active, areas);
        }
        return Ok(());
    }
    match action.as_str() {
        "replace" | "extend" | "drag" => select_areas(session, active, vec![area]),
        "append" | "toggle" => {
            let previous = selected_areas(session);
            if action == "toggle" && covers_area(&previous, area) {
                subtract_selection(session, at, &previous, area);
            } else if let Some(areas) = add_disjoint_rectangle(session, previous, area) {
                select_areas(session, active, areas);
            }
        }
        _ => return Err("Choose how to select the worksheet heading.".into()),
    }
    Ok(())
}

fn targets_divider(target: Option<leptos::web_sys::EventTarget>) -> bool {
    target.and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .is_some_and(|target| target.closest(".dna-axis-divider").ok().flatten().is_some())
}

fn point_gesture(event: &leptos::ev::PointerEvent) -> PointClick {
    if event.ctrl_key() || event.meta_key() {
        PointClick::Append
    } else if event.shift_key() {
        PointClick::Extend
    } else {
        PointClick::Replace
    }
}

fn heading_point_down(
    session: Session,
    fields: PointFields,
    drag: RwSignal<Option<Pointing>>,
    event: &leptos::ev::PointerEvent,
    band: PointBand,
) -> bool {
    let mode = session.mode();
    if !mode.editing() || event.button() != 0
        || event.pointer_type() != "mouse" || targets_divider(event.target())
    {
        return true;
    }
    let picked = fields.pick(|editor| editor.point_band(band, point_gesture(event)));
    drag.set(picked.then_some(match band {
        PointBand::Row(_) => Pointing::Rows,
        PointBand::Column(_) => Pointing::Columns,
        PointBand::Worksheet => Pointing::Cells,
    }));
    let taken = picked || mode == InputMode::Point;
    if taken {
        event.prevent_default();
    }
    taken
}

fn heading_point_enter(
    fields: PointFields,
    drag: RwSignal<Option<Pointing>>,
    event: leptos::ev::PointerEvent,
    band: PointBand,
) {
    if event.buttons() & 1 != 0 && drag.get_untracked().is_some() {
        fields.pick(|editor| editor.point_band(band, PointClick::Extend));
    }
}

fn heading_ready_down(
    session: Session,
    state: HeadingDragState,
    event: leptos::ev::PointerEvent,
    rows: bool,
    index: u32,
) {
    state.current.set(None);
    state.moved.set(false);
    state.pressed.set(false);
    let control = event.ctrl_key() || event.meta_key();
    if event.button() != 0 || event.pointer_type() != "mouse" || opens_menu(&event) || targets_divider(event.target()) {
        return;
    }
    if event.shift_key() || event.alt_key() || (!control && (session.adding_selection() || session.extending_selection())) {
        heading_press(session, state, &event, Some((rows, index)));
        return;
    }
    if let Some(at) = session.active() {
        let toggle = control.then(|| {
            let areas = selected_areas(session);
            let subtract = covers_area(&areas, heading_area(at, rows, index, index));
            HeadingToggle { active: at, areas, subtract }
        });
        state.current.set(Some(HeadingDrag { sheet: Sheet(at.0, at.1), rows, anchor: index, toggle }));
    }
    heading_press(session, state, &event, Some((rows, index)));
}

/// A press on a heading, or on the corner of the sheet: it selects at once, as in Excel. An entry being typed goes to its
/// cell first, and one still on its way is waited for.
fn heading_press(session: Session, state: HeadingDragState, event: &leptos::ev::MouseEvent, heading: Option<(bool, u32)>) {
    let Some(action) = heading_action(session, event, heading) else { return };
    state.pressed.set(true);
    session.mounted::<SelectingHeld>().0.set(true);
    session.press_began();
    let select = move || {
        // The pointer went on to another heading meanwhile, and that is selected.
        if !state.moved.get_untracked() {
            select_pressed_heading(session, heading, action);
        }
    };
    session.leave_entry_then(|| false, select);
}

/// A press that brings the menu: on a Mac, Control with the only button.
fn opens_menu(event: &leptos::ev::MouseEvent) -> bool {
    dna_kit::mac::on_mac() && event.ctrl_key()
}

fn heading_ready_enter(
    session: Session,
    state: HeadingDragState,
    event: leptos::ev::PointerEvent,
    rows: bool,
    index: u32,
) {
    let Some(drag) = state.current.get_untracked() else { return };
    if event.buttons() & 1 != 0 && drag.rows == rows {
        heading_drag_to(session, state, drag, index);
    }
}

fn heading_drag_to(session: Session, state: HeadingDragState, drag: HeadingDrag, index: u32) {
    if !session.active().is_some_and(|at| drag.sheet == Sheet(at.0, at.1))
        || (index == drag.anchor && !state.moved.get_untracked())
    {
        return;
    }
    state.moved.set(true);
    let _ = session.run(&Invocation {
        command: CommandId::new("grid.select-heading"),
        args: serde_json::json!([[drag.rows, drag.anchor], "drag", index]),
    });
}

fn heading_click(session: Session, event: leptos::ev::MouseEvent, heading: Option<(bool, u32)>) {
    let state = session.mounted::<HeadingDragState>();
    let pressed = state.pressed.get_untracked();
    state.pressed.set(false);
    if pressed || event.button() != 0 || session.mode() != InputMode::Ready {
        return;
    }
    if targets_divider(event.target()) {
        return;
    }
    if heading.is_some() && state.moved.get_untracked() {
        state.moved.set(false);
        return;
    }
    if let Some(action) = heading_action(session, &event, heading) {
        select_pressed_heading(session, heading, action);
    }
}

/// What a click on a heading does to the selection.
fn heading_action(session: Session, event: &leptos::ev::MouseEvent, heading: Option<(bool, u32)>) -> Option<&'static str> {
    let toggle = event.ctrl_key() || event.meta_key();
    let action = if toggle && event.shift_key() {
        refuse_selection(session, "Selecting worksheet headings with Control and Shift together");
        return None;
    } else if toggle {
        "toggle"
    } else if event.shift_key() || session.extending_selection() {
        "extend"
    } else if session.adding_selection() {
        "append"
    } else {
        "replace"
    };
    if heading.is_none() && action != "replace" {
        refuse_selection(session, "Selecting the worksheet corner with a selection modifier");
        return None;
    }
    Some(action)
}

fn select_pressed_heading(session: Session, heading: Option<(bool, u32)>, action: &str) {
    let _ = session.run(&Invocation {
        command: CommandId::new("grid.select-heading"),
        args: serde_json::json!([heading, action, null]),
    });
}

fn axis_dividers(session: Session, rows: bool, index: u32, hidden_before: bool) -> impl IntoView {
    // The leading edge belongs to the hidden band immediately before this heading.
    // Test its actual size so scrolled-out bands never get an unhide handle.
    // Excel's grip straddles the line: the start of each heading is the previous band's grip too.
    view! {
        {hidden_before.then(|| autofit_divider(session, rows, index - 1, true, false))}
        {(index > 1 && !hidden_before).then(|| autofit_divider(session, rows, index - 1, false, true))}
        {autofit_divider(session, rows, index, false, false)}
    }
}

fn autofit_divider(session: Session, rows: bool, index: u32, reveal: bool, lead: bool) -> impl IntoView {
    let axis = if rows { "row" } else { "column" };
    view! {
        <span class="dna-axis-divider" data-axis=axis data-band=index
            aria-hidden="true" class:dna-axis-reveal=reveal class:dna-axis-lead=lead
            on:pointerdown=move |event| axis_resize::begin(session, event, rows, index, reveal, lead)
            on:dblclick=move |event: leptos::ev::MouseEvent| {
                if event.button() != 0 { return; }
                event.stop_propagation();
                autofit_band(session, rows, index);
            }>
        </span>
    }
}

fn autofit_band(session: Session, rows: bool, index: u32) {
    let command = if rows { "grid.autofit-rows" } else { "grid.autofit-columns" };
    let _ = session.run(&Invocation { command: CommandId::new(command), args: serde_json::json!(index) });
}

#[derive(Clone, PartialEq)]
struct VisibleWorksheet {
    area: Area,
    geometry: Option<WorksheetGeometry>,
    frozen_rows: u32,
    frozen_columns: u32,
    row_bands: Vec<(u32, u32)>,
    /// The rows `window` holds, which are more than the ones drawn.
    held_rows: Vec<(u32, u32)>,
    column_bands: Vec<(u32, u32)>,
    window: HeldCells,
    /// Whether this is what the sheet holds now. While other cells load, the window drawn before stays.
    current: bool,
}

impl VisibleWorksheet {
    /// The state of the workbook this shows. The host sends no cells again that a change left alone, so theirs can
    /// be from before it.
    fn stamp(&self, session: Session) -> Stamp {
        session.stamp().filter(|_| self.current).unwrap_or(self.window.stamp)
    }
}

/// One answer of cells, shared by the windows drawn from it: moving the window within it copies no cell.
#[derive(Clone)]
struct HeldCells {
    stamp: Stamp,
    window: std::sync::Arc<CellWindow>,
}

impl PartialEq for HeldCells {
    fn eq(&self, other: &Self) -> bool {
        self.stamp == other.stamp
            && (std::sync::Arc::ptr_eq(&self.window, &other.window) || self.window == other.window)
    }
}

impl std::ops::Deref for HeldCells {
    type Target = CellWindow;

    fn deref(&self) -> &CellWindow {
        &self.window
    }
}

/// The cells a window asks for, read and decoded once for each answer.
fn held_cells(session: Session, interest: impl Fn() -> Option<Interest> + Send + Sync + 'static) -> Memo<Option<HeldCells>> {
    let cells = session.following_with_budget::<query::Cells>(GRID_BUDGET);
    let interest = Memo::new(move |_| interest());
    Memo::new(move |_| match cells.at(interest.get().map(|interest| query::Cells { interest })) {
        Live::Ready(answer) => Some(HeldCells { stamp: answer.stamp, window: answer.body.into() }),
        _ => None,
    })
}

/// The rows and columns the worksheet draws, and the rows it reads for them.
#[derive(Clone, PartialEq)]
struct Bands {
    area: Area,
    frozen_rows: u32,
    frozen_columns: u32,
    row_bands: Vec<(u32, u32)>,
    held_rows: Vec<(u32, u32)>,
    column_bands: Vec<(u32, u32)>,
}

/// The text beside the scrolled columns that may reach into them, by row.
#[derive(Clone, PartialEq)]
struct Beside {
    sheet: Sheet,
    from: u32,
    rows: BTreeMap<u32, calc_skin::WorkbookCell>,
}

/// What a worksheet surface is for.
#[derive(Clone, Copy)]
enum Surface {
    /// The active sheet, with its editor.
    Entry,
    /// The active sheet, for selecting only.
    Picker,
    /// One sheet, for reading only.
    Excerpt(Signal<Option<Sheet>>),
}

fn worksheet(
    session: Session,
    surface: Surface,
    provenance_tints: impl Fn() -> bool + Send + 'static,
) -> impl IntoView {
    let editable = matches!(surface, Surface::Entry);
    let provenance_tints = StoredValue::new_local(provenance_tints);
    let provenance_tints = move || provenance_tints.with_value(|tints| tints());
    let excerpt = match surface {
        Surface::Excerpt(sheet) => Some(excerpt::Excerpt::new(sheet)),
        _ => None,
    };
    let focus = if editable { session.mounted::<autofit::GridElement>().0 } else { NodeRef::new() };
    if editable {
        autofit::automatic_rows(session, focus);
        autofit::pivot_columns(session, focus);
        autofit::serve_macros(session, focus);
    }
    let content = NodeRef::<leptos::html::Div>::new();
    let active = Memo::new(move |_| session.active().filter(|_| excerpt.is_none()));
    let bridge = editable.then(|| session.local::<dna_kit::formula_bar::FormulaBar>());
    // The sheet drawn when it is not the active one: the one a formula points at, or an excerpt's own.
    let point_sheet = move || match excerpt {
        Some(excerpt) => excerpt.sheet.get(),
        None => bridge.and_then(|bar| bar.point_sheet()),
    };
    let point_geometry = (editable || excerpt.is_some()).then(|| session.following::<query::Geometry>());
    let page = Memo::new(move |_| {
        if let Some(excerpt) = excerpt {
            let read = point_geometry.map(|watch| watch.at(point_sheet().map(|sheet| query::Geometry { sheet })));
            return excerpt.window(match &read {
                Some(Live::Ready(answer)) => Some(&answer.body),
                _ => None,
            });
        }
        if let Some(Sheet(slot, generation)) = point_sheet() {
            return Some(page_of(Key(slot, generation, 1, 1)));
        }
        active.get().map(|at| {
            if editable { paging::draw(session, at) } else { page_of(at) }
        })
    });
    let calc = session.following::<query::CalcState>();
    let format_stale = move || match calc.at(Some(query::CalcState)) {
        Live::Ready(answer) => dna_kit::stale_values::strikes_stale_cells(
            answer.body.mode,
            dna_kit::stale_values::format_stale_values(),
        ),
        _ => false,
    };
    let geometry = Memo::new(move |_| {
        let reference_sheet = point_sheet();
        let read = point_geometry.map(|watch| watch.at(reference_sheet.map(|sheet| query::Geometry { sheet })));
        let geometry = if reference_sheet.is_some() || excerpt.is_some() {
            read.unwrap_or(Live::Idle)
        } else {
            session.worksheet_geometry()
        };
        match geometry { Live::Ready(answer) => Some(answer.body), _ => None }
    });
    let measures = Memo::new(move |_| geometry.with(|geometry| geometry.as_ref().map(|geometry| std::sync::Arc::new(worksheet_metrics(geometry)))));
    let bands = Memo::new(move |_| {
        let area @ Area(first, last) = page.get()?;
        let measures = measures.get();
        let (frozen_rows, frozen_columns) = geometry.with(|geometry| geometry.as_ref().map_or((0, 0), |g| {
            (g.frozen_rows.min(PAGE_ROWS), g.frozen_columns.min(PAGE_COLUMNS))
        }));
        let row_bands = visible_bands(first.2, last.2, frozen_rows);
        let column_bands = visible_bands(first.3, last.3, frozen_columns);
        // The cells are read for whole blocks of rows: the window can then move several times before the host is
        // asked again, and a scroll never waits for the same rows twice.
        let mut held_rows = row_bands.clone();
        if let Some(band) = held_rows.last_mut() {
            let block = ((band.0 - 1) / HELD_ROWS * HELD_ROWS + 1, (band.1.div_ceil(HELD_ROWS) * HELD_ROWS).min(LAST_ROW));
            let columns: u64 = column_bands.iter().map(|&(left, right)| u64::from(right - left + 1)).sum();
            let above = if row_bands.len() > 1 { frozen_rows + 1 } else { 1 };
            let shown = measures.as_ref().map_or(u64::from(block.1 - block.0 + 1), |measures| measures.count_rows(block.0, block.1));
            if (shown + u64::from(frozen_rows)) * columns <= TABLE_CELLS {
                *band = (block.0.max(above), block.1);
            }
        }
        let held_rows = geometry.with(|geometry| match (geometry, &measures) {
            (Some(geometry), Some(measures)) => rows::to_read(&held_rows, measures, &geometry.merges),
            _ => held_rows,
        });
        Some(Bands { area, frozen_rows, frozen_columns, row_bands, held_rows, column_bands })
    });
    let cells = held_cells(session, move || bands.with(|bands| {
        let Bands { area: Area(first, _), held_rows, column_bands, .. } = bands.as_ref()?;
        let mut areas = Vec::new();
        for &(top, bottom) in held_rows {
            for &(left, right) in column_bands {
                areas.push(Area(Key(first.0, first.1, top, left), Key(first.0, first.1, bottom, right)));
            }
        }
        Some(match areas.as_slice() {
            [only] => Interest::Area(*only),
            _ => Interest::Areas(areas),
        })
    }));
    let worksheet_window = Memo::new(move |previous: Option<&Option<VisibleWorksheet>>| {
        let geometry = geometry.get();
        let window = cells.get();
        let Bands { area, frozen_rows, frozen_columns, row_bands, held_rows, column_bands } = bands.get()?;
        let Some(window) = window else {
            // While the next window of the same sheet loads, the one drawn stays: a scroll that
            // moves the window never blanks the grid (dc-necv1).
            let workbook = session.stamp().map(|stamp| stamp.workbook);
            return previous.and_then(Option::as_ref).filter(|shown| {
                Some(shown.window.stamp.workbook) == workbook
                    && (shown.area.0.0, shown.area.0.1) == (area.0.0, area.0.1)
            }).map(|shown| VisibleWorksheet { current: false, ..shown.clone() });
        };
        Some(VisibleWorksheet { area, geometry, frozen_rows, frozen_columns, row_bands, held_rows, column_bands, window, current: true })
    });
    let frame = Memo::new(move |previous: Option<&Option<rows::Frame>>| worksheet_window.with(|shown| {
        let shown = shown.as_ref()?;
        match previous.and_then(Option::as_ref) {
            Some(frame) if frame.frames(shown) => Some(frame.clone()),
            _ => Some(rows::Frame::of(shown)),
        }
    }));
    let desk = editable.then(|| painted::Desk::new(move || paging::moves(session)));
    if let Some(desk) = desk {
        Effect::new(move |_| paging::draws_large(session, desk.covers()));
    }
    // The number of each frame drawn, so that no row of one is taken for the same row of the next.
    let frames = StoredValue::new(0_u64);
    // Long text that starts left of the first scrolled column still runs into view, as in Excel.
    let beside_edge = Memo::new(move |_| worksheet_window.with(|shown| shown.as_ref().and_then(|shown| {
        let Key(slot, generation, ..) = shown.area.0;
        let from = shown.column_bands.last().map(|band| band.0).filter(|&from| from > 1)?;
        Some((Sheet(slot, generation), from, shown.held_rows.clone()))
    })));
    let strip = held_cells(session, move || beside_edge.get().map(|(Sheet(slot, generation), from, rows)| {
        let areas: Vec<_> = rows.iter().map(|&(top, bottom)| Area(
            Key(slot, generation, top, from.saturating_sub(alignment::BESIDE).max(1)),
            Key(slot, generation, bottom, from - 1))).collect();
        match areas.as_slice() {
            [only] => Interest::Area(*only),
            _ => Interest::Areas(areas),
        }
    }));
    let beside = Memo::new(move |previous: Option<&Option<Beside>>| {
        let (sheet, from, _) = beside_edge.get()?;
        strip.with(|strip| match strip {
            Some(strip) => {
                let layout = worksheet_window.with(|shown| shown.as_ref().and_then(|shown| shown.geometry.as_ref()).map(worksheet_metrics)).unwrap_or_default();
                Some(Beside { sheet, from, rows: alignment::nearest(&strip.cells, |column| layout.width(column)) })
            }
            None => previous.and_then(Option::as_ref).filter(|shown| (shown.sheet, shown.from) == (sheet, from)).cloned(),
        })
    });
    let worksheet_objects = (editable || excerpt.is_some()).then(|| session.following_with_budget::<query::Objects>(dna_kit::DRAWING_BUDGET));
    // The kinds of the selected objects, for a ribbon's contextual tabs. Cells give none.
    // One sparkline in the active cell does.
    if let (Some(watch), true, true) = (worksheet_objects, editable, excerpt.is_none()) {
        let chart = session.local::<ActiveChart>().0;
        let drawing = session.mounted::<object_draw::ActiveDrawing>().0;
        let drawn = session.mounted::<object_drag::Drawn>();
        let size = Memo::new(move |_| drawn.selected_size(session));
        let shown_size = session.local::<dna_kit::charts::ObjectSize>().0;
        Effect::new(move |_| shown_size.set(size.get()));
        let text = session.local::<dna_kit::charts::ObjectText>().0;
        let sparkline = session.local::<ActiveSparkline>().0;
        // It stays known while its cell is scrolled out of the window.
        let held = Memo::new(move |previous: Option<&Option<(Key, Option<std::sync::Arc<calc_skin::Sparkline>>)>>| {
            let at = session.active()?;
            let shown = worksheet_window.with(|shown| {
                let cell = shown.as_ref()?.window.cells.iter().find(|cell| cell.at == at)?;
                Some(cell.mark.as_ref().and_then(|mark| mark.sparkline.as_deref()).cloned().map(std::sync::Arc::new))
            });
            let before = || previous.and_then(Option::as_ref).filter(|before| before.0 == at);
            let inside = || worksheet_window.with(|shown| shown.as_ref().is_some_and(|shown| {
                shown.window.areas.iter().any(|area| (area.0.0, area.0.1) == (at.0, at.1)
                    && (area.0.2..=area.1.2).contains(&at.2) && (area.0.3..=area.1.3).contains(&at.3))
            }));
            match shown {
                Some(sparkline) => Some((at, sparkline)),
                None if inside() => Some((at, None)),
                None => before().cloned(),
            }
        });
        let at_active = Memo::new(move |_| held.with(|held| held.as_ref()?.1.clone()));
        let pivot = session.local::<dna_kit::pivots::ActivePivot>().0;
        let pivot_watch = session.following::<query::PivotAt>();
        let pivot_asked = Memo::new(move |_| {
            let at = session.active()?;
            let Live::Ready(geometry) = session.worksheet_geometry() else { return None };
            // The report filters stand in the rows above the table.
            let near = |area: &Area| (area.0.3..=area.1.3.max(area.0.3 + 1)).contains(&at.3) && at.2 <= area.1.2;
            geometry.body.pivot_tables.iter().any(near).then_some(query::PivotAt { at })
        });
        let pivot_active = Memo::new(move |before: Option<&Option<std::sync::Arc<calc_skin::PivotFacts>>>| match pivot_asked.get() {
            None => None,
            asked => match pivot_watch.at(asked) {
                Live::Ready(answer) => answer.body.clone().map(std::sync::Arc::new),
                Live::Refused(_) => None,
                // The tabs and the field list stay while the next answer is on its way.
                _ => before.cloned().flatten(),
            },
        });
        let pivot_view = session.local::<dna_kit::pivots::FieldListDisplay>().view;
        Effect::new(move |_| {
            pivot.set(pivot_active.get());
            pivot_view.set(Some(session.view()));
        });
        Effect::new(move |_| sparkline.set(at_active.get()));
        Effect::new(move |_| {
            let kinds = session.selection().and_then(|selection| {
                let (sheet, names) = selection.target.object_names()?;
                match watch.at(Some(query::Objects { sheet })) {
                    Live::Ready(answer) => {
                        let selected = charts::selected(&answer.body, sheet, names).map(std::sync::Arc::new);
                        if chart.with_untracked(|held| *held != selected) {
                            let name = |chart: &Option<std::sync::Arc<dna_kit::charts::SelectedChart>>| chart.as_ref().map(|chart| (chart.sheet, chart.name.clone()));
                            if chart.with_untracked(name) != name(&selected) {
                                dna_kit::charts::choose_part(session, None);
                            }
                            chart.set(selected);
                        }
                        let alone = |name: &String| answer.body.drawings.iter().find(|drawing| drawing.name == *name);
                        let selected = names.iter().filter(|_| names.len() == 1).find_map(alone);
                        if drawing.with_untracked(|held| held.as_deref() != selected) {
                            drawing.set(selected.cloned().map(std::sync::Arc::new));
                        }
                        let look = object_arrange::text_look(&answer.body, names);
                        if text.with_untracked(|held| *held != look) {
                            text.set(look);
                        }
                        Some(objects::target_kinds(&answer.body, names))
                    }
                    _ => None,
                }
            });
            if let Some(sheet) = dna_kit::charts::awaited(session).map(|awaited| awaited.sheet)
                && let Live::Ready(answer) = watch.at(Some(query::Objects { sheet }))
            {
                charts::drawn(session, sheet, &answer.body);
            }
            if kinds.is_none() && chart.with_untracked(Option::is_some) {
                dna_kit::charts::choose_part(session, None);
                chart.set(None);
            }
            if kinds.is_none() && text.with_untracked(Option::is_some) {
                text.set(None);
            }
            if kinds.is_none() && drawing.with_untracked(Option::is_some) {
                drawing.set(None);
            }
            let cell = || at_active.with(Option::is_some).then(|| "sparkline".to_owned());
            // Excel shows the tabs of a sparkline in a table beside the table's.
            let pivot = || pivot_active.with(Option::is_some).then(|| "pivot-table".to_owned());
            let table = || {
                let at = session.active()?;
                let Live::Ready(geometry) = session.worksheet_geometry() else { return None };
                geometry.body.table_at(at).map(|_| "table".to_owned())
            };
            let cells = || table().into_iter().chain(pivot()).chain(cell()).collect();
            session.set_selection_targets(kinds.unwrap_or_else(cells));
        });
        on_cleanup(move || {
            session.set_selection_targets(Vec::new());
            sparkline.set(None);
            pivot.set(None);
            chart.set(None);
        });
    }
    let chart_scroll = RwSignal::new((0, 0));
    let table_headings = Memo::new(move |_| if !editable || point_sheet().is_some() { None } else {
        worksheet_window.with(|shown| headings::table_headings(session, active.get(), shown.as_ref().and_then(|shown| shown.geometry.as_ref())))
    });
    let selected = Memo::new(move |_| if excerpt.is_some() { Vec::new() } else { selected_areas(session) });
    let clipboard_outline = Memo::new(move |_| {
        editable.then(|| dna_kit::paste_special::clipboard_outline(session)).flatten()
    });
    let fill_corner = Memo::new(move |_| {
        if editable && preferences::cell_dragging(session).observe() {
            fill_handle::corner(session)
        } else {
            None
        }
    });
    // The active cell where it offers a list of entries, by an arrow beside it.
    let listed = Memo::new(move |_| {
        let at = session.active().filter(|_| editable && session.mode() == InputMode::Ready)?;
        let Live::Ready(geometry) = session.worksheet_geometry() else { return None };
        geometry.body.entry_lists.iter().any(|area| contains_cell(&[*area], at)).then_some(at)
    });
    let fill_preview = Memo::new(move |_| editable.then(|| fill_handle::preview(session)).flatten());
    let move_preview = Memo::new(move |_| editable.then(|| range_drag::preview(session)).flatten());
    let border_preview = Memo::new(move |_| {
        editable.then(|| border_pen::preview(session)).flatten()
            .map(|area| range_drag::Preview { source: area, target: area, copy: false, insert: None })
    });
    let move_preview = Memo::new(move |_| move_preview.get().or_else(|| border_preview.get()));
    if editable {
        let release = window_event_listener(leptos::ev::pointerup, move |event| {
            range_drag::release_outside(session, &event);
            border_pen::finish(session, &event);
        });
        // A press anywhere else closes the menu that is open over the worksheet: on the ribbon and the sheet tabs too.
        let away = window_event_listener(leptos::ev::pointerdown, move |event| {
            fill_handle::outside_menu(session, &event);
            range_drop::outside(session, &event);
            column_entries::outside(session, &event);
            object_menu::outside(session, &event);
            cell_menu::outside(session, &event);
        });
        on_cleanup(move || {
            release.remove();
            away.remove();
            fill_handle::cancel_active(session);
            range_drag::unmount(session);
            border_pen::drop_stroke(session);
            range_drop::cancel(session);
            column_entries::cancel(session);
            object_menu::cancel(session);
            cell_menu::cancel(session);
            point_marks::clear_drag(session);
        });
    }
    // A session without a page has no editor that could take the keys.
    if editable && cfg!(target_arch = "wasm32") {
        session.edits_in_cells();
    }
    let inline_edit = Memo::new(move |_| {
        editable.then(|| session.edit()).flatten()
            .filter(|draft| draft.surface == EditSurface::Cell && session.has_focus())
            .map(|draft| draft.at)
    });
    let mounted_editor = RwSignal::<Option<FormulaAssist>, LocalStorage>::new_local(None);
    let point_viewport = StoredValue::new_local(None);
    let point_references = editable.then(|| PointReferences {
        inventory: point_inventory(session),
        worksheet: worksheet_window,
        spills: Memo::new(move |_| worksheet_window.with(|view| {
            view.iter().flat_map(|view| &view.window.cells).filter_map(|cell| match cell.spill {
                Some(SpillExtent::Filled(area)) => Some(area),
                _ => None,
            }).collect()
        })),
    });
    let point_fields = PointFields {
        cell: mounted_editor,
        bar: point_references.map(|references| formula_bar_pointing(session, references, mounted_editor, point_viewport)),
    };
    let point_marks = Memo::new(move |_| {
        let (Some(bridge), Some(references)) = (bridge, point_references) else {
            return Vec::new();
        };
        let mounted = mounted_editor.get();
        let caret = mounted.map_or_else(|| {
            let at = bridge.caret();
            if let Some(bar) = point_fields.bar {
                // A point command can move the field before the browser's select event.
                bar.caret.track();
                bar.selection().0
            } else {
                at
            }
        }, |editor| editor.caret.get());
        let name = mounted.or(point_fields.bar).and_then(FormulaAssist::pointed_name);
        references.inventory.with(|inventory| references.spills.with(|spills| {
            point_marks::draft_marks(session, caret, &inventory.tables, spills, name)
        }))
    });
    if let Some(bridge) = bridge {
        Effect::new(move |_| {
            if session.has_focus() {
                bridge.set_reference_badges(point_marks.with(|marks| point_marks::sheet_badges(marks)));
            }
        });
        on_cleanup(move || {
            if untrack(|| session.has_focus()) {
                bridge.clear_reference_badges();
            }
        });
    }
    let dragging = RwSignal::new(None::<SelectionDrag>);
    let dragged_addition = RwSignal::new(false);
    let painted_drag = RwSignal::new(false);
    let link_press = RwSignal::new(None::<(Key, f64)>);
    let pointing_drag = RwSignal::new(None::<Pointing>);
    let heading_drag = if editable {
        session.mounted::<HeadingDragState>()
    } else {
        HeadingDragState::default()
    };
    let press = RwSignal::new(None::<Press>);
    // Where on the screen the button went down. A view that takes the keyboard can get a ribbon above it then, and the
    // cells move away under a pointer that stands still: that is no drag.
    let pressed_at = StoredValue::new(None::<(i32, i32)>);
    let presses = StoredValue::new(0_u64);
    let held_down = session.mounted::<SelectingHeld>().0;
    let end_drag = move |_: leptos::ev::PointerEvent| {
        if editable && held_down.get_untracked() {
            // A drag leaves the view where it went. Otherwise the pressed cell comes fully into view now.
            let dragged = dragging.get_untracked().is_some() && press.get_untracked().is_some_and(|press| press.to != press.key)
                || heading_drag.current.get_untracked().is_some() && heading_drag.moved.get_untracked();
            if dragged {
                session.mounted::<ViewportScroll>().reveal_active.set(None);
            }
            held_down.set(false);
            session.press_ended();
        }
        dragging.set(None);
        pointing_drag.set(None);
        heading_drag.current.set(None);
    };
    // The pointer that selects cells has come to `key`.
    let select_to = move |key: Key| {
        if held_down.get_untracked() {
            press.update(|press| if let Some(press) = press { press.to = key; });
            if press.get_untracked().is_some_and(|press| !press.selected) {
                return;
            }
        }
        let Some(drag) = dragging.get_untracked() else { return };
        if let Some(previous) = drag.previous {
            dragged_addition.set(true);
            let area = selection_rectangle(session, drag.anchor, key);
            if let Some(active) = drag.subtract_from {
                subtract_selection(session, active, &previous, area);
            } else if let Some(areas) = add_disjoint_rectangle(session, previous, area) {
                select_areas(session, drag.anchor, areas);
            }
        } else {
            select_range(session, drag.anchor, key);
            if editable && drag.anchor != key && dna_kit::paste_special::painter_active(session) {
                painted_drag.set(true);
            }
        }
    };
    // The button went down on a cell: the selection moves there, and a drag goes on from it.
    let press_cell = move |key: Key, merge: Option<Area>, on_arrow: bool, event: &leptos::ev::PointerEvent| {
        let serial = presses.get_value() + 1;
        presses.set_value(serial);
        press.set(Some(Press { serial, key, on_arrow, selected: false, to: key }));
        held_down.set(true);
        session.press_began();
        dragging.set(None);
        let entering = session.mode().editing();
        let (shift, control) = (event.shift_key(), event.ctrl_key() || event.meta_key());
        let select = move || {
            let now = press.try_get_untracked().flatten().filter(|press| press.serial == serial);
            press.try_update(|press| if let Some(press) = press.as_mut().filter(|press| press.serial == serial) { press.selected = true; });
            // A press that leaves an entry only selects. An object that was selected gives way to the cell.
            let ready = !entering && session.mode() == InputMode::Ready;
            let add = ready && !shift && (control || session.adding_selection());
            let extend = ready && !add && (shift || session.extending_selection());
            let drag = if add {
                session.mounted::<AddSelection>().0.set(None);
                let previous = selected_areas(session);
                let subtract_from = if control && contains_cell(&previous, key) { session.active() } else { None };
                let _ = session.run(&Invocation { command: CommandId::new("grid.add-selection"), args: serde_json::json!(key) });
                SelectionDrag { anchor: key, previous: Some(previous), subtract_from }
            } else if extend {
                let anchor = session.active().unwrap_or(key);
                select_range(session, anchor, key);
                SelectionDrag { anchor, previous: None, subtract_from: None }
            } else {
                // A press in any pane selects the complete merge, like arrow navigation.
                match merge {
                    Some(merge) => select_areas(session, merge.0, vec![merge]),
                    None => session.select_cell(key),
                }
                SelectionDrag { anchor: key, previous: None, subtract_from: None }
            };
            // The button may be up already when the entry before it has arrived.
            if let Some(now) = now.filter(|_| held_down.get_untracked()) {
                dragging.set(Some(drag));
                if now.to != key {
                    select_to(now.to);
                }
            }
        };
        let gesture = point_gesture(event);
        session.leave_entry_then(move || point_fields.pick(|editor| editor.point_click(key.2, key.3, gesture)), select);
    };
    let paint_dragged = move |event: &leptos::ev::PointerEvent| {
        if editable && event.button() == 0 && painted_drag.get_untracked()
            && dna_kit::paste_special::painter_active(session)
        {
            let _ = session.command(dna_kit::paste_special::PAINT_FORMATS);
        }
    };
    if editable {
        // The cell a drag outside the grid has reached: each one is selected once.
        let reached = StoredValue::new(None::<Key>);
        let held = move |event: &leptos::ev::PointerEvent| {
            if fill_handle::held(session, event) || range_drag::moves(session, event) || point_marks::held(session, event) {
                return Some((true, true));
            }
            if event.buttons() & 1 == 0 {
                return None;
            }
            if let Some(drag) = heading_drag.current.get_untracked() {
                return Some((!drag.rows, drag.rows));
            }
            match pointing_drag.get_untracked() {
                Some(pointing) => Some((pointing != Pointing::Rows, pointing != Pointing::Columns)),
                None => (dragging.with_untracked(Option::is_some) || border_pen::drawing(session)).then_some((true, true)),
            }
        };
        let reach = move |event: &leptos::ev::PointerEvent| {
            if fill_handle::held(session, event) {
                return fill_handle::update(session, event);
            }
            if range_drag::moves(session, event) {
                return range_drag::update(session, event);
            }
            if point_marks::move_border(session, event) {
                return;
            }
            let Some(sheet) = point_sheet().or_else(|| session.active().map(|at| Sheet(at.0, at.1))) else { return };
            let Some(key) = nearest_cell(session, event, sheet).filter(|key| reached.get_value() != Some(*key)) else { return };
            reached.set_value(Some(key));
            if let Some(drag) = heading_drag.current.get_untracked() {
                let index = if drag.rows { key.2 } else { key.3 };
                heading_drag_to(session, heading_drag, drag, index);
            } else if let Some(pointing) = pointing_drag.get_untracked() {
                point_fields.pick(|editor| match pointing {
                    Pointing::Cells => editor.point_click(key.2, key.3, PointClick::Extend),
                    Pointing::Rows => editor.point_band(PointBand::Row(key.2), PointClick::Extend),
                    Pointing::Columns => editor.point_band(PointBand::Column(key.3), PointClick::Extend),
                });
            } else if !border_pen::over(session, selection_rectangle(session, key, key)) {
                select_to(key);
            }
        };
        edge_scroll::watch(session, focus, held, reach);
        let moved = window_event_listener(leptos::ev::pointermove, move |event| {
            fill_handle::update(session, &event);
            if event.buttons() & 1 == 0 && held_down.get_untracked() {
                // The button was let go where the page could not see it.
                held_down.set(false);
                session.press_ended();
            }
            if focus.try_get_untracked().flatten().is_some_and(|grid| event.target()
                .and_then(|target| target.dyn_into::<leptos::web_sys::Node>().ok())
                .is_some_and(|target| grid.contains(Some(&target))))
            {
                // Over the grid the cells themselves say where the pointer is.
                reached.set_value(None);
            }
        });
        // A drag that ends outside the grid.
        let released = window_event_listener(leptos::ev::pointerup, move |event| {
            fill_handle::finish(session, &event);
            if dragging.with_untracked(Option::is_some) {
                paint_dragged(&event);
            }
            end_drag(event);
        });
        on_cleanup(move || {
            moved.remove();
            released.remove();
        });
    }
    let scroll = session.mounted::<ViewportScroll>();
    if editable {
        scroll.scrolled.set(false);
        paging::watch_presses(session);
        session.on_scroll_to(move |first, show_active| paging::place(session, first, show_active));
        // A cell that becomes active is scrolled into view, as Excel's arrow keys, Enter and Tab
        // do: the grid's scroll position is kept when the drawn window changes (dc-necv1).
        Effect::new(move |previous: Option<Option<Key>>| {
            let at = session.active();
            if let (Some(previous), Some(at)) = (previous, at)
                && previous != Some(at)
                && !session.scroll_lock()
            {
                let same_sheet = previous.is_some_and(|previous| (previous.0, previous.1) == (at.0, at.1));
                if same_sheet {
                    paging::moved(session, at);
                }
                if same_sheet && paging::has_the_view(session) {
                    paging::keep(session, at);
                    return Some(at);
                }
                if same_sheet {
                    paging::release(session, at);
                }
                scroll.reveal_active.set(Some(at));
            }
            at
        });
        // The arrow keys of a box that takes cells went to this one.
        let picked = session.local::<dna_kit::range_pick::RangePick>();
        Effect::new(move |_| if let Some(at) = picked.reached() {
            untrack(|| paging::bring(session, at));
        });
        Effect::new(move |_| {
            let Some(target) = scroll.reveal_active.get() else {
                return;
            };
            if held_down.get() {
                return;
            }
            if session.active() != Some(target) {
                scroll.reveal_active.set(None);
                return;
            }
            // The window holding the cell may still be loading: the window drawn stays until it
            // comes (dc-necv1), and the reveal waits for it.
            worksheet_window.track();
            let (Some(grid), Some(content)) = (focus.get_untracked(), content.get_untracked()) else {
                return;
            };
            let element = |selector| content.query_selector(selector).ok().flatten()?
                .dyn_into::<HtmlElement>().ok();
            let Some(cell) = element("td.dna-active") else {
                return;
            };
            scroll.reveal_active.set(None);
            let Some((left, top)) = offset_within(cell.clone(), &content) else {
                return;
            };
            let table = element("table");
            let pane_inset = |attr, heading| table.as_ref()
                .and_then(|table| table.get_attribute(attr))
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(heading);
            if !cell.matches(".dna-frozen-row").unwrap_or(false) {
                let scroll_top = f64::from(grid.scroll_top());
                let heading = element("thead").map_or(0.0, |heading| f64::from(heading.offset_height()));
                let inset = pane_inset("data-pane-top", heading);
                let delta = scroll_delta(
                    top, top + f64::from(cell.offset_height()), scroll_top + inset,
                    scroll_top + f64::from(grid.client_height()),
                );
                if delta != 0 {
                    grid.set_scroll_top(grid.scroll_top().saturating_add(delta));
                    paging::shifted(session, (0.0, f64::from(delta)));
                }
            }
            if !cell.matches(".dna-frozen-column").unwrap_or(false) {
                let scroll_left = f64::from(grid.scroll_left());
                let heading = element("tbody th").map_or(0.0, |heading| f64::from(heading.offset_width()));
                let inset = pane_inset("data-pane-left", heading);
                let delta = scroll_delta(
                    left, left + f64::from(cell.offset_width()), scroll_left + inset,
                    scroll_left + f64::from(grid.client_width()),
                );
                if delta != 0 {
                    grid.set_scroll_left(grid.scroll_left().saturating_add(delta));
                    paging::shifted(session, (f64::from(delta), 0.0));
                }
            }
        });
    }
    // Attach to the grid so the worksheet can consume Ctrl+wheel locally.
    let wheel = leptos::tachys::html::event::on(
        leptos::tachys::html::event::Custom::new("wheel"),
        move |event: leptos::ev::WheelEvent| {
            if editable && axis_resize::active(session) {
                // A resize being dragged keeps the worksheet still: the wheel neither scrolls nor
                // moves the edge being dragged (dc-necv1).
                event.prevent_default();
                return;
            }
            if editable && event.ctrl_key() && !event.shift_key() && event.delta_y() != 0.0 {
                event.prevent_default();
                if !pinch::wheel(session, &event) && session.mode() == InputMode::Ready {
                    let _ = session.command(if event.delta_y() < 0.0 { "grid.zoom-in" } else { "grid.zoom-out" });
                }
            } else if editable && !event.ctrl_key() {
                paging::wheel(session, &event);
            }
        },
    );
    if editable {
        pinch::listen(session, focus, desk);
    }
    let worksheet = view! {
        <div class="dna-sheet" data-dnacalc=if excerpt.is_some() { "sheet-excerpt" } else { "grid" } tabindex="0" node_ref=focus
            data-provenance-tints=move || provenance_tints().to_string()
            data-format-stale=move || format_stale().to_string()
            role="region" aria-label=if excerpt.is_some() { "Worksheet, read only" } else { "Worksheet grid" }
            // The worksheet takes text as Excel's window does: an IME, dictation or the emoji
            // panel give text without a key press of their own, and only an editable focus receives
            // it. The grid is an editing host whose content is not editable: the text it receives
            // starts the active cell's entry ([`grid_text`]), and nothing is ever written into it.
            contenteditable=editable.then_some("true")
            spellcheck=editable.then_some("false")
            autocapitalize=editable.then_some("off")
            translate=editable.then_some("no")
            on:beforeinput=move |event: leptos::web_sys::InputEvent| {
                if editable {
                    grid_text::before_input(session, &event);
                }
            }
            on:compositionend=move |event: leptos::web_sys::CompositionEvent| {
                if editable {
                    grid_text::composed(session, &event);
                }
            }
            on:keydown=move |event: leptos::ev::KeyboardEvent| {
                if let (Some(excerpt), Some(viewport)) = (excerpt, focus.get_untracked())
                    && !event.shift_key() && !event.alt_key() && !event.meta_key()
                    && worksheet_window.with_untracked(|shown| shown.as_ref().and_then(|shown| shown.geometry.as_ref())
                        .is_some_and(|geometry| excerpt.key(&event.key(), event.ctrl_key() || dna_kit::mac::on_mac() && event.meta_key(), &viewport, geometry)))
                {
                    event.prevent_default();
                    event.stop_propagation();
                    return;
                }
                if editable && event.key() == "Escape" && range_drag::captured(session)
                    && (event.shift_key() || event.ctrl_key() || event.alt_key() || event.meta_key())
                {
                    // The drag modifiers do not change what Escape means while the pointer is captured.
                    let _ = session.command("edit.cancel");
                    event.prevent_default();
                    event.stop_propagation();
                }
            }
            on:keyup=move |event: leptos::ev::KeyboardEvent| {
                if editable && event.key() == "Alt" && range_drag::captured(session) {
                    range_drag::release_alt(session);
                }
            }
            on:contextmenu=move |event| {
                if editable {
                    fill_handle::suppress_context_menu(session, &event);
                    range_drag::suppress_context_menu(session, &event);
                    cell_menu::on_context(session, &event);
                }
            }
            on:pointermove=move |event: leptos::ev::PointerEvent| {
                if editable && axis_resize::active(session) {
                    axis_resize::update(session, event);
                } else if editable && !point_marks::move_border(session, &event) {
                    range_drag::update(session, &event);
                }
            }
            on:pointerup=move |event: leptos::ev::PointerEvent| {
                if editable && axis_resize::active(session) {
                    axis_resize::finish(session, event.clone());
                } else if editable && !point_marks::finish(session, &event, true) {
                    range_drag::finish(session, &event);
                }
                paint_dragged(&event);
                end_drag(event);
            }
            on:pointercancel=move |event: leptos::ev::PointerEvent| {
                if editable {
                    axis_resize::cancel(session, event.clone());
                }
                painted_drag.set(false);
                link_press.set(None);
                if editable && !point_marks::finish(session, &event, false) {
                    range_drag::cancel_pointer(session, &event);
                }
                end_drag(event);
            }
            on:lostpointercapture=move |event: leptos::ev::PointerEvent| {
                if editable {
                    axis_resize::cancel(session, event.clone());
                }
                if editable && !point_marks::finish(session, &event, false) {
                    range_drag::lost_capture(session, &event);
                }
            }
            on:dblclick=move |event: leptos::ev::MouseEvent| {
                if editable && let Some((rows, index)) = axis_resize::captured_divider(&event) {
                    autofit_band(session, rows, index);
                }
            }
            on:pointerleave=move |event: leptos::ev::PointerEvent| {
                // With the button held the drag goes on outside ([`edge_scroll`]).
                if event.buttons() & 1 == 0 {
                    pointing_drag.set(None);
                    heading_drag.current.set(None);
                }
            }
            on:scroll=move |_| {
                if editable && let Some(viewport) = focus.get_untracked() {
                    let position = (viewport.scroll_left(), viewport.scroll_top());
                    if scroll.scrolled.get_untracked() != (position != (0, 0)) {
                        scroll.scrolled.set(position != (0, 0));
                    }
                    chart_scroll.set(position);
                    if let Some(desk) = desk {
                        desk.scrolled();
                    }
                    paging::follow(session);
                    paging::scrolled(session);
                }
                if let (Some(excerpt), Some(viewport)) = (excerpt, focus.get_untracked()) {
                    chart_scroll.set((viewport.scroll_left(), viewport.scroll_top()));
                    worksheet_window.with_untracked(|shown| {
                        if let Some(geometry) = shown.as_ref().and_then(|shown| shown.geometry.as_ref()) {
                            excerpt.scrolled(&viewport, geometry);
                        }
                    });
                }
            }
        >
            {editable.then(grid_text::anchor)}
            <div class="dna-sheet-content" node_ref=content contenteditable=editable.then_some("false")
                style=("--dna-worksheet-scale", move || worksheet_window.with(|shown| {
                    let geometry = shown.as_ref().and_then(|shown| shown.geometry.as_ref());
                    geometry.map(|geometry| worksheet_display_zoom(geometry.zoom).to_string())
                }))>
            {move || frame.with(|shown| {
                let Some(shown) = shown else {
                    return view! { <p class="dna-sheet-loading">"Loading worksheet…"</p> }.into_any();
                };
                let frame = std::sync::Arc::new(shown.clone());
                let rows::Frame { sheet, geometry, frozen_rows, frozen_columns, column_bands, widest_row } = shown;
                let sheet = *sheet;
                let (frozen_rows, frozen_columns) = (*frozen_rows, *frozen_columns);
                let reference_sheet = point_sheet();
                if editable && reference_sheet.is_some() {
                    untrack(|| paging::set_aside(session));
                }
                if reference_sheet.is_none() && point_viewport.get_value().is_some() {
                    // The loading placeholder can clamp scroll to zero. Restore after the home grid mounts.
                    request_animation_frame(move || {
                        let Some(grid) = focus.try_get_untracked().flatten() else { return; };
                        if untrack(point_sheet).is_some() {
                            return;
                        }
                        let Some(origin) = point_viewport.try_update_value(Option::take).flatten() else { return; };
                        if session.stamp().is_some_and(|stamp| stamp.workbook == origin.workbook)
                            && active.get_untracked().is_some_and(|at| Sheet(at.0, at.1) == origin.sheet)
                        {
                            paging::return_to(session, &grid, (origin.left, origin.top));
                        }
                    });
                }
                let hide_headings = geometry.as_ref().is_some_and(|g| g.hide_headings);
                let hide_gridlines = geometry.as_ref().is_some_and(|g| g.show_grid_lines == Some(false));
                let show_formulas = geometry.as_ref().is_some_and(|g| g.show_formulas);
                let show_drawing_objects = geometry.as_ref().is_some_and(|g| !g.hide_drawing_objects);
                let view_mode = match geometry.as_ref().and_then(|g| g.view_mode) {
                    Some(calc_skin::SheetViewMode::PageLayout) => "page-layout",
                    Some(calc_skin::SheetViewMode::PageBreakPreview) => "page-break-preview",
                    _ => "normal",
                };
                let page_bodies = geometry.as_ref().map_or(&[][..], |g| g.page_bodies.as_slice());
                let page_breaks = geometry.as_ref().and_then(|g| g.page_breaks.clone()).unwrap_or_default();
                // The row headings fit the largest row number this window shows (dc-971p.43.3).
                let layout = geometry.as_ref().map(|g| headings::excel_headings(
                    display_metrics(g), g.default_digit_px, *widest_row, !g.hide_headings))
                    .unwrap_or_default();
                let digit = headings::digit(geometry.as_ref().map_or(7., |g| g.default_digit_px));
                let heading_digit = format!("{digit}px");
                let normal_face = geometry.as_ref().and_then(|g| g.normal_face.clone());
                let column_scale = column_display_scale(show_formulas);
                let column_width = |column| layout.width(column) * column_scale;
                let columns: Vec<_> = column_bands.iter().copied().flat_map(|(a, b)| a..=b)
                    .filter(|&column| layout.width(column) > 0.).collect();
                let paned = frozen_rows > 0 || frozen_columns > 0;
                let pane_row_edge = (frozen_rows > 0)
                    .then(|| layout.visible_row(frozen_rows, false, frozen_rows));
                let pane_column_edge = (frozen_columns > 0)
                    .then(|| layout.visible_col(frozen_columns, false, frozen_columns));
                let pixels = |dimension| format!("{dimension}px");
                let pinned_left = |column| (column <= frozen_columns)
                    .then(|| pixels(layout.header_w + layout.col_start(column) * column_scale));
                let table_width = pixels(layout.header_w + columns.iter()
                    .map(|&column| column_width(column)).sum::<f64>());
                let column_class = places::widths(&std::iter::once((0, layout.header_w))
                    .chain(columns.iter().map(|&column| (column, column_width(column)))).collect::<Vec<_>>());
                let headings = columns.iter().copied().map(|column| {
                    let letters = address::column_letters(column);
                    let heading_class = places::class(column) + match column {
                        _ if Some(column) == pane_column_edge => "dna-frozen-column dna-frozen-column-edge",
                        _ if column <= frozen_columns => "dna-frozen-column",
                        _ => "",
                    };
                    view! { <th scope="col" role="columnheader" class=heading_class
                        data-sheet-column=letters.clone()
                        style:inset-inline-start=pinned_left(column)
                        on:click=move |event| {
                            if editable { heading_click(session, event, Some((false, column))); }
                        }
                        on:pointerdown=move |event| {
                            if editable && session.mode() == InputMode::Ready {
                                heading_ready_down(session, heading_drag, event, false, column);
                            } else if editable && !heading_point_down(session, point_fields, pointing_drag, &event, PointBand::Column(column)) {
                                heading_press(session, heading_drag, &event, Some((false, column)));
                            }
                        }
                        on:pointerenter=move |event| {
                            if editable && session.mode() == InputMode::Ready {
                                heading_ready_enter(session, heading_drag, event, false, column);
                            } else if editable {
                                heading_point_enter(point_fields, pointing_drag, event, PointBand::Column(column));
                            }
                        }>
                        {headings::heading_text(session, table_headings, column, letters.clone())}
                        {outline::heading_marks(session, sheet, geometry, false, column, editable)}
                        {editable.then(|| axis_dividers(session, false, column, column > 1 && layout.width(column - 1) == 0.))}
                    </th> }
                }).collect_view();
                // A merged area is one cell (dc-971p.73): each band and pane draws its part of it.
                let column_segments: Vec<(u32, usize)> = column_bands.iter().copied().enumerate()
                    .flat_map(|(band, (a, b))| (a..=b).map(move |column| (column, 2 * band + usize::from(column <= frozen_columns))))
                    .filter(|&(column, _)| layout.width(column) > 0.).collect();
                let sheet_merges: Vec<Area> = geometry.as_ref().map(|g| g.merges.iter().copied()
                    .filter(|Area(at, _)| Sheet(at.0, at.1) == sheet).collect()).unwrap_or_default();
                let sheet_merges: std::sync::Arc<[Area]> = sheet_merges.into();
                // Dropping a cell's effect leaves its entry in the subscriber list of every memo it read
                // (reactive_graph 0.2 only clears an effect that runs again), and that list is searched
                // and shifted for each effect that does run. The cells therefore read memos that live
                // as long as this drawing: read directly, the lists of the worksheet's own memos grew by
                // thousands of dead cells at each redraw, until fast typing froze the page for seconds.
                let active = Memo::new(move |_| active.get());
                let selected = Memo::new(move |_| selected.get());
                let clipboard_outline = Memo::new(move |_| clipboard_outline.get());
                let point_marks = Memo::new(move |_| point_marks.get());
                let beside = Memo::new(move |_| beside.get().filter(|_| !show_formulas));
                let fill_corner = Memo::new(move |_| fill_corner.get());
                let fill_preview = Memo::new(move |_| fill_preview.get());
                let move_preview = Memo::new(move |_| move_preview.get());
                let inline_edit = Memo::new(move |_| inline_edit.get());
                // The rows of the window drawn in this frame. The numbers of those that draw the same stay.
                let serial = frames.with_value(|&serial| serial) + 1;
                frames.set_value(serial);
                let drawn_rows = {
                    let (frame, layout, merges, segments) =
                        (frame.clone(), layout.clone(), sheet_merges.clone(), column_segments.clone());
                    Memo::new(move |previous: Option<&(Area, Vec<rows::Row>)>| worksheet_window.with(|shown| {
                        let held = previous.map_or(&[][..], |(_, rows)| rows);
                        match shown {
                            Some(shown) if frame.frames(shown) =>
                                (shown.area, rows::rows(shown, &layout, &merges, &segments, held)),
                            // Another frame is about to take this one's place.
                            _ => previous.cloned().unwrap_or((Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 1, 1)), Vec::new())),
                        }
                    }))
                };
                let each_row = {
                    let frame = frame.clone();
                    let column_count = columns.len() as u64;
                    let waiting = StoredValue::new(rows::Waiting::default());
                    let filled = session.mounted::<rows::Filled>().0;
                    move || {
                        let (area, mut rows) = drawn_rows.get();
                        let pace = desk.and_then(painted::Desk::pace);
                        let whole = rows.len() as u64 * column_count <= TABLE_CELLS;
                        let waits = untrack(|| {
                            let at = active.get().filter(|at| Sheet(at.0, at.1) == sheet).map(|at| at.2);
                            let editing = inline_edit.get().map(|at| at.2);
                            waiting.try_update_value(|waiting| waiting.mark(&mut rows, pace, whole, |row| {
                                // A merged cell takes its place from the rows it spans, and a frozen row stays anyway.
                                row.row <= frozen_rows || desk.is_some_and(|desk| desk.points_at(row.row)) || Some(row.row) == at || Some(row.row) == editing || !row.content.slots.is_empty()
                            }))
                        });
                        match (waits, desk) {
                            (Some(true), Some(desk)) => desk.later(),
                            _ => if pace.is_some() { filled.update(|filled| *filled += 1) },
                        }
                        // Untracked: a read of the stamp or the selection here would run this at every calculation step.
                        untrack(|| {
                            if editable && reference_sheet.is_none() {
                                paging::restore_from_runtime(session);
                                paging::shown(session, area);
                                paging::restore(session, area);
                                paging::show_fitted(session);
                                paging::place_window(session);
                            }
                            if let (Some(excerpt), Some(geometry)) = (excerpt, &frame.geometry) {
                                excerpt.shown(area, geometry, focus);
                            }
                        });
                        rows
                    }
                };
                if editable {
                    session.mounted::<dna_kit::checkboxes::Checkboxes>().drawn(move |at| {
                        drawn_rows.try_with_untracked(|(_, rows)| {
                            let row = rows.iter().find(|drawn| drawn.row == at.2 && (at.0, at.1) == (sheet.0, sheet.1))?;
                            row.content.cell(at)?.mark.as_ref()?.checkbox
                        })?
                    });
                }
                let checkbox_font = StoredValue::new((normal_face.clone(), layout.scale));
                // The cell an event happened in. Its row holds what it shows.
                let hit = move |event: &leptos::web_sys::Event| {
                    let element = event.target()?.dyn_into::<leptos::web_sys::Element>().ok()?.closest("td[data-cell]").ok()??;
                    let row = element.parent_element()?.get_attribute("aria-rowindex")?.parse().ok()?;
                    let column = element.get_attribute("aria-colindex")?.parse().ok()?;
                    let key = Key(sheet.0, sheet.1, row, column);
                    drawn_rows.with_untracked(|(_, rows)| {
                        let content = &rows.iter().find(|drawn| drawn.row == row)?.content;
                        let slot = content.slots.get(&(row, column)).copied();
                        let piece = match slot {
                            Some(merged::Slot::Host(piece)) => Some(piece),
                            _ => None,
                        };
                        let merge = piece.map(|piece| piece.merge);
                        let shown = content.cell(merge.filter(|_| piece.is_some_and(|piece| piece.holds_anchor((row, column))))
                            .map_or(key, |merge| merge.0));
                        let link = editable.then(|| shown.and_then(|cell| cell.hyperlink.clone())).flatten();
                        let on_checkbox = editable && shown.is_some_and(|cell| checkbox_font.with_value(|(face, scale)| {
                            checkboxes::under(event, &element, cell, face.as_ref(), *scale)
                        }));
                        let on_button = shown.filter(|_| editable)
                            .and_then(|cell| pivot_detail::on_button(event, &element, cell, checkbox_font.with_value(|(_, scale)| *scale)));
                        Some(CellHit { key, drawn: merged::extent(key, slot), merge, link, on_checkbox, on_button, element })
                    })
                };
                // The place on the sheet of an event over cells that wait ([`rows::Waiting`]).
                let waiting_layout = StoredValue::new(layout.clone());
                let band_column = column_bands.last().map_or(1, |band| band.0).max(frozen_columns + 1);
                let waiting_cell = move |event: &leptos::ev::PointerEvent| {
                    let element = event.target()?.dyn_into::<leptos::web_sys::Element>().ok().filter(|element| element.class_name() == "dna-waiting")?;
                    let row = element.parent_element()?.get_attribute("aria-rowindex")?.parse().ok()?;
                    let inside = f64::from(event.client_x()) - element.get_bounding_client_rect().left();
                    Some((row, waiting_layout.with_value(|layout| layout.col_at(layout.col_start(band_column) + inside, LAST_COLUMN))))
                };
                let page_bodies: std::sync::Arc<[Area]> = page_bodies.into();
                let shared = std::sync::Arc::new((frame.clone(), layout.clone(), columns.clone(), column_segments.clone(),
                    sheet_merges.clone(), page_bodies, page_breaks, normal_face.clone()));
                // One reader for all rows. If each read the selection, every row scrolled past would stay in its list of
                // readers (reactive_graph 0.2 does not take a dropped effect out of a memo's list); and if each cell
                // did, thousands of them would be asked at every key whether something changed for them.
                let drawn = StoredValue::new_local(rows::Drawn::default());
                Effect::new(move |_| {
                    active.track();
                    selected.track();
                    clipboard_outline.track();
                    point_marks.track();
                    fill_corner.track();
                    fill_preview.track();
                    move_preview.track();
                    inline_edit.track();
                    untrack(|| drawn.with_value(rows::Drawn::rows).iter().for_each(|mark| mark()));
                });
                let rows_home = Owner::current().unwrap_or_default();
                let draw_row = move |rows::Row { row, version, content, bare }: rows::Row| {
                    let (frame, layout, columns, column_segments, sheet_merges, page_bodies, page_breaks, normal_face) = &*shared;
                    let (geometry, column_bands) = (&frame.geometry, &frame.column_bands);
                    let column_width = |column| layout.width(column) * column_scale;
                    let pixels = |dimension| format!("{dimension}px");
                    let pinned_left = |column| (column <= frozen_columns)
                        .then(|| pixels(layout.header_w + layout.col_start(column) * column_scale));
                    let (cells, merge_slots, decorated) = (rows::cell_map(&content), &content.slots, content.decorated);
                    // A merged cell drawn in this row can reach down to a later one.
                    let drawn_bottom = columns.iter()
                        .map(|&column| merged::extent(Key(sheet.0, sheet.1, row, column),
                            merge_slots.get(&(row, column)).copied()).1.2)
                        .max().unwrap_or(row);
                    // What changes with each selection move. The table reads it, once for all rows ([`rows::Drawn`]).
                    let marks = move || {
                        let mut ranges = Vec::new();
                        let mut touch = |area| rows::touches(&mut ranges, area, (row, drawn_bottom));
                        clipboard_outline.with(|areas| if let Some(areas) = areas {
                            areas.iter().copied().for_each(&mut touch);
                        });
                        point_marks.with(|marks| marks.iter().for_each(|mark| touch(mark.area())));
                        fill_corner.get().into_iter().for_each(|corner| touch(Area(corner, corner)));
                        listed.get().into_iter().for_each(|at| touch(Area(at, at)));
                        fill_preview.get().into_iter().for_each(|target| touch(target.area()));
                        move_preview.get().into_iter().for_each(|preview| touch(preview.target));
                        inline_edit.get().into_iter().for_each(|at| touch(Area(at, at)));
                        rows::Marks {
                            active: active.get().filter(|at| (at.0, at.1, at.2) == (sheet.0, sheet.1, row)).map(|at| at.3),
                            selected: selected.with(|areas| areas.iter()
                                .filter(|Area(from, to)| Sheet(from.0, from.1) == sheet && (from.2..=to.2).contains(&row))
                                .map(|Area(from, to)| (from.3, to.3)).collect()),
                            touched: ranges,
                        }
                    };
                    // What lies over one cell: made only in the cells that something touches.
                    let over = move |key: Key, drawn: Area, occupied: bool| view! {
                        {move || clipboard_outline.get()
                            .and_then(|areas| areas.iter().copied().find(|area| merged::overlaps(*area, drawn)))
                            .and_then(|area| {
                                let (top, bottom, start, end) = merged::edges(area, drawn);
                                (top || bottom || start || end).then(|| view! {
                                    <span data-dnacalc="copy-outline" aria-hidden="true" class="dna-copy-outline"
                                        class:dna-copy-top=top class:dna-copy-bottom=bottom
                                        class:dna-copy-start=start class:dna-copy-end=end />
                                })
                            })}
                        {move || point_marks.with(|marks| point_marks::cell_marks(key, marks))}
                        {move || fill_corner.get().is_some_and(|corner| merged::overlaps(Area(corner, corner), drawn))
                            .then(|| fill_handle::handle(session))}
                        {move || listed.get().is_some_and(|at| merged::overlaps(Area(at, at), drawn))
                            .then(|| column_entries::entry_arrow(session))}
                        {move || fill_preview.get().filter(|target| merged::overlaps(target.area(), drawn)).map(|target| {
                            let (class, marker) = match target {
                                fill_handle::FillTarget::Extend(_) => ("dna-fill-preview", "fill-preview"),
                                fill_handle::FillTarget::Clear(_) => ("dna-fill-clear-preview", "fill-clear-preview"),
                            };
                            view! { <span class=class data-dnacalc=marker aria-hidden="true"></span> }
                        })}
                        {move || move_preview.get().filter(|preview| merged::overlaps(preview.target, drawn))
                            .and_then(|range_drag::Preview { source, target, copy, insert }| {
                                let Area(first, _) = target;
                                if let Some(axis) = insert {
                                    return axis.leads(first, key).then(|| view! {
                                        <span class="dna-insert-preview" data-dnacalc="insert-preview"
                                            data-insert-axis=axis.label() aria-hidden="true"></span>
                                    }.into_any());
                                }
                                Some(view! {
                                    <span class="dna-move-preview" data-dnacalc="move-preview" aria-hidden="true"
                                        data-occupied=(occupied && (copy || !contains_cell(&[source], key))).to_string()
                                        class:dna-move-copy=copy
                                        class:dna-move-top=merged::edges(target, drawn).0
                                        class:dna-move-bottom=merged::edges(target, drawn).1
                                        class:dna-move-start=merged::edges(target, drawn).2
                                        class:dna-move-end=merged::edges(target, drawn).3></span>
                                }.into_any())
                            })}
                        {move || (point_references.is_some() && inline_edit.get() == Some(key)).then(|| {
                            view! { <EditorSlot session=session mounted_editor=mounted_editor/> }
                        })}
                    }.into_any();
                    let first_marks = untrack(marks);
                    let row_element = NodeRef::<leptos::html::Tr>::new();
                    let shown_marks = StoredValue::new(first_marks.clone());
                    let overlays = StoredValue::new_local(rows::Overlays::default());
                    let content_marked = content.clone();
                    let home = Owner::current().unwrap_or_default();
                    let mark = move || {
                        let marks = marks();
                        let Some(element) = row_element.get_untracked() else { return };
                        let before = shown_marks.get_value();
                        if marks != before {
                            marks.repaint(&before, &element);
                        }
                        overlays.update_value(|overlays| overlays.show(&marks.touched, &element, &home, |column| {
                            let key = Key(sheet.0, sheet.1, row, column);
                            over(key, merged::extent(key, content_marked.slots.get(&(row, column)).copied()), content_marked.occupies(key))
                        }));
                        shown_marks.set_value(marks);
                    };
                    let mark: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(mark);
                    row_element.on_load({
                        let mark = mark.clone();
                        move |_| untrack(|| mark())
                    });
                    drawn.update_value(|drawn| drawn.enter(row, version, mark));
                    on_cleanup(move || { drawn.try_update_value(|drawn| drawn.leave(row, version)); });
                    let beside = Memo::new(move |_| beside.with(|beside| beside.as_ref()
                        .filter(|beside| beside.sheet == sheet)
                        .and_then(|beside| Some((beside.from, beside.rows.get(&row)?.clone())))));
                    let row_height = pixels(layout.height(row));
                    let pinned_top = (row <= frozen_rows)
                        .then(|| pixels(layout.header_h + layout.row_start(row)));
                    let mut contents: Vec<AnyView> = Vec::new();
                    let mut plain = rows::Plain::default();
                    let made = if bare { columns.partition_point(|&column| column <= frozen_columns) } else { columns.len() };
                    for column in columns[..made].iter().copied() {
                        let key = Key(sheet.0, sheet.1, row, column);
                        let slot = merge_slots.get(&(row, column)).copied();
                        let piece = match slot {
                            Some(merged::Slot::Covered) => {
                                // A written one would have the parser drop the cells after it.
                                contents.extend(plain.take());
                                contents.push(view! { <i class=format!("dna-covered {}", places::class(column)) aria-hidden="true"></i> }.into_any());
                                continue;
                            }
                            Some(merged::Slot::Host(piece)) => Some(piece),
                            None => None,
                        };
                        let drawn = merged::extent(key, slot);
                        // The merged cell shows its upper-left cell, in the piece that holds it.
                        let cell = match piece {
                            Some(piece) => piece.holds_anchor((row, column))
                                .then(|| cells.get(&piece.merge.0).copied()).flatten(),
                            None => cells.get(&key).copied(),
                        };
                        let drawn_height = pixels((row..=drawn.1.2).map(|row| layout.height(row)).sum::<f64>());
                        let merged_height = piece.map(|_| drawn_height.clone());
                        let hyperlink = editable.then(|| cell.and_then(|cell| cell.hyperlink.clone())).flatten();
                        let has_hyperlink = hyperlink.is_some();
                        let review = cell.and_then(|cell| cell.review.as_deref());
                        let marker = review.map(|review| if review.threaded { "comment" } else { "note" });
                        let tooltip = review.filter(|review| !review.messages.is_empty()).map(|review| review.transcript());
                        let displays_formula = show_formulas && cell.is_some_and(|cell| cell.showable_formula);
                        let text = cell.filter(|cell| displays_formula || cell.draws_text())
                            .map(|cell| if displays_formula { &cell.input } else { &cell.text })
                            .cloned().unwrap_or_default();
                        use calc_skin::HorizontalAlignment as H;
                        let align = cell.map(|cell| cell.alignment).unwrap_or_default();
                        let value = cell.filter(|_| !displays_formula).map(|cell| &cell.shown.value);
                        let horizontal = alignment::horizontal(align.horizontal, value);
                        let indent = alignment::beside_icon(cell, horizontal, alignment::indent(align.indent, layout.scale), normal_face.as_ref(), layout.scale);
                        let wrap = horizontal != H::Fill && cell.is_some_and(|cell| {
                            (cell.wrap_text || matches!(horizontal, H::Justify | H::Distributed))
                                && (displays_formula || matches!(cell.shown.value, RawValue::Text(_)))
                        });
                        // Center Across Selection retains each cell's independent hit target.
                        let across = if horizontal == H::CenterAcrossSelection && piece.is_none() && !text.is_empty() {
                            alignment::across_width(key, column_segments, &cells, merge_slots, column_width)
                        } else { 0. };
                        // Parts of the text that look different from one another say it themselves.
                        let pieces = cell.filter(|cell| !cell.pieces.is_empty() && !displays_formula && !text.is_empty()).map(|cell| {
                            text_pieces::view(&cell.pieces, normal_face.as_ref(), layout.scale, cell.display_fill().is_some(), false)
                        });
                        let font = cell.filter(|_| pieces.is_none()).map(|cell| cell.font_effects).unwrap_or_default();
                        let double = matches!(font.underline, Some(UnderlineStyle::Double | UnderlineStyle::DoubleAccounting));
                        let accounting = matches!(font.underline, Some(UnderlineStyle::SingleAccounting | UnderlineStyle::DoubleAccounting));
                        let separate_strike = (double && font.strikethrough).then_some("line-through");
                        let stale_value = !displays_formula && cell.is_some_and(|cell| {
                            matches!(cell.shown.provenance, Provenance::Stale { .. })
                        });
                        // Keep the strike on the text when the cell's underline is double.
                        let stale_text = double && stale_value;
                        let number = matches!(value, Some(RawValue::Number { .. }));
                        let figures = alignment::figures(&text);
                        let turned = align.rotation != 0 && !text.is_empty();
                        let shrink = align.shrink && piece.is_none() && !displays_formula;
                        let general = number.then(|| alignment::NumberFit {
                            general: cell.is_some_and(|cell| cell.general_number), digit, zoom: layout.scale,
                            icon: alignment::number_beside_icon(cell, horizontal, normal_face.as_ref(), layout.scale),
                        });
                        let overflow = (matches!(value, Some(RawValue::Text(_))) && !wrap && !shrink && !turned).then(|| {
                            alignment::overflow(key, &text, horizontal, piece.is_some(),
                                alignment::em(cell.and_then(|cell| cell.face.as_deref()).or(normal_face.as_ref()), layout.scale), 0.,
                                column_segments, &cells, merge_slots, column_width)
                        }).flatten();
                        let overflows = overflow.as_ref().is_some_and(|room| room.left + room.right > 0.);
                        // Nothing but its text, or nothing at all.
                        let plain_text = text.is_empty() && !turned || !turned && across <= 0. && !wrap && overflow.is_none()
                            && pieces.is_none() && horizontal != H::Fill && !number && !shrink && separate_strike.is_none() && !stale_text;
                        let written = plain_text.then(|| text.clone());
                        let entry = move || if turned {
                            alignment::turned_text(pieces.unwrap_or_else(|| text.into_any()), align, stale_text, separate_strike)
                        } else if across > 0. {
                            alignment::across_text(text, pieces, general, across, stale_text, separate_strike)
                        } else if pieces.is_none() && (horizontal == H::Fill || number || shrink) && !text.is_empty() {
                            fitting::fitted(text, general, horizontal == H::Fill, shrink, stale_text, separate_strike)
                        } else if wrap {
                            view! {
                                <span class="dna-wrapped-text" class:dna-stale-text=stale_text
                                    style:max-block-size=format!("calc({drawn_height} - 1px)")
                                    style:text-decoration-line=separate_strike>{pieces.map_or_else(|| text.into_any(), text_pieces::flowing)}</span>
                            }.into_any()
                        } else if let Some(room) = &overflow {
                            alignment::overflow_text(pieces.unwrap_or_else(|| text.into_any()), room, horizontal, column_width(column), 0., stale_text, separate_strike)
                        } else if let Some(pieces) = pieces {
                            pieces
                        } else if separate_strike.is_some() || stale_text {
                            view! { <span class:dna-stale-text=stale_text style:text-decoration-line=separate_strike>{text}</span> }.into_any()
                        } else {
                            text.into_any()
                        };
                        let landing = (!show_formulas).then(|| {
                            alignment::landing(key, column_segments, &cells, merge_slots, column_width)
                        }).flatten();
                        // The columns before a scrolled band are read after the page is drawn.
                        let scrolled = column_bands.last().is_some_and(|band| band.0 == column);
                        let incoming = landing.filter(|landing| scrolled && column > 1 || landing.source.is_some()).map(|landing| {
                            let (layout, merges) = (layout.clone(), sheet_merges.clone());
                            let (normal, height) = (normal_face.clone(), layout.height(row));
                            move || {
                                let read = if scrolled {
                                    beside.get().filter(|&(from, _)| from == column).map(|(_, source)| source)
                                } else { landing.source.clone() };
                                read.and_then(|source| alignment::incoming(&source, &landing, &merges, normal.as_ref(),
                                    layout.scale, height,
                                    horizontal == H::Left, ink::css(source.font_color, false), 0., |column| layout.width(column) * column_scale))
                            }
                        });
                        let fill = cell.and_then(|cell| cell.display_fill()).map(rgb_css);
                        let ink = cell.and_then(|cell| match cell.shown.value {
                            // An error keeps the view's colour for errors.
                            RawValue::Error(_) if cell.font_color.is_none() => None,
                            _ => ink::css(cell.font_color, cell.display_fill().is_some()),
                        });
                        let borders = decorated.then(|| borders::Sheet {
                            cells: &cells,
                            joined: &|a, b| merged::joined(merge_slots, sheet_merges, a, b),
                            column: &column_width, row: &|row| layout.height(row),
                            at: &|row, column| (
                                layout.header_w + layout.col_start(column) * column_scale, layout.header_h + layout.row_start(row)),
                            shown: &|at| {
                                ((row..=drawn_bottom).contains(&at.2) || content.above == Some(at.2) || content.below == Some(at.2))
                                    && layout.height(at.2) > 0. && columns.binary_search(&at.3).is_ok()
                            },
                            color: &rgb_css, scale: layout.scale, normal: normal_face.as_ref(),
                        }.paint(drawn, cell)).unwrap_or_default();
                        let error = !displays_formula && cell.is_some_and(|cell| matches!(cell.shown.value, RawValue::Error(_)));
                        // Use the print plan's body on the editable sheet. A repeated title
                        // appears only at its source address here and on each page in preview.
                        let page = page_bodies.iter().find(|&&area| merged::overlaps(area, drawn));
                        let outside = !page_bodies.is_empty() && page.is_none();
                        let (page_top, page_bottom, page_left, page_right) = page
                            .map(|&area| merged::edges(area, drawn)).unwrap_or_default();
                        let break_top = page_breaks.rows.iter().find(|b| page_top && b.0 == row).map(|b| b.1);
                        let break_left = page_breaks.columns.iter().find(|b| page_left && b.0 == column).map(|b| b.1);
                        // Tachys supports at most 26 attributes per element (more panics the page at render, dc-56ph3),
                        // so the static classes of the cell are one class attribute.
                        let place = places::class(column);
                        let cell_classes = [
                            piece.is_none().then_some(place.as_str()),
                            outside.then_some("dna-outside-print "),
                            page_top.then_some("dna-page-top "),
                            page_bottom.then_some("dna-page-bottom "),
                            page_left.then_some("dna-page-left "),
                            page_right.then_some("dna-page-right "),
                            break_top.is_some().then_some("dna-page-break-top "),
                            (break_top == Some(true)).then_some("dna-page-break-top-manual "),
                            break_left.is_some().then_some("dna-page-break-left "),
                            (break_left == Some(true)).then_some("dna-page-break-left-manual "),
                            Some(alignment::horizontal_class(horizontal)),
                            Some(alignment::vertical_class(align.vertical)),
                            (across > 0. || overflows).then_some("dna-extend-across "),
                            (number || (!wrap && figures)).then_some("dna-number "),
                            turned.then_some(alignment::turned_class(key, align, piece.is_some(), &cells)),
                            error.then_some("dna-error "),
                            font.bold.then_some("dna-font-bold "),
                            font.italic.then_some("dna-font-italic "),
                            font.underline.is_some().then_some("dna-font-underline "),
                            (font.strikethrough && !double).then_some("dna-font-strike "),
                            (stale_value && !double).then_some("dna-stale-value "),
                            double.then_some("dna-font-double-underline "),
                            accounting.then_some("dna-font-accounting-underline "),
                            has_hyperlink.then_some("dna-cell-hyperlink "),
                            (row <= frozen_rows).then_some("dna-frozen-row "),
                            (column <= frozen_columns).then_some("dna-frozen-column "),
                            (Some(drawn.1.2) == pane_row_edge).then_some("dna-frozen-row-edge "),
                            (Some(drawn.1.3) == pane_column_edge).then_some("dna-frozen-column-edge "),
                            // The row keeps these two up to date ([`rows::Marks::repaint`]).
                            first_marks.selects(column).then_some("dna-selected "),
                            (first_marks.active == Some(column)).then_some("dna-active "),
                        ].into_iter().flatten().collect::<String>();
                        // One attribute too, for the same reason. A face is worksheet data, escaped by `css`.
                        let cell_style = CssText::of([
                            ("inset-inline-start", pinned_left(column)),
                            // A merged cell stands over the places of the cells it covers.
                            ("inline-size", piece.map(|_| pixels(columns.iter().filter(|at| (column..=drawn.1.3).contains(at))
                                .map(|&column| column_width(column)).sum::<f64>()))),
                            ("margin-inline-end", piece.map(|_| pixels(-columns.iter().filter(|&&at| column < at && at <= drawn.1.3)
                                .map(|&column| column_width(column)).sum::<f64>()))),
                            ("block-size", merged_height),
                            ("color", ink),
                            ("--dna-sheet-cell-fill", fill),
                            ("--dna-cell-indent", indent),
                            ("--dna-cell-below", cell.and_then(|cell| alignment::below(cell, normal_face.as_ref(), layout.scale))),
                            ("border-block-end-color", borders.bottom),
                            ("border-inline-end-color", borders.end),
                        ]).and(borders.layers)
                            .and(cell.and_then(|cell| cell.face.as_deref()).map(|face| face.css(layout.scale, None)));
                        let filter_header = match geometry.as_ref() {
                            Some(geometry) if geometry.auto_filter_areas.iter().any(|Area(first, last)| {
                                row == first.2 && (first.3..=last.3).contains(&column)
                            }) && !geometry.no_filter_arrows.iter().any(|at| (at.2, at.3) == (row, column)) => "true",
                            Some(geometry) if geometry.pivot_arrows.iter().any(|at| (at.2, at.3) == (row, column)) => "pivot",
                            _ => "false",
                        };
                        let provenance = cell.map(|cell| match &cell.shown.provenance {
                            Provenance::Empty => "empty",
                            Provenance::Literal => "literal",
                            Provenance::Calculated { .. } => "calculated",
                            Provenance::AsSaved => "file-cache",
                            Provenance::Stale { .. } => "stale",
                            Provenance::Refused { .. } => "refused",
                            Provenance::External { .. } => "external",
                        }).unwrap_or("empty");
                        let location = format!("{}{row}", address::column_letters(column));
                        let title = tooltip.or_else(|| match filter_header {
                            "true" => Some("AutoFilter is enabled for this column".to_owned()),
                            "pivot" => Some("This PivotTable field can be filtered".to_owned()),
                            _ => None,
                        })
                            .or_else(|| hyperlink.as_ref().and_then(|link| link.tooltip.clone()));
                        let selected = first_marks.selects(column).to_string();
                        // Most cells of most sheets are only written, many at a time, which is much the fastest way to draw
                        // them. The page takes no style from markup, so a cell with one is not.
                        if let Some(written) = written.filter(|_| cell_style.0.is_empty() && incoming.is_none()
                            && marker.is_none() && piece.is_none() && title.is_none())
                        {
                            plain.cell(&rows::Written { column, selected: &selected, classes: &cell_classes, location: &location,
                                provenance, filter_header, text: &written });
                            continue;
                        }
                        contents.extend(plain.take());
                        contents.push(view! {
                            <td role="gridcell" aria-colindex=column
                                colspan=piece.map(|piece| piece.columns.to_string())
                                rowspan=piece.map(|piece| piece.rows.to_string())
                                aria-selected=selected
                                class=cell_classes
                                style=cell_style
                                data-cell=location data-provenance=provenance data-review=marker
                                data-filter-header=filter_header
                                title=title
                            >
                                {entry()}
                                {incoming}
                                {marker.map(|kind| view! {
                                    <span class="dna-review-marker" role="img" aria-label=kind />
                                })}
                                // The cell draws the box itself. This says it to a screen reader.
                                {cell.and_then(|cell| cell.mark.as_ref()?.checkbox).map(|ticked| view! {
                                    <span class="dna-cell-checkbox" role="checkbox" aria-checked=ticked.to_string() aria-label="Checkbox" />
                                })}
                            </td>
                        }.into_any());
                    }
                    contents.extend(plain.take());
                    if made < columns.len() {
                        contents.push(view! { <td class="dna-waiting"></td> }.into_any());
                    }
                    view! { <tr role="row" node_ref=row_element aria-rowindex=row class:dna-pinned-row=row <= frozen_rows
                        style:inset-block-start=(row <= frozen_rows).then(|| pixels(layout.row_start(row)))
                        style=("--dna-sheet-row", row_height) style=("--dna-pinned-top", pinned_top)>
                        <th scope="row" role="rowheader" class="dna-c0" class:dna-frozen-row=row <= frozen_rows
                            class:dna-frozen-row-edge=Some(row) == pane_row_edge
                            on:click=move |event| {
                                if editable { heading_click(session, event, Some((true, row))); }
                            }
                            on:pointerdown=move |event| {
                                if editable && session.mode() == InputMode::Ready {
                                    heading_ready_down(session, heading_drag, event, true, row);
                                } else if editable && !heading_point_down(session, point_fields, pointing_drag, &event, PointBand::Row(row)) {
                                    heading_press(session, heading_drag, &event, Some((true, row)));
                                }
                            }
                            on:pointerenter=move |event| {
                                if editable && session.mode() == InputMode::Ready {
                                    heading_ready_enter(session, heading_drag, event, true, row);
                                } else if editable {
                                    heading_point_enter(point_fields, pointing_drag, event, PointBand::Row(row));
                                }
                            }>
                            {row}
                            {outline::heading_marks(session, sheet, geometry, true, row, editable)}
                            {editable.then(|| axis_dividers(session, true, row, row > 1 && layout.height(row - 1) == 0.))}
                        </th>
                        {contents}</tr> }.into_any()
                };
                let draw_row: rows::DrawRow = std::sync::Arc::new(draw_row);
                // The table's cells as a picture, where the page has a graphics chip and a host that draws characters.
                let picture = desk.filter(|_| reference_sheet.is_none()).map(|desk| painted::layer(
                    desk,
                    painted::Frame { sheet, geometry: geometry.clone(), layout: layout.clone(), segments: column_segments.clone(),
                        band: column_bands.last().map_or(1, |band| band.0), frozen: (frozen_rows, frozen_columns),
                        merges: sheet_merges.clone(), normal: normal_face.clone(), digit },
                    drawn_rows,
                    move |row| beside.with(|beside| beside.as_ref().filter(|beside| beside.sheet == sheet)?.rows.get(&row).cloned()),
                    move || !provenance_tints(),
                    format_stale,
                    move || inline_edit.get(),
                ));
                let chart_layout = layout.clone();
                let all_merges: std::sync::Arc<[Area]> = geometry.as_ref().map_or_else(Default::default, |g| g.merges.as_slice().into());
                // The grid's own layers stand on the sheet, not on the window that moves over it: they are drawn for
                // whole blocks of rows and scroll with the body. An excerpt's stand on its window.
                let on_sheet = editable && reference_sheet.is_none();
                let layer_page = Memo::new(move |_| {
                    let Area(mut first, mut last) = drawn_rows.with(|(area, _)| *area);
                    if on_sheet {
                        first.2 = (first.2 - 1) / LAYER_ROWS * LAYER_ROWS + 1;
                        last.2 = (last.2.div_ceil(LAYER_ROWS) * LAYER_ROWS).min(LAST_ROW);
                    }
                    Area(first, last)
                });
                let range = on_sheet.then(|| paging::range(session));
                let space = on_sheet.then(|| paging::space(session));
                let selection_layout = layout.clone();
                let selection = move || selection_layer::layer(
                    selection_layer::Selected { areas: selected, active, corner: fill_corner },
                    all_merges.clone(),
                    objects::Viewport { page: layer_page.get(), layout: &selection_layout, column_scale, frozen_rows, frozen_columns,
                        scroll: chart_scroll, range });
                let frame_layout = layout.clone();
                let frame_geometry = geometry.clone();
                let pivot_frames = move || pivot_frame::layer(frame_geometry.as_ref()?, active, objects::Viewport {
                    page: layer_page.get(), layout: &frame_layout, column_scale, frozen_rows, frozen_columns, scroll: chart_scroll, range,
                });
                let ranges_layout = layout.clone();
                let chart_ranges = editable.then(|| move || chart_ranges::layer(session, objects::Viewport {
                    page: layer_page.get(), layout: &ranges_layout, column_scale, frozen_rows, frozen_columns, scroll: chart_scroll, range,
                }));
                let drawing_layout = layout.clone();
                let drawing = move || object_draw::surface(session, objects::Viewport {
                    page: layer_page.get(), layout: &drawing_layout, column_scale, frozen_rows, frozen_columns, scroll: chart_scroll, range,
                });
                let pick_layout = layout.clone();
                let picking = move || object_select::surface(session, objects::Viewport {
                    page: layer_page.get(), layout: &pick_layout, column_scale, frozen_rows, frozen_columns, scroll: chart_scroll, range,
                });
                // As far as the browser scrolls by itself: the sheet's end, or the end of its scroll range.
                let reach = range.map(|range| {
                    let frozen = (layout.col_start(frozen_columns + 1) * column_scale, layout.row_start(frozen_rows + 1));
                    let head = (layout.header_w + frozen.0, layout.header_h + frozen.1);
                    let end = (layout.col_start(LAST_COLUMN + 1) * column_scale - frozen.0, layout.row_start(LAST_ROW + 1) - frozen.1);
                    view! { <div class="dna-sheet-reach" aria-hidden="true"
                        style:left=move || pixels(head.0 + (end.0 - range.get().0).min(paging::RANGE) - 1.)
                        style:top=move || pixels(head.1 + (end.1 - range.get().1).min(paging::RANGE) - 1.)></div> }
                });
                let table_style = CssText(format!("width:{table_width};--dna-sheet-digit:{heading_digit};"))
                    .and(normal_face.as_ref().map(|face| face.css(layout.scale, Some(digit))));
                // One text, because setting the class of another set of widths would take single ones away.
                let table_class = [Some(column_class.as_str()), hide_gridlines.then_some("dna-sheet-gridlines-hidden"),
                    hide_headings.then_some("dna-sheet-headings-hidden"), paned.then_some("dna-sheet-paned")]
                    .into_iter().flatten().collect::<Vec<_>>().join(" ");
                view! {
                    <div class="dna-sheet-window" class:dna-painted=move || desk.is_some_and(painted::Desk::covers)
                        style:margin-inline-start=move || space.map(|space| pixels(space.get().0))
                        style:margin-block-start=move || space.map(|space| pixels(space.get().1))>
                    <table on:mousedown=dna_kit::mac::press_does_not_scroll class=table_class role="grid" aria-label="Worksheet" aria-rowcount="1048576" aria-colcount="16384"
                        style=table_style data-view-mode=view_mode
                        data-pane-top=paned.then(|| (layout.header_h + layout.row_start(frozen_rows + 1)).to_string())
                        data-pane-left=paned.then(|| (layout.header_w + layout.col_start(frozen_columns + 1)).to_string())>
                        <thead role="rowgroup"><tr role="row" style=("--dna-sheet-row", pixels(layout.header_h))>
                            <th class="dna-sheet-corner dna-c0" aria-label="Row headings"
                                title=editable.then_some("Select all cells")
                                on:pointerdown=move |event| {
                                    heading_drag.pressed.set(false);
                                    let press = event.button() == 0 && event.pointer_type() == "mouse" && !opens_menu(&event) && !targets_divider(event.target());
                                    let ready = session.mode() == InputMode::Ready;
                                    if editable && press && (ready || !heading_point_down(session, point_fields, pointing_drag, &event, PointBand::Worksheet)) {
                                        heading_press(session, heading_drag, &event, None);
                                    }
                                }
                                on:click=move |event| {
                                    if editable { heading_click(session, event, None); }
                                }>{outline::level_buttons(session, sheet, geometry, editable)}</th>{headings}
                        </tr></thead>
                        // The cells' events are answered here: a listener on every cell costs more to put there and take
                        // away, at every row scrolled past, than the cell itself.
                        <tbody role="rowgroup" style:padding-block-start=pixels(layout.row_start(frozen_rows + 1))
                        on:pointerdown=move |event: leptos::ev::PointerEvent| {
                            // The click after this belongs to this press, and to no earlier one.
                            press.set(None);
                            pressed_at.set_value(Some((event.client_x(), event.client_y())));
                            if let Some((row, column)) = waiting_cell(&event) {
                                // A press right after a scroll, before the row has its cells: it selects at once, because the
                                // click would find another element there.
                                if let Some(desk) = desk {
                                    desk.at_once();
                                }
                                if session.mode() == InputMode::Ready && event.button() == 0 && !event.shift_key() && !event.ctrl_key() && !event.meta_key() {
                                    session.select_cell(Key(sheet.0, sheet.1, row, column));
                                }
                                return;
                            }
                            let Some(CellHit { key, drawn, merge, link, element, .. }) = hit(&event) else { return };
                            let (has_hyperlink, row, column) = (link.is_some(), key.2, key.3);
                            if excerpt.is_some() {
                                return;
                            }
                            let on_link = has_hyperlink && event.button() == 0 && session.mode() == InputMode::Ready;
                            link_press.set(on_link.then(|| (key, event.time_stamp())));
                            if event.pointer_type() != "mouse" {
                                return;
                            }
                            let mode = session.mode();
                            if event.button() == 2 || event.button() == 0 && opens_menu(&event) {
                                if event.button() == 2 && editable && mode == InputMode::Ready
                                    && range_drag::begin(session, drawn, &event)
                                {
                                    event.prevent_default();
                                } else if editable && mode == InputMode::Ready && !session.awaiting_input()
                                    && !contains_cell(&selected_areas(session), key)
                                {
                                    // The menu comes when the button is let go, for the cell that is selected now.
                                    match merge {
                                        Some(merge) => select_areas(session, merge.0, vec![merge]),
                                        None => session.select_cell(key),
                                    }
                                }
                                return;
                            }
                            if event.button() != 0 {
                                return;
                            }
                            if editable && mode.editing() {
                                if let Some(viewport) = focus.get_untracked()
                                    && point_marks.with_untracked(|marks| point_fields.pick(|editor| {
                                        point_marks::begin(session, editor, key, &viewport, &event, marks)
                                    }))
                                {
                                    return;
                                }
                                let picked = point_fields.pick(|editor| {
                                    editor.point_click(row, column, point_gesture(&event))
                                });
                                pointing_drag.set(picked.then_some(Pointing::Cells));
                                if picked || mode == InputMode::Point {
                                    event.prevent_default();
                                    return;
                                }
                            }
                            if editable && mode == InputMode::Ready
                                && border_pen::begin(session, merge.unwrap_or(Area(key, key)), &event)
                            {
                                link_press.set(None);
                                event.prevent_default();
                                return;
                            }
                            if mode == InputMode::Ready && editable
                                && !dna_kit::paste_special::painter_active(session)
                                && range_drag::begin(session, drawn, &event)
                            {
                                link_press.set(None);
                                return;
                            }
                            dragged_addition.set(false);
                            painted_drag.set(false);
                            if mode.editing() && session.edit().is_some_and(|draft| draft.at == key) {
                                return;
                            }
                            press_cell(key, merge, editable && column_entries::on_arrow(&element, &event), &event);
                        }
                        on:pointerover=move |event: leptos::ev::PointerEvent| {
                            // The row under the pointer has its cells before a press can come.
                            if let (Some(desk), Some((row, _))) = (desk, waiting_cell(&event)) {
                                desk.point_at(row);
                            }
                            if event.buttons() & 1 == 0 || pressed_at.get_value() == Some((event.client_x(), event.client_y())) {
                                return;
                            }
                            let Some(CellHit { key, element, merge, .. }) = hit(&event) else { return };
                            let (row, column) = (key.2, key.3);
                            // Only on the way into the cell, not from one part of it to another.
                            if event.related_target().and_then(|from| from.dyn_into::<leptos::web_sys::Node>().ok())
                                .is_some_and(|from| element.contains(Some(&from)))
                            {
                                return;
                            }
                            if editable && border_pen::over(session, merge.unwrap_or(Area(key, key))) {
                                return;
                            }
                            if link_press.get_untracked().is_some_and(|(source, _)| source != key) {
                                link_press.set(None);
                            }
                            if pointing_drag.get_untracked().is_some() {
                                point_fields.pick(|editor| editor.point_click(row, column, PointClick::Extend));
                                return;
                            }
                            select_to(key);
                        }
                        on:click=move |event: leptos::ev::MouseEvent| {
                            let Some(CellHit { key, drawn, merge, link: hyperlink, on_checkbox, on_button, element }) = hit(&event) else { return };
                            // The press has moved the selection already. A finger, a pen and a click made by a program have none.
                            let pressed = press.try_update(Option::take).flatten().filter(|press| press.key == key);
                            // A click in any pane selects the complete merge, like arrow navigation.
                            let select_drawn = move || match merge {
                                _ if pressed.is_some() => {}
                                Some(merge) => select_areas(session, merge.0, vec![merge]),
                                None => session.select_cell(key),
                            };
                            if excerpt.is_some() || editable && session.mode() == InputMode::Point {
                                return;
                            }
                            if editable && session.mode() == InputMode::Ready && border_pen::active(session) {
                                if let Some(grid) = focus.get() { let _ = grid.focus(); }
                                return;
                            }
                            let on_arrow = pressed.map_or_else(|| editable && column_entries::on_arrow(&element, &event), |press| press.on_arrow);
                            // A click made while the last change is still on its way takes effect after it, a filter
                            // arrow's too.
                            let on_checkbox = on_checkbox && !event.shift_key() && !event.ctrl_key() && !event.meta_key();
                            let on_button = on_button.filter(|_| !event.shift_key() && !event.ctrl_key() && !event.meta_key());
                            let click_drawn = move || {
                                select_drawn();
                                if let Some(expand) = on_button {
                                    pivot_detail::turn(session, merge.map_or(key, |merge| merge.0), expand);
                                }
                                if on_checkbox {
                                    let _ = session.run(&Invocation {
                                        command: CommandId::new(dna_kit::checkboxes::TOGGLE),
                                        args: serde_json::json!(merge.map_or(key, |merge| merge.0)),
                                    });
                                }
                                if on_arrow {
                                    column_entries::open_at(session, key);
                                }
                            };
                            if editable && session.defer_grid_click(click_drawn) {
                                if let Some(grid) = focus.get() { let _ = grid.focus(); }
                                return;
                            }
                            // A click on another cell enters the draft there and then selects
                            // that cell, as Excel does; it used to move the selection away from
                            // the draft, which then refused ("The selection changed during this
                            // edit.", Windows 2026-12-11). A click that picked a reference has
                            // already returned at pointerdown.
                            if editable && pressed.is_none() && session.mode().editing()
                                && session.edit().is_some_and(|draft| draft.at != key)
                            {
                                session.commit_edit_then(select_drawn);
                                return;
                            }
                            if pressed.is_some() && session.mode().editing() {
                                // The entry could not go to its cell: it is still being typed.
                                return;
                            }
                            if let Some(grid) = focus.get() { let _ = grid.focus(); }
                            if painted_drag.get_untracked() {
                                painted_drag.set(false);
                                return;
                            }
                            if editable && dna_kit::paste_special::painter_active(session) {
                                select_drawn();
                                let _ = session.command(dna_kit::paste_special::PAINT_FORMATS);
                                return;
                            }
                            if dragged_addition.get_untracked() {
                                dragged_addition.set(false);
                                return;
                            }
                            let press = link_press.try_update(Option::take).flatten();
                            if let Some(link) = hyperlink.as_ref()
                                && press.is_some_and(|(source, start)| source == key
                                    && (0.0..350.0).contains(&(event.time_stamp() - start)))
                                && !event.ctrl_key() && !event.meta_key()
                                && !event.shift_key() && !event.alt_key()
                                && session.mode() == InputMode::Ready
                            {
                                if let Some(stamp) = worksheet_window.with_untracked(|shown| shown.as_ref().map(|shown| shown.stamp(session))) {
                                    hyperlinks::follow(session, stamp, link, Some(key));
                                }
                                return;
                            }
                            if (on_arrow || on_checkbox || on_button.is_some()) && session.mode() == InputMode::Ready {
                                click_drawn();
                                return;
                            }
                            if pressed.is_some() {
                                return;
                            }
                            if editable && preferences::cell_dragging(session).enabled()
                                && !dna_kit::mac::control_held(&event) && selected_border(session, drawn, &event).is_some()
                            {
                                return;
                            }
                            let add = event.ctrl_key() || event.meta_key() || session.adding_selection();
                            let extend = event.shift_key() || (!add && session.extending_selection());
                            if extend && session.mode() == InputMode::Ready {
                                select_range(session, session.active().unwrap_or(key), key);
                            } else if add && session.mode() == InputMode::Ready {
                                let _ = session.run(&Invocation {
                                    command: CommandId::new("grid.add-selection"),
                                    args: serde_json::json!(key),
                                });
                            } else {
                                select_drawn();
                            }
                        }
                        on:dblclick=move |event: leptos::ev::MouseEvent| {
                            let Some(CellHit { key, drawn, on_checkbox, on_button, .. }) = hit(&event) else { return };
                            // Its two clicks have ticked and cleared the checkbox, or used the button of a label.
                            if editable && !on_checkbox && on_button.is_none() && session.mode() != InputMode::Point {
                                if let Some(direction) = selected_border(session, drawn, &event).filter(|_| !dna_kit::mac::control_held(&event) && !event.alt_key()) {
                                    let _ = session.run(&Invocation {
                                        command: CommandId::new(data_edge_command(direction, event.shift_key())),
                                        args: serde_json::Value::Null,
                                    });
                                } else {
                                    let caret = alignment::caret(&event);
                                    // Its first press may still wait for an entry on its way, and this comes after it.
                                    session.after_input(move || {
                                        session.click(vec![Area(key, key)], false, move || double_clicked(session, key, caret));
                                    });
                                }
                            }
                        }
                        
                        >{move || rows::RowList { frame: serial, rows: each_row(), draw: draw_row.clone(), home: rows_home.clone() }}</tbody>
                    </table>
                    {picture}
                    </div>
                    {reach}
                    {pivot_frames}
                    {chart_ranges}
                    {selection}
                    {picking}
                    {move || {
                        let watch = worksheet_objects?;
                        let query = show_drawing_objects.then_some(query::Objects { sheet });
                        let objects = watch.at(query);
                        let viewport = || objects::Viewport {
                            page: layer_page.get(),
                            layout: &chart_layout,
                            column_scale,
                            frozen_rows,
                            frozen_columns,
                            scroll: chart_scroll,
                            range,
                        };
                        if let (true, Live::Ready(answer)) = (on_sheet, &objects) {
                            charts::note(session, sheet, &answer.body);
                        }
                        let notes = match &objects {
                            Live::Ready(answer) if editable && excerpt.is_none() => {
                                let seen = || worksheet_window.with(|shown| shown.iter().flat_map(|shown| &shown.window.cells).filter_map(|cell| {
                                    let review = cell.review.as_deref().filter(|review| !review.threaded)?;
                                    let text = review.messages.first()?.text.clone();
                                    Some(calc_skin::OpenNote { at: cell.at, text, look: *review.look.clone()? })
                                }).collect::<Vec<_>>());
                                Some(open_notes::of_sheet(session, &answer.body.open_notes, seen)).filter(|notes| !notes.is_empty())
                            }
                            _ => None,
                        }.map(|notes| {
                            let merges = worksheet_window.with_untracked(|shown| shown.as_ref()
                                .and_then(|shown| shown.geometry.as_ref()).map(|geometry| geometry.merges.clone()).unwrap_or_default());
                            open_notes::layer(session, focus, viewport(), &merges, notes)
                        });
                        let objects = match objects {
                            Live::Ready(answer) if !answer.body.charts.is_empty() || !answer.body.drawings.is_empty() || !answer.body.controls.is_empty() => {
                                let layer = objects::layer(session, focus, viewport(), answer.body);
                                Some(if excerpt.is_some() {
                                    view! { <div class="dna-sheet-still" inert>{layer}</div> }.into_any()
                                } else {
                                    layer.into_any()
                                })
                            }
                            _ => None,
                        };
                        Some(view! { {objects}{notes} })
                    }}
                    {on_sheet.then_some(drawing)}
                }.into_any()
            })}
            {editable.then(|| trace::layer(session, content, page))}
            {focus_cell::layer(session, content, page, worksheet_window)}
            {editable.then(|| invalid_circles::layer(session, content, page, worksheet_window))}
            // The draft's one in-cell editor. Its cell's slot adopts it ([`EditorSlot`]); it waits
            // here only while that cell is not drawn.
            <div class="dna-editor-park">
                {move || point_references.zip(inline_edit.get()).map(|(references, at)| {
                    let select_cell = move || {
                        let merges = worksheet_window.with_untracked(|shown| shown.as_ref()
                            .and_then(|shown| shown.geometry.as_ref()).map(|g| g.merges.clone()).unwrap_or_default());
                        select_cell_or_merge(session, at, &merges);
                    };
                    view! { <InlineCellEditor session=session references=references
                        mounted_editor=mounted_editor select_cell=select_cell/> }.into_any()
                })}
            </div>
            </div>
            <div class="dna-sheet-overlays" contenteditable=editable.then_some("false")>
            {editable.then(|| axis_resize::tooltip(session))}
            {editable.then(|| axis_resize::picked_size(session))}
            {editable.then(|| fill_handle::menu(session))}
            {editable.then(|| range_drop::view(session))}
            {editable.then(|| column_entries::view(session))}
            {editable.then(|| object_menu::view(session))}
            {editable.then(|| live_controls::keys(session, focus))}
            {editable.then(|| form_controls::follow(session))}
            {editable.then(|| settle_drags(session))}
            {editable.then(|| object_draw::chooser(session))}
            {editable.then(|| cell_menu::view(session, worksheet_window))}
            {editable.then(|| addin_menus::popup(session, move || worksheet_menu::focus_grid(session)))}
            {move || move_preview.get().map(|preview| view! {
                <output class="dna-move-address" aria-label={match (preview.insert, preview.copy) {
                    (Some(_), _) => "Insert before",
                    (None, true) => "Copy destination",
                    (None, false) => "Move destination",
                }}>
                    {range_drag::address_of(preview.target)}
                </output>
            })}
            </div>
        </div>
    }
    .add_any_attr(wheel);
    if let Some(excerpt) = excerpt {
        scrollbars::observe(focus, content, move |size| {
            if excerpt.size.get_untracked() != size {
                excerpt.size.set(size);
            }
        });
    }
    if editable {
        scrollbars::layout(session, focus, content, session.mounted::<GridViewport>().0, worksheet).into_any()
    } else {
        worksheet.into_any()
    }
}
