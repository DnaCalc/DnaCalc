//! Worksheet entry choices for the active cell.

use calc_skin::{
    Batch, Change, Coverage, ModelChange, RawValue, Refusal, Stamp,
    grid::{Area, Key},
    query,
};
use dna_kit::{InputMode, Invocation, Seam, Session, ViewCommand, commands::CommandId};
use leptos::{
    ev::PointerEvent,
    prelude::*,
    wasm_bindgen::JsCast,
    web_sys::{Element, HtmlElement},
};

const COMPONENT: &str = "column-entry-list";
const APPLY: &str = "grid.apply-column-entry";
const FILTER_COMPONENT: &str = "column-filter-list";
const APPLY_FILTER: &str = "grid.apply-column-filter";
const PICKER_ID: &str = "dna-column-entry-list";

#[derive(Clone, Copy, PartialEq, Eq)]
struct Request {
    sequence: u64,
    stamp: Stamp,
    at: Key,
}

impl Request {
    fn current(self, session: Session) -> bool {
        session.stamp() == Some(self.stamp)
            && session.active() == Some(self.at)
            && session.mode() == InputMode::Ready
            && matches!(session.seam(), Seam::Idle)
    }
}

#[derive(Clone)]
enum Choices {
    Cell(query::ColumnEntryChoices),
    /// The items of a PivotTable's field, from its filter arrow. The ticks are in [`Picker::pivot`].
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
    filter: RwSignal<Option<query::ColumnFilterChoices>>,
    pivot: RwSignal<Option<query::PivotFilterChoices>>,
    /// The cell whose arrow was clicked, until it is the active cell.
    arrow: RwSignal<Option<Key>>,
}

impl Picker {
    fn discard(self) {
        self.pending.set(None);
        self.list.set(None);
        self.filter.set(None);
        self.pivot.set(None);
        self.arrow.set(None);
    }
}

pub(super) fn cancel(session: Session) -> bool {
    let picker = session.mounted::<Picker>();
    let pending = picker.pending.try_update(Option::take).flatten().is_some();
    let open = picker.list.try_update(Option::take).flatten().is_some();
    picker.filter.set(None);
    picker.pivot.set(None);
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
                .closest("[data-dnacalc=column-entry-list]")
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
    };
    picker.pending.set(Some(request));
    if pivot {
        ask_pivot(session, request, None, x, y);
        return Ok(());
    }
    session.ask_once(
        query::ColumnEntries {
            at,
            use_validation: true,
        },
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
                        && (answer.body.filter.is_some() || !answer.body.entries.is_empty()) =>
                {
                    picker.selected.set(0);
                    picker.filter.set(answer.body.filter.clone());
                    picker.list.set(Some(List {
                        request,
                        choices: Choices::Cell(answer.body),
                        x,
                        y,
                    }));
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

/// Show the items of `field`, or of the arrow's first field.
fn ask_pivot(session: Session, request: Request, field: Option<u32>, x: i32, y: i32) {
    let picker = session.mounted::<Picker>();
    session.ask_once(query::PivotItemsAt { at: request.at, field }, move |result| {
        if picker.pending.try_get_untracked().flatten() != Some(request) {
            return;
        }
        picker.pending.set(None);
        if !request.current(session) {
            return;
        }
        match result {
            Ok(answer) => {
                picker.pivot.set(Some(answer.body.clone()));
                picker.list.set(Some(List { request, choices: Choices::Pivot(answer.body), x, y }));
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
    let shown: Vec<u32> = choices.items.iter().filter(|item| item.2).map(|item| item.0).collect();
    // OK is grey while nothing is ticked.
    if shown.is_empty() {
        return Ok(());
    }
    let Some(list) = picker.list.try_update(Option::take).flatten() else {
        return Ok(());
    };
    picker.pivot.set(None);
    super::worksheet_menu::focus_grid(session);
    if !list.request.current(session) {
        return Err("The worksheet changed. Open the filter list again.".into());
    }
    let change = ModelChange::FilterPivot { at: list.request.at, field: choices.field, shown };
    submit(session, list.request, "Filter PivotTable", change);
    Ok(())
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
    let Some(value) = choices.entries.into_iter().nth(selected) else {
        return Ok(());
    };
    let at = list.request.at;
    let change = match value {
        RawValue::Text(text) if choices.typed => {
            ModelChange::Enter { at, text: String::from_utf16_lossy(&text), over: false }
        }
        value => ModelChange::EnterLiteral { at, areas: vec![Area(at, at)], value },
    };
    submit(session, list.request, "Pick Cell Entry", change);
    Ok(())
}

fn apply_filter(session: Session) -> Result<(), String> {
    let picker = session.mounted::<Picker>();
    if let Some(choices) = picker.pivot.get_untracked() {
        return apply_pivot(session, choices);
    }
    let Some(filter) = picker.filter.try_update(Option::take).flatten() else {
        return Ok(());
    };
    let Some(list) = picker.list.try_update(Option::take).flatten() else {
        return Ok(());
    };
    super::worksheet_menu::focus_grid(session);
    if !list.request.current(session) {
        return Err("The worksheet changed. Open the filter list again.".into());
    }
    let clear = filter.values.iter().all(|(_, selected)| *selected) && filter.blank.unwrap_or(true);
    let values = filter
        .values
        .into_iter()
        .filter_map(|(value, selected)| selected.then_some(value))
        .collect();
    let label = if clear {
        "Clear Column Filter"
    } else {
        "Apply Column Filter"
    };
    submit(
        session,
        list.request,
        label,
        ModelChange::SetColumnFilter {
            at: list.request.at,
            values,
            blank: filter.blank.unwrap_or(false),
            clear,
        },
    );
    Ok(())
}

fn submit(session: Session, request: Request, label: &str, change: ModelChange) {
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
            Choices::Cell(choices) => choices.entries.len(),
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
            if let Some(filter) = choices.filter {
                return filter_list(session, picker, x, y, filter).into_any();
            }
            let label = if choices.validation {
                "Data Validation List"
            } else {
                "Pick From Drop-down List"
            };
            let options = choices
                .entries
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    let label = if value == RawValue::Blank {
                        "Blank".into()
                    } else {
                        value.display()
                    };
                    view! {
                        <button type="button" role="option" tabindex="-1" id=option_id(index)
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
    let name = initial.fields.iter().find(|(position, _)| *position == field).map(|(_, name)| name.clone()).unwrap_or_default();
    let ticked = move |all: bool| {
        picker.pivot.with(|pivot| pivot.as_ref().is_some_and(|pivot| {
            if all { pivot.items.iter().all(|item| item.2) } else { pivot.items.iter().any(|item| item.2) }
        }))
    };
    let fields = (initial.fields.len() > 1).then(|| {
        let options = initial.fields.into_iter()
            .map(|(position, name)| view! { <option value=position.to_string() selected=position == field>{name}</option> })
            .collect_view();
        view! {
            <label>"Select field:"
                <select on:change=move |event| {
                    if let Ok(field) = event_target_value(&event).parse() {
                        picker.pending.set(Some(request));
                        ask_pivot(session, request, Some(field), x, y);
                    }
                }>{options}</select>
            </label>
        }
    });
    let options = initial.items.into_iter().enumerate().map(|(index, (_, text, _))| view! {
        <label>
            <input type="checkbox" value=text.clone()
                prop:checked=move || picker.pivot.with(|pivot| {
                    pivot.as_ref().and_then(|pivot| pivot.items.get(index)).is_some_and(|item| item.2)
                })
                on:change=move |event| picker.pivot.update(|pivot| {
                    if let Some(item) = pivot.as_mut().and_then(|pivot| pivot.items.get_mut(index)) {
                        item.2 = event_target_checked(&event);
                    }
                })/>
            <span>{text}</span>
        </label>
    }).collect_view();
    view! {
        <div id=PICKER_ID class="dna-worksheet-menu dna-column-entry-list"
            role="dialog" aria-label=format!("Filter {name}") tabindex="0"
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            style:left=format!("clamp(0px, {x}px, max(0px, calc(100vw - 12rem)))")
            style:top=format!("clamp(0px, {y}px, max(0px, calc(100vh - 16rem)))")>
            <div class="dna-filter-value-list" role="group" aria-label="Filter values">
                {fields}
                <label>
                    <input type="checkbox" value="(Select All)"
                        prop:checked=move || ticked(true)
                        on:change=move |event| picker.pivot.update(|pivot| {
                            for item in pivot.iter_mut().flat_map(|pivot| &mut pivot.items) {
                                item.2 = event_target_checked(&event);
                            }
                        })/>
                    <span>"(Select All)"</span>
                </label>
                {options}
            </div>
            <div class="dna-filter-list-buttons">
                <button type="button" data-command=APPLY_FILTER disabled=move || !ticked(false)
                    on:click=move |_| { let _ = session.command(APPLY_FILTER); }>"OK"</button>
                <button type="button" on:click=move |_| { let _ = session.command("edit.cancel"); }>"Cancel"</button>
            </div>
        </div>
    }
}

fn filter_list(
    session: Session,
    picker: Picker,
    x: i32,
    y: i32,
    initial: query::ColumnFilterChoices,
) -> impl IntoView {
    let has_blank = initial.blank.is_some();
    let options = initial.values.into_iter().enumerate().map(|(index, (value, _))| view! {
        <label>
            <input type="checkbox" value=value.clone()
                prop:checked=move || picker.filter.with(|filter| {
                    filter.as_ref().and_then(|filter| filter.values.get(index)).is_some_and(|(_, selected)| *selected)
                })
                on:change=move |event| picker.filter.update(|filter| {
                    if let Some((_, selected)) = filter.as_mut().and_then(|filter| filter.values.get_mut(index)) {
                        *selected = event_target_checked(&event);
                    }
                })/>
            <span>{value}</span>
        </label>
    }).collect_view();
    view! {
        <div id=PICKER_ID class="dna-worksheet-menu dna-column-entry-list"
            role="dialog" aria-label="AutoFilter" tabindex="0"
            data-dnacalc=COMPONENT data-dna-key-component=FILTER_COMPONENT
            style:left=format!("clamp(0px, {x}px, max(0px, calc(100vw - 12rem)))")
            style:top=format!("clamp(0px, {y}px, max(0px, calc(100vh - 16rem)))")>
            <div class="dna-filter-value-list" role="group" aria-label="Filter values">
                {options}
                {has_blank.then(|| view! {
                    <label>
                        <input type="checkbox" value=""
                            prop:checked=move || picker.filter.with(|filter| filter.as_ref().and_then(|filter| filter.blank).unwrap_or(false))
                            on:change=move |event| picker.filter.update(|filter| {
                                if let Some(filter) = filter {
                                    filter.blank = Some(event_target_checked(&event));
                                }
                            })/>
                        <span>"(Blanks)"</span>
                    </label>
                })}
            </div>
            <div class="dna-filter-list-buttons">
                <button type="button" data-command=APPLY_FILTER
                    on:click=move |_| { let _ = session.command(APPLY_FILTER); }>"OK"</button>
                <button type="button" on:click=move |_| { let _ = session.command("edit.cancel"); }>"Cancel"</button>
            </div>
        </div>
    }
}
