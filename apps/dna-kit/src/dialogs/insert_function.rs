//! Insert Function: finds a worksheet function by what it does, its category or its name, and enters it.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::functions::{self, RECENT, Recent};
use crate::{Live, Session};
use calc_catalogue::{DeclarationRef, HELP, function_categories, named};
use leptos::prelude::*;

pub const OPEN: &str = "classic.insert-function";
pub(crate) const WHEN: &str = "!mode:object && !mode:key-tips && writable";

const SEARCH: FieldId = "insert-function.search";
const CATEGORY: FieldId = "insert-function.category";
const FUNCTION: FieldId = "insert-function.function";
const SIGNATURE: FieldId = "insert-function.signature";
const ABOUT: FieldId = "insert-function.about";
/// Never shown: the functions used last, by which the list is made again.
const USED: FieldId = "insert-function.used";

const ALL: &str = "All";
const FOUND: &str = "Recommended";

/// The category that the dialog opens at.
#[derive(Clone, Copy, Default)]
struct At(RwSignal<Option<String>>);

pub(crate) fn open_at(session: Session, category: &str) -> Result<(), String> {
    session.local::<At>().0.set(Some(category.into()));
    session.command(OPEN).map_err(|error| {
        session.local::<At>().0.set(None);
        session.command_error(&error)
    })
}

pub static FAMILY: Family = Family {
    id: "insert-function",
    command: OPEN,
    label: "Insert Function",
    chords: &[],
    when: WHEN,
    target: Target::selection,
    spec: |_| Spec {
        id: "insert-function",
        title: "Insert Function",
        accept: "OK",
        tabs: vec![Tab {
            id: "insert-function",
            label: "Insert Function",
            fields: vec![
                Field::new(SEARCH, "&Search for a function:", Kind::Edit { max_length: 255 }),
                Field::new(CATEGORY, "Or select a &category:", Kind::DropDown(categories())),
                Field::new(FUNCTION, "Select a functio&n:", Kind::List(Vec::new(), 8)),
                Field::new(SIGNATURE, "", Kind::Note),
                Field::new(ABOUT, "", Kind::Note),
                Field::new(USED, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: Family::no_read,
    poll: |session, _, state| {
        let at = session.local::<At>().0.get_untracked().unwrap_or_else(|| RECENT.into());
        state.set_text(USED, session.local::<Recent>().0.get_untracked().join(" "));
        state.set_choice(CATEGORY, at);
        list(state);
        Live::Ready(())
    },
    end: |session| session.local::<At>().0.set(None),
    enabled: Family::always,
    shown: |_, field| field != USED,
    changed: |state, field| match field {
        SEARCH => {
            let blank = state.text(SEARCH).trim().is_empty();
            state.set_choice(CATEGORY, if blank { RECENT } else { FOUND });
            list(state);
        }
        CATEGORY => list(state),
        FUNCTION => describe(state),
        _ => {}
    },
    press: Family::unlinked,
    custom: Family::no_custom,
    commit: |state, _| commit(state),
    act: Family::no_act,
    done: Family::no_done,
    modal: true,
};

fn categories() -> Vec<Choice> {
    [FOUND, RECENT, ALL].into_iter().chain(function_categories().map(|one| one.name))
        .map(|name| Choice::new(name, name)).collect()
}

fn chosen(state: &State) -> Option<DeclarationRef> {
    state.choice(FUNCTION).and_then(named)
}

fn all() -> impl Iterator<Item = DeclarationRef> {
    HELP.iter().filter_map(|help| named(help.spelling))
}

/// The functions whose name begins with the text, then those whose name or description has every word of it.
fn search(text: &str) -> Vec<DeclarationRef> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let rank = |function: &DeclarationRef| {
        let name = function.spelling().to_lowercase();
        let about = function.help().map(|help| help.description().to_lowercase()).unwrap_or_default();
        if name == text {
            Some(0)
        } else if name.starts_with(&text) {
            Some(1)
        } else {
            words.iter().all(|word| name.contains(word) || about.contains(word)).then_some(2)
        }
    };
    let mut found: Vec<_> = all().filter_map(|function| Some((rank(&function)?, function))).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, function)| function).collect()
}

fn commit(state: &State) -> Result<Commit, String> {
    let function = chosen(state).ok_or("Choose a function.")?;
    Ok(Commit::Function(function.spelling().into()))
}

/// Lists the functions of the chosen category and picks the first.
fn list(state: &mut State) {
    let functions = match state.choice(CATEGORY).unwrap_or(RECENT) {
        FOUND => search(state.text(SEARCH)),
        ALL => all().collect(),
        RECENT => state.text(USED).split(' ').filter_map(named).collect(),
        category => functions::of(category, &[]),
    };
    let names: Vec<&str> = functions.into_iter().map(DeclarationRef::spelling).collect();
    state.set_choice(FUNCTION, names.first().copied().unwrap_or_default());
    state.set_choices(FUNCTION, names.into_iter().map(|name| Choice::new(name, name)).collect());
    describe(state);
}

fn describe(state: &mut State) {
    let function = chosen(state);
    state.set_text(SIGNATURE, function.map(|one| one.signature_help().display).unwrap_or_default());
    state.set_text(ABOUT, function.and_then(DeclarationRef::help).map_or("", |help| help.description()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__insert_function_lists_a_category_and_finds_by_name_or_by_what_it_does() {
        let mut state = State::new(Spec {
            id: "insert-function", title: "", accept: "",
            tabs: vec![Tab { id: "", label: "", fields: vec![
                Field::new(SEARCH, "", Kind::Edit { max_length: 255 }),
                Field::new(CATEGORY, "", Kind::DropDown(categories())),
                Field::new(FUNCTION, "", Kind::List(Vec::new(), 8)),
            ] }],
        }, []);
        let names = |state: &State| state.list_choices(FUNCTION).iter().map(|one| one.value.clone()).collect::<Vec<_>>();
        state.set_text(USED, "SUM IF");
        state.set_choice(CATEGORY, RECENT);
        list(&mut state);
        assert_eq!(names(&state), ["SUM", "IF"]);
        state.set_choice(CATEGORY, "Logical");
        (FAMILY.changed)(&mut state, CATEGORY);
        assert_eq!(state.choice(FUNCTION), Some("AND"));
        assert!(state.text(SIGNATURE).starts_with("AND("), "{}", state.text(SIGNATURE));
        state.set_text(SEARCH, "xl");
        (FAMILY.changed)(&mut state, SEARCH);
        assert_eq!((state.choice(CATEGORY), names(&state)[0].as_str()), (Some(FOUND), "XLOOKUP"));
        state.set_text(SEARCH, "loan payment");
        (FAMILY.changed)(&mut state, SEARCH);
        assert!(names(&state).contains(&"PMT".to_owned()), "{:?}", names(&state));
        let commit = commit(&state);
        assert!(matches!(commit, Ok(Commit::Function(_))));
    }
}
