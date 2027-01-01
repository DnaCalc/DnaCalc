//! Worksheet entry choices for the active cell.

use calc_skin::{
    Batch, Change, Coverage, ModelChange, PivotSort, RawValue, Refusal, Stamp,
    grid::{Area, Key},
    query,
};
use super::filter_menu::Entry;
use dna_forms::{Control, Event, Form, FormView, Handle, Kind, Place, Value};
use dna_kit::dialogs::pivot_sort;
use dna_kit::pane_form::KeyInput;
use dna_kit::{InputMode, Invocation, Seam, Session, ViewCommand, commands::CommandId};
use leptos::{
    ev::PointerEvent,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, HtmlElement},
};

pub(super) const COMPONENT: &str = "column-entry-list";
const APPLY: &str = "grid.apply-column-entry";
pub(super) const FILTER_COMPONENT: &str = "column-filter-list";
pub(super) const APPLY_FILTER: &str = "grid.apply-column-filter";
pub(super) const PICKER_ID: &str = "dna-column-entry-list";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Request {
    sequence: u64,
    stamp: Stamp,
    /// The cell whose list it is.
    pub(super) at: Key,
    /// The active cell when it was asked for: a table's header can be scrolled away while a cell below it is active.
    from: Key,
}

impl Request {
    pub(super) fn current(self, session: Session) -> bool {
        session.stamp() == Some(self.stamp)
            && session.active() == Some(self.from)
            && session.mode() == InputMode::Ready
            && matches!(session.seam(), Seam::Idle)
    }
}

#[derive(Clone)]
enum Choices {
    Cell(query::ColumnEntryChoices),
    /// The items of a PivotTable's field, from its filter arrow. The ticks are in the list of filter_list.rs.
    Pivot(query::PivotFilterChoices),
}

#[derive(Clone)]
struct List {
    request: Request,
    choices: Choices,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default)]
struct Picker {
    sequence: RwSignal<u64>,
    pending: RwSignal<Option<Request>>,
    list: RwSignal<Option<List>>,
    selected: RwSignal<usize>,
    /// The cell whose arrow was clicked, until it is the active cell.
    arrow: RwSignal<Option<Key>>,
}

impl Picker {
    fn discard(self) {
        self.pending.set(None);
        self.list.set(None);
        self.arrow.set(None);
    }
}

pub(super) fn cancel(session: Session) -> bool {
    let picker = session.mounted::<Picker>();
    let pending = picker.pending.try_update(Option::take).flatten().is_some();
    let open = picker.list.try_update(Option::take).flatten().is_some();
    if open {
        super::worksheet_menu::focus_grid(session);
    }
    pending || open
}

pub(super) fn outside(session: Session, event: &PointerEvent) {
    let picker = session.mounted::<Picker>();
    let inside = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .and_then(|element| {
            element
                .closest("[data-dnacalc=column-entry-list], [data-dnacalc=entry-arrow], [data-dnacalc=table-heading-filter]")
                .ok()
                .flatten()
        })
        .is_some();
    if !inside {
        picker.discard();
    }
}

/// Whether the pointer is on the filter arrow drawn over the end of `cell` (workbook.css).
pub(super) fn on_arrow(cell: &Element, event: &leptos::ev::MouseEvent) -> bool {
    if event.shift_key() || event.ctrl_key() || event.meta_key()
        || !matches!(cell.get_attribute("data-filter-header").as_deref(), Some("true" | "pivot"))
    {
        return false;
    }
    let Some(style) = window().get_computed_style_with_pseudo_elt(cell, "::after").ok().flatten() else { return false };
    let size = |name| {
        style.get_property_value(name).ok()
            .and_then(|size| size.trim_end_matches("px").parse::<f64>().ok())
            .unwrap_or(16.0)
    };
    let bounds = cell.get_bounding_client_rect();
    let backwards = style.get_property_value("direction").is_ok_and(|direction| direction == "rtl");
    let from_end = if backwards {
        f64::from(event.client_x()) - bounds.left()
    } else {
        bounds.right() - f64::from(event.client_x())
    };
    from_end <= size("inline-size") + 2.0 && bounds.bottom() - f64::from(event.client_y()) <= size("block-size") + 2.0
}

/// The arrow beside the active cell where it offers a list: for a cell whose validation has one, and in a table's total
/// row. A click on it opens the list, or closes it again.
pub(super) fn entry_arrow(session: Session) -> impl IntoView {
    view! {
        <button type="button" tabindex="-1" aria-hidden="true" class="dna-entry-arrow" data-dnacalc="entry-arrow"
            on:pointerdown=|event| { event.prevent_default(); event.stop_propagation(); }
            on:mousedown=|event| event.stop_propagation()
            on:dblclick=|event| event.stop_propagation()
            on:click=move |event| {
                event.stop_propagation();
                if !cancel(session) { let _ = session.command(OPEN); }
            }></button>
    }
}

/// Open the list of the arrow in `at` once it is the active cell.
pub(super) fn open_at(session: Session, at: Key) {
    session.mounted::<Picker>().arrow.set(Some(at));
}

fn open(session: Session) -> Result<(), String> {
    let at = session.active().ok_or("Select a worksheet cell first.")?;
    let stamp = session.stamp().ok_or("The worksheet is unavailable.")?;
    let grid = session
        .mounted::<super::autofit::GridElement>()
        .0
        .get_untracked()
        .ok_or("Open the worksheet first.")?;
    let cell = grid
        .query_selector("td.dna-active")
        .ok()
        .flatten()
        .ok_or("The selected cell is outside the viewport.")?;
    let bounds = cell.get_bounding_client_rect();
    let (x, y) = (bounds.left().round() as i32, bounds.bottom().round() as i32);
    let pivot = cell.get_attribute("data-filter-header").as_deref() == Some("pivot");
    open_for(session, stamp, (at, at), (x, y), pivot)
}

/// Open the filter list of the header `at` under `heading`, the column heading that shows its name; or close it.
pub(super) fn open_under_heading(session: Session, at: Key, heading: &Element) {
    if cancel(session) {
        return;
    }
    let (Some(from), Some(stamp)) = (session.active(), session.stamp()) else { return };
    let bounds = heading.get_bounding_client_rect();
    if let Err(reason) = open_for(session, stamp, (at, from), (bounds.left().round() as i32, bounds.bottom().round() as i32), false) {
        session.refuse(Refusal::Invalid { reason });
    }
}

/// Ask for the list of the cell `at`, while `from` is the active cell, and show it at `x` and `y`.
fn open_for(session: Session, stamp: Stamp, (at, from): (Key, Key), (x, y): (i32, i32), pivot: bool) -> Result<(), String> {
    let picker = session.mounted::<Picker>();
    picker.discard();
    let sequence = picker
        .sequence
        .try_update(|sequence| {
            *sequence = sequence.wrapping_add(1);
            *sequence
        })
        .ok_or("The worksheet is unavailable.")?;
    let request = Request {
        sequence,
        stamp,
        at,
        from,
    };
    picker.pending.set(Some(request));
    if pivot {
        ask_pivot(session, request, None, x, y);
        return Ok(());
    }
    session.ask_in_turn_with_budget(
        query::ColumnEntries {
            at,
            use_validation: true,
        },
        dna_kit::LIST_BUDGET,
        move |result| {
            if picker.pending.try_get_untracked().flatten() != Some(request) {
                return;
            }
            picker.pending.set(None);
            if !request.current(session) {
                return;
            }
            match result {
                Ok(answer)
                    if answer.coverage == Coverage::Complete
                        && (answer.body.filter.is_some() || answer.body.totals.is_some() || !answer.body.entries.is_empty()) =>
                {
                    picker.selected.set(answer.body.totals.as_ref().and_then(|totals| totals.chosen).unwrap_or(0) as usize);
                    if let Some(choices) = &answer.body.filter {
                        super::filter_menu::begin(session, choices.clone());
                    }
                    picker.list.set(Some(List {
                        request,
                        choices: Choices::Cell(answer.body),
                        x,
                        y,
                    }));
                    list_takes_keys(session);
                }
                Ok(_) => {}
                // The arrow of a protected sheet without "Use AutoFilter" does nothing in Excel, without a message
                // (docs/research/protection-2026-12-22/filter-arrow.tsv).
                Err(Refusal::Protected(_)) => {}
                Err(reason) => session.refuse(reason),
            }
        },
    );
    Ok(())
}

/// Keys that come before the list has the keyboard are the list's.
fn list_takes_keys(session: Session) {
    let list = session.mounted::<Picker>().list;
    // The submenus of a filter's menu stand beside it, with the same name.
    session.menu_opens("[data-dnacalc=column-entry-list]", move || list.try_with_untracked(Option::is_some) == Some(true));
}

/// Show the items of `field`, or of the arrow's first field.
fn ask_pivot(session: Session, request: Request, field: Option<u32>, x: i32, y: i32) {
    let picker = session.mounted::<Picker>();
    session.ask_in_turn_with_budget(query::PivotItemsAt { at: request.at, field }, dna_kit::LIST_BUDGET, move |result| {
        if picker.pending.try_get_untracked().flatten() != Some(request) {
            return;
        }
        picker.pending.set(None);
        if !request.current(session) {
            return;
        }
        match result {
            Ok(answer) => {
                let values = answer.body.items.iter().map(|(_, text, shown)| (text.clone(), *shown)).collect();
                super::filter_menu::begin(session, query::ColumnFilterChoices { values, ..Default::default() });
                picker.list.set(Some(List { request, choices: Choices::Pivot(answer.body), x, y }));
                list_takes_keys(session);
            }
            // The arrow of a protected sheet without "Use PivotTable" does nothing in Excel either, without a message
            // (docs/research/protection-2026-12-22/commands3.tsv).
            Err(Refusal::Protected(_)) => {}
            Err(reason) => session.refuse(reason),
        }
    });
}

fn apply_pivot(session: Session, choices: query::PivotFilterChoices) -> Result<(), String> {
    let picker = session.mounted::<Picker>();
    let (chosen, _) = session.mounted::<super::filter_menu::Menu>().draft.with_untracked(super::filter_list::Draft::result);
    let shown: Vec<u32> = choices.items.iter().zip(chosen).filter_map(|(item, chosen)| chosen.then_some(item.0)).collect();
    // OK is grey while nothing is ticked.
    if shown.is_empty() {
        return Ok(());
    }
    let Some(list) = picker.list.try_update(Option::take).flatten() else {
        return Ok(());
    };
    super::worksheet_menu::focus_grid(session);
    if !list.request.current(session) {
        return Err("The worksheet changed. Open the filter list again.".into());
    }
    let change = ModelChange::FilterPivot { at: list.request.at, field: choices.field, shown };
    submit(session, list.request, "Filter PivotTable", change);
    Ok(())
}

/// Closes the list of a PivotTable's arrow and makes one change to the field it showed.
pub(super) fn change_pivot(session: Session, request: Request, label: &str, change: ModelChange) {
    close(session);
    if request.current(session) {
        submit(session, request, label, change);
    } else {
        session.refuse(Refusal::Invalid { reason: "The worksheet changed. Open the filter list again.".into() });
    }
}

fn apply(session: Session, invocation: &Invocation) -> Result<(), String> {
    let picker = session.mounted::<Picker>();
    let Some(list) = picker.list.try_update(Option::take).flatten() else {
        return Ok(());
    };
    super::worksheet_menu::focus_grid(session);
    if !list.request.current(session) {
        return Err("The worksheet changed. Open the drop-down list again.".into());
    }
    let selected = invocation
        .args
        .as_u64()
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or_else(|| picker.selected.get_untracked());
    let Choices::Cell(choices) = list.choices else {
        return Ok(());
    };
    let at = list.request.at;
    if let Some(totals) = choices.totals {
        // The last entry, after the functions, is More Functions.
        let Some((_, formula)) = totals.functions.into_iter().nth(selected) else {
            let _ = dna_kit::dialogs::insert_function::open_at(session, dna_kit::functions::RECENT);
            return Ok(());
        };
        let change = if formula.is_empty() {
            ModelChange::ClearContents { areas: vec![Area(at, at)] }
        } else {
            ModelChange::Enter { at, text: formula, over: false }
        };
        submit(session, list.request, "Total Row Function", change);
        return Ok(());
    }
    let Some(value) = choices.entries.into_iter().nth(selected) else {
        return Ok(());
    };
    let change = match value {
        RawValue::Text(text) if choices.typed => {
            ModelChange::Enter { at, text: String::from_utf16_lossy(&text), over: false }
        }
        // A blank cell of the list's source empties the cell.
        RawValue::Blank => ModelChange::ClearContents { areas: vec![Area(at, at)] },
        value => ModelChange::EnterLiteral { at, areas: vec![Area(at, at)], value },
    };
    submit(session, list.request, "Pick Cell Entry", change);
    Ok(())
}

fn apply_filter(session: Session) -> Result<(), String> {
    let picker = session.mounted::<Picker>();
    let Some(List { request, choices, .. }) = picker.list.get_untracked() else { return Ok(()) };
    match choices {
        Choices::Pivot(choices) => return apply_pivot(session, choices),
        Choices::Cell(_) => super::filter_menu::apply(session, request),
    }
    Ok(())
}

/// Closes the open list and gives the keys back to the worksheet.
pub(super) fn close(session: Session) {
    session.mounted::<Picker>().discard();
    super::worksheet_menu::focus_grid(session);
}

pub(super) fn submit(session: Session, request: Request, label: &str, change: ModelChange) {
    let stamp = request.stamp;
    session.submit(Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some(label.into()),
        changes: vec![Change::Model(change)],
    });
}

fn option_id(index: usize) -> String {
    format!("{PICKER_ID}-{index}")
}

fn select(session: Session, offset: isize) {
    let picker = session.mounted::<Picker>();
    let len = picker
        .list
        .with_untracked(|list| list.as_ref().map_or(0, |list| match &list.choices {
            Choices::Cell(choices) => choices.totals.as_ref().map_or(choices.entries.len(), |totals| totals.functions.len() + 1),
            Choices::Pivot(_) => 0,
        }));
    if len == 0 {
        return;
    }
    let next = picker
        .selected
        .get_untracked()
        .saturating_add_signed(offset)
        .min(len - 1);
    picker.selected.set(next);
    if let Some(option) = document().get_element_by_id(&option_id(next)) {
        option.scroll_into_view_with_bool(offset < 0);
    }
}

/// Excel's Pick From Drop-down List (Alt+Down and the cell menu).
pub(super) const OPEN: &str = "grid.open-column-entry-list";

pub(super) fn commands(view: &dna_kit::view::Scope, session: Session) -> Vec<ViewCommand> {
    let mut commands = vec![
        ViewCommand::new(
            view,
            OPEN,
            "Pick From Drop-down List",
            &["Alt+ArrowDown"],
            move |_| open(session),
        )
        .when("mode:ready && writable"),
        ViewCommand::new(
            view,
            APPLY,
            "Pick Cell Entry",
            &["Enter", "Space"],
            move |invocation| apply(session, invocation),
        )
            .args(dna_kit::commands::Args::Any)
        .when("mode:ready && writable")
        .in_component(COMPONENT),
        ViewCommand::new(
            view,
            APPLY_FILTER,
            "Apply Column Filter",
            &["Enter"],
            move |_| apply_filter(session),
        )
        .when("mode:ready && writable")
        .in_component(FILTER_COMPONENT),
    ];
    commands.extend(
        [
            ("grid.next-column-entry", "Next Cell Entry", "ArrowDown", 1),
            (
                "grid.previous-column-entry",
                "Previous Cell Entry",
                "ArrowUp",
                -1,
            ),
            (
                "grid.first-column-entry",
                "First Cell Entry",
                "Home",
                isize::MIN,
            ),
            (
                "grid.last-column-entry",
                "Last Cell Entry",
                "End",
                isize::MAX,
            ),
        ]
        .map(|(id, label, key, offset)| {
            ViewCommand::new(view, id, label, &[key], move |_| {
                select(session, offset);
                Ok(())
            })
            .when("mode:ready")
            .in_component(COMPONENT)
        }),
    );
    commands
}

pub(super) fn view(session: Session) -> impl IntoView {
    let picker = session.mounted::<Picker>();
    Effect::new(move |_| {
        let pending = picker.pending.get();
        let open = picker
            .list
            .with(|list| list.as_ref().map(|list| list.request));
        if pending
            .or(open)
            .is_some_and(|request| !request.current(session))
        {
            picker.discard();
        }
    });
    Effect::new(move |_| {
        let Some(at) = picker.arrow.get() else { return };
        if session.active() == Some(at) && session.mode() == InputMode::Ready && matches!(session.seam(), Seam::Idle) {
            // The cell carries the active cell's mark, which `open` looks for, once it is drawn again.
            request_animation_frame(move || {
                if picker.arrow.try_update(Option::take).flatten() == Some(at) {
                    let _ = session.command(OPEN);
                }
            });
        }
    });
    Effect::new(move |_| {
        if picker.list.with(Option::is_some) {
            request_animation_frame(move || {
                if let Some(list) = document()
                    .get_element_by_id(PICKER_ID)
                    .and_then(|element| element.dyn_into::<HtmlElement>().ok())
                {
                    let _ = list.focus();
                }
            });
        }
    });
    move || {
        picker.list.get().map(|list| {
            let List { request, choices, x, y } = list;
            let choices = match choices {
                Choices::Cell(choices) => choices,
                Choices::Pivot(choices) => return pivot_list(session, picker, request, x, y, choices).into_any(),
            };
            if choices.filter.is_some() {
                return super::filter_menu::view(session, request, x, y).into_any();
            }
            let label = if choices.totals.is_some() {
                "Total Row Functions"
            } else if choices.validation {
                "Data Validation List"
            } else {
                "Pick From Drop-down List"
            };
            let names: Vec<String> = match choices.totals {
                Some(totals) => totals.functions.into_iter().map(|(name, _)| name).chain(["More Functions…".to_owned()]).collect(),
                None => choices.entries.iter().map(|value| if *value == RawValue::Blank { String::new() } else { value.display() }).collect(),
            };
            let options = names
                .into_iter()
                .enumerate()
                .map(|(index, label)| {
                    // An empty item, as a blank cell of a list's source gives, is as high as the others.
                    let empty = label.is_empty();
                    let label = if empty { "\u{a0}".to_owned() } else { label };
                    view! {
                        <button type="button" role="option" tabindex="-1" id=option_id(index)
                            aria-label=empty.then_some("Blank")
                            aria-selected=move || (picker.selected.get() == index).to_string()
                            on:click=move |_| { let _ = session.run(&Invocation {
                                command: CommandId::new(APPLY), args: serde_json::json!(index),
                            }); }>{label}</button>
                    }
                })
                .collect_view();
            view! {
                <div id=PICKER_ID class="dna-worksheet-menu dna-column-entry-list"
                    role="listbox" aria-label=label tabindex="0"
                    aria-activedescendant=move || option_id(picker.selected.get())
                    data-dnacalc=COMPONENT data-dna-key-component=COMPONENT
                    style:left=format!("clamp(0px, {x}px, max(0px, calc(100vw - 12rem)))")
                    style:top=format!("clamp(0px, {y}px, max(0px, calc(100vh - 16rem)))")>
                    {options}
                </div>
            }
            .into_any()
        })
    }
}

/// The choice of field above a PivotTable's filter, as a form as wide as the list of values.
fn field_choice(session: Session, picker: Picker, request: Request, x: i32, y: i32, choices: &query::PivotFilterChoices) -> impl IntoView + use<> {
    const SIDE: f64 = 6.;
    const CAPTION: &str = "Select field:";
    let width = super::filter_list::WIDTH;
    let left = SIDE + dna_forms::text_size(CAPTION, false, None).0 + 4.;
    let label = Control {
        caption: CAPTION.into(),
        marks: vec![("aria-hidden".into(), "true".into())],
        ..Control::new("label", Kind::Label { wrap: false }, Place { x: SIDE, y: 7., w: left - SIDE, h: 12. })
    };
    let positions: Vec<_> = choices.fields.iter().map(|(position, _)| *position).collect();
    let now = positions.iter().position(|position| *position == choices.field);
    let field = Control {
        items: choices.fields.iter().map(|(_, name)| vec![name.clone()]).collect(),
        names: positions.iter().map(ToString::to_string).collect(),
        value: Value::Rows(now.into_iter().collect()),
        marks: vec![("data-filter-entry".into(), "field".into()), ("aria-label".into(), "Select field".into())],
        ..Control::new("field", Kind::Drop, Place { x: left, y: 4., w: width - left - SIDE, h: 18. })
    };
    let form = Form { title: "Field".into(), width, height: 25., controls: vec![label, field] };
    let menu = session.mounted::<super::filter_menu::Menu>();
    let form = Signal::derive(move || {
        let (mut form, more) = (form.clone(), menu.width() - width);
        form.width += more;
        form.controls[1].place.w += more;
        form
    });
    let ready = dna_kit::pane_form::ready();
    let on_event = Callback::new(move |event: Event| {
        if let Event::Changed { value: Value::Rows(rows), .. } = event
            && let Some(field) = rows.first().and_then(|row| positions.get(*row))
        {
            picker.pending.set(Some(request));
            ask_pivot(session, request, Some(*field), x, y);
        }
    });
    let leave = super::filter_menu::leave_list();
    let on_key = Callback::new(move |(key, _): (KeyInput, Option<String>)| {
        match key.key.as_str() {
            "Escape" => close(session),
            "Tab" => leave.run(!key.shift),
            _ => return false,
        }
        true
    });
    view! {
        <div>
            <Show when=move || ready.get()>
                <FormView form=form handle=Handle::default() on_event=on_event on_key=on_key beside=true/>
            </Show>
        </div>
    }
}

/// A PivotTable field's items to tick, under a choice of field where the arrow filters several.
fn pivot_list(
    session: Session,
    picker: Picker,
    request: Request,
    x: i32,
    y: i32,
    initial: query::PivotFilterChoices,
) -> impl IntoView {
    let field = initial.field;
    let shown = initial.clone();
    let name = initial.fields.iter().find(|(position, _)| *position == field).map(|(_, name)| name.clone()).unwrap_or_default();
    let fields = (initial.fields.len() > 1).then(|| field_choice(session, picker, request, x, y, &initial));
    let submenus = super::pivot_rules::submenus(session, request, shown.clone());
    let filtered = !shown.rules.is_empty() || shown.items.iter().any(|(_, _, shown)| !shown);
    let rules = super::pivot_rules::branches(&shown);
    let mut entries = Vec::new();
    // A report filter's items have no order in the table.
    if let Some(now) = shown.sort {
        let [(up, _), (down, _)] = pivot_sort::orders(shown.content);
        let entry = move |label: &'static str, key: char, name: &'static str, descending: bool| {
            let sort = PivotSort::Sorted { descending, by: None };
            Entry::new(("data-filter-entry", name), label, move || {
                change_pivot(session, request, pivot_sort::LABEL, ModelChange::SortPivot { at: request.at, field, sort });
            }).key(key).current(now == sort)
        };
        entries.extend([
            entry(up, 'S', "sort-up", false),
            entry(down, 'O', "sort-down", true),
            Entry::new(("data-filter-entry", "sort-options"), "More Sort Options…", move || {
                close(session);
                if let Ok(target) = dna_kit::dialog::Target::selection(session) {
                    session.local::<pivot_sort::OpenArrow>().0.set(Some(pivot_sort::Arrow { target, choices: shown.clone() }));
                    let _ = session.command(pivot_sort::SORT);
                }
            }).key('M').current(matches!(now, PivotSort::Sorted { by: Some(_), .. })),
            Entry::line(),
        ]);
    }
    entries.push(Entry::new(("data-filter-entry", "clear"), super::filter_menu::clear_label(&name), move || {
        change_pivot(session, request, "Clear Filter", ModelChange::FilterPivotBy { at: request.at, field, rule: None });
    }).key('C').off((!filtered).then(String::new)));
    entries.extend(rules);
    let super::filter_menu::Menu { draft, open, .. } = session.mounted();
    let close_submenu = move |_| open.update(Vec::clear);
    view! {
        <div id=PICKER_ID class="dna-worksheet-menu dna-filter-menu"
            role="dialog" aria-label=format!("Filter {name}") tabindex="0" data-depth="0"
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            on:keydown:capture=move |event| super::filter_menu::in_order(session, &event)
            on:keydown=move |event| super::filter_menu::on_key(session, &event)
            style:left=format!("{}px", x.max(0)) style:top=format!("{}px", y.max(0))
            style:translate=super::filter_menu::inside(x.max(0), y.max(0))>
            {fields}
            {super::filter_menu::draw(session, "Filter", 0, entries)}
            <div on:pointerenter=close_submenu>
                {super::filter_list::view(session, draft, super::filter_menu::leave_list())}
            </div>
        </div>
        {submenus}
    }
}
