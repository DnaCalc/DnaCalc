//! View > Navigation: the worksheets of the workbook, each with its tables, PivotTables, names, charts and pictures.
//! Microsoft describes it in "Use the Navigation pane in Excel" (support.microsoft.com). A click goes to the thing.

use calc_skin::{InventoryItem, InventoryKind, SheetVisibility, SourceRef, Target, grid::{Area, Sheet}, query};
use dna_kit::{
    Live, Session, ViewCommand,
    commands::StateBinding,
    note_display::NoteDisplay,
    pane_form::{self, Control, Event, Kind, Pane, Room, SEARCH_HEIGHT, TreeRow, Value, mark},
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

const LIST: &str = "list";

fn sheet_row(sheet: Sheet) -> String {
    format!("sheet {} {}", sheet.0, sheet.1)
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
    let listed = Memo::new(move |_| match inventory.at(Some(asked.clone())) {
        Live::Ready(answer) => {
            let found = text.with(|text| found(sections(answer.body), text));
            if found.is_empty() { Err("Nothing in this workbook has that name.".to_owned()) } else { Ok(found) }
        }
        Live::Refused(reason) => Err(dna_kit::refusal_text(reason)),
        _ => Err("Reading the workbook…".to_owned()),
    });
    let body = move |room: Room| {
        let [label, search] = text.with(|text| pane_form::search(text, "Search the workbook", "navigation-search", room, room.top));
        let top = room.top + SEARCH_HEIGHT;
        let list = listed.with(|listed| match listed {
            Err(words) => pane_form::words("words", words.clone(), room, top),
            Ok(sections) => {
                // What a search found is shown at once.
                let searching = text.with(|text| !text.trim().is_empty());
                let active = session.active().map(|at| Sheet(at.0, at.1));
                let place = pane_form::Place { x: room.left, y: top, w: room.width, h: (room.height - SEARCH_HEIGHT).max(60.) };
                Control {
                    tree: open.with(|open| rows(sections, |sheet| searching || open.contains(&sheet), active)),
                    ..Control::new(LIST, Kind::Tree { checks: false }, place)
                }
            }
        });
        vec![label, search, list]
    };
    let on_event = move |event: Event| match event {
        Event::Changed { value: Value::Text(now), .. } => text.set(now),
        Event::Expanded { row, open: now, .. } => {
            let sheet = listed.with_untracked(|listed| {
                listed.as_ref().ok()?.iter().map(|section| section.sheet).find(|sheet| sheet_row(*sheet) == row)
            });
            if let Some(sheet) = sheet {
                open.update(|open| if now { open.push(sheet) } else { open.retain(|held| *held != sheet) });
            }
        }
        Event::Chosen { row, .. } => {
            let target = listed.with_untracked(|listed| target(listed.as_ref().ok()?, &row));
            if let Some(target) = target {
                session.navigate(target);
                focus_grid(session);
            }
        }
        _ => {}
    };
    let close = Callback::new(move |()| toggle(session));
    pane_form::pane(session, Pane { component: "navigation", title: "Navigation", close, dropped: None }, body, on_event, |_, _| false)
}

/// The rows of the list: each worksheet, and below it what stands on it.
fn rows(sections: &[Section], open: impl Fn(Sheet) -> bool, active: Option<Sheet>) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    for Section { sheet, name, hidden, places } in sections {
        let mut marks = vec![mark("data-navigation-sheet", name)];
        marks.extend((active == Some(*sheet)).then(|| mark("aria-current", "true")));
        marks.extend(hidden.then(|| mark("title", "This worksheet is hidden.")));
        let row = TreeRow { enabled: !hidden, checked: Some(false), ..TreeRow::default() };
        rows.push(TreeRow {
            id: sheet_row(*sheet),
            text: name.clone(),
            detail: if *hidden { "Hidden".to_owned() } else { String::new() },
            open: open(*sheet),
            marks,
            ..row.clone()
        });
        rows.extend(places.iter().enumerate().map(|(at, place)| TreeRow {
            id: format!("{} {at}", sheet_row(*sheet)),
            text: place.name.clone(),
            level: 1,
            detail: place.kind.to_owned(),
            open: true,
            marks: vec![mark("data-navigation-place", &place.name), mark("data-kind", place.kind)],
            ..row.clone()
        }));
    }
    rows
}

/// Where a click on a row goes.
fn target(sections: &[Section], row: &str) -> Option<Target> {
    sections.iter().find_map(|section| {
        let place = row.strip_prefix(&sheet_row(section.sheet))?;
        if place.is_empty() {
            return Some(Target::Sheet(section.sheet));
        }
        let at = place.strip_prefix(' ')?.parse::<usize>().ok()?;
        section.places.get(at).map(|place| Target::Source(place.target.clone()))
    })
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
            InventoryItem::Table(TableInfo { name: "Orders".into(), area: area(data), headers: 1, totals: 0, columns: Vec::new(), id: 0, column_ids: Vec::new(), calculated: Vec::new(), empty: false }),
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
        assert!(found(all.clone(), "nothing").is_empty());
        let listed = rows(&all, |sheet| sheet == data, Some(data));
        let shown = listed.iter().map(|row| (row.text.as_str(), row.level, row.open, row.enabled, row.detail.as_str())).collect::<Vec<_>>();
        assert_eq!(shown, [
            ("Data", 0, true, true, ""), ("Orders", 1, true, true, "Table"), ("Sales", 1, true, true, "Name"),
            ("Report", 0, false, false, "Hidden"), ("Sales chart", 1, true, false, "Chart"),
        ]);
        assert_eq!(target(&all, &listed[3].id), Some(Target::Sheet(report)));
        assert_eq!(target(&all, &listed[2].id), Some(Target::Source(SourceRef::Cells { sheet: data, areas: vec![area(data)] })));
    }
}
