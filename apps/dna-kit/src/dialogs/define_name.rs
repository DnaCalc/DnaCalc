//! Define Name (Formulas > Define Name, and the cell menu): Excel's New Name dialog over the
//! selection, defining one name in one edit.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Picks, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::address::quoted_sheet;
use calc_skin::grid::{Area, Key};
use calc_skin::{InventoryItem, InventoryKind, ModelChange, NameChange, NameScope, Provenance, RawValue, WorkbookCell, query};

pub const OPEN: &str = "classic.define-name";

const NAME: FieldId = "define-name.name";
const SCOPE: FieldId = "define-name.scope";
const COMMENT: FieldId = "define-name.comment";
const REFERS_TO: FieldId = "define-name.refers-to";

pub static FAMILY: Family = Family {
    id: "define-name",
    command: OPEN,
    label: "New Name",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| Spec {
        id: "define-name",
        title: "New Name",
        accept: "OK",
        tabs: vec![Tab {
            id: "define-name",
            label: "New Name",
            fields: vec![
                Field::new(NAME, "&Name:", Kind::Edit { max_length: 255 }),
                Field::new(SCOPE, "&Scope:", Kind::DropDown(Vec::new())),
                Field::new(COMMENT, "&Comment:", Kind::Multiline { max_length: 255 }),
                Field::new(REFERS_TO, "&Refers to:", Kind::Edit { max_length: 8_192 }).picks(Picks::Formula),
            ],
        }],
    },
    begin,
    poll,
    end: super::cell_read::end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

fn begin(session: Session, target: &Target) {
    let at = match target.areas.as_slice() {
        [Area(first, _)] => *first,
        _ => target.active,
    };
    let Key(slot, generation, row, column) = at;
    let mut areas = vec![Area(at, at)];
    if row > 1 {
        let above = Key(slot, generation, row - 1, column);
        areas.push(Area(above, above));
    }
    if column > 1 {
        let left = Key(slot, generation, row, column - 1);
        areas.push(Area(left, left));
    }
    super::cell_read::begin_areas(session, areas);
}

fn suggestion(target: &Target, cells: &[WorkbookCell]) -> Option<String> {
    let label = |cell: &WorkbookCell| {
        if !matches!(cell.shown.provenance, Provenance::Literal | Provenance::Calculated { .. }) {
            return None;
        }
        let RawValue::Text(units) = &cell.shown.value else { return None };
        let text = String::from_utf16(units).ok()?;
        let label = text.trim().replace(' ', "_");
        super::create_names::plain_header(&label).then_some(label)
    };
    // Excel proposes the row label beside B2:C3 even with a column
    // heading and text inside the selection (wck1, menu.xlsx).
    let left = match target.areas.as_slice() {
        [Area(first, last)] if first != last && first.3 > 1 => {
            let at = Key(first.0, first.1, first.2, first.3 - 1);
            cells.iter().find(|cell| cell.at == at).and_then(label)
        }
        _ => None,
    };
    let label = left.or_else(|| {
        let mut labels = cells.iter().filter_map(label);
        let only = labels.next()?;
        labels.next().is_none().then_some(only)
    })?;
    if label.len() > 255 || calc_skin::address::parse_address(&label).is_some() {
        return None;
    }
    let upper = label.to_ascii_uppercase();
    if matches!(upper.as_str(), "R" | "C" | "TRUE" | "FALSE")
        || upper.strip_prefix('R').and_then(|tail| tail.split_once('C'))
            .is_some_and(|(r, c)| r.bytes().chain(c.bytes()).all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some(label)
}

fn scope_value(scope: &NameScope) -> String {
    serde_json::to_string(scope).unwrap_or_default()
}

/// Excel opens New Name on workbook scope, referring to the selection: `=Sheet1!$B$2:$C$3`.
fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(book) = session.summary() else {
        return Live::Loading;
    };
    let worksheets: Vec<_> = book.sheets.into_iter().filter(|sheet| sheet.worksheet).collect();
    let Some(name) = worksheets.iter().find(|sheet| sheet.sheet == target.sheet).map(|sheet| sheet.name.clone()) else {
        return Live::Loading;
    };
    match super::cell_read::cells(session, target) {
        Live::Ready(cells) => {
            if let Some(label) = suggestion(target, &cells) {
                state.set_text(NAME, label);
            }
        }
        // A missing suggestion must not prevent typing a name.
        Live::Refused(_) => {}
        _ => return Live::Loading,
    }
    let mut choices = vec![Choice::new(scope_value(&NameScope::Workbook), "Workbook")];
    choices.extend(worksheets.into_iter().map(|sheet| Choice::new(scope_value(&NameScope::Sheet(sheet.sheet)), sheet.name)));
    state.set_choices(SCOPE, choices);
    state.set_choice(SCOPE, scope_value(&NameScope::Workbook));
    state.set_text(REFERS_TO, refers_to(&name, &target.areas));
    Live::Ready(())
}

fn refers_to(sheet: &str, areas: &[Area]) -> String {
    let sheet = quoted_sheet(sheet);
    let areas = areas.iter().map(|&area| format!("{sheet}!{}", super::absolute_area(area)));
    format!("={}", areas.collect::<Vec<_>>().join(","))
}

/// What Enter in the Name Box does: it goes to the address or name, and text that is neither names the selected cells.
/// The workbook gets the name, as from New Name. After an entry it waits until that entry has moved the active cell.
/// On a protected sheet it goes to any cell, whatever may be selected there, and a new name does nothing (dc-5m6h8).
pub fn enter_name_box(session: Session, text: String) {
    session.after_input(move || go_or_name(session, text));
}

fn go_or_name(session: Session, text: String) {
    let text = text.trim().to_owned();
    let mut characters = text.chars();
    let names = characters.next().is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '\\'))
        && characters.all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?'));
    let target = match Target::selection(session) {
        Ok(target) if names => target,
        _ => return session.go_to_typed(text),
    };
    // What is typed next goes into the cell this ends at.
    session.ask_once(query::Resolve { address: text.clone() }, session.before_next_input(move |answer: Result<calc_skin::Answer<_>, _>| {
        if let Ok(answer) = answer {
            return session.navigate(calc_skin::Target::Typed(answer.body));
        }
        if super::protection::sheet_protected(session) {
            return;
        }
        session.ask_once(query::Inventory { kinds: vec![InventoryKind::Names] }, session.before_next_input(move |answer: Result<calc_skin::Answer<Vec<InventoryItem>>, _>| {
            let taken = answer.is_ok_and(|answer| answer.body.iter().any(|item| {
                matches!(item, InventoryItem::Name { name, .. } if calc_skin::names::defined_names_equal(name, &text))
            }));
            let sheet = session.summary().and_then(|book| {
                book.sheets.into_iter().find(|sheet| sheet.sheet == target.sheet && sheet.worksheet).map(|sheet| sheet.name)
            });
            match sheet {
                Some(sheet) if !taken => {
                    let change = NameChange::Define { name: text, formula: refers_to(&sheet, &target.areas), comment: None };
                    session.submit(target.batch("Define Name", ModelChange::Name { scope: NameScope::Workbook, change }));
                }
                // The name is there and stands for no cells: the workbook says so.
                _ => session.go_to(text),
            }
        }));
    }));
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let name = state.text(NAME).trim();
    if name.is_empty() {
        return Err("The name that you entered is not valid.".into());
    }
    let formula = state.text(REFERS_TO).trim();
    if formula.is_empty() {
        return Err("Enter what the name refers to.".into());
    }
    let formula = if formula.starts_with('=') { formula.to_owned() } else { format!("={formula}") };
    let scope: NameScope = state.choice(SCOPE).and_then(|value| serde_json::from_str(value).ok()).unwrap_or(NameScope::Workbook);
    let comment = state.text(COMMENT);
    let change = NameChange::Define {
        name: name.to_owned(),
        formula,
        comment: (!comment.is_empty()).then(|| comment.to_owned()),
    };
    Ok(Commit::Edit(target.batch("Define Name", ModelChange::Name { scope, change })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::Sheet;
    use calc_skin::{Change, Revision, WorkbookId};

    fn target(areas: Vec<Area>) -> Target {
        Target { workbook: WorkbookId(1), revision: Revision(3), sheet: Sheet(0, 1), active: areas[0].0, areas }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn refers_to_names_each_area_on_its_quoted_sheet() {
        let at = |row, column| Key(0, 1, row, column);
        assert_eq!(refers_to("Sheet1", &[Area(at(2, 2), at(2, 2))]), "=Sheet1!$B$2");
        assert_eq!(
            refers_to("Q2 Data", &[Area(at(2, 2), at(3, 3)), Area(at(5, 1), at(5, 1))]),
            "='Q2 Data'!$B$2:$C$3,'Q2 Data'!$A$5"
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn ok_defines_the_typed_name_in_the_chosen_scope() {
        let at = |row, column| Key(0, 1, row, column);
        let target = target(vec![Area(at(2, 2), at(3, 3))]);
        let mut state = State::new((FAMILY.spec)(&target), []);
        state.set_choices(SCOPE, vec![
            Choice::new(scope_value(&NameScope::Workbook), "Workbook"),
            Choice::new(scope_value(&NameScope::Sheet(Sheet(0, 1))), "Sheet1"),
        ]);
        state.set_choice(SCOPE, scope_value(&NameScope::Workbook));
        state.set_text(REFERS_TO, "=Sheet1!$B$2:$C$3");
        state.settle();
        assert_eq!(commit(&state, &target), Err("The name that you entered is not valid.".into()));
        state.set_text(NAME, " Revenue ");
        let Ok(Commit::Edit(batch)) = commit(&state, &target) else { panic!("an edit") };
        assert_eq!(batch.label.as_deref(), Some("Define Name"));
        assert_eq!(batch.base, Some(Revision(3)));
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::Name {
                scope: NameScope::Workbook,
                change: NameChange::Define { name: "Revenue".into(), formula: "=Sheet1!$B$2:$C$3".into(), comment: None },
            })]
        );
        state.set_choice(SCOPE, scope_value(&NameScope::Sheet(Sheet(0, 1))));
        state.set_text(REFERS_TO, "Sheet1!$A$1");
        let Ok(Commit::Edit(batch)) = commit(&state, &target) else { panic!("an edit") };
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::Name {
                scope: NameScope::Sheet(Sheet(0, 1)),
                change: NameChange::Define { name: "Revenue".into(), formula: "=Sheet1!$A$1".into(), comment: None },
            })]
        );
    }
}
