//! Go To and Go To Special: Excel's F5 dialog and the dialog its Special button opens.
//!
//! Go To lists the workbook's names and the places Go To was last used from, takes any
//! reference or name, and moves the selection there. Go To Special selects the cells of one
//! kind inside the selection, or on the sheet when one cell is selected.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, Session};
use calc_skin::{InventoryItem, InventoryKind, SpecialCells, ValueKinds, query};
use leptos::prelude::*;

pub const GO_TO: &str = "classic.go-to";
pub const GO_TO_SPECIAL: &str = "classic.go-to-special";
/// The grid owns object selection, including which worksheet objects it can display.
pub const SELECT_OBJECTS: &str = "grid.go-to-objects";

const LIST: FieldId = "go-to.list";
const REFERENCE: FieldId = "go-to.reference";
const SPECIAL: FieldId = "go-to.special";
/// How many earlier places the list keeps, as Excel's does.
const KEPT: usize = 4;

pub static FAMILY: Family = Family {
    id: "go-to",
    command: GO_TO,
    label: "Go To",
    chords: &["F5", "Ctrl+G"],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "go-to",
        title: "Go To",
        accept: "OK",
        tabs: vec![Tab {
            id: "go-to",
            label: "Go To",
            fields: vec![
                Field::new(LIST, "&Go to:", Kind::List(Vec::new(), 8)).accepts(),
                Field::new(REFERENCE, "&Reference:", Kind::Edit { max_length: 255 }).begins(),
                Field::new(SPECIAL, "&Special...", Kind::Button),
            ],
        }],
    },
    begin,
    poll,
    end,
    enabled: Family::always,
    shown: Family::always,
    changed: |state, id| {
        // Choosing a place in the list writes it in the Reference box.
        if id == LIST
            && let Some(place) = state.choice(LIST).map(str::to_owned)
        {
            state.set_text(REFERENCE, place);
        }
    },
    press: Family::unlinked,
    act: |session, _, id| {
        // Special closes Go To and opens the second dialog over the same selection.
        if id == SPECIAL {
            crate::dialog::close(session);
            let _ = session.command(GO_TO_SPECIAL);
        }
    },
    commit: |state, _| {
        let reference = state.text(REFERENCE).trim();
        if reference.is_empty() {
            return Err("Enter a reference or a name to go to.".into());
        }
        Ok(Commit::GoTo(reference.to_owned()))
    },
    done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Places {
    names: RwSignal<Option<dna_skin_runtime::client::Watch<query::Inventory>>>,
    /// Where Go To was used from, most recent first.
    earlier: RwSignal<Vec<String>>,
}

fn begin(session: Session, _: &Target) {
    end(session);
    let watch = session.watch(query::Inventory { kinds: vec![InventoryKind::Names] });
    session.local::<Places>().names.set(Some(watch));
}

fn end(session: Session) {
    let places = session.local::<Places>();
    if let Some(watch) = places.names.get_untracked() {
        session.unwatch(watch);
    }
    places.names.set(None);
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let places = session.local::<Places>();
    let Some(watch) = places.names.get() else {
        return Live::Idle;
    };
    match session.read(watch) {
        Live::Ready(answer) => {
            let sheet = untrack(|| sheet_name(session, target));
            let mut list: Vec<String> = places.earlier.get_untracked()
                .iter()
                .map(|place| on_sheet(place, sheet.as_deref()).to_owned())
                .collect();
            // Excel 16.0.20729 starts the box with the place that Go To was last used from, without its dollar signs.
            if let Some(last) = list.first() {
                state.set_text(REFERENCE, without_anchors(last));
            }
            let mut names: Vec<String> = answer
                .body
                .iter()
                .filter_map(|item| match item {
                    InventoryItem::Name { name, hidden: false, .. } => Some(name.clone()),
                    _ => None,
                })
                .collect();
            names.sort_by_key(|name: &String| name.to_lowercase());
            names.dedup();
            list.extend(names);
            state.set_choices(LIST, list.into_iter().map(|place| Choice::new(place.clone(), place)).collect());
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

fn column(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        letters.push(char::from(b'A' + ((column - 1) % 26) as u8));
        column = (column - 1) / 26;
    }
    letters.into_iter().rev().collect()
}

/// The place a selection is, as the Go to list writes it: `Sheet1!$B$2:$C$3`.
pub fn place(sheet: &str, target: &Target) -> String {
    let area = target.areas[0];
    let corner = |key: calc_skin::grid::Key| format!("${}${}", column(key.3), key.2);
    let cells = if area.0 == area.1 { corner(area.0) } else { format!("{}:{}", corner(area.0), corner(area.1)) };
    format!("{}!{cells}", calc_skin::address::quoted_sheet(sheet))
}

/// `place` without its sheet when that is the sheet that shows, as Excel's list writes it.
fn on_sheet<'a>(place: &'a str, sheet: Option<&str>) -> &'a str {
    match place.rsplit_once('!') {
        Some((named, cells)) if sheet.is_some_and(|sheet| calc_skin::address::quoted_sheet(sheet) == named) => cells,
        _ => place,
    }
}

/// `place` with its cells relative. A dollar sign in the sheet's name stays.
fn without_anchors(place: &str) -> String {
    match place.rsplit_once('!') {
        Some((sheet, cells)) => format!("{sheet}!{}", cells.replace('$', "")),
        None => place.replace('$', ""),
    }
}

fn sheet_name(session: Session, target: &Target) -> Option<String> {
    session.summary()?.sheets.into_iter().find(|sheet| sheet.sheet == target.sheet).map(|sheet| sheet.name)
}

/// After Go To moved the selection: the place it was used from heads the list next time.
fn done(session: Session, target: &Target, commit: &Commit) {
    if !matches!(commit, Commit::GoTo(_)) {
        return;
    }
    let Some(sheet) = sheet_name(session, target) else {
        return;
    };
    let from = place(&sheet, target);
    session.local::<Places>().earlier.update(|earlier| {
        earlier.retain(|known| *known != from);
        earlier.insert(0, from);
        earlier.truncate(KEPT);
    });
}

const SELECT: FieldId = "special.select";
const LEVELS: FieldId = "special.levels";
const WHICH: FieldId = "special.which";
const KINDS: [(FieldId, &str); 4] = [
    ("special.numbers", "N&umbers"),
    ("special.text", "Te&xt"),
    ("special.logicals", "Lo&gicals"),
    ("special.errors", "&Errors"),
];

/// The Objects request runs after Special closes. An empty sheet gets a modal acknowledgement.
pub fn no_objects(session: Session) {
    static EMPTY: Family = Family {
        id: "no-objects",
        command: SELECT_OBJECTS,
        label: "No objects found.",
        spec: |_| Spec {
            id: "no-objects",
            title: calc_identity::THIS.name,
            accept: "OK",
            tabs: vec![Tab {
                id: "objects",
                label: "Objects",
                fields: vec![Field::new("objects.message", "No objects found.", Kind::Note)],
            }],
        },
        poll: Family::ready,
        enabled: Family::always,
        commit: |_, _| Ok(Commit::Nothing),
        ..SPECIAL_FAMILY
    };
    let reason = calc_skin::Refusal::Invalid { reason: "No worksheet objects".into() };
    if crate::dialog::open(session).is_none()
        && crate::dialog::open_with_target(session, &EMPTY, || Target::selection(session)).is_ok()
    {
        session.refuse_in_dialog(reason);
    } else {
        session.refuse(reason);
    }
}

pub static SPECIAL_FAMILY: Family = Family {
    id: "go-to-special",
    command: GO_TO_SPECIAL,
    label: "Go To Special",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| {
        let mut fields = vec![Field::new(SELECT, "Select", Kind::Options(vec![
            Choice::new("notes", "&Notes"),
            Choice::new("constants", "C&onstants"),
            Choice::new("formulas", "&Formulas"),
            Choice::new("blanks", "Blan&ks"),
            Choice::new("current-region", "Current &region"),
            Choice::new("current-array", "Current &array"),
            Choice::new("objects", "O&bjects"),
            Choice::new("row-differences", "Ro&w differences"),
            Choice::new("column-differences", "Colu&mn differences"),
            Choice::new("precedents", "&Precedents"),
            Choice::new("dependents", "&Dependents"),
            Choice::new("last-cell", "La&st cell"),
            Choice::new("visible", "Visible cells onl&y"),
            Choice::new("conditional-formats", "Condi&tional formats"),
            Choice::new("data-validation", "Data &validation"),
        ]))];
        fields.extend(KINDS.iter().map(|(id, label)| Field::new(id, label, Kind::Check).in_group("Constants and Formulas")));
        fields.push(Field::new(LEVELS, "", Kind::Options(vec![
            Choice::new("direct", "D&irect only"),
            Choice::new("all", "A&ll levels"),
        ])).in_group("Precedents and Dependents"));
        fields.push(Field::new(WHICH, "", Kind::Options(vec![
            Choice::new("all", "All"),
            Choice::new("same", "Same"),
        ])).in_group("Conditional formats and Data validation"));
        Spec {
            id: "go-to-special",
            title: "Go To Special",
            accept: "OK",
            tabs: vec![Tab { id: "special", label: "Go To Special", fields }],
        }
    },
    begin: Family::no_read,
    poll: |_, _, state| {
        defaults(state);
        Live::Ready(())
    },
    end: Family::no_end,
    enabled: |state, id| match id {
        LEVELS => matches!(state.choice(SELECT), Some("precedents" | "dependents")),
        WHICH => matches!(state.choice(SELECT), Some("conditional-formats" | "data-validation")),
        id if KINDS.iter().any(|(kind, _)| *kind == id) => matches!(state.choice(SELECT), Some("constants" | "formulas")),
        _ => true,
    },
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    commit: |state, target| {
        let kind = special(state).ok_or("Choose what to select.")?;
        Ok(Commit::SelectSpecial { areas: target.areas.clone(), active: target.active, kind })
    },
    done: Family::no_done,
    modal: true,
};

/// Excel opens Go To Special on Notes, with the four value kinds ticked.
fn defaults(state: &mut State) {
    state.set_choice(SELECT, "notes");
    for (id, _) in KINDS {
        state.set_flag(id, true);
    }
    state.set_choice(LEVELS, "direct");
    state.set_choice(WHICH, "all");
}

/// The option the dialog holds.
pub fn special(state: &State) -> Option<SpecialCells> {
    let kinds = ValueKinds {
        numbers: state.flag("special.numbers") == Some(true),
        text: state.flag("special.text") == Some(true),
        logicals: state.flag("special.logicals") == Some(true),
        errors: state.flag("special.errors") == Some(true),
    };
    let all_levels = state.choice(LEVELS) == Some("all");
    let same = state.choice(WHICH) == Some("same");
    Some(match state.choice(SELECT)? {
        "notes" => SpecialCells::Notes,
        "constants" => SpecialCells::Constants(kinds),
        "formulas" => SpecialCells::Formulas(kinds),
        "blanks" => SpecialCells::Blanks,
        "current-region" => SpecialCells::CurrentRegion,
        "current-array" => SpecialCells::CurrentArray,
        "objects" => SpecialCells::Objects,
        "row-differences" => SpecialCells::RowDifferences,
        "column-differences" => SpecialCells::ColumnDifferences,
        "precedents" => SpecialCells::Precedents { all_levels },
        "dependents" => SpecialCells::Dependents { all_levels },
        "last-cell" => SpecialCells::LastCell,
        "visible" => SpecialCells::VisibleCellsOnly,
        "conditional-formats" => SpecialCells::ConditionalFormats { same },
        "data-validation" => SpecialCells::DataValidation { same },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Revision, WorkbookId};

    fn target(first: (u32, u32), last: (u32, u32)) -> Target {
        Target {
            workbook: WorkbookId(1),
            revision: Revision(0),
            sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, first.0, first.1), Key(0, 1, last.0, last.1))],
            active: Key(0, 1, first.0, first.1),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn go_to_takes_a_reference_and_a_listed_place_fills_the_box() {
        let target = target((2, 2), (3, 30));
        let mut state = State::new((FAMILY.spec)(&target), []);
        state.set_choices(LIST, vec![Choice::new("Sheet1!$A$1", "Sheet1!$A$1"), Choice::new("Rates", "Rates")]);
        state.settle();
        assert_eq!((FAMILY.commit)(&state, &target), Err("Enter a reference or a name to go to.".into()));
        state.set_choice(LIST, "Rates");
        (FAMILY.changed)(&mut state, LIST);
        assert_eq!(state.text(REFERENCE), "Rates");
        assert_eq!((FAMILY.commit)(&state, &target), Ok(Commit::GoTo("Rates".into())));
        state.set_text(REFERENCE, "  d7:e9 ");
        assert_eq!((FAMILY.commit)(&state, &target), Ok(Commit::GoTo("d7:e9".into())));
        assert_eq!(place("Sheet1", &target), "Sheet1!$B$2:$AD$3");
        assert_eq!(on_sheet("Sheet1!$B$2", Some("Sheet1")), "$B$2");
        assert_eq!(on_sheet("Sheet1!$B$2", Some("Sheet2")), "Sheet1!$B$2");
        assert_eq!(on_sheet("Rates", Some("Sheet1")), "Rates");
        assert_eq!(without_anchors("$B$2:$C$3"), "B2:C3");
        assert_eq!(without_anchors("'US$ plan'!$B$2"), "'US$ plan'!B2");
        assert_eq!(place("Q1 plan", &self::target((1, 1), (1, 1))), "'Q1 plan'!$A$1");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn go_to_special_opens_on_notes_and_commits_the_chosen_kind_with_its_options() {
        let target = target((1, 1), (9, 4));
        let mut state = State::new((SPECIAL_FAMILY.spec)(&target), []);
        defaults(&mut state);
        state.settle();
        let Kind::Options(options) = &state.field(SELECT).unwrap().kind else { panic!("option buttons") };
        assert_eq!(options.len(), 15);
        assert_eq!(special(&state), Some(SpecialCells::Notes));
        assert!(!(SPECIAL_FAMILY.enabled)(&state, "special.numbers"));
        state.set_choice(SELECT, "formulas");
        assert!((SPECIAL_FAMILY.enabled)(&state, "special.numbers") && !(SPECIAL_FAMILY.enabled)(&state, LEVELS));
        state.set_flag("special.text", false);
        state.set_flag("special.logicals", false);
        assert_eq!(
            special(&state),
            Some(SpecialCells::Formulas(ValueKinds { numbers: true, text: false, logicals: false, errors: true }))
        );
        state.set_choice(SELECT, "dependents");
        state.set_choice(LEVELS, "all");
        assert_eq!(special(&state), Some(SpecialCells::Dependents { all_levels: true }));
        state.set_choice(SELECT, "data-validation");
        state.set_choice(WHICH, "same");
        assert_eq!((SPECIAL_FAMILY.commit)(&state, &target), Ok(Commit::SelectSpecial {
            areas: target.areas.clone(),
            active: target.active,
            kind: SpecialCells::DataValidation { same: true },
        }));
    }
}
