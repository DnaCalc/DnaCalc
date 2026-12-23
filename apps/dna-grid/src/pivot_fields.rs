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
    view::{DockSide, DockSpec},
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
struct Pane {
    session: Session,
    /// The PivotTable as it will be: that of the workbook, with what is deferred.
    shown: Memo<Option<Arc<PivotFacts>>>,
    defer: RwSignal<bool>,
    waiting: RwSignal<Option<PivotArrangement>>,
    dragged: RwSignal<Option<Moved>>,
    menu: RwSignal<Option<Slot>>,
}

impl Pane {
    fn ask(self, change: impl FnOnce(&PivotFacts) -> Option<PivotArrangement>) {
        self.menu.set(None);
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

    fn drop_on(self, to: Slot) {
        if let Some(what) = self.dragged.try_update(Option::take).flatten() {
            self.ask(|facts| moved(facts, what, to));
        }
    }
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
fn choices(facts: &PivotFacts, slot: Slot) -> Vec<(&'static str, Option<PivotArrangement>)> {
    let last = count(&facts.arrangement, slot.area);
    let to = |area, at| moved(facts, Moved::Slot(slot), Slot { area, at });
    let within = |at| to(slot.area, at);
    let over = |area: FieldArea| (area != slot.area).then(|| to(area, count(&facts.arrangement, area))).flatten();
    vec![
        ("Move Up", slot.at.checked_sub(1).and_then(within)),
        ("Move Down", (slot.at + 1 < last).then(|| within(slot.at + 2)).flatten()),
        ("Move to Beginning", within(0)),
        ("Move to End", within(last)),
        ("Move to Report Filter", over(FieldArea::Filters)),
        ("Move to Row Labels", over(FieldArea::Rows)),
        ("Move to Column Labels", over(FieldArea::Columns)),
        ("Move to Values", over(FieldArea::Values)),
        ("Remove Field", removed(facts, slot)),
    ]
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
    // What waits belongs to one PivotTable as it was.
    let whole = Memo::new(move |_| held.with(|facts| facts.as_ref().map(|facts| (facts.name.clone(), facts.arrangement.clone()))));
    Effect::new(move |before: Option<Option<(String, PivotArrangement)>>| {
        let now = whole.get();
        if before.is_some_and(|before| before != now) {
            waiting.set(None);
        }
        now
    });
    let pane = Pane { session, shown, defer: RwSignal::new(false), waiting, dragged: RwSignal::new(None), menu: RwSignal::new(None) };
    let text = RwSignal::new(String::new());
    let names = Memo::new(move |_| shown.with(|facts| facts.as_ref().map(|facts| facts.fields.clone()).unwrap_or_default()));
    let fixed = Memo::new(move |_| shown.with(|facts| facts.as_ref().and_then(|facts| facts.fixed.clone())));
    let locked = move || fixed.with(Option::is_some) || session.context().read_only;
    let fields = move || {
        let wanted = text.get().trim().to_lowercase();
        names.get().into_iter().enumerate().filter(|(_, field)| field.name.to_lowercase().contains(&wanted)).map(|(at, field)| {
            let at = at as u32;
            let on = move || shown.with(|facts| facts.as_ref().is_some_and(|facts| placed(&facts.arrangement, at)));
            view! {
                <li draggable="true" on:dragstart=move |_| pane.dragged.set(Some(Moved::Field(at)))
                    on:dragend=move |_| pane.dragged.set(None)>
                    <label>
                        <input type="checkbox" data-pivot-field=field.name.clone() prop:checked=on disabled=locked
                            on:change=move |event| {
                                let on = event_target_checked(&event);
                                pane.ask(|facts| Some(ticked(facts, at, on)));
                            } />
                        {field.name.clone()}
                        {field.filtered.then(|| view! { <span class="dna-pivot-filtered" title="Some of its items are filtered out">"▼"</span> })}
                    </label>
                </li>
            }
        }).collect_view()
    };
    view! {
        <aside class="dna-selection-pane dna-pivot-pane" aria-label="PivotTable Fields" data-dnacalc="pivot-fields">
            <header>
                <h2>"PivotTable Fields"</h2>
                <button type="button" aria-label="Close PivotTable Fields" data-dnacalc="pivot-fields-close"
                    on:click=move |_| { let _ = session.command(TOGGLE); super::worksheet_menu::focus_grid(session); }>"×"</button>
            </header>
            <p>"Choose fields to add to report:"</p>
            <input type="search" aria-label="Search fields" placeholder="Search" data-dnacalc="pivot-fields-search"
                prop:value=move || text.get() on:input=move |event| text.set(event_target_value(&event)) />
            <ul class="dna-pivot-list" data-dnacalc="pivot-field-list" on:dragover=move |event| event.prevent_default()
                on:drop=move |event| {
                    // An entry that is dropped on the list leaves its area.
                    event.prevent_default();
                    if let Some(Moved::Slot(slot)) = pane.dragged.try_update(Option::take).flatten() {
                        pane.ask(|facts| removed(facts, slot));
                    }
                }>{fields}</ul>
            {move || fixed.get().map(|reason| view! { <p role="note">{reason}</p> })}
            <p>"Drag fields between areas below:"</p>
            <div class="dna-pivot-areas">
                {FieldArea::ALL.into_iter().map(|own| area(pane, own)).collect_view()}
            </div>
            <footer>
                <label><input type="checkbox" data-dnacalc="pivot-defer" prop:checked=move || pane.defer.get()
                    on:change=move |event| {
                        let on = event_target_checked(&event);
                        pane.defer.set(on);
                        if !on && let Some(next) = waiting.try_update(Option::take).flatten() {
                            pane.send(next);
                        }
                    } />"Defer Layout Update"</label>
                <button type="button" data-dnacalc="pivot-update" disabled=move || waiting.with(Option::is_none)
                    on:click=move |_| if let Some(next) = waiting.try_update(Option::take).flatten() { pane.send(next) }>"Update"</button>
            </footer>
        </aside>
    }
    .into_any()
}

fn area(pane: Pane, own: FieldArea) -> AnyView {
    let entries = Memo::new(move |_| pane.shown.with(|facts| facts.as_ref().map(|facts| {
        (0..count(&facts.arrangement, own)).map(|at| caption(facts, Slot { area: own, at })).collect::<Vec<_>>()
    }).unwrap_or_default()));
    let end = move || Slot { area: own, at: entries.with_untracked(Vec::len) };
    let name = own.label();
    view! {
        <section aria-label=name data-pivot-area=name.to_lowercase()
            on:dragover=move |event| event.prevent_default()
            on:drop=move |event| { event.prevent_default(); pane.drop_on(end()); }>
            <h3>{if own == FieldArea::Values { "Σ Values" } else { name }}</h3>
            <ul>{move || entries.get().into_iter().enumerate().map(|(at, label)| {
                let slot = Slot { area: own, at };
                let shown = label.clone();
                let open = move || pane.menu.get() == Some(slot);
                view! {
                    <li draggable="true"
                        on:dragstart=move |event| { event.stop_propagation(); pane.dragged.set(Some(Moved::Slot(slot))); }
                        on:dragend=move |_| pane.dragged.set(None)
                        on:drop=move |event| { event.prevent_default(); event.stop_propagation(); pane.drop_on(slot); }>
                        <button type="button" data-pivot-entry=label aria-haspopup="menu" aria-expanded=move || open().to_string()
                            on:click=move |_| pane.menu.update(|menu| *menu = (*menu != Some(slot)).then_some(slot))>
                            <span>{shown}</span><span aria-hidden="true">"▾"</span>
                        </button>
                        {move || open().then(|| menu(pane, slot))}
                    </li>
                }
            }).collect_view()}</ul>
        </section>
    }
    .into_any()
}

fn focus(element: leptos::web_sys::Element) {
    if let Ok(element) = element.dyn_into::<leptos::web_sys::HtmlElement>() {
        let _ = element.focus();
    }
}

/// Moves the input to the next entry of the menu that can be chosen, or to the one before.
fn step(down: bool) {
    let beside = |element: &leptos::web_sys::Element| if down { element.next_element_sibling() } else { element.previous_element_sibling() };
    let mut next = document().active_element().and_then(|element| beside(&element));
    while let Some(element) = next {
        if !element.has_attribute("disabled") {
            return focus(element);
        }
        next = beside(&element);
    }
}

fn menu(pane: Pane, slot: Slot) -> AnyView {
    let Some(facts) = pane.shown.get_untracked() else { return ().into_any() };
    let list = NodeRef::<leptos::html::Div>::new();
    // The first entry has the input, so that the arrow keys and Escape work at once.
    Effect::new(move |_| {
        if let Some(first) = list.get().and_then(|list| list.query_selector("button:not(:disabled)").ok().flatten()) {
            focus(first);
        }
    });
    let entries = choices(&facts, slot).into_iter().map(|(label, next)| {
        let off = next.is_none() || facts.fixed.is_some();
        view! {
            <button type="button" role="menuitem" disabled=off on:click=move |_| pane.ask(|_| next.clone())>{label}</button>
        }
    }).collect_view();
    // The window shows the PivotTable as the workbook has it, so it waits for the layout that is deferred.
    let settings = (slot.area == FieldArea::Values).then(|| {
        let off = facts.fixed.is_some() || pane.waiting.with_untracked(Option::is_some);
        view! {
            <button type="button" role="menuitem" disabled=off data-dnacalc="pivot-value-settings" on:click=move |_| {
                pane.menu.set(None);
                pane.session.local::<OpenValue>().0.set(Some(slot.at));
                let _ = pane.session.command(VALUE);
            }>"Value Field Settings…"</button>
        }
    });
    view! {
        <div class="dna-worksheet-menu dna-pivot-menu" role="menu" data-dnacalc="pivot-entry-menu" node_ref=list
            on:keydown=move |event| match event.key().as_str() {
                "Escape" => { event.stop_propagation(); pane.menu.set(None); }
                key @ ("ArrowDown" | "ArrowUp") => { event.prevent_default(); step(key == "ArrowDown"); }
                _ => {}
            }>{entries}{settings}</div>
    }
    .into_any()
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
            name: "PivotTable1".into(), area: Area(Key(0, 1, 3, 1), Key(0, 1, 9, 2)), source: None, style: None, options: Vec::new(), fixed: None,
            fields: ["Region", "Amount"].map(|name| PivotFieldFacts { name: name.into(), numeric: name == "Amount", filtered: false }).to_vec(),
            arrangement: PivotArrangement {
                rows: vec![PivotPlace::Field(0)],
                values: vec![PivotValue { held: None, field: 1, summary: PivotSummary::Average, caption: String::new() }],
                ..Default::default()
            },
        };
        let on = |area, at| choices(&facts, Slot { area, at }).into_iter().filter(|(_, next)| next.is_some()).map(|(label, _)| label).collect::<Vec<_>>();
        assert_eq!(on(FieldArea::Rows, 0), ["Move to Report Filter", "Move to Column Labels", "Move to Values", "Remove Field"]);
        assert_eq!(on(FieldArea::Values, 0), ["Move to Report Filter", "Move to Row Labels", "Move to Column Labels", "Remove Field"]);
        assert_eq!(caption(&facts, Slot { area: FieldArea::Values, at: 0 }), "Average of Amount");
    }
}
