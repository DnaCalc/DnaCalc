//! Find and Replace: Excel's Ctrl+F and Ctrl+H, docked above the grid so that it covers no cell.
//!
//! The bar is not modal: the grid stays live beside it, and every search runs over the
//! selection as it is at that moment. Find Next walks the matches from the active cell and
//! wraps; Find All lists them; Replace changes the active cell's match and moves on; Replace
//! All goes through the review seam before anything changes.

use crate::dialog::piece::{Piece, known, picked};
use crate::dialog::{self, Choice, Commit, Family, Field, FieldId, Kind, Own, Spec, State, Tab, Target, Value};
use crate::{Live, Session, ViewCommand};
use calc_skin::grid::{Area, Key};
use calc_skin::{
    FindLookIn, FindMatches, FindOptions, FindOrder, FindScope, FindWithin, ModelChange,
    Refusal, Stamp, WorkbookId, query,
};
use dna_forms::{Choose, Event, Kind as Drawn, Value as Shown};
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
    begin: |session, _| {
        let found = session.local::<Found>();
        found.matches.set(None);
        found.went.set(None);
    },
    poll: |_, _, state| ready(state, false),
    end: end_search,
    enabled,
    shown,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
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
    begin: |session, _| {
        let found = session.local::<Found>();
        found.matches.set(None);
        found.went.set(None);
    },
    poll: |_, _, state| ready(state, true),
    end: end_search,
    enabled,
    shown,
    changed: Family::unlinked,
    press: Family::unlinked,
    act,
    commit: |_, _| Ok(Commit::Press(NEXT)),
    done: Family::no_done,
    modal: false,
};

fn end_search(session: Session) {
    // A reply may arrive after closing and reopening over the very same cell.
    let found = session.local::<Found>();
    found.request.update(|id| *id = id.wrapping_add(1));
    found.matches.set(None);
}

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
                .in_group("Options")
                .beside(),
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
                Field::new(EVERY, "Replace &All", Kind::Button).in_group("Actions").beside(),
                Field::new(ONE, "&Replace", Kind::Button).in_group("Actions"),
                Field::new(ALL, "F&ind All", Kind::Button).in_group("Actions"),
                Field::new(RESULTS, "", Kind::Own(&LISTED)).beside(),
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

#[derive(Clone, Copy, Default)]
struct Found {
    /// What Find All last listed.
    matches: RwSignal<Option<ResultPage>>,
    /// The row chosen in the list.
    chosen: RwSignal<Option<usize>>,
    request: RwSignal<u64>,
    /// Options of the last search made in this workbook.
    options: RwSignal<Option<(WorkbookId, FindOptions)>>,
    /// The found cell that this dialog went to last, and what was searched then.
    went: RwSignal<Option<(WorkbookId, Key, FindScope)>>,
}

#[derive(Clone)]
struct ResultPage {
    query: query::FindIn,
    stamp: Stamp,
    size: usize,
    matches: FindMatches,
}

pub(super) fn repeat_command(view: &crate::view::Scope, session: Session) -> ViewCommand {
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

/// Where to search: the selection. When this dialog went to a found cell, it is still the selection that was searched,
/// unless the cell is on another worksheet, which a search of the workbook can find.
fn scope(session: Session, target: &Target) -> FindScope {
    let came_from = session.local::<Found>().went.get_untracked();
    match came_from {
        Some((workbook, at, scope))
            if workbook == target.workbook && scope.sheet == target.sheet && target.active == at && target.areas == [Area(at, at)] => scope,
        _ => FindScope { sheet: target.sheet, areas: target.areas.clone() },
    }
}

/// Goes to a found cell and keeps in mind what was searched.
fn go(session: Session, workbook: WorkbookId, at: Key, scope: FindScope) {
    session.local::<Found>().went.set(Some((workbook, at, scope)));
    session.navigate_cell(at);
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
        let scope = scope(session, &target);
        let every = query::FindIn { offset: 0, scope: scope.clone(), options: options.clone() };
        let batch = target.batch("Replace All", ModelChange::Replace {
            scope,
            options,
            replacement: state.text(WITH).to_owned(),
            only: None,
        });
        session.ask_once_with_budget(every, crate::LIST_BUDGET, move |answer| {
            if Target::selection(session).as_ref() != Ok(&target) {
                return;
            }
            let total = match answer {
                Ok(answer) if answer.body.total > 0 => answer.body.total,
                Ok(_) => return say_failure(session, Refusal::Excel { reason: NOT_FOUND.into() }),
                Err(reason) => return say_failure(session, reason),
            };
            session.submit_then(batch, move || {
                let cells = if total == 1 { "1 cell".to_owned() } else { format!("{total} cells") };
                dialog::say(session, format!("Replaced in {cells}."));
            });
        });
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

fn list(session: Session, target: Target, query: query::FindIn, size: Option<usize>) {
    let found = session.local::<Found>();
    let request = found.request.get_untracked().wrapping_add(1);
    found.request.set(request);
    session.ask_once_with_budget(query.clone(), crate::LIST_BUDGET, move |answer| {
        if found.request.get_untracked() != request || Target::selection(session).as_ref() != Ok(&target) {
            return;
        }
        let answer = match answer {
            Ok(answer) => answer,
            Err(reason) => return say_failure(session, reason),
        };
        let matches = answer.body;
        if matches.cells.is_empty() {
            found.matches.set(None);
            let reason = if matches.partial {
                Refusal::NotModelled { owner: "dc-971p.74".into(), what: "Find All reached the search limit. Narrow the search.".into() }
            } else {
                Refusal::Excel { reason: NOT_FOUND.into() }
            };
            return say_failure(session, reason);
        }
        let size = size.unwrap_or(matches.cells.len());
        let limit = if matches.partial { " (search limit reached)" } else { "" };
        dialog::say(session, format!("{} cell(s) found{limit}", matches.total));
        found.chosen.set(None);
        found.matches.set(Some(ResultPage { query, stamp: answer.stamp, size, matches }));
    });
}

// A result click changes the selection. Paging still belongs to the original
// search, including its selected areas, workbook order and Look in setting.
fn turn_page(session: Session, forward: bool) {
    let found = session.local::<Found>();
    let Some((mut query, stamp, size)) = found.matches.with_untracked(|current| {
        current.as_ref().map(|page| (page.query.clone(), page.stamp, page.size))
    }) else { return };
    let Ok(target) = Target::selection(session) else { return };
    if target.workbook != stamp.workbook || target.revision != stamp.model
        || (query.options.look_in == FindLookIn::Values && session.stamp().is_none_or(|now| now.calc != stamp.calc))
    {
        found.matches.set(None);
        return dialog::say(session, "The workbook changed. Run Find All again.".into());
    }
    query.offset = if forward { query.offset + size } else { query.offset.saturating_sub(size) };
    list(session, target, query, Some(size));
}

fn search(session: Session, target: Target, options: FindOptions, id: FieldId, replacement: Option<String>) {
    let found = session.local::<Found>();
    if id == ALL {
        let query = query::FindIn { offset: 0, scope: scope(session, &target), options };
        return list(session, target, query, None);
    }
    let within = scope(session, &target);
    let step = query::FindNext { scope: within.clone(), options: options.clone(), active: target.active };
    session.ask_once_with_budget(step, crate::LIST_BUDGET, move |answer| {
        // The bar is modeless. A late reply must not apply an old match to a new selection.
        if Target::selection(session).as_ref() != Ok(&target) {
            return;
        }
        let step = match answer {
            Ok(answer) => answer.body,
            Err(reason) => return say_failure(session, reason),
        };
        let Some(next) = step.next else {
            found.matches.set(None);
            return say_failure(session, Refusal::Excel { reason: NOT_FOUND.into() });
        };
        // Replace changes the active cell when it is a match, then moves on; otherwise it
        // only finds, as Excel's Replace does on its first press.
        if let Some(replacement) = replacement && step.active_matches {
            session.submit_then(
                target.batch("Replace", ModelChange::Replace {
                    scope: within.clone(),
                    options,
                    replacement,
                    only: Some(target.active),
                }),
                move || {
                    if next != target.active {
                        go(session, target.workbook, next, within);
                    }
                },
            );
        } else {
            go(session, target.workbook, next, within);
        }
    });
}

/// The cells that Find All found. Choosing one goes to it.
static LISTED: Own = Own {
    hear: |session, event| {
        let found = session.local::<Found>();
        match event {
            Event::Pressed { id } => turn_page(session, id == "next"),
            Event::Opened { row, .. } => go_to_match(session, *row),
            event => if let Some((_, row)) = picked(event) {
                found.chosen.set(Some(row));
                go_to_match(session, row);
            }
        }
    },
    enter: |session, id| {
        let chosen = session.local::<Found>().chosen.get_untracked().filter(|_| id == "rows");
        if let Some(row) = chosen {
            go_to_match(session, row);
        }
        chosen.is_some()
    },
    ..Own::drawn(|session| {
        const WIDTHS: [f64; 4] = [60., 60., 100., 150.];
        let mut piece = Piece::default();
        let found = session.local::<Found>();
        let chosen = found.chosen.get();
        found.matches.with(|page| {
            let Some(page) = page else { return };
            let (cells, total) = (&page.matches.cells, page.matches.total);
            let (start, end) = (page.query.offset, page.query.offset + cells.len());
            let mut y = 0.;
            if start != 0 || end < total {
                let mut x = 0.;
                let previous = piece.button("previous", "Previous page", &mut x, 0.);
                previous.enabled = start != 0;
                previous.marks = known("find-previous-page");
                let next = piece.button("next", "Next page", &mut x, 0.);
                next.enabled = end < total;
                next.marks = known("find-next-page");
                piece.text("page", &format!("{}–{end} of {total}", start + 1), x, 4., false, 120.);
                y = 24.;
            }
            let mut x = 3.;
            for (name, width) in ["Sheet", "Cell", "Value", "Formula"].into_iter().zip(WIDTHS) {
                piece.text(name, name, x, y, true, width);
                x += width;
            }
            let width = WIDTHS.iter().sum::<f64>() + dna_forms::SCROLL_BAR + 6.;
            let kind = Drawn::List { columns: WIDTHS.to_vec(), choose: Choose::One, marks: false };
            let list = piece.put("rows", kind, 0., y + 14., width, dna_forms::list_height(14));
            list.marks = known("find-results");
            list.marks.push(("aria-label".into(), "Find results".into()));
            list.value = Shown::Rows(chosen.into_iter().collect());
            list.items = cells.iter().map(|cell| vec![cell.sheet.clone(), cell.cell.clone(), cell.value.clone(), cell.formula.clone()]).collect();
            let mark = |name: &str, value: &str| (name.to_owned(), value.to_owned());
            list.row_marks = cells.iter().map(|cell| vec![
                mark("data-dnacalc", "find-result"), mark("data-sheet", &cell.sheet), mark("data-found", &cell.cell),
                mark("data-value", &cell.value), mark("data-formula", &cell.formula),
            ]).collect();
        });
        piece
    })
};

fn go_to_match(session: Session, row: usize) {
    let found = session.local::<Found>().matches.with_untracked(|page| {
        let page = page.as_ref()?;
        Some((page.stamp.workbook, page.matches.cells.get(row)?.at, page.query.scope.clone()))
    });
    if let Some((workbook, at, scope)) = found {
        go(session, workbook, at, scope);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
