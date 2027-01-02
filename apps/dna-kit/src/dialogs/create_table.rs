//! Create Table (`Ctrl+T`, `Ctrl+L`): Excel asks whether the table has headers, then makes the table
//! over the selected range, or over the current region of a single cell. The box for the name is of Excel 16.0.20729.

use crate::dialog::{Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::{Live, Session, Watch};
use calc_skin::grid::Area;
use calc_skin::names::defined_names_equal;
use calc_skin::{InventoryItem, InventoryKind, ModelChange, SpecialCells, TableInfo, query};
use leptos::prelude::*;

pub const OPEN: &str = "classic.create-table";

const RANGE: FieldId = "create-table.range";
const NAME: FieldId = "create-table.name";
const HEADERS: FieldId = "create-table.headers";
/// Never shown: the style that Format as Table was asked for.
const STYLE: FieldId = "create-table.style";

#[derive(Clone, Copy, Default)]
struct Style(RwSignal<Option<String>>);

/// Asks for the range of a new table that will have `style`.
pub fn open_with(session: Session, style: String) -> Result<(), String> {
    session.local::<Style>().0.set(Some(style));
    session.command(OPEN).map_err(|error| {
        session.local::<Style>().0.set(None);
        session.command_error(&error)
    })
}

pub static FAMILY: Family = Family {
    id: "create-table",
    command: OPEN,
    label: "Create Table",
    chords: &["Ctrl+T", "Ctrl+L"],
    when: "mode:ready && writable",
    target: one_area,
    spec: |_| Spec {
        id: "create-table",
        title: "Create Table",
        accept: "OK",
        tabs: vec![Tab {
            id: "create-table",
            label: "Create Table",
            fields: vec![
                Field::new(RANGE, "&Where is the data for your table?", Kind::Edit { max_length: 255 }).picks(Picks::Cells),
                Field::new(NAME, "What is the &name of your table?", Kind::Edit { max_length: 255 }),
                Field::new(HEADERS, "&My table has headers", Kind::Check),
                Field::new(STYLE, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin,
    poll,
    end: |session| {
        session.local::<Style>().0.set(None);
        unwatch(session);
    },
    enabled: Family::always,
    shown: |_, field| field != STYLE,
    changed: Family::unlinked,
    press: Family::unlinked,
    commit,
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

/// The range around a single cell.
#[derive(Clone, Copy, Default)]
struct Around(RwSignal<Option<Watch<query::SpecialCellsOf>>>);

/// The names that tables and cells have already.
#[derive(Clone, Copy, Default)]
struct Names(RwSignal<Option<Watch<query::Inventory>>>);

fn begin(session: Session, target: &Target) {
    unwatch(session);
    let watch = session.watch(query::SpecialCellsOf {
        areas: target.areas.clone(), active: target.active, kind: SpecialCells::CurrentRegion,
    });
    session.local::<Around>().0.set(Some(watch));
    let names = session.watch(query::Inventory { kinds: vec![InventoryKind::Tables, InventoryKind::Names] });
    session.local::<Names>().0.set(Some(names));
}

fn unwatch(session: Session) {
    let around = session.local::<Around>().0;
    if let Some(watch) = around.get_untracked() {
        session.unwatch(watch);
    }
    around.set(None);
    let names = session.local::<Names>().0;
    if let Some(watch) = names.get_untracked() {
        session.unwatch(watch);
    }
    names.set(None);
}

/// The first of Table1, Table2 and so on that nothing in the workbook is called.
fn free_name(taken: &[InventoryItem]) -> String {
    let taken = |name: &str| taken.iter().any(|item| match item {
        InventoryItem::Table(TableInfo { name: own, .. }) | InventoryItem::Name { name: own, .. } => defined_names_equal(own, name),
        _ => false,
    });
    (1..).map(|n| format!("Table{n}")).find(|name| !taken(name)).expect("an unused name")
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Around>().0.get() else { return Live::Loading };
    let area = match session.read(watch) {
        Live::Ready(answer) => answer.body.areas.first().copied().unwrap_or(target.areas[0]),
        // Empty cells, for one, make a table too.
        Live::Refused(_) => target.areas[0],
        _ => return Live::Loading,
    };
    let Some(names) = session.local::<Names>().0.get() else { return Live::Loading };
    match session.read(names) {
        Live::Ready(answer) => state.set_text(NAME, free_name(&answer.body)),
        // The workbook then chooses the name.
        Live::Refused(_) => {}
        _ => return Live::Loading,
    }
    state.set_text(STYLE, session.local::<Style>().0.get_untracked().unwrap_or_default());
    // A range that was selected stays as it is.
    let one = target.areas[0].0 == target.areas[0].1;
    state.set_text(RANGE, absolute(if one { area } else { target.areas[0] }));
    state.set_flag(HEADERS, true);
    Live::Ready(())
}

/// Excel acts on one rectangle: several areas get its "multiple selections" refusal.
fn one_area(session: Session) -> Result<Target, String> {
    let target = Target::selection(session)?;
    if target.areas.len() != 1 {
        return Err("This command cannot be used on multiple selections.".into());
    }
    Ok(target)
}

/// The range as Excel shows it in the dialog: `$A$1:$B$3`.
fn absolute(area: Area) -> String {
    super::absolute_area(area)
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let selected = super::parse_range(state.text(RANGE), target.sheet).ok_or("The reference is not valid.")?;
    let headers = state.flag(HEADERS) == Some(true);
    let style = Some(state.text(STYLE).to_owned()).filter(|style| !style.is_empty());
    let name = Some(state.text(NAME).trim().to_owned()).filter(|name| !name.is_empty());
    Ok(Commit::Edit(target.batch("Create Table", ModelChange::CreateTable { selected, headers, style, name })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    fn target() -> Target {
        Target {
            workbook: WorkbookId(1),
            revision: Revision(3),
            sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 2, 2), Key(0, 1, 4, 3))],
            active: Key(0, 1, 2, 2),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn range_field_and_headers_choose_the_table() {
        let mut state = State::new((FAMILY.spec)(&target()), []);
        state.set_text(RANGE, absolute(target().areas[0]));
        state.set_flag(HEADERS, true);
        state.settle();
        assert_eq!(state.text(RANGE), "$B$2:$C$4");
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::CreateTable { selected: target().areas[0], headers: true, style: None, name: None })]
        );
        assert_eq!(batch.label.as_deref(), Some("Create Table"));
        // Unticked headers and a typed range, upside down and without the equals sign.
        state.set_flag(HEADERS, false);
        state.set_text(RANGE, "D6:$A$5");
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::CreateTable {
                selected: Area(Key(0, 1, 5, 1), Key(0, 1, 6, 4)),
                headers: false,
                style: None,
                name: None,
            })]
        );
        state.set_text(NAME, " Sales ");
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert!(matches!(&batch.changes[0], Change::Model(ModelChange::CreateTable { name: Some(name), .. }) if name == "Sales"));
        state.set_text(RANGE, "Sheet2!A1");
        assert!(commit(&state, &target()).is_err());
    }
}
