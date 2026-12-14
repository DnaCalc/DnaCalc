//! Find and Replace: Excel's Ctrl+F and Ctrl+H, docked above the grid so that it covers no cell.
//!
//! The bar is not modal: the grid stays live beside it, and every search runs over the
//! selection as it is at that moment. Find Next walks the matches from the active cell and
//! wraps; Find All lists them; Replace changes the active cell's match and moves on; Replace
//! All goes through the review seam before anything changes.

use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::Key;
use calc_skin::{
    FindLookIn, FindMatch, FindMatches, FindOptions, FindOrder, FindScope, FindWithin, ModelChange,
    Refusal, ViewId, WorkbookId, query,
};
use leptos::prelude::*;

pub const FIND: &str = "classic.find";
pub const REPLACE: &str = "classic.replace";

const WHAT: FieldId = "find.what";
const WITH: FieldId = "find.replace-with";
const NEXT: FieldId = "find.next";
const ALL: FieldId = "find.all";
const ONE: FieldId = "find.replace-one";
const EVERY: FieldId = "find.replace-all";
const RESULTS: FieldId = "find.results";
/// Excel's alert when a search finds nothing.
pub const NOT_FOUND: &str = "We couldn't find what you were looking for. Click Options for more ways to search.";

pub static FIND_FAMILY: Family = Family {
    id: "find",
    command: FIND,
    label: "Find",
    chords: &["Ctrl+F", "Shift+F5"],
    when: "mode:ready",
    target: Target::selection,
    spec: |_| spec("find", "Find and Replace"),
    begin: |session, _| session.local::<Found>().matches.set(None),
    poll: |_, _, state| ready(state, false),
    end: Family::no_end,
    enabled,
    shown,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    custom,
    commit: |_, _| Ok(Commit::Press(NEXT)),
    done: Family::no_done,
    modal: false,
};

pub static REPLACE_FAMILY: Family = Family {
    id: "replace",
    command: REPLACE,
    label: "Replace",
    chords: &["Ctrl+H"],
    when: "mode:ready && writable",
    target: Target::selection,
    spec: |_| spec("replace", "Find and Replace"),
    begin: |session, _| session.local::<Found>().matches.set(None),
    poll: |_, _, state| ready(state, true),
    end: Family::no_end,
    enabled,
    shown,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    custom,
    commit: |_, _| Ok(Commit::Press(NEXT)),
    done: Family::no_done,
    modal: false,
};

fn spec(id: &'static str, title: &'static str) -> Spec {
    Spec {
        id,
        title,
        accept: "Find Next",
        tabs: vec![Tab {
            id: "find",
            label: "Find",
            fields: vec![
                Field::new(WHAT, "Fi&nd what:", Kind::Edit { max_length: 255 }),
                Field::new(WITH, "R&eplace with:", Kind::Edit { max_length: 255 }),
                Field::new("find.within", "Wit&hin:", Kind::DropDown(vec![
                    Choice::new("sheet", "Sheet"),
                    Choice::new("workbook", "Workbook"),
                ]))
                .in_group("Options"),
                Field::new("find.search", "&Search:", Kind::DropDown(vec![
                    Choice::new("rows", "By Rows"),
                    Choice::new("columns", "By Columns"),
                ]))
                .in_group("Options"),
                Field::new("find.look-in", "&Look in:", Kind::DropDown(vec![
                    Choice::new("formulas", "Formulas"),
                    Choice::new("values", "Values"),
                    Choice::new("notes", "Notes"),
                ]))
                .in_group("Options"),
                Field::new("find.match-case", "Match &case", Kind::Check).in_group("Options"),
                Field::new("find.entire", "Match entire cell c&ontents", Kind::Check).in_group("Options"),
                Field::new(EVERY, "Replace &All", Kind::Button).in_group("Actions"),
                Field::new(ONE, "&Replace", Kind::Button).in_group("Actions"),
                Field::new(ALL, "F&ind All", Kind::Button).in_group("Actions"),
                Field::new(RESULTS, "", Kind::Custom),
            ],
        }],
    }
}

/// Excel's defaults: this sheet, by rows, in formulas, any case, any part of a cell.
fn ready(state: &mut State, replace: bool) -> Live<()> {
    state.set("meta.replace", Value::Flag(Some(replace)));
    state.set_choice("find.within", "sheet");
    state.set_choice("find.search", "rows");
    state.set_choice("find.look-in", "formulas");
    Live::Ready(())
}

fn replacing(state: &State) -> bool {
    state.flag("meta.replace") == Some(true)
}

fn shown(state: &State, id: FieldId) -> bool {
    !matches!(id, WITH | ONE | EVERY) || replacing(state)
}

fn enabled(state: &State, id: FieldId) -> bool {
    // Replace changes entries, so it looks in formulas, as Excel's Replace tab does.
    !(id == "find.look-in" && replacing(state))
}

/// What the bar asks for now.
pub fn options(state: &State) -> Result<FindOptions, String> {
    let text = state.text(WHAT);
    if text.is_empty() {
        return Err("Enter what to find.".into());
    }
    Ok(FindOptions {
        text: text.to_owned(),
        within: if state.choice("find.within") == Some("workbook") { FindWithin::Workbook } else { FindWithin::Sheet },
        order: if state.choice("find.search") == Some("columns") { FindOrder::ByColumns } else { FindOrder::ByRows },
        look_in: match state.choice("find.look-in") {
            _ if replacing(state) => FindLookIn::Formulas,
            Some("values") => FindLookIn::Values,
            Some("notes") => FindLookIn::Notes,
            _ => FindLookIn::Formulas,
        },
        match_case: state.flag("find.match-case") == Some(true),
        entire_cell: state.flag("find.entire") == Some(true),
    })
}

/// The match Find Next goes to from `active`: the first after it in the search order, wrapping
/// to the first match.
pub fn next_match(matches: &[FindMatch], active: Key, order: FindOrder) -> Option<&FindMatch> {
    let place = |at: Key| match order {
        FindOrder::ByRows => (at.0, at.1, at.2, at.3),
        FindOrder::ByColumns => (at.0, at.1, at.3, at.2),
    };
    let from = place(active);
    matches
        .iter()
        .filter(|found| place(found.at) > from)
        .min_by_key(|found| place(found.at))
        .or_else(|| matches.iter().min_by_key(|found| place(found.at)))
}

#[derive(Clone, Copy, Default)]
struct Found {
    /// What Find All last listed.
    matches: RwSignal<Option<FindMatches>>,
    /// Options of the last search made in this workbook.
    options: RwSignal<Option<(WorkbookId, FindOptions)>>,
}

pub(super) fn repeat_command(view: &ViewId, session: Session) -> ViewCommand {
    ViewCommand::new(view, "classic.find-next", "Find Next", &["Shift+F4"], move |_| {
        let target = Target::selection(session)?;
        if let Some((workbook, options)) = session.local::<Found>().options.get_untracked()
            && workbook == target.workbook
        {
            search(session, target, options, NEXT, None);
        }
        Ok(())
    })
    .when("mode:ready")
}

fn scope(target: &Target) -> FindScope {
    FindScope { sheet: target.sheet, areas: target.areas.clone() }
}

fn act(session: Session, state: &State, id: FieldId) {
    if !matches!(id, NEXT | ALL | ONE | EVERY) {
        return;
    }
    // The bar is not modal: the search runs over the selection as it is now.
    let (options, target) = match options(state).and_then(|options| Ok((options, Target::selection(session)?))) {
        Ok(ready) => ready,
        Err(message) => return dialog::say(session, message),
    };
    if id == EVERY {
        let batch = target.batch("Replace All", ModelChange::Replace {
            scope: scope(&target),
            options,
            replacement: state.text(WITH).to_owned(),
            only: None,
        });
        // Every replacement is reviewed in the seam before the workbook changes.
        session.submit_for_review(batch);
        return;
    }
    let replacement = (id == ONE).then(|| state.text(WITH).to_owned());
    if matches!(id, NEXT | ALL) {
        session.local::<Found>().options.set(Some((target.workbook, options.clone())));
    }
    search(session, target, options, id, replacement);
}

fn say_failure(session: Session, reason: Refusal) {
    if matches!(dialog::open(session), Some("find" | "replace")) {
        dialog::say(session, crate::refusal_text(reason));
    } else {
        session.refuse(reason);
    }
}

// Use the same navigation as Go To. A hit on a merge anchor selects the
// complete rectangle so the Merge & Center toggle can split it again.
fn select_match(session: Session, at: Key) {
    session.navigate(calc_skin::Target::Source(dna_skin_runtime::client::cell_source(at)));
}

fn search(session: Session, target: Target, options: FindOptions, id: FieldId, replacement: Option<String>) {
    let found = session.local::<Found>();
    let order = options.order;
    let asked = options.clone();
    session.ask_once(query::FindIn { scope: scope(&target), options }, move |answer| {
        if !session.stamp().is_some_and(|stamp| stamp.workbook == target.workbook) {
            return;
        }
        let matches = match answer {
            Ok(answer) => answer.body,
            Err(reason) => return say_failure(session, reason),
        };
        if matches.cells.is_empty() {
            found.matches.set(None);
            return say_failure(session, Refusal::Excel { reason: NOT_FOUND.into() });
        }
        if id == ALL {
            let count = matches.cells.len();
            dialog::say(session, format!("{count} cell(s) found{}", if matches.partial { " (more than the search limit)" } else { "" }));
            found.matches.set(Some(matches));
            return;
        }
        // Replace changes the active cell when it is a match, then moves on; otherwise it
        // only finds, as Excel's Replace does on its first press.
        let next = next_match(&matches.cells, target.active, order).map(|next| next.at);
        if let Some(replacement) = replacement
            && matches.cells.iter().any(|cell| cell.at == target.active)
            && let Ok(current) = Target::selection(session)
        {
            // The selection moves on once the workbook has taken the change: a batch is made
            // against the selection it was submitted at.
            session.submit_then(
                current.batch("Replace", ModelChange::Replace {
                    scope: scope(&current),
                    options: asked,
                    replacement,
                    only: Some(target.active),
                }),
                move || {
                    if let Some(next) = next.filter(|next| *next != target.active) {
                        select_match(session, next);
                    }
                },
            );
            return;
        }
        if let Some(next) = next {
            select_match(session, next);
        }
    });
}

fn custom(session: Session, id: FieldId) -> AnyView {
    if id != RESULTS {
        return ().into_any();
    }
    let found = session.local::<Found>();
    let rows = move || {
        found.matches.get().map(|matches| {
            let rows = matches.cells.into_iter().map(|cell| {
                let at = cell.at;
                // The cell is a button: a row is reached and chosen with the keyboard as well.
                view! {
                    <tr>
                        <td>{cell.sheet}</td>
                        <td>
                            <button type="button" data-dnacalc="find-result" on:click=move |_| select_match(session, at)>
                                {cell.cell}
                            </button>
                        </td>
                        <td>{cell.value}</td>
                        <td>{cell.formula}</td>
                    </tr>
                }
            }).collect_view();
            view! {
                <table class="dna-find-results" data-dnacalc="find-results">
                    <thead><tr><th scope="col">"Sheet"</th><th scope="col">"Cell"</th><th scope="col">"Value"</th><th scope="col">"Formula"</th></tr></thead>
                    <tbody>{rows}</tbody>
                </table>
            }
        })
    };
    view! { {rows} }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(row: u32, column: u32) -> FindMatch {
        FindMatch {
            at: Key(0, 1, row, column),
            sheet: "Sheet1".into(),
            cell: String::new(),
            value: String::new(),
            formula: String::new(),
        }
    }

    fn opened(replace: bool) -> State {
        let target = Target {
            workbook: calc_skin::WorkbookId(1),
            revision: calc_skin::Revision(0),
            sheet: calc_skin::grid::Sheet(0, 1),
            areas: Vec::new(),
            active: Key(0, 1, 1, 1),
        };
        let mut state = State::new((FIND_FAMILY.spec)(&target), []);
        let _ = ready(&mut state, replace);
        state.settle();
        state
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_bar_opens_on_excels_defaults_and_replace_adds_its_fields() {
        let mut find = opened(false);
        assert!(!shown(&find, WITH) && !shown(&find, ONE) && !shown(&find, EVERY));
        assert!(shown(&find, ALL) && enabled(&find, "find.look-in"));
        assert_eq!(options(&find), Err("Enter what to find.".into()));
        find.set_text(WHAT, "tot*");
        assert_eq!(options(&find), Ok(FindOptions {
            text: "tot*".into(),
            within: FindWithin::Sheet,
            order: FindOrder::ByRows,
            look_in: FindLookIn::Formulas,
            match_case: false,
            entire_cell: false,
        }));
        find.set_choice("find.within", "workbook");
        find.set_choice("find.search", "columns");
        find.set_choice("find.look-in", "values");
        find.set_flag("find.match-case", true);
        find.set_flag("find.entire", true);
        let asked = options(&find).unwrap();
        assert_eq!((asked.within, asked.order, asked.look_in), (FindWithin::Workbook, FindOrder::ByColumns, FindLookIn::Values));
        assert!(asked.match_case && asked.entire_cell);
        // Enter is Find Next and the bar stays.
        assert_eq!((FIND_FAMILY.commit)(&find, &Target::clone(&target())), Ok(Commit::Press(NEXT)));
        let mut replace = opened(true);
        assert!(shown(&replace, WITH) && shown(&replace, EVERY) && !enabled(&replace, "find.look-in"));
        replace.set_text(WHAT, "a");
        replace.set_choice("find.look-in", "values");
        assert_eq!(options(&replace).unwrap().look_in, FindLookIn::Formulas, "Replace looks in formulas");
    }

    fn target() -> Target {
        Target {
            workbook: calc_skin::WorkbookId(1),
            revision: calc_skin::Revision(0),
            sheet: calc_skin::grid::Sheet(0, 1),
            areas: Vec::new(),
            active: Key(0, 1, 1, 1),
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn find_next_walks_the_matches_in_order_and_wraps() {
        let matches = [found(2, 3), found(5, 1), found(2, 1)];
        let at = |row, column| Key(0, 1, row, column);
        let next = |active, order| next_match(&matches, active, order).map(|found| (found.at.2, found.at.3));
        assert_eq!(next(at(1, 1), FindOrder::ByRows), Some((2, 1)));
        assert_eq!(next(at(2, 1), FindOrder::ByRows), Some((2, 3)));
        assert_eq!(next(at(2, 3), FindOrder::ByRows), Some((5, 1)));
        assert_eq!(next(at(5, 1), FindOrder::ByRows), Some((2, 1)), "past the last match it wraps");
        assert_eq!(next(at(2, 1), FindOrder::ByColumns), Some((5, 1)));
        assert_eq!(next(at(5, 1), FindOrder::ByColumns), Some((2, 3)));
        assert_eq!(next_match(&[], at(1, 1), FindOrder::ByRows), None);
    }
}
