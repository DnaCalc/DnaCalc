//! Excel's Custom Lists dialog: the lists the fill handle continues.
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::{Live, fill_lists};
use calc_skin::WorkbookCell;

pub const OPEN: &str = "classic.custom-lists";
const LISTS: FieldId = "custom-lists.lists";
const ENTRIES: FieldId = "custom-lists.entries";
const ADD: FieldId = "custom-lists.add";
const DELETE: FieldId = "custom-lists.delete";
const IMPORT: FieldId = "custom-lists.import";
/// Never shown: the lists the selected cells hold.
const SELECTED: FieldId = "custom-lists.selected";
const NEW: &str = "new";
const BUILT_IN: &str = "built-in ";
/// Between the entries of one list in a choice's value, and between lists.
const ENTRY: char = '\n';
const LIST: char = '\u{1f}';

pub static FAMILY: Family = Family {
    id: "custom-lists",
    command: OPEN,
    label: "Edit Custom Lists",
    chords: &[],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| Spec {
        id: "custom-lists",
        title: "Custom Lists",
        accept: "OK",
        tabs: vec![Tab {
            id: "custom-lists",
            label: "Custom Lists",
            fields: vec![
                Field::new(LISTS, "Custom &lists:", Kind::List(Vec::new(), 10)),
                Field::new(
                    ENTRIES,
                    "List &entries (one on each line):",
                    Kind::Multiline { max_length: 2000 },
                ),
                Field::new(ADD, "&Add", Kind::Button),
                Field::new(DELETE, "&Delete", Kind::Button),
                Field::new(IMPORT, "I&mport from the selected cells", Kind::Button),
                Field::new(SELECTED, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: |session, target| super::cell_read::begin_areas(session, target.areas.clone()),
    poll: |session, target, state| match super::cell_read::cells(session, target) {
        Live::Ready(cells) => {
            show(state, &fill_lists::own(session), NEW);
            let selected = in_cells(&cells)
                .iter()
                .map(|list| list.join("\n"))
                .collect::<Vec<_>>();
            state.set_text(SELECTED, selected.join("\u{1f}"));
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    },
    end: super::cell_read::end,
    enabled: |state, id| match id {
        DELETE => own_choice(state).is_some(),
        ADD | ENTRIES => state
            .choice(LISTS)
            .is_some_and(|value| !value.starts_with(BUILT_IN)),
        IMPORT => !state.text(SELECTED).is_empty(),
        _ => true,
    },
    shown: |_, id| id != SELECTED,
    changed: |state, id| {
        if id == LISTS {
            let value = state.choice(LISTS).unwrap_or(NEW);
            let entries = if value == NEW {
                ""
            } else {
                value.strip_prefix(BUILT_IN).unwrap_or(value)
            }
            .to_owned();
            state.set_text(ENTRIES, entries);
        }
    },
    press: |state, id| match id {
        ADD => {
            if let Err(message) = add(state) {
                state.message = Some(message);
            }
        }
        DELETE => {
            if let Some(chosen) = own_choice(state) {
                let mut lists = own(state);
                lists.retain(|list| list.join("\n") != chosen);
                show(state, &lists, NEW);
            }
        }
        IMPORT => {
            let mut lists = own(state);
            let selected = state.text(SELECTED).to_owned();
            for text in selected.split(LIST) {
                match entries(text) {
                    Ok(list) if !lists.contains(&list) => lists.push(list),
                    Ok(_) => {}
                    Err(message) => return state.message = Some(message),
                }
            }
            show(state, &lists, selected.rsplit(LIST).next().unwrap_or(NEW));
        }
        _ => {}
    },
    act: Family::no_act,
    custom: Family::no_custom,
    commit: |state, _| {
        // OK also takes entries that were typed and not added yet, as in Excel.
        let mut state = state.clone();
        if !state.text(ENTRIES).trim().is_empty()
            && state
                .choice(LISTS)
                .is_some_and(|value| !value.starts_with(BUILT_IN))
        {
            add(&mut state)?;
        }
        Ok(if state.list_changed(LISTS) {
            Commit::FillLists(own(&state))
        } else {
            Commit::Nothing
        })
    },
    done: Family::no_done,
    modal: true,
};

fn own_choice(state: &State) -> Option<String> {
    state
        .choice(LISTS)
        .filter(|value| *value != NEW && !value.starts_with(BUILT_IN))
        .map(str::to_owned)
}

fn own(state: &State) -> Vec<Vec<String>> {
    state
        .list_choices(LISTS)
        .iter()
        .map(|choice| choice.value.as_str())
        .filter(|value| *value != NEW && !value.starts_with(BUILT_IN))
        .map(|value| value.split(ENTRY).map(str::to_owned).collect())
        .collect()
}

fn show(state: &mut State, lists: &[Vec<String>], chosen: &str) {
    let built_in = fill_lists::BUILT_IN
        .iter()
        .map(|list| Choice::new(format!("{BUILT_IN}{}", list.join("\n")), list.join(", ")));
    let own = lists
        .iter()
        .map(|list| Choice::new(list.join("\n"), list.join(", ")));
    let choices = std::iter::once(Choice::new(NEW, "NEW LIST"))
        .chain(built_in)
        .chain(own)
        .collect();
    state.set_choices(LISTS, choices);
    state.set_choice(LISTS, chosen.to_owned());
    state.set_text(ENTRIES, if chosen == NEW { "" } else { chosen });
}

/// A typed or imported list. Excel takes no list that starts with a number.
fn entries(text: &str) -> Result<Vec<String>, String> {
    let list: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect();
    if list.is_empty() {
        return Err("Type the entries of the list, one on each line.".into());
    }
    if list[0].starts_with(|c: char| c.is_ascii_digit()) {
        return Err("A custom list cannot start with a number.".into());
    }
    if list.iter().any(|entry| entry.chars().count() > 255) {
        return Err("An entry can have at most 255 characters.".into());
    }
    Ok(list)
}

/// Adds the typed list, or replaces the chosen one with it.
fn add(state: &mut State) -> Result<(), String> {
    let list = entries(state.text(ENTRIES))?;
    let mut lists = own(state);
    let text = list.join("\n");
    let chosen = own_choice(state);
    lists.retain(|held| *held != list || chosen.as_deref() == Some(&text));
    match chosen.and_then(|chosen| lists.iter().position(|held| held.join("\n") == chosen)) {
        Some(at) => lists[at] = list,
        None => lists.push(list),
    }
    show(state, &lists, &text);
    Ok(())
}

/// One list for each column of the cells, or one for a single row.
fn in_cells(cells: &[WorkbookCell]) -> Vec<Vec<String>> {
    let texts = || {
        cells
            .iter()
            .filter(|cell| !cell.text.trim().is_empty() && !cell.text.contains(['\n', LIST]))
    };
    let one_row = texts().all(|cell| cell.at.2 == cells[0].at.2);
    let mut lists = std::collections::BTreeMap::<u32, Vec<(u32, String)>>::new();
    for cell in texts() {
        let (list, at) = if one_row {
            (0, cell.at.3)
        } else {
            (cell.at.3, cell.at.2)
        };
        lists
            .entry(list)
            .or_default()
            .push((at, cell.text.trim().to_owned()));
    }
    lists
        .into_values()
        .map(|mut list| {
            list.sort();
            list.into_iter().map(|(_, text)| text).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Revision, WorkbookId};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_list_is_added_changed_imported_and_deleted_and_the_built_in_ones_stay() {
        let at = Key(0, 1, 1, 1);
        let target = Target {
            workbook: WorkbookId(1),
            revision: Revision(1),
            sheet: Sheet(0, 1),
            areas: vec![Area(at, at)],
            active: at,
        };
        let mut state = State::new((FAMILY.spec)(&target), []);
        show(&mut state, &[], NEW);
        state.settle();
        let list = |words: &[&str]| {
            words
                .iter()
                .map(|word| (*word).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!((FAMILY.commit)(&state, &target), Ok(Commit::Nothing));
        assert_eq!(state.list_choices(LISTS).len(), 5);
        state.set_text(ENTRIES, "North\n South\r\n\nEast");
        assert_eq!(
            (FAMILY.commit)(&state, &target),
            Ok(Commit::FillLists(vec![list(&["North", "South", "East"])]))
        );
        (FAMILY.press)(&mut state, ADD);
        state.set_text(ENTRIES, "North\nSouth\nEast\nWest");
        (FAMILY.press)(&mut state, ADD);
        assert_eq!(own(&state), [list(&["North", "South", "East", "West"])]);

        state.set_text(SELECTED, "Low\nHigh\u{1f}2 first\nsecond");
        (FAMILY.press)(&mut state, IMPORT);
        assert_eq!(
            (own(&state).len(), state.message.take().as_deref()),
            (1, Some("A custom list cannot start with a number."))
        );
        state.set_text(SELECTED, "Low\nHigh");
        (FAMILY.press)(&mut state, IMPORT);
        assert_eq!(own(&state).last(), Some(&list(&["Low", "High"])));

        let built_in = state.list_choices(LISTS)[1].value.clone();
        state.set_choice(LISTS, built_in);
        (FAMILY.changed)(&mut state, LISTS);
        assert!(state.text(ENTRIES).starts_with("Sun\nMon"));
        assert!(
            !(FAMILY.enabled)(&state, DELETE)
                && !(FAMILY.enabled)(&state, ADD)
                && !(FAMILY.enabled)(&state, ENTRIES)
        );
        state.set_choice(LISTS, "Low\nHigh");
        (FAMILY.press)(&mut state, DELETE);
        assert_eq!(own(&state).len(), 1);
    }
}
