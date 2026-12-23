//! View > Navigation: the worksheets of the workbook, each with its tables, PivotTables, names, charts and pictures.
//! Microsoft describes it in "Use the Navigation pane in Excel" (support.microsoft.com). A click goes to the thing.

use calc_skin::{InventoryItem, InventoryKind, SheetVisibility, SourceRef, Target, grid::{Area, Sheet}, query};
use dna_kit::{
    Live, Session, ViewCommand,
    commands::StateBinding,
    note_display::NoteDisplay,
    view::{DockSide, DockSpec},
};
use leptos::prelude::*;

const OPEN: &str = "grid.navigation";

fn visible(session: Session) -> bool {
    session.local::<NoteDisplay>().navigation_beside(&session.view())
}

fn focus_grid(session: Session) {
    if let Some(grid) = session.mounted::<super::autofit::GridElement>().0.get_untracked() {
        let _ = grid.focus();
    }
}

fn toggle(session: Session) {
    let shown = !untrack(|| visible(session));
    session.local::<NoteDisplay>().navigation.set(shown.then(|| session.view()));
    if !shown {
        focus_grid(session);
    }
}

pub(super) fn command(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> ViewCommand {
    ViewCommand::new(view, OPEN, "Navigation", &[], move |_| {
        toggle(session);
        Ok(())
    })
    .when("!editing")
    .state(StateBinding::NavigationPane)
}

pub(super) fn spec() -> DockSpec {
    DockSpec {
        id: "navigation".into(),
        command: OPEN.into(),
        label: "Navigation".into(),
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

/// One thing on a worksheet that a click goes to.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    kind: &'static str,
    name: String,
    target: SourceRef,
}

#[derive(Clone, Debug, PartialEq)]
struct Section {
    sheet: Sheet,
    name: String,
    /// A click cannot show a hidden worksheet.
    hidden: bool,
    places: Vec<Place>,
}

/// The worksheets in tab order, each with what stands on it. A name that means no cells has no place here.
fn sections(items: Vec<InventoryItem>) -> Vec<Section> {
    let mut sections = Vec::new();
    let mut found = Vec::new();
    let cells = |area: Area| (Sheet(area.0.0, area.0.1), SourceRef::Cells { sheet: Sheet(area.0.0, area.0.1), areas: vec![area] });
    for item in items {
        let (kind, name, (sheet, target)) = match item {
            InventoryItem::Sheet { sheet, name, visibility, .. } => {
                if visibility != SheetVisibility::VeryHidden {
                    sections.push(Section { sheet, name, hidden: visibility == SheetVisibility::Hidden, places: Vec::new() });
                }
                continue;
            }
            InventoryItem::Table(table) => ("Table", table.name, cells(table.area)),
            InventoryItem::PivotTable { name, area } => ("PivotTable", name, cells(area)),
            InventoryItem::Name { name, hidden: false, source: Some(area), .. } => ("Name", name, cells(area)),
            InventoryItem::Chart { object: SourceRef::Object { sheet, name } } =>
                ("Chart", name.clone(), (sheet, SourceRef::Object { sheet, name })),
            InventoryItem::Shape { object: SourceRef::Object { sheet, name } } =>
                ("Object", name.clone(), (sheet, SourceRef::Object { sheet, name })),
            _ => continue,
        };
        found.push((sheet, Place { kind, name, target }));
    }
    for (sheet, place) in found {
        if let Some(section) = sections.iter_mut().find(|section| section.sheet == sheet) {
            section.places.push(place);
        }
    }
    for section in &mut sections {
        let order = |place: &Place| ["Table", "PivotTable", "Name", "Chart", "Object"].iter().position(|kind| *kind == place.kind);
        section.places.sort_by_key(order);
    }
    sections
}

/// What is left with `text` in the search box: the worksheets whose own name has it, with everything on them, and the
/// others with the places that have it.
fn found(sections: Vec<Section>, text: &str) -> Vec<Section> {
    let text = text.trim().to_lowercase();
    let has = |name: &str| name.to_lowercase().contains(&text);
    sections.into_iter().filter_map(|mut section| {
        if !has(&section.name) {
            section.places.retain(|place| has(&place.name));
            if section.places.is_empty() {
                return None;
            }
        }
        Some(section)
    }).collect()
}

fn pane(session: Session) -> AnyView {
    let inventory = session.following::<query::Inventory>();
    let asked = query::Inventory { kinds: vec![
        InventoryKind::Sheets, InventoryKind::Tables, InventoryKind::PivotTables, InventoryKind::NamedRanges,
        InventoryKind::Charts, InventoryKind::Shapes,
    ] };
    let text = RwSignal::new(String::new());
    // The worksheets that are open in the list. The active one starts open.
    let open = RwSignal::new(untrack(|| session.active()).map(|at| Sheet(at.0, at.1)).into_iter().collect::<Vec<_>>());
    view! {
        <aside class="dna-selection-pane dna-navigation-pane" aria-label="Navigation" data-dnacalc="navigation">
            <header>
                <h2>"Navigation"</h2>
                <button type="button" aria-label="Close Navigation" data-dnacalc="navigation-close"
                    on:click=move |_| toggle(session)>"×"</button>
            </header>
            <input type="search" aria-label="Search the workbook" placeholder="Search" data-dnacalc="navigation-search"
                prop:value=move || text.get() on:input=move |event| text.set(event_target_value(&event)) />
            {move || match inventory.at(Some(asked.clone())) {
                Live::Ready(answer) => {
                    let sections = Memo::new(move |_| sections(answer.body.clone()));
                    view! { {move || list(session, found(sections.get(), &text.get()), open, !text.with(|text| text.trim().is_empty()))} }.into_any()
                }
                Live::Refused(reason) => view! { <p role="alert">{dna_kit::refusal_text(reason)}</p> }.into_any(),
                _ => view! { <p>"Reading the workbook…"</p> }.into_any(),
            }}
        </aside>
    }
    .into_any()
}

fn list(session: Session, sections: Vec<Section>, open: RwSignal<Vec<Sheet>>, searching: bool) -> AnyView {
    if sections.is_empty() {
        return view! { <p role="status">"Nothing in this workbook has that name."</p> }.into_any();
    }
    let go = move |target: Target| {
        session.navigate(target);
        focus_grid(session);
    };
    let sections = sections.into_iter().map(|Section { sheet, name, hidden, places }| {
        // What a search found is shown at once.
        let shown = move || searching || open.with(|open| open.contains(&sheet));
        let empty = places.is_empty();
        let places = StoredValue::new(places);
        let label = name.clone();
        let current = move || session.active().is_some_and(|at| Sheet(at.0, at.1) == sheet).then_some("true");
        view! {
            <li>
                <div class="dna-navigation-sheet">
                    <button type="button" class="dna-navigation-open" disabled=empty || searching
                        aria-label=format!("What is on {name}") aria-expanded=move || shown().to_string()
                        on:click=move |_| open.update(|open| match open.iter().position(|held| *held == sheet) {
                            Some(at) => drop(open.remove(at)),
                            None => open.push(sheet),
                        })>{move || if empty { "" } else if shown() { "▾" } else { "▸" }}</button>
                    <button type="button" data-navigation-sheet=name aria-current=current disabled=hidden
                        title=hidden.then_some("This worksheet is hidden.")
                        on:click=move |_| go(Target::Sheet(sheet))>{label}</button>
                </div>
                {move || (shown() && !empty).then(|| view! {
                    <ul>{places.get_value().into_iter().map(|Place { kind, name, target }| {
                        let label = name.clone();
                        view! {
                            <li><button type="button" data-navigation-place=name data-kind=kind disabled=hidden
                                on:click=move |_| go(Target::Source(target.clone()))>
                                {label}<span class="dna-navigation-kind">{kind}</span>
                            </button></li>
                        }
                    }).collect_view()}</ul>
                })}
            </li>
        }
    }).collect_view();
    view! { <ul>{sections}</ul> }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::{NameScope, TableInfo, grid::Key};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__navigation_puts_each_thing_under_its_worksheet_and_finds_by_name() {
        let [data, report, kept] = [Sheet(0, 1), Sheet(1, 1), Sheet(2, 1)];
        let sheet = |sheet, name: &str, visibility| InventoryItem::Sheet { sheet, name: name.into(), visibility, worksheet: true };
        let area = |at: Sheet| Area(Key(at.0, at.1, 1, 1), Key(at.0, at.1, 5, 2));
        let name = |name: &str, hidden, source| InventoryItem::Name {
            scope: NameScope::Workbook, name: name.into(), formula: "=1".into(), comment: None, hidden, source,
        };
        let items = vec![
            sheet(data, "Data", SheetVisibility::Visible),
            InventoryItem::Chart { object: SourceRef::Object { sheet: report, name: "Sales chart".into() } },
            sheet(report, "Report", SheetVisibility::Hidden),
            sheet(kept, "Kept", SheetVisibility::VeryHidden),
            name("Rate", false, None),
            name("Sales", false, Some(area(data))),
            name("_filter", true, Some(area(data))),
            InventoryItem::Table(TableInfo { name: "Orders".into(), area: area(data), headers: 1, totals: 0, columns: Vec::new() }),
        ];
        let all = sections(items);
        let seen = |sections: &[Section]| sections.iter().map(|section| {
            (section.name.clone(), section.hidden, section.places.iter().map(|place| place.name.clone()).collect::<Vec<_>>())
        }).collect::<Vec<_>>();
        assert_eq!(seen(&all), [
            ("Data".into(), false, vec!["Orders".into(), "Sales".into()]),
            ("Report".into(), true, vec!["Sales chart".to_owned()]),
        ]);
        assert_eq!(seen(&found(all.clone(), " sales ")), [
            ("Data".into(), false, vec!["Sales".to_owned()]),
            ("Report".into(), true, vec!["Sales chart".to_owned()]),
        ]);
        assert_eq!(seen(&found(all.clone(), "DATA")), [("Data".into(), false, vec!["Orders".into(), "Sales".to_owned()])]);
        assert!(found(all, "nothing").is_empty());
    }
}
