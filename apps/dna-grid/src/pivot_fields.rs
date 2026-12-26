//! The PivotTable Fields pane: the fields of the active PivotTable, and the four areas they stand in. Microsoft
//! describes it in "Use the Field List to arrange fields in a PivotTable" (support.microsoft.com). A tick, a drag or an
//! entry's menu asks for a new arrangement at once; Defer Layout Update holds it back until Update.

use std::sync::Arc;

use calc_skin::grid::Sheet;
use calc_skin::{ModelChange, PivotArrangement, PivotFacts, SourceRef, Target};
use dna_kit::dialogs::pivot_value::{OpenValue, VALUE};
use dna_kit::pivots::{ActivePivot, FieldArea, FieldListDisplay, Moved, Slot, count, entry, moved, placed, removed, automatic_caption, ticked};
use dna_kit::{
    Session, ViewCommand,
    commands::{PivotState, StateBinding},
    pane_form::{self, Control, DRAG, DROP, Event, Kind, Pane, Place, Room, SEARCH, SEARCH_HEIGHT, TreeRow, Value, mark},
    view::{DockSide, DockSpec},
    worksheet_menu::{Choice, focus_item_in, panel_with_submenus, step_focus},
};
use leptos::{prelude::*, wasm_bindgen::JsCast};

use super::model_batch;

const TOGGLE: &str = "grid.pivot-field-list";

fn visible(session: Session) -> bool {
    session.local::<FieldListDisplay>().beside(&session.view()) && session.local::<ActivePivot>().0.with(Option::is_some)
}

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> [ViewCommand; 3] {
    let held = session.local::<ActivePivot>().0;
    let facts = move || held.get_untracked().ok_or("Select a cell of a PivotTable.");
    [
        ViewCommand::new(view, TOGGLE, "Field List", &[], move |_| {
            session.local::<FieldListDisplay>().wanted.update(|wanted| *wanted = !*wanted);
            Ok(())
        })
        .when("!editing")
        .state(StateBinding::Pivot(PivotState::FieldList)),
        ViewCommand::new(view, "grid.pivot-select-table", "Entire PivotTable", &[], move |_| {
            let area = facts()?.area;
            session.navigate(Target::Source(SourceRef::Cells { sheet: Sheet(area.0.0, area.0.1), areas: vec![area] }));
            Ok(())
        })
        .when("mode:ready")
        .state(StateBinding::Pivot(PivotState::Any)),
        ViewCommand::new(view, "grid.pivot-clear", "Clear All", &[], move |_| {
            let facts = facts()?;
            let stamp = session.stamp().ok_or("Open the workbook first.")?;
            let change = ModelChange::ArrangePivot { at: facts.area.0, arrangement: PivotArrangement::default() };
            session.submit(model_batch(stamp, "Clear PivotTable", change));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Pivot(PivotState::Any)),
    ]
}

pub(super) fn spec() -> DockSpec {
    DockSpec {
        id: "pivot-fields".into(),
        command: TOGGLE.into(),
        label: "PivotTable Fields".into(),
        mount: std::rc::Rc::new(mount),
        movable: false,
        panel: None,
    }
}

fn mount(session: Session, side: DockSide) -> AnyView {
    if side != DockSide::Right {
        return ().into_any();
    }
    view! { <Show when=move || visible(session)>{move || pane(session)}</Show> }.into_any()
}

/// What the pane holds beside the PivotTable itself.
#[derive(Clone, Copy)]
struct Asked {
    session: Session,
    /// The PivotTable as it will be: that of the workbook, with what is deferred.
    shown: Memo<Option<Arc<PivotFacts>>>,
    defer: RwSignal<bool>,
    waiting: RwSignal<Option<PivotArrangement>>,
    /// The entry whose menu is open, and where in the window.
    menu: RwSignal<Option<(Slot, i32, i32)>>,
}

impl Asked {
    fn ask(self, change: impl FnOnce(&PivotFacts) -> Option<PivotArrangement>) {
        let Some(next) = self.shown.get_untracked().and_then(|facts| change(&facts)) else { return };
        if self.defer.get_untracked() {
            self.waiting.set(Some(next));
        } else {
            self.send(next);
        }
    }

    fn send(self, arrangement: PivotArrangement) {
        let held = self.session.local::<ActivePivot>().0.get_untracked();
        if let Some((stamp, facts)) = self.session.stamp().zip(held) {
            self.session.submit(model_batch(stamp, "PivotTable Fields", ModelChange::ArrangePivot { at: facts.area.0, arrangement }));
        }
    }

    fn send_waiting(self) {
        if let Some(next) = self.waiting.try_update(Option::take).flatten() {
            self.send(next);
        }
    }

    /// Something was dropped: on the end of an area, on an entry of it, or on the list of fields, which takes an
    /// entry out of its area.
    fn dropped(self, what: &str, to: &str) {
        match (dragged(what), slot(to)) {
            (Some(what), Some((area, at))) => self.ask(|facts| {
                moved(facts, what, Slot { area, at: at.unwrap_or_else(|| count(&facts.arrangement, area)) })
            }),
            (Some(Moved::Slot(slot)), None) => self.ask(|facts| removed(facts, slot)),
            _ => {}
        }
    }
}

/// The rows of the list and of the areas by their names: `field 3`, `rows 0`, and `rows` for the end of the area.
fn area_name(area: FieldArea) -> String {
    area.label().to_lowercase()
}

fn entry_name(slot: Slot) -> String {
    format!("{} {}", area_name(slot.area), slot.at)
}

fn slot(name: &str) -> Option<(FieldArea, Option<usize>)> {
    let (area, at) = name.split_once(' ').map_or((name, None), |(area, at)| (area, at.parse().ok()));
    FieldArea::ALL.into_iter().find(|own| area_name(*own) == area).map(|area| (area, at))
}

fn field(name: &str) -> Option<u32> {
    name.strip_prefix("field ")?.parse().ok()
}

fn dragged(name: &str) -> Option<Moved> {
    let entry = || slot(name).and_then(|(area, at)| Some(Moved::Slot(Slot { area, at: at? })));
    field(name).map(Moved::Field).or_else(entry)
}

/// The caption of an entry.
fn caption(facts: &PivotFacts, slot: Slot) -> String {
    let name = |field: u32| facts.fields.get(field as usize).map(|field| field.name.clone()).unwrap_or_default();
    match entry(&facts.arrangement, slot) {
        Some(Some(_)) if slot.area == FieldArea::Values => {
            let value = &facts.arrangement.values[slot.at];
            if value.caption.is_empty() { automatic_caption(facts, value.summary, value.field) } else { value.caption.clone() }
        }
        Some(Some(field)) => name(field),
        Some(None) => "Σ Values".into(),
        None => String::new(),
    }
}

/// The entries of an entry's menu: the label, whether it can be chosen, and what it asks for.
fn choices(facts: &PivotFacts, slot: Slot) -> Vec<((&'static str, &'static str), Option<PivotArrangement>)> {
    let last = count(&facts.arrangement, slot.area);
    let to = |area, at| moved(facts, Moved::Slot(slot), Slot { area, at });
    let within = |at| to(slot.area, at);
    let over = |area: FieldArea| (area != slot.area).then(|| to(area, count(&facts.arrangement, area))).flatten();
    vec![
        (("up", "Move Up"), slot.at.checked_sub(1).and_then(within)),
        (("down", "Move Down"), (slot.at + 1 < last).then(|| within(slot.at + 2)).flatten()),
        (("first", "Move to Beginning"), within(0)),
        (("last", "Move to End"), within(last)),
        (("filters", "Move to Report Filter"), over(FieldArea::Filters)),
        (("rows", "Move to Row Labels"), over(FieldArea::Rows)),
        (("columns", "Move to Column Labels"), over(FieldArea::Columns)),
        (("values", "Move to Values"), over(FieldArea::Values)),
        (("remove", "Remove Field"), removed(facts, slot)),
    ]
}

const FIELDS: &str = "fields";
const DEFER: &str = "defer";
const UPDATE: &str = "update";

/// A text in one line at `place`.
fn line(id: &str, caption: &str, place: Place) -> Control {
    Control { caption: caption.to_owned(), ..Control::new(id, Kind::Label { wrap: false }, place) }
}

/// The pane's controls: the list of fields takes what the areas and the footer leave.
fn controls(facts: &PivotFacts, search: &str, locked: bool, defer: bool, waiting: bool, room: Room) -> Vec<Control> {
    const LINE: f64 = 14.;
    const AREA: f64 = 72.;
    const GAP: f64 = 6.;
    let Room { left, top, width, height } = room;
    let mut controls = vec![line("choose", "Choose fields to add to report:", Place { x: left, y: top, w: width, h: 12. })];
    controls.extend(pane_form::search(search, "Search fields", "pivot-fields-search", room, top + LINE));
    let wanted = search.trim().to_lowercase();
    let fields = facts.fields.iter().enumerate().filter(|(_, field)| field.name.to_lowercase().contains(&wanted)).map(|(at, field)| {
        let id = format!("field {at}");
        TreeRow {
            text: field.name.clone(),
            detail: if field.filtered { "▼".to_owned() } else { String::new() },
            enabled: !locked,
            open: true,
            checked: Some(placed(&facts.arrangement, at as u32)),
            marks: vec![mark("data-pivot-field", &field.name), mark(DRAG, &id)],
            id,
            ..TreeRow::default()
        }
    });
    let reason = facts.fixed.as_ref().map(|reason| pane_form::words("fixed", reason.clone(), room, 0.));
    let below = reason.as_ref().map_or(0., |reason| reason.place.h + 4.) + LINE + 2. * (LINE + AREA) + 26.;
    let start = top + LINE + SEARCH_HEIGHT;
    let mut at = start + (top + height - start - below).max(80.);
    controls.push(Control {
        tree: fields.collect(),
        marks: vec![mark("data-dnacalc", "pivot-field-list"), mark("aria-label", "Fields"), mark(DROP, FIELDS)],
        ..Control::new(FIELDS, Kind::Tree { checks: true }, Place { x: left, y: start, w: width, h: at - start - 5. })
    });
    if let Some(reason) = reason {
        let high = reason.place.h;
        controls.push(Control { place: Place { y: at, ..reason.place }, ..reason });
        at += high + 4.;
    }
    controls.push(line("drag", "Drag fields between areas below:", Place { x: left, y: at, w: width, h: 12. }));
    at += LINE;
    let half = (width - GAP) / 2.;
    for (number, area) in FieldArea::ALL.into_iter().enumerate() {
        let (x, y) = (left + (number % 2) as f64 * (half + GAP), at + (number / 2) as f64 * (LINE + AREA));
        let (name, title) = (area_name(area), if area == FieldArea::Values { "Σ Values" } else { area.label() });
        controls.push(Control { bold: true, ..line(&format!("title {name}"), title, Place { x, y, w: half, h: 12. }) });
        let entries = (0..count(&facts.arrangement, area)).map(|at| {
            let slot = Slot { area, at };
            let (id, text) = (entry_name(slot), caption(facts, slot));
            TreeRow {
                marks: vec![mark("data-pivot-entry", &text), mark(DRAG, &id), mark(DROP, &id), mark("aria-haspopup", "menu")],
                id,
                text,
                detail: "▾".to_owned(),
                enabled: true,
                open: true,
                checked: Some(false),
                ..TreeRow::default()
            }
        });
        controls.push(Control {
            tree: entries.collect(),
            marks: vec![mark("data-pivot-area", &name), mark("aria-label", area.label()), mark(DROP, &name)],
            ..Control::new(name, Kind::Tree { checks: false }, Place { x, y: y + 12., w: half, h: AREA - 4. })
        });
    }
    at += 2. * (LINE + AREA);
    controls.push(Control {
        caption: "Defer Layout Update".to_owned(),
        value: Value::Flag(Some(defer)),
        marks: vec![mark("data-dnacalc", "pivot-defer")],
        ..Control::new(DEFER, Kind::Check, Place { x: left, y: at + 2., w: (width - 56.).max(20.), h: 18. })
    });
    controls.push(Control {
        caption: "Update".to_owned(),
        enabled: waiting,
        marks: vec![mark("data-dnacalc", "pivot-update")],
        ..Control::new(UPDATE, Kind::Button { default: false }, Place { x: left + width - 52., y: at + 2., w: 52., h: 18. })
    });
    controls
}

fn pane(session: Session) -> AnyView {
    let held = session.local::<ActivePivot>().0;
    let waiting = RwSignal::new(None::<PivotArrangement>);
    let shown = Memo::new(move |_| {
        let facts = held.get()?;
        Some(match waiting.get() {
            Some(arrangement) => Arc::new(PivotFacts { arrangement, ..(*facts).clone() }),
            None => facts,
        })
    });
    let menu = RwSignal::new(None::<(Slot, i32, i32)>);
    // What waits belongs to one PivotTable as it was, and so does an open menu.
    let whole = Memo::new(move |_| held.with(|facts| facts.as_ref().map(|facts| (facts.name.clone(), facts.arrangement.clone()))));
    Effect::new(move |before: Option<Option<(String, PivotArrangement)>>| {
        let now = whole.get();
        if before.is_some_and(|before| before != now) {
            waiting.set(None);
            menu.set(None);
        }
        now
    });
    let asked = Asked { session, shown, defer: RwSignal::new(false), waiting, menu };
    let text = RwSignal::new(String::new());
    let body = move |room: Room| {
        let locked = shown.with(|facts| facts.as_ref().is_some_and(|facts| facts.fixed.is_some())) || session.context().read_only;
        let waits = waiting.with(Option::is_some);
        shown.with(|facts| facts.as_ref().map(|facts| text.with(|text| controls(facts, text, locked, asked.defer.get(), waits, room))))
            .unwrap_or_default()
    };
    let tick = move |row: &str| {
        if let Some(at) = field(row) {
            asked.ask(|facts| Some(ticked(facts, at, !placed(&facts.arrangement, at))));
        }
    };
    let on_event = move |event: Event| match event {
        Event::Changed { id, value: Value::Text(now) } if id == SEARCH => text.set(now),
        Event::Changed { id, value: Value::Flag(on) } if id == DEFER => {
            asked.defer.set(on == Some(true));
            if on != Some(true) {
                asked.send_waiting();
            }
        }
        Event::Pressed { id } if id == UPDATE => asked.send_waiting(),
        Event::Checked { row, .. } => tick(&row),
        Event::Chosen { id, row } if id == FIELDS => tick(&row),
        Event::Chosen { row, .. } => {
            let Some((area, Some(at))) = slot(&row) else { return };
            let element = document().query_selector(&format!("[data-dnacalc=pivot-fields] [{DRAG}='{row}']")).ok().flatten();
            let place = element.map(|element| element.get_bounding_client_rect());
            let (x, y) = place.map_or((0, 0), |place| (place.left() as i32, place.bottom() as i32));
            menu.set(Some((Slot { area, at }, x, y)));
        }
        _ => {}
    };
    let close = Callback::new(move |()| {
        let _ = session.command(TOGGLE);
        super::worksheet_menu::focus_grid(session);
    });
    let dropped = Callback::new(move |(what, to): (String, String)| asked.dropped(&what, &to));
    let pane = Pane { component: "pivot-fields", title: "PivotTable Fields", close, dropped: Some(dropped) };
    let form = pane_form::pane(session, pane, body, on_event, |_, _| false);
    let outside = window_event_listener(leptos::ev::pointerdown, move |event| {
        let target = event.target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok());
        let inside = target.and_then(|target| target.closest(&format!("[data-dnacalc={MENU}]")).ok().flatten()).is_some();
        if !inside && menu.with_untracked(Option::is_some) {
            menu.set(None);
        }
    });
    on_cleanup(move || outside.remove());
    view! { {form}{move || menu.get().map(|(slot, x, y)| entry_menu(asked, slot, (x, y)))} }.into_any()
}

const MENU: &str = "pivot-entry-menu";

fn entry_menu(asked: Asked, slot: Slot, at: (i32, i32)) -> AnyView {
    let Some(facts) = asked.shown.get_untracked() else { return ().into_any() };
    let fixed = facts.fixed.is_some().then_some("This PivotTable's fields can't be moved here.");
    let moves = choices(&facts, slot);
    let mut rows: Vec<Choice> = moves.iter().map(|(choice, next)| {
        (*choice, fixed.or_else(|| next.is_none().then_some("The field can't go there.")))
    }).collect();
    if slot.area == FieldArea::Values {
        // The window shows the PivotTable as the workbook has it, so it waits for the layout that is deferred.
        let waits = asked.waiting.with_untracked(Option::is_some).then_some("Update the layout first.");
        rows.push(((VALUE, "Value Field Settings..."), fixed.or(waits)));
    }
    // The first entry has the input, so that the arrow keys and Escape work at once.
    if let Some(((first, _), _)) = rows.iter().find(|row| row.1.is_none()) {
        focus_item_in(MENU, first);
    }
    let moves = StoredValue::new(moves);
    let run = move |command: &'static str| {
        asked.menu.set(None);
        if command == VALUE {
            asked.session.local::<OpenValue>().0.set(Some(slot.at));
            let _ = asked.session.command(VALUE);
            return;
        }
        asked.ask(|_| moves.with_value(|moves| moves.iter().find(|(choice, _)| choice.0 == command)?.1.clone()));
    };
    let panel = panel_with_submenus(MENU, "Field", at, move || rows.clone(), run, |_| None, |_| {});
    let on_key = move |event: leptos::ev::KeyboardEvent| {
        if event.key() == "Escape" {
            event.prevent_default();
            event.stop_propagation();
            asked.menu.set(None);
            super::worksheet_menu::focus_grid(asked.session);
        } else {
            step_focus(MENU, &event);
        }
    };
    view! { <div on:keydown=on_key>{panel}</div> }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key};
    use calc_skin::{PivotFieldFacts, PivotPlace, PivotSummary, PivotValue};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__an_entrys_menu_offers_only_the_moves_that_change_something() {
        let facts = PivotFacts {
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 9, 2)), source: None, style: None, options: Vec::new(), settings: Default::default(), fixed: None,
            fields: ["Region", "Amount"].map(|name| PivotFieldFacts { name: name.into(), numeric: name == "Amount", filtered: false, source: None, formula: None, settings: Default::default() }).to_vec(),
            arrangement: PivotArrangement {
                rows: vec![PivotPlace::Field(0)],
                values: vec![PivotValue { held: None, field: 1, summary: PivotSummary::Average, caption: String::new() }],
                ..Default::default()
            },
        };
        let on = |area, at| choices(&facts, Slot { area, at }).into_iter().filter(|(_, next)| next.is_some()).map(|((_, label), _)| label).collect::<Vec<_>>();
        assert_eq!(on(FieldArea::Rows, 0), ["Move to Report Filter", "Move to Column Labels", "Move to Values", "Remove Field"]);
        assert_eq!(on(FieldArea::Values, 0), ["Move to Report Filter", "Move to Row Labels", "Move to Column Labels", "Remove Field"]);
        assert_eq!(caption(&facts, Slot { area: FieldArea::Values, at: 0 }), "Average of Amount");
        assert_eq!((slot("rows"), slot("values 1"), slot("fields")), (Some((FieldArea::Rows, None)), Some((FieldArea::Values, Some(1))), None));
        let own = Slot { area: FieldArea::Rows, at: 0 };
        assert_eq!((dragged("field 1"), dragged(&entry_name(own)), dragged("rows")), (Some(Moved::Field(1)), Some(Moved::Slot(own)), None));
        let room = Room { left: 6., top: 24., width: 160., height: 500. };
        let placed = controls(&facts, " am", false, false, false, room);
        let list = placed.iter().find(|control| control.id == FIELDS).unwrap();
        assert_eq!(list.tree.iter().map(|row| (row.text.as_str(), row.checked)).collect::<Vec<_>>(), [("Amount", Some(true))]);
        let end = placed.iter().map(|control| control.place.y + control.place.h).fold(0., f64::max);
        assert!((500. ..=524.).contains(&end), "the pane is filled and does not scroll: {end}");
    }
}
