//! A pointer drag from the corner of one worksheet selection.

use super::worksheet_menu::{focus_grid, focus_item};
use calc_skin::{DeleteShift, FillHandleChoice, InsertShift, ModelChange, RawValue, Stamp, grid::{Area, Key, Sheet}};
use dna_kit::{worksheet_menu::{Choice, panel_with_submenus}, InputMode, Invocation, Seam, Session, ViewCommand, commands::CommandId};
use leptos::{
    ev::{MouseEvent, PointerEvent}, leptos_dom::helpers::request_animation_frame, prelude::*,
    wasm_bindgen::JsCast, web_sys::Element,
};

#[derive(Clone, Copy)]
struct Drag {
    pointer: i32,
    button: i16,
    stamp: Stamp,
    from: Area,
    target: Option<FillTarget>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum FillTarget {
    Extend(Area),
    Clear(Area),
}

impl FillTarget {
    pub(super) fn area(self) -> Area {
        match self {
            Self::Extend(area) | Self::Clear(area) => area,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FillDrag(RwSignal<Option<Drag>>);

#[derive(Clone, Copy)]
struct Menu {
    stamp: Stamp,
    from: Area,
    to: Area,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct FillMenu(RwSignal<Option<Menu>>);

/// What the start cells of the open menu hold, which only the workbook can tell.
#[derive(Clone, Copy, Default)]
struct StartsWith(RwSignal<Starts>);

/// What the start cells hold, as far as the menu's entries depend on it.
#[derive(Clone, Copy, Default, PartialEq)]
struct Starts {
    /// A cell holds something. Until the workbook has answered, and for empty cells, which nobody has tried in Excel, only
    /// what needs a date is grey.
    held: bool,
    date: bool,
    /// Numbers that are no dates; a time is one.
    numbers: usize,
    /// Texts that a fill carries on: with a number in them, or from a list.
    counted: bool,
    /// Something that is neither a text nor a formula.
    other: bool,
    /// More than one column.
    wide: bool,
}

impl Starts {
    fn take_in(&mut self, value: &RawValue, formula: bool, date: bool, in_list: impl Fn(&str) -> bool) {
        self.held |= !matches!(value, RawValue::Blank);
        self.date |= date;
        self.numbers += usize::from(matches!(value, RawValue::Number { .. }) && !date);
        match value {
            RawValue::Blank => {}
            _ if formula => {}
            RawValue::Text(units) => {
                let text = String::from_utf16_lossy(units);
                self.counted |= text.contains(|c: char| c.is_ascii_digit()) || in_list(&text);
            }
            _ => self.other = true,
        }
    }

    /// Why an entry is grey: in the cases read from Excel 16.0.20729 on 27 December 2026 (dc-p1ef1.20).
    fn greys(self, action: MenuAction) -> Option<&'static str> {
        use FillHandleChoice::{Days, GrowthTrend, LinearTrend, Months, Series, Weekdays, Years};
        let (open, why) = match action {
            MenuAction::Fill(Days | Weekdays | Months | Years) => (self.date, "Start from a cell that holds a date."),
            _ if !self.held => return None,
            MenuAction::Fill(LinearTrend | GrowthTrend) => (self.numbers > 1, "Start from two or more numbers."),
            MenuAction::Fill(Series) => (self.other || self.counted, "Start from a number, a date, or a text that can be continued."),
            MenuAction::SeriesDialog => (self.other, "Start from a number or a date."),
            MenuAction::FlashFill => (!self.wide, "Start from cells of one column."),
            MenuAction::Fill(_) => return None,
        };
        (!open).then_some(why)
    }
}

const MENU_COMPONENT: &str = "fill-handle-menu";
#[derive(Clone, Copy)]
enum MenuAction {
    Fill(FillHandleChoice),
    FlashFill,
    SeriesDialog,
}

const MENU_ITEMS: [(MenuAction, &str, &str); 12] = [
    (MenuAction::Fill(FillHandleChoice::Copy), "grid.fill-handle-copy", "Copy Cells"),
    (MenuAction::Fill(FillHandleChoice::Series), "grid.fill-handle-series", "Fill Series"),
    (MenuAction::Fill(FillHandleChoice::FormatsOnly), "grid.fill-handle-formats", "Fill Formatting Only"),
    (MenuAction::Fill(FillHandleChoice::WithoutFormatting), "grid.fill-handle-without-formats", "Fill Without Formatting"),
    (MenuAction::Fill(FillHandleChoice::Days), "grid.fill-handle-days", "Fill Days"),
    (MenuAction::Fill(FillHandleChoice::Weekdays), "grid.fill-handle-weekdays", "Fill Weekdays"),
    (MenuAction::Fill(FillHandleChoice::Months), "grid.fill-handle-months", "Fill Months"),
    (MenuAction::Fill(FillHandleChoice::Years), "grid.fill-handle-years", "Fill Years"),
    (MenuAction::Fill(FillHandleChoice::LinearTrend), "grid.fill-handle-linear-trend", "Linear Trend"),
    (MenuAction::Fill(FillHandleChoice::GrowthTrend), "grid.fill-handle-growth-trend", "Growth Trend"),
    (MenuAction::FlashFill, "grid.fill-handle-flash-fill", "Flash Fill"),
    (MenuAction::SeriesDialog, "grid.fill-handle-series-dialog", "Series…"),
];

fn source(session: Session) -> Option<Area> {
    match super::selected_areas(session).as_slice() {
        [area] => Some(*area),
        _ => None,
    }
}

pub(super) fn corner(session: Session) -> Option<Key> {
    if session.mode() != InputMode::Ready
        || !matches!(session.seam(), Seam::Idle)
        || session.summary().is_some_and(|book| book.capabilities.read_only)
    {
        return None;
    }
    source(session).map(|area| area.1)
}

pub(super) fn preview(session: Session) -> Option<FillTarget> {
    session.mounted::<FillDrag>().0.get().and_then(|drag| drag.target)
        .or_else(|| session.mounted::<FillMenu>().0.get().map(|menu| FillTarget::Extend(menu.to)))
}

fn handle_element(event: &PointerEvent) -> Option<Element> {
    event.current_target()?.dyn_into().ok()
}

/// The pointer is still on the square. Half of that lies over the next cells, and a click there is no drag to them.
fn on_square(event: &PointerEvent) -> bool {
    let Ok(Some(square)) = document().query_selector("[data-dnacalc=fill-handle]") else { return false };
    let bounds = square.get_bounding_client_rect();
    let (x, y) = (f64::from(event.client_x()), f64::from(event.client_y()));
    (bounds.left()..bounds.right()).contains(&x) && (bounds.top()..bounds.bottom()).contains(&y)
}

fn destination(session: Session, event: &PointerEvent, Area(first, last): Area) -> Option<FillTarget> {
    if on_square(event) {
        return None;
    }
    let Key(_, _, row, column) = super::pointer_cell(session, event, Sheet(first.0, first.1))?;
    let distance = |index: u32, first: u32, last: u32| first.saturating_sub(index).max(index.saturating_sub(last));
    let rows = distance(row, first.2, last.2);
    let columns = distance(column, first.3, last.3);
    if rows == 0 && columns == 0 {
        let up = last.2 - row;
        let left = last.3 - column;
        let first_cleared = if up > 0 && up >= left {
            Key(first.0, first.1, row + 1, first.3)
        } else if left > 0 {
            Key(first.0, first.1, first.2, column + 1)
        } else {
            return None;
        };
        return Some(FillTarget::Clear(Area(first_cleared, last)));
    }
    let mut result = Area(first, last);
    if rows >= columns && row < first.2 {
        result.0.2 = row;
        result.1.2 = first.2 - 1;
    } else if rows >= columns {
        result.0.2 = last.2 + 1;
        result.1.2 = row;
    } else if column < first.3 {
        result.0.3 = column;
        result.1.3 = first.3 - 1;
    } else {
        result.0.3 = last.3 + 1;
        result.1.3 = column;
    }
    Some(FillTarget::Extend(result))
}

fn begin(session: Session, event: PointerEvent) {
    let button = event.button();
    if !super::preferences::cell_dragging(session).enabled()
        || !matches!(button, 0 | 2) || button == 2 && event.shift_key()
        || event.pointer_type() != "mouse" || corner(session).is_none()
    {
        return;
    }
    let (Some(from), Some(stamp), Some(handle)) = (source(session), session.stamp(), handle_element(&event)) else {
        return;
    };
    let pointer = event.pointer_id();
    if handle.set_pointer_capture(pointer).is_err() {
        return;
    }
    event.prevent_default();
    event.stop_propagation();
    session.mounted::<FillMenu>().0.set(None);
    session.mounted::<FillDrag>().0.set(Some(Drag { pointer, button, stamp, from, target: None }));
}

/// Whether the handle is dragged with this pointer, its button still down.
pub(super) fn held(session: Session, event: &PointerEvent) -> bool {
    session.mounted::<FillDrag>().0.get_untracked().is_some_and(|drag| {
        drag.pointer == event.pointer_id() && event.buttons() & if drag.button == 2 { 2 } else { 1 } != 0
    })
}

/// The pointer moved, wherever on the page: the handle leaves it with its row when the sheet scrolls far.
pub(super) fn update(session: Session, event: &PointerEvent) {
    let state = session.mounted::<FillDrag>().0;
    let Some(mut drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    let next = destination(session, event, drag.from);
    if next != drag.target {
        drag.target = next;
        state.set(Some(drag));
    }
}

pub(super) fn finish(session: Session, event: &PointerEvent) {
    let state = session.mounted::<FillDrag>().0;
    let Some(drag) = state.get_untracked().filter(|drag| drag.pointer == event.pointer_id()) else {
        return;
    };
    state.set(None);
    if session.stamp() != Some(drag.stamp) || source(session) != Some(drag.from) {
        return;
    }
    let Some(target) = destination(session, event, drag.from) else {
        return;
    };
    if drag.button == 2 {
        if let FillTarget::Extend(to) = target {
            session.mounted::<FillMenu>().0.set(Some(Menu {
                stamp: drag.stamp, from: drag.from, to, x: event.client_x(), y: event.client_y(),
            }));
            read_starts(session, drag);
        }
        return;
    }
    let args = match target {
        FillTarget::Extend(to) if event.shift_key() => serde_json::json!({ "insert_at": to }),
        FillTarget::Extend(to) if dna_kit::mac::control_held(&event) => serde_json::json!((to, true)),
        FillTarget::Extend(to) => serde_json::json!(to),
        FillTarget::Clear(to) if event.shift_key() => serde_json::json!({ "delete_tail": to }),
        FillTarget::Clear(to) => serde_json::json!({ "clear_tail": to }),
    };
    let _ = session.run(&Invocation {
        command: CommandId::new("grid.fill-handle"),
        args,
    });
}

/// Learn what the start cells of the open menu hold.
fn read_starts(session: Session, drag: Drag) {
    let found = session.mounted::<StartsWith>().0;
    found.set(Starts::default());
    // The first cells tell: a long selection is not read to its end.
    let Area(first, last) = drag.from;
    let end = Key(last.0, last.1, last.2.min(first.2 + 99), last.3.min(first.3 + 99));
    let request = calc_skin::query::Cells { interest: calc_skin::Interest::Area(Area(first, end)) };
    session.ask_in_turn(request, move |result| {
        let menu = session.mounted::<FillMenu>().0.try_get_untracked().flatten();
        if !menu.is_some_and(|menu| menu.stamp == drag.stamp && menu.from == drag.from) {
            return;
        }
        let cells = match result {
            Ok(answer) => answer.body.cells,
            Err(why) => return session.refuse(why),
        };
        let own = dna_kit::fill_lists::own(session);
        let in_list = |text: &str| {
            let text = text.to_lowercase();
            dna_kit::fill_lists::BUILT_IN.iter().any(|list| list.iter().any(|word| word.to_lowercase() == text))
                || own.iter().flatten().any(|word| word.to_lowercase() == text)
        };
        let mut starts = Starts { wide: last.3 > first.3, ..Starts::default() };
        for cell in &cells {
            let formula = cell.showable_formula || cell.input.starts_with('=');
            starts.take_in(&cell.shown.value, formula, cell.entered_date, in_list);
        }
        found.set(starts);
    });
}

/// Extend through the blank part of the current data region. Read the
/// destination before submitting the normal fill, so a displayed empty
/// formula or a spill child is never mistaken for a gap.
fn double_click(session: Session, event: MouseEvent) {
    event.stop_propagation();
    if event.button() != 0 || !super::preferences::cell_dragging(session).enabled() {
        return;
    }
    let (Some(stamp), Some(from), Some(active)) = (session.stamp(), source(session), corner(session)) else {
        return;
    };
    let view = session.view();
    let current = move || session.stamp() == Some(stamp) && session.view() == view
        && source(session) == Some(from) && corner(session) == Some(active);
    let request = calc_skin::query::SpecialCellsOf {
        areas: vec![from], active, kind: calc_skin::SpecialCells::CurrentRegion,
    };
    // The cells under a long list are read in one go: there are few beside the list to fill.
    session.ask_once_with_budget(request, dna_kit::LIST_BUDGET, move |result| {
        if !current() { return; }
        let region = match result {
            Ok(answer) if answer.stamp == stamp => answer.body,
            Ok(_) => return,
            Err(why) => return session.refuse(why),
        };
        let [Area(left, right)] = region.areas.as_slice() else { return };
        let Area(first, last) = from;
        if right.2 <= last.2 || (left.3 >= first.3 && right.3 <= last.3) {
            return;
        }
        let start = Key(first.0, first.1, last.2 + 1, first.3);
        let mut end = Key(first.0, first.1, right.2, last.3);
        let request = calc_skin::query::Cells { interest: calc_skin::Interest::Area(Area(start, end)) };
        session.ask_once_with_budget(request, dna_kit::LIST_BUDGET, move |result| {
            if !current() { return; }
            let window = match result {
                Ok(answer) if answer.stamp == stamp => answer.body,
                Ok(_) => return,
                Err(why) => return session.refuse(why),
            };
            for cell in window.cells {
                if !cell.input.is_empty() || cell.spill.is_some() || !matches!(cell.shown.value, calc_skin::RawValue::Blank) {
                    end.2 = end.2.min(cell.at.2 - 1);
                }
            }
            if end.2 >= start.2 {
                let _ = session.run(&Invocation {
                    command: CommandId::new("grid.fill-handle"),
                    args: serde_json::json!(Area(start, end)),
                });
            }
        });
    });
}

fn cancel(session: Session, event: PointerEvent) {
    if event.type_() == "lostpointercapture" && held(session, &event) {
        return;
    }
    let state = session.mounted::<FillDrag>().0;
    if state.get_untracked().is_some_and(|drag| drag.pointer == event.pointer_id()) {
        state.set(None);
    }
}

fn close_menu(session: Session) -> Option<Menu> {
    let menu = session.mounted::<FillMenu>().0.try_update(Option::take).flatten()?;
    focus_grid(session);
    Some(menu)
}

pub(super) fn cancel_active(session: Session) -> bool {
    close_menu(session).is_some()
        || session.mounted::<FillDrag>().0.try_update(Option::take).flatten().is_some()
}

pub(super) fn suppress_context_menu(session: Session, event: &MouseEvent) {
    if !event.shift_key() && (session.mounted::<FillMenu>().0.get_untracked().is_some()
        || session.mounted::<FillDrag>().0.get_untracked().is_some_and(|drag| drag.button == 2))
    {
        event.prevent_default();
    }
}

pub(super) fn outside_menu(session: Session, event: &PointerEvent) {
    if session.mounted::<FillMenu>().0.get_untracked().is_none() {
        return;
    }
    let inside = event.target().and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|target| target.closest("[data-dnacalc=fill-handle-menu]").ok().flatten()).is_some();
    if !inside {
        close_menu(session);
    }
}

fn keep_after_clear(Area(first, last): Area, Area(cleared, end): Area) -> Result<Area, String> {
    if end == last && (cleared.0, cleared.1) == (first.0, first.1) {
        let Key(slot, generation, row, column) = cleared;
        if column == first.3 && (first.2 + 1..=last.2).contains(&row) {
            return Ok(Area(first, Key(slot, generation, row - 1, last.3)));
        }
        if row == first.2 && (first.3 + 1..=last.3).contains(&column) {
            return Ok(Area(first, Key(slot, generation, last.2, column - 1)));
        }
    }
    Err("Drag inside the selected range to clear its trailing cells.".into())
}

fn insert_direction(from: Area, to: Area) -> Option<InsertShift> {
    let source = from.area()?;
    let destination = to.area()?;
    if source.sheet() != destination.sheet() {
        return None;
    }
    let (first, last) = (source.first(), source.last());
    let (start, end) = (destination.first(), destination.last());
    if (start.column(), end.column()) == (first.column(), last.column())
        && (end.row() + 1 == first.row() || last.row() + 1 == start.row())
    {
        Some(InsertShift::Down)
    } else if (start.row(), end.row()) == (first.row(), last.row())
        && (end.column() + 1 == first.column() || last.column() + 1 == start.column())
    {
        Some(InsertShift::Right)
    } else {
        None
    }
}

fn expanded_selection(Area(Key(slot, generation, top, left), Key(_, _, bottom, right)): Area, to: Area) -> Area {
    Area(
        Key(slot, generation, top.min(to.0.2), left.min(to.0.3)),
        Key(slot, generation, bottom.max(to.1.2), right.max(to.1.3)),
    )
}

pub(super) fn commit(session: Session, invocation: &Invocation) -> Result<(), String> {
    let from = source(session).ok_or("Select one worksheet range.")?;
    let active = session.active().ok_or("Select a worksheet cell.")?;
    let view = session.view();
    let delete_tail = invocation.args.get("delete_tail");
    let lists = || dna_kit::fill_lists::own(session);
    let (change, selection) = if let Some(value) = invocation.args.get("insert_at") {
        let to: Area = serde_json::from_value(value.clone()).map_err(|_| "Choose cells to insert.")?;
        let shift = insert_direction(from, to).ok_or("Drag to an adjacent worksheet area.")?;
        (ModelChange::InsertCells { selected: to, shift }, expanded_selection(from, to))
    } else if let Some(value) = invocation.args.get("clear_tail").or(delete_tail) {
        let tail: Area = serde_json::from_value(value.clone()).map_err(|_| "Choose a tail to remove.")?;
        let kept = keep_after_clear(from, tail)?;
        let change = if delete_tail.is_some() {
            let shift = if tail.0.2 > from.0.2 { DeleteShift::Up } else { DeleteShift::Left };
            ModelChange::DeleteCells { selected: tail, shift }
        } else {
            ModelChange::ClearContents { areas: vec![tail] }
        };
        (change, kept)
    } else if let Some(value) = invocation.args.get("choice") {
        let (to, choice): (Area, FillHandleChoice) = serde_json::from_value(value.clone())
            .map_err(|_| "Choose an area and fill pattern.")?;
        (
            ModelChange::ExtendFillWithChoice {
                from,
                to,
                choice,
                lists: lists(),
            },
            expanded_selection(from, to),
        )
    } else if let Some(value) = invocation.args.get("flash_fill") {
        let to: Area = serde_json::from_value(value.clone()).map_err(|_| "Choose an area to fill.")?;
        // The start cells are the examples.
        let selected = expanded_selection(from, to);
        (ModelChange::FlashFill { selected }, selected)
    } else {
        let (to, invert_series): (Area, bool) =
            serde_json::from_value::<Area>(invocation.args.clone())
                .map(|to| (to, false))
                .or_else(|_| serde_json::from_value(invocation.args.clone()))
                .map_err(|_| "Choose an area to fill.")?;
        (
            ModelChange::ExtendFill {
                from,
                to,
                invert_series,
                lists: lists(),
            },
            expanded_selection(from, to),
        )
    };
    let batch = super::range_batch(session, "Fill Handle", "Select one worksheet range.", |_| change)?;
    let workbook = batch.workbook;
    session.submit_then_with_stamp(batch, move |stamp| {
        if Some(stamp.workbook) == workbook && session.view() == view
            && source(session) == Some(from) && session.active() == Some(active)
        {
            let at = if super::contains_cell(&[selection], active) { active } else { selection.0 };
            super::select_areas(session, at, vec![selection]);
        }
    });
    Ok(())
}

fn choose(session: Session, action: MenuAction) -> Result<(), String> {
    if let Some(why) = session.mounted::<StartsWith>().0.get_untracked().greys(action) {
        return Err(why.into());
    }
    let menu = close_menu(session).ok_or("Right-drag the Fill Handle first.")?;
    if session.stamp() != Some(menu.stamp) || source(session) != Some(menu.from) {
        return Err("The selection changed. Right-drag the Fill Handle again.".into());
    }
    match action {
        MenuAction::Fill(choice) => commit(session, &Invocation {
            command: CommandId::new("grid.fill-handle"),
            args: serde_json::json!({ "choice": (menu.to, choice) }),
        }),
        MenuAction::FlashFill => commit(session, &Invocation {
            command: CommandId::new("grid.fill-handle"),
            args: serde_json::json!({ "flash_fill": menu.to }),
        }),
        MenuAction::SeriesDialog => {
            let direction = insert_direction(menu.from, menu.to).ok_or("Drag to an adjacent worksheet area.")?;
            dna_kit::dialogs::fill_series::open_for_fill_handle(
                session, expanded_selection(menu.from, menu.to), direction == InsertShift::Down,
            )
        }
    }
}

pub(super) fn menu_commands(view: &dna_kit::view::Scope, session: Session) -> Vec<ViewCommand> {
    let mut commands: Vec<_> = MENU_ITEMS.into_iter().map(|(choice, command, label)| {
        ViewCommand::new(view, command, label, &[], move |_| choose(session, choice))
            .when("mode:ready && writable")
    }).collect();
    commands.push(ViewCommand::new(view, "grid.apply-fill-choice", "Apply Fill Choice", &["Enter", "Space"], move |_| {
        let current = document().active_element().and_then(|node| node.get_attribute("data-command"));
        if let Some((choice, _, _)) = MENU_ITEMS.iter()
            .find(|(_, command, _)| current.as_deref() == Some(*command))
        {
            choose(session, *choice)
        } else {
            Ok(())
        }
    }).when("mode:ready && writable").in_component(MENU_COMPONENT));
    commands.extend([
        ("grid.focus-fill-choice", "Next Fill Choice", "ArrowDown", true),
        ("grid.previous-fill-choice", "Previous Fill Choice", "ArrowUp", false),
    ].map(|(id, label, key, next)| {
        ViewCommand::new(view, id, label, &[key], move |_| {
            if session.mounted::<FillMenu>().0.get_untracked().is_some() {
                dna_kit::worksheet_menu::focus_beside(&format!("[data-dnacalc='{MENU_COMPONENT}']"), next);
            }
            Ok(())
        }).when("mode:ready").in_component(MENU_COMPONENT)
    }));
    commands
}

pub(super) fn menu(session: Session) -> impl IntoView {
    let menu = session.mounted::<FillMenu>().0;
    Effect::new(move |_| {
        if menu.get().is_some() {
            request_animation_frame(move || {
                if menu.try_get_untracked().flatten().is_some() { focus_item(MENU_ITEMS[0].1); }
            });
        }
    });
    let starts = session.mounted::<StartsWith>().0;
    move || menu.get().map(|menu| panel_with_submenus(
        MENU_COMPONENT, "Fill Handle", (menu.x, menu.y),
        move || MENU_ITEMS.map(|(action, command, label)| -> Choice {
            ((command, label), starts.get().greys(action))
        }),
        move |command| {
            let _ = session.command(command);
        },
        |_| None,
        |_| {},
    ))
}

/// The square at the selection's corner, drawn by [`super::selection_layer`]: what a person sees is what takes the pointer.
pub(super) fn handle(session: Session, corner: Key, (left, top, width, height): (String, String, String, String)) -> impl IntoView {
    view! {
        <button type="button" tabindex="-1" aria-hidden="true" class="dna-selection-handle"
            style:left=left style:top=top style:width=width style:height=height
            data-dnacalc="fill-handle" data-corner=format!("{}{}", super::address::column_letters(corner.3), corner.2)
            title="Drag outward to fill cells or inward to clear them"
            // The worksheet keeps the keys.
            on:mousedown=|event| event.prevent_default()
            on:pointerdown=move |event| begin(session, event)
            on:pointercancel=move |event| cancel(session, event)
            on:lostpointercapture=move |event| cancel(session, event)
            on:click=|event| event.stop_propagation()
            on:dblclick=move |event| double_click(session, event)
            on:contextmenu=|event: MouseEvent| {
                if !event.shift_key() { event.prevent_default(); }
            }>
        </button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The eight kinds of right-drag of Excel 16.0.20729 that dc-p1ef1.20 names, with the entries that were grey, and empty cells as before.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1_20__the_fill_menu_greys_what_excel_greys() {
        let number = || (RawValue::Number { bits: 5f64.to_bits() }, false, false);
        let date = || (RawValue::Number { bits: 46052f64.to_bits() }, false, true);
        let today = || (RawValue::Number { bits: 46052f64.to_bits() }, true, false);
        let text = |text: &str| (RawValue::Text(text.encode_utf16().collect()), false, false);
        let days = ["Fill Days", "Fill Weekdays", "Fill Months", "Fill Years"];
        let trends = ["Linear Trend", "Growth Trend"];
        let cases = [
            (vec![number()], false, [&days[..], &trends].concat()),
            (vec![text("Item 1")], false, [&days[..], &trends, &["Series…"]].concat()),
            (vec![number(), number()], false, days.to_vec()),
            (vec![text("Apple")], false, [&["Fill Series"], &days[..], &trends, &["Series…"]].concat()),
            (vec![today()], false, [&["Fill Series"], &days[..], &trends, &["Series…"]].concat()),
            (vec![date()], false, trends.to_vec()),
            (vec![date(), date()], false, trends.to_vec()),
            (vec![(RawValue::Blank, false, false)], false, days.to_vec()),
            (vec![date(), text("Apple")], true, [&trends[..], &["Flash Fill"]].concat()),
        ];
        for (cells, wide, grey) in cases {
            let mut starts = Starts { wide, ..Starts::default() };
            for (value, formula, date) in &cells {
                starts.take_in(value, *formula, *date, |text| text == "Mon");
            }
            let ours: Vec<_> = MENU_ITEMS.iter().filter(|(action, ..)| starts.greys(*action).is_some()).map(|(.., label)| *label).collect();
            assert_eq!(ours, grey, "{cells:?}");
        }
    }
}
