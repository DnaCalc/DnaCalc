//! Insert Function: finds a worksheet function by what it does, its category or its name, and enters it.

use super::function_arguments;
use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target};
use crate::functions::{self, RECENT, Recent};
use calc_skin::{FunctionArgument, FunctionFacts, FunctionList, query, site::handbook_page};
use dna_skin_runtime::client::{DRAWING_BUDGET, Watch};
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
const HELP_PAGE: FieldId = "insert-function.help";
/// Never shown: the functions used last, by which the list is made again.
const USED: FieldId = "insert-function.used";

/// Never shown: the functions of add-ins, VBA code and LAMBDA names, as the workbook told them.
const OWN: FieldId = "insert-function.own";

const ALL: &str = "All";
const FOUND: &str = "Recommended";

/// The category that the dialog opens at.
#[derive(Clone, Copy, Default)]
struct At(RwSignal<Option<String>>);

/// Opens the list of functions at `category`, whatever the active cell holds.
pub fn open_at(session: Session, category: &str) -> Result<(), String> {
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
    chords: &["Shift+F3"],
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
                Field::new(CATEGORY, "Or select a &category:", Kind::DropDown(categories(&FunctionList::default()))),
                Field::new(FUNCTION, "Select a functio&n:", Kind::List(Vec::new(), 8)).accepts(),
                Field::new(SIGNATURE, "\n", Kind::Note),
                Field::new(ABOUT, "\n\n\n", Kind::Note),
                Field::new(HELP_PAGE, "&Help on this function", Kind::Button),
                Field::new(USED, "", Kind::Edit { max_length: 0 }),
                Field::new(OWN, "", Kind::Edit { max_length: 0 }),
            ],
        }],
    },
    begin: |session, _| session.local::<Asked>().0.set(Some(session.watch_with_budget(query::FunctionsOf {}, DRAWING_BUDGET))),
    poll: |session, _, state| {
        let own = match session.local::<Asked>().0.get_untracked().map(|watch| session.read(watch)) {
            Some(Live::Loading | Live::Idle) => return Live::Loading,
            Some(Live::Ready(answer)) => answer.body,
            // The built-in functions are here whatever becomes of the others.
            _ => FunctionList::default(),
        };
        functions::learn(session, &own);
        let at = session.local::<At>().0.get_untracked().unwrap_or_else(|| RECENT.into());
        state.set_text(USED, session.local::<Recent>().0.get_untracked().join(" "));
        state.set_text(OWN, serde_json::to_string(&own).unwrap_or_default());
        state.set_choices(CATEGORY, categories(&own));
        state.set_choice(CATEGORY, at);
        list(state);
        Live::Ready(())
    },
    end: |session| {
        session.local::<At>().0.set(None);
        if let Some(watch) = session.local::<Asked>().0.try_update(Option::take).flatten() {
            session.unwatch(watch);
        }
    },
    enabled: |state, field| field != HELP_PAGE || help_page(state).is_some(),
    shown: |_, field| !matches!(field, USED | OWN),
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
    commit: |state, _| commit(state),
    act: |_, state, field| {
        if field == HELP_PAGE && let Some(page) = help_page(state) {
            crate::dialog::open_page(&page);
        }
    },
    done: Family::no_done,
    modal: true,
};

#[derive(Clone, Copy, Default)]
struct Asked(RwSignal<Option<Watch<query::FunctionsOf>>>);

/// The built-in categories, and after them the ones that only the add-ins have.
fn categories(own: &FunctionList) -> Vec<Choice> {
    let mut names: Vec<&str> = [FOUND, RECENT, ALL].into_iter().chain(function_categories().map(|one| one.name)).collect();
    let mut more: Vec<&str> = own.functions.iter().map(|one| one.category.as_str()).filter(|name| !names.contains(name)).collect();
    more.sort_by_key(|name| name.to_lowercase());
    more.dedup();
    names.append(&mut more);
    names.into_iter().map(|name| Choice::new(name, name)).collect()
}

fn own(state: &State) -> FunctionList {
    serde_json::from_str(state.text(OWN)).unwrap_or_default()
}

/// Opens the dialog, or Function Arguments where the caret or the active cell is at a function already. A category that
/// was asked for always opens the list.
pub(crate) fn open(session: Session) -> Result<(), String> {
    let listed = session.local::<At>().0.with_untracked(Option::is_some);
    // Which of the two it is depends on the cell's formula: right after a press on the cell it has yet to arrive.
    if !listed && session.draft_insertion().is_none() && untrack(|| session.entry_is_coming()) {
        let at = session.active();
        crate::changes::after(session, move || !session.entry_is_coming(), move || {
            if session.active() == at { open(session) } else { Ok(()) }
        });
        return Ok(());
    }
    if let Some((at, call, typed)) = (!listed).then(|| function_arguments::here(session)).flatten() {
        return function_arguments::open(session, at, call, typed);
    }
    crate::dialog::open_with_target(session, &FAMILY, || Target::selection(session))
}

/// A built-in function in the form of the others.
pub(super) fn facts(function: DeclarationRef) -> FunctionFacts {
    FunctionFacts {
        name: function.spelling().to_owned(),
        description: function.help().map(|help| help.description().to_owned()).unwrap_or_default(),
        arguments: function.signature_help().parameters.into_iter()
            .map(|held| FunctionArgument {
                name: held.name.to_owned(),
                description: calc_catalogue::argument_help(function.spelling(), held.name).unwrap_or_default().to_owned(),
                optional: held.optional,
                repeats: held.repeats,
            })
            .collect(),
        ..FunctionFacts::default()
    }
}

fn chosen(state: &State) -> Option<FunctionFacts> {
    let name = state.choice(FUNCTION)?;
    named(name).map(facts).or_else(|| own(state).functions.into_iter().find(|one| one.name == name))
}

/// The page that explains the chosen function, the one that the help card of a formula links to.
fn help_page(state: &State) -> Option<String> {
    page_of(state.choice(FUNCTION)?, &chosen(state)?)
}

pub(super) fn page_of(name: &str, facts: &FunctionFacts) -> Option<String> {
    match named(name) {
        Some(function) => handbook_page(name).map(|page| page.url).or_else(|| function.help()?.source).map(str::to_owned),
        None => facts.web_help().map(str::to_owned),
    }
}

/// Every built-in function and every one of `own`, which a built-in function of the same name hides.
fn all(own: &FunctionList) -> Vec<FunctionFacts> {
    let mut found: Vec<FunctionFacts> = HELP.iter().filter_map(|help| named(help.spelling)).map(facts).collect();
    found.extend(own.functions.iter().filter(|one| named(&one.name).is_none()).cloned());
    found.sort_by_cached_key(|one| one.name.to_uppercase());
    found
}

/// The functions whose name begins with the text, then those whose name or description has every word of it.
fn search(text: &str, own: &FunctionList) -> Vec<FunctionFacts> {
    let text = text.trim().to_lowercase();
    let words: Vec<&str> = text.split_whitespace().collect();
    let rank = |function: &FunctionFacts| {
        let name = function.name.to_lowercase();
        let about = function.description.to_lowercase();
        if name == text {
            Some(0)
        } else if name.starts_with(&text) {
            Some(1)
        } else {
            words.iter().all(|word| name.contains(word) || about.contains(word)).then_some(2)
        }
    };
    let mut found: Vec<_> = all(own).into_iter().filter_map(|function| Some((rank(&function)?, function))).collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, function)| function).collect()
}

fn commit(state: &State) -> Result<Commit, String> {
    let function = chosen(state).ok_or("Choose a function.")?;
    Ok(Commit::Function(function.name))
}

/// Lists the functions of the chosen category and picks the first.
fn list(state: &mut State) {
    let own = own(state);
    let mut names: Vec<String> = match state.choice(CATEGORY).unwrap_or(RECENT) {
        FOUND => search(state.text(SEARCH), &own).into_iter().map(|one| one.name).collect(),
        ALL => all(&own).into_iter().map(|one| one.name).collect(),
        RECENT => state.text(USED).split(' ')
            .filter(|name| named(name).is_some() || own.functions.iter().any(|one| one.name == *name))
            .map(str::to_owned).collect(),
        category => functions::of(category, &[]).into_iter().map(|one| one.spelling().to_owned())
            .chain(own.functions.iter().filter(|one| one.category == category && named(&one.name).is_none()).map(|one| one.name.clone()))
            .collect(),
    };
    if !matches!(state.choice(CATEGORY), Some(FOUND | RECENT)) {
        names.sort_by_cached_key(|name| name.to_uppercase());
    }
    state.set_choice(FUNCTION, names.first().map(String::as_str).unwrap_or_default());
    state.set_choices(FUNCTION, names.into_iter().map(|name| Choice::new(&name, &name)).collect());
    describe(state);
}

fn describe(state: &mut State) {
    let function = chosen(state).unwrap_or_default();
    let label = |argument: &FunctionArgument| if argument.optional { format!("[{}]", argument.name) } else { argument.name.clone() };
    let mut arguments: Vec<String> = function.arguments.iter().map(label).collect();
    if function.arguments.last().is_some_and(|last| last.repeats) {
        arguments.push("...".into());
    }
    let signature = if function.name.is_empty() { String::new() } else { format!("{}({})", function.name, arguments.join(", ")) };
    state.set_text(SIGNATURE, signature);
    state.set_text(ABOUT, function.description);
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
                Field::new(CATEGORY, "", Kind::DropDown(categories(&FunctionList::default()))),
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
        state.set_choice(FUNCTION, "PMT");
        assert!(help_page(&state).is_some_and(|page| page.starts_with("https://")), "{:?}", help_page(&state));
        let own = FunctionList { functions: vec![FunctionFacts {
            name: "AddThem".into(), category: "My tools".into(), description: "Adds a loan's parts.".into(),
            arguments: vec![FunctionArgument { name: "part".into(), repeats: true, ..FunctionArgument::default() }],
            ..FunctionFacts::default()
        }] };
        state.set_text(OWN, serde_json::to_string(&own).unwrap());
        state.set_text(SEARCH, "loan's parts");
        (FAMILY.changed)(&mut state, SEARCH);
        assert_eq!((names(&state), state.text(SIGNATURE)), (vec!["AddThem".to_owned()], "AddThem(part, ...)"));
        assert_eq!(help_page(&state), None, "its author named no page");
        assert_eq!(categories(&own).last().unwrap().value, "My tools");
        let commit = commit(&state);
        assert!(matches!(commit, Ok(Commit::Function(_))));
    }
}
