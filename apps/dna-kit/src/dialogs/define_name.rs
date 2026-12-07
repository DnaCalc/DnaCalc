//! Define Name (Formulas > Define Name, and the cell menu): Excel's New Name dialog over the
//! selection, defining one name in one edit.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::address::{column_letters, quoted_sheet};
use calc_skin::grid::{Area, Key};
use calc_skin::{ModelChange, NameChange, NameScope};

pub const OPEN: &str = "classic.define-name";

const NAME: FieldId = "define-name.name";
const SCOPE: FieldId = "define-name.scope";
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
                Field::new(REFERS_TO, "&Refers to:", Kind::Edit { max_length: 8_192 }),
            ],
        }],
    },
    begin: Family::no_read,
    poll,
    end: Family::no_end,
    enabled: Family::always,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    custom: Family::no_custom,
    act: Family::no_act,
    commit,
    done: Family::no_done,
    modal: true,
};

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
    let mut choices = vec![Choice::new(scope_value(&NameScope::Workbook), "Workbook")];
    choices.extend(worksheets.into_iter().map(|sheet| Choice::new(scope_value(&NameScope::Sheet(sheet.sheet)), sheet.name)));
    state.set_choices(SCOPE, choices);
    state.set_choice(SCOPE, scope_value(&NameScope::Workbook));
    state.set_text(REFERS_TO, refers_to(&name, &target.areas));
    Live::Ready(())
}

fn refers_to(sheet: &str, areas: &[Area]) -> String {
    let sheet = quoted_sheet(sheet);
    let cell = |at: Key| format!("${}${}", column_letters(at.3), at.2);
    let areas = areas.iter().map(|&Area(first, last)| if first == last {
        format!("{sheet}!{}", cell(first))
    } else {
        format!("{sheet}!{}:{}", cell(first), cell(last))
    });
    format!("={}", areas.collect::<Vec<_>>().join(","))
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
    let change = NameChange::Define { name: name.to_owned(), formula };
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
                change: NameChange::Define { name: "Revenue".into(), formula: "=Sheet1!$B$2:$C$3".into() },
            })]
        );
        state.set_choice(SCOPE, scope_value(&NameScope::Sheet(Sheet(0, 1))));
        state.set_text(REFERS_TO, "Sheet1!$A$1");
        let Ok(Commit::Edit(batch)) = commit(&state, &target) else { panic!("an edit") };
        assert_eq!(
            batch.changes,
            vec![Change::Model(ModelChange::Name {
                scope: NameScope::Sheet(Sheet(0, 1)),
                change: NameChange::Define { name: "Revenue".into(), formula: "=Sheet1!$A$1".into() },
            })]
        );
    }
}
