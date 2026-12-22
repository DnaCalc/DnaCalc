//! Find and Replace over CalcHost's bounded search.

use crate::{State, cell, grid_area, invalid, unavailable};
use calc_host::search::{self, SearchMatches, SearchMode, SearchOptions, SearchScope, SearchWalk};
use calc_host::value::{CellKey, GridArea};
use calc_host::{CellEdit, WorkbookCommand};
use calc_skin::grid::Key;
use calc_skin::*;

const OWNER: &str = "dc-s2xup";

fn column(mut column: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        letters.push(char::from(b'A' + ((column - 1) % 26) as u8));
        column = (column - 1) / 26;
    }
    letters.into_iter().rev().collect()
}

/// The host search for a scope and options. A selection of more than one cell narrows the
/// search to itself; Within Workbook searches every sheet.
fn search(state: &State, scope: &FindScope, options: &FindOptions) -> Result<SearchOptions, Refusal> {
    let held = state.session(); let host = held.host();
    let sheet = crate::query::checked_sheet(host, scope.sheet)?;
    let areas = scope.areas.iter().map(|area| grid_area(*area)).collect::<Result<Vec<GridArea>, _>>()?;
    if areas.iter().any(|area| area.sheet() != sheet) {
        return Err(invalid("Search the selection on one worksheet"));
    }
    // The dialog's settings are Excel's Find settings: a later FindNext repeats them. Comments are not a LookIn
    // Range.Find models, so they leave the saved ones alone.
    if options.look_in != FindLookIn::Notes {
        state.runtime.remember_find(calc_host::automation::FindSettings {
            what: Some(options.text.clone()),
            formulas: options.look_in == FindLookIn::Formulas,
            whole: options.entire_cell,
            by_columns: options.order == FindOrder::ByColumns,
            match_case: options.match_case,
        });
    }
    // A single merged cell is one Find destination. Restricting the next
    // search to its rectangle would keep returning the same match.
    let several = areas.len() > 1 || areas.first().is_some_and(|area| {
        area.first() != area.last() && !host.merged_areas(sheet).contains(area)
    });
    Ok(SearchOptions {
        sheet,
        scope: match options.within {
            FindWithin::Workbook => SearchScope::Workbook,
            FindWithin::Sheet if several => SearchScope::Selection,
            FindWithin::Sheet => SearchScope::Sheet,
        },
        areas,
        text: options.text.clone(),
        case_sensitive: options.match_case,
        whole: options.entire_cell,
        wildcards: true,
        formulas: options.look_in == FindLookIn::Formulas,
    })
}

fn matches(
    state: &State,
    scope: &FindScope,
    options: &FindOptions,
    mode: SearchMode,
) -> Result<SearchMatches, Refusal> {
    let held = state.session();
    let host = held.host();
    let search = search(state, scope, options)?;
    let walk = SearchWalk { by_columns: options.order == FindOrder::ByColumns, mode };
    match options.look_in {
        FindLookIn::Notes => search::find_notes_ordered(host, &search, walk),
        FindLookIn::Values => search::find_ordered(host, &search, walk, |projected| {
            crate::query::show_cell(state, projected).text
        }),
        FindLookIn::Formulas => search::find_ordered(host, &search, walk, |projected| {
            search::edited_text(host, projected.at(), projected.input())
        }),
    }
    .map_err(|reason| Refusal::Excel { reason })
}

pub(crate) fn next(state: &State, scope: &FindScope, options: &FindOptions, active: Key) -> Result<FindStep, Refusal> {
    let found = matches(state, scope, options, SearchMode::Next(cell(active)?))?;
    if found.partial {
        return Err(unavailable("dc-971p.74", "Find Next reached the search limit. Narrow the search."));
    }
    Ok(FindStep {
        active_matches: found.rows.first().is_some_and(|row| Key::of(row.at()) == active),
        next: found.rows.last().map(|row| Key::of(row.at())),
    })
}

pub(crate) fn find(state: &State, scope: &FindScope, options: &FindOptions, offset: usize) -> Result<FindMatches, Refusal> {
    let found = matches(state, scope, options, SearchMode::Page(offset))?;
    let held = state.session();
    let host = held.host();
    let cells: Vec<FindMatch> = found
        .rows
        .iter()
        .map(|projected| {
            let at = projected.at();
            let shown = crate::query::show_cell(state, projected);
            let formula = matches!(projected.input(), Some(calc_doc_model::CellInput::Formula(_)));
            FindMatch {
                at: Key::of(at),
                sheet: host
                    .model()
                    .sheet_by_id(at.sheet())
                    .map(|sheet| sheet.name().text().to_string_lossy())
                    .unwrap_or_default(),
                cell: format!("${}${}", column(at.column()), at.row()),
                value: shown.text,
                formula: if formula { shown.input } else { String::new() },
            }
        })
        .collect();
    Ok(FindMatches { cells, total: found.total, partial: found.partial })
}

/// The edits of Replace (one cell) or Replace All, and the cells they rewrite.
pub(crate) fn replace(
    state: &State,
    scope: &FindScope,
    options: &FindOptions,
    replacement: &str,
    only: Option<Key>,
    revision: Revision,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    if options.look_in != FindLookIn::Formulas {
        return Err(Refusal::Excel { reason: "Replace looks in formulas: set Look in to Formulas.".into() });
    }
    let mut search = search(state, scope, options)?;
    if let Some(text) = calc_host::search::literal_pattern(&search.text) {
        search.text = text;
        search.wildcards = false;
    } else if !calc_host::search::replacement_pattern_supported(&search.text) {
        return Err(unavailable(OWNER, "Replace with an unsupported tilde escape"));
    }
    let only = only.map(cell).transpose()?;
    let edits = state
        .session()
        .prepare_workbook_command(WorkbookCommand::Replace {
            options: search,
            replacement: replacement.to_owned(),
            revision: revision.0,
            only,
        })
        .map_err(|error| match error {
            calc_host::IntentError::Workbook(reason) if reason == search::REPLACE_LIMIT => unavailable("dc-971p.74", &reason),
            other => crate::batch::refusal(other),
        })?;
    let touched = edits
        .iter()
        .filter_map(|edit| match edit {
            CellEdit::Set { at, .. } => Some(GridArea::cell(*at)),
            CellEdit::Clear { area } => Some(*area),
            CellEdit::SetArray { array, .. } => Some(array.area()),
            _ => None,
        })
        .collect();
    let _: Option<CellKey> = only;
    Ok((edits, touched))
}
