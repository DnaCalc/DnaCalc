//! Bounded workbook search and atomic replacement, shared by host clients.
use crate::value::{CellKey, GridArea, SheetId};
use crate::{CellEdit, CellInput, HostState, ProjectedCell, ProjectionRequest};
pub use calc_engine::text_match::{literal_pattern, matches, replacement_pattern_supported};
use calc_engine::text_match::{Token, same, tokens};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// Where to look for matching cells.
pub enum SearchScope {
    /// Search the active worksheet.
    Sheet,
    /// Search the selected areas on the active worksheet.
    Selection,
    /// Search every worksheet in workbook order.
    Workbook,
}
#[derive(Clone, Debug, PartialEq, Eq)]
/// Scope and matching rules for a workbook search.
pub struct SearchOptions {
    /// Active worksheet, which must exist even for a workbook search.
    pub sheet: crate::value::SheetId,
    /// Areas to search when the scope is [`SearchScope::Selection`].
    pub areas: Vec<GridArea>,
    /// Search text, between 1 and 256 characters.
    pub text: String,
    /// Require matching letter case.
    pub case_sensitive: bool,
    /// Require the pattern to match the entire cell text.
    pub whole: bool,
    /// Interpret `*`, `?`, and `~` using Excel wildcard syntax.
    pub wildcards: bool,
    /// Limit candidates to authored entries when true or use occupied areas when false.
    /// The text callback passed to [`find`] determines what is matched.
    pub formulas: bool,
    /// Worksheets or selection to search.
    pub scope: SearchScope,
}
/// How much of an ordered search the caller needs.
#[derive(Clone, Copy, Debug, Default)]
pub enum SearchMode {
    /// Stop at the first page and report any additional hit as partial.
    #[default]
    List,
    /// Count all matches but retain only one page, starting at this match offset.
    Page(usize),
    /// Test the active cell for Replace, then stop at the next match, wrapping once.
    Next(CellKey),
    /// Collect every match for an atomic replacement, subject to the scan budgets.
    ReplaceAll,
}

/// Visit sheets in workbook order.
#[derive(Clone, Copy, Debug, Default)]
pub struct SearchWalk {
    /// Visit each column from top to bottom before moving right.
    pub by_columns: bool,
    /// Which matches to retain.
    pub mode: SearchMode,
}

/// Matching cells and the extent of the search.
pub struct SearchMatches {
    /// Projected cells that match the pattern, in search order.
    pub rows: Vec<ProjectedCell>,
    /// Number of matches seen, including those outside the requested page.
    pub total: usize,
    /// Number of projected cells examined.
    pub scanned: u64,
    /// Whether a search limit may have left some matches out.
    pub partial: bool,
}
fn cell_label(host: &HostState, at: CellKey) -> String {
    let sheet = host
        .model()
        .sheet_by_id(at.sheet())
        .map(|s| s.name().text().to_string_lossy())
        .unwrap_or_default();
    let mut col = at.column();
    let mut letters = Vec::new();
    while col > 0 {
        letters.push(char::from(b'A' + ((col - 1) % 26) as u8));
        col = (col - 1) / 26;
    }
    format!(
        "{sheet}!{}{}",
        letters.into_iter().rev().collect::<String>(),
        at.row()
    )
}

/// Enough for lists of a few hundred thousand rows.
const SEARCH_CELLS: usize = 2_000_000;
/// Characters read times those of the pattern.
const SEARCH_CHARACTERS: u64 = 2_000_000_000;
const REPLACED_CHARACTERS: usize = 50_000_000;
/// How many cells are read before they are compared, so that Find Next stops soon after its match.
const SEARCH_STEP: usize = 4_096;
const SEARCH_HITS: usize = 1000;
/// A replacement cannot proceed if the search or the expanded text exceeds its budget.
pub const REPLACE_LIMIT: &str = "Narrow the search before replacing; the result set exceeds the search limit";

/// Literal replacements retain original UTF-8 boundaries, even when case folding expands a char.
pub fn replace_literal(
    text: &str,
    needle: &str,
    replacement: &str,
    case: bool,
    whole: bool,
) -> String {
    if !matches(text, needle, case, whole, false) {
        return text.into();
    }
    if whole {
        return replacement.into();
    }
    if case {
        return text.replace(needle, replacement);
    }
    let source = text.char_indices().collect::<Vec<_>>();
    let needle = needle.chars().collect::<Vec<_>>();
    let mut output = String::new();
    let (mut at, mut kept) = (0usize, 0usize);
    while at + needle.len() <= source.len() {
        if source[at..at + needle.len()]
            .iter()
            .zip(&needle)
            .all(|((_, a), b)| same(*a, *b, false))
        {
            let first = source[at].0;
            let last = source
                .get(at + needle.len())
                .map(|(i, _)| *i)
                .unwrap_or(text.len());
            output.push_str(&text[kept..first]);
            output.push_str(replacement);
            kept = last;
            at += needle.len();
        } else {
            at += 1;
        }
    }
    output.push_str(&text[kept..]);
    output
}

fn replace_wildcards(text: &str, pattern: &[Token], replacement: &str, case: bool) -> String {
    let source: Vec<_> = text.char_indices().collect();
    let length = source.len();
    // At each starting character, keep the match end for the suffix seen so far.
    let mut ends: Vec<_> = (0..=length).map(Some).collect();
    for (index, token) in pattern.iter().copied().enumerate().rev() {
        if matches!(token, Token::Star) {
            if index + 1 == pattern.len() {
                // A trailing star takes the rest of the entry.
                ends.fill(Some(length));
            } else {
                // An inner star consumes only enough to let the remaining pattern match.
                for start in (0..length).rev() {
                    ends[start] = ends[start].or(ends[start + 1]);
                }
            }
        } else {
            for (start, &(_, character)) in source.iter().enumerate() {
                ends[start] = if token.matches_char(character, case) { ends[start + 1] } else { None };
            }
            ends[length] = None;
        }
    }

    let (mut start, mut kept) = (0, 0);
    let mut output = String::new();
    while start < length {
        let Some(end) = ends[start].filter(|end| *end > start) else {
            start += 1;
            continue;
        };
        output.push_str(&text[kept..source[start].0]);
        output.push_str(replacement);
        kept = source.get(end).map_or(text.len(), |&(offset, _)| offset);
        start = end;
    }
    output.push_str(&text[kept..]);
    output
}

/// Render an authored cell entry for search or replacement.
///
/// Formulas include the leading `=`. Literal text receives a leading apostrophe
/// when entering it as-is would make the host interpret it as another cell type.
pub fn entry_text(input: Option<&CellInput>) -> String {
    match input {
        None => String::new(),
        Some(CellInput::Formula(formula)) => format!("={}", formula.text().to_string_lossy()),
        Some(CellInput::Number(number)) => number.get().to_string(),
        Some(CellInput::Text(text)) => {
            let text = text.text().to_string_lossy();
            match crate::interpret_entry(&text) {
                Ok(Some(CellInput::Text(_))) if !text.starts_with('\'') => text,
                _ => format!("'{text}"),
            }
        }
        Some(CellInput::Logical(true)) => "TRUE".to_owned(),
        Some(CellInput::Logical(false)) => "FALSE".to_owned(),
        Some(CellInput::Error(code)) => code.excel_spelling().to_owned(),
    }
}

/// The text of the cell `at` as Excel edits, finds and replaces it: [`entry_text`], with a number as its format
/// asks for it (Excel 16.0.20625, dc-7xbin). A percentage is `50%`; a date is the region's short date, with two
/// spaces and the long time when the number or the format has a time of day; any other number has 15 digits.
pub fn edited_text(host: &HostState, at: CellKey, input: Option<&CellInput>) -> String {
    let plain = match input {
        // The apostrophe shows where the text was entered with one, or starts with one. Another text is bare, and
        // read again when it is entered: 5 becomes a number.
        Some(CellInput::Text(text)) => {
            let text = text.text().to_string_lossy();
            return if host.quote_prefix(at) || text.starts_with('\'') { format!("'{text}") } else { text };
        }
        Some(CellInput::Formula(_)) => host.own_add_in_names(entry_text(input)),
        input => entry_text(input),
    };
    let Some(CellInput::Number(number)) = input else { return plain };
    let environment = host.entry_environment();
    let Some(profile) = environment.profile else { return plain };
    let number = number.get();
    let digits = |number| {
        crate::automation::formula::edited_digits(number).replacen('.', profile.decimal_separator, 1)
    };
    let shown = |number: f64, code: &str| {
        let system = if host.declared_date1904() {
            calc_func::locale::DateSystem::System1904
        } else {
            calc_func::locale::DateSystem::System1900
        };
        calc_func::cell_text(&profile, system, &calc_value::CalcValue::number(number), code).ok()
    };
    let kind = host.number_format(at).map_or(calc_func::EditedNumber::Plain, |code| calc_func::edited_number(code, Some(number)));
    let text = |long_time: &str| match kind {
        calc_func::EditedNumber::Plain => None,
        calc_func::EditedNumber::Percent => Some(format!("{}%", digits(number * 100.0))),
        calc_func::EditedNumber::DateTime { .. } if number < 0.0 => None,
        calc_func::EditedNumber::DateTime { date: shows_date, time: shows_time } => {
            let day = number.trunc();
            // To the nearest second, a half second down. Excel keeps the day when the time rounds up to midnight, so 46024.999999 is
            // edited as `2026/01/02  00:00:00`, a day less.
            let seconds = (number.fract() * 86_400.0 - 0.5).ceil() % 86_400.0;
            let date = || shown(day, &profile.short_date_pattern.to_ascii_lowercase());
            let time = || shown(seconds / 86_400.0, long_time);
            if day == 0.0 && !shows_date {
                time()
            } else if number.fract() == 0.0 && !shows_time {
                date()
            } else {
                date().zip(time()).map(|(date, time)| format!("{date}  {time}"))
            }
        }
    };
    // A region whose dates, percentages or decimals are not read back is edited by the bare number. The day 0 is no
    // date to Excel either, which makes `1900/01/00` a text when it is entered.
    let day_zero = matches!(kind, calc_func::EditedNumber::DateTime { date: true, .. }) && (0.0..1.0).contains(&number);
    let reads_back = |text: &String| {
        let units: Vec<u16> = text.encode_utf16().collect();
        match calc_fml::read_entry_text(&units, &environment) {
            Ok(Some(_)) => true,
            Ok(None) => day_zero,
            Err(_) => false,
        }
    };
    // Where the region's own words for AM and PM are not read back, the time has the region's form or 24 hours.
    let long_time = if host.options().time_leading_zero { "hh:mm:ss" } else { "h:mm:ss AM/PM" };
    let forms = [Some(long_time), profile.system_time, Some("h:mm:ss")];
    forms.into_iter().flatten().filter_map(text).find(reads_back).or_else(|| Some(digits(number)).filter(reads_back)).unwrap_or(plain)
}

/// The day of `now`, or its time to the minute, as Excel's Ctrl+; and Ctrl+Shift+: type them: the region's short date, and the
/// time without seconds. `now` is a serial number that counts from 1900. `None` without a region.
pub fn now_text(host: &HostState, now: f64, time: bool) -> Option<String> {
    let environment = host.entry_environment();
    let profile = environment.profile?;
    let shown = |number: f64, code: &str| {
        calc_func::cell_text(&profile, calc_func::locale::DateSystem::System1900, &calc_value::CalcValue::number(number), code).ok()
    };
    let reads_as = |text: &String, wanted: f64| {
        let units: Vec<u16> = text.encode_utf16().collect();
        matches!(calc_fml::read_entry_text(&units, &environment), Ok(Some((read, _))) if (read - wanted).abs() < 1e-6)
    };
    if !time {
        let day = now.trunc();
        let wanted = match environment.date_system {
            calc_func::locale::DateSystem::System1904 => day - 1_462.0,
            calc_func::locale::DateSystem::System1900 => day,
        };
        let text = shown(day, &profile.short_date_pattern.to_ascii_lowercase())?;
        // Croatian and Hungarian dates end in a point, which no typed date has, and Korean ones have points where a
        // typed one has the region's separator.
        let plain = text.trim_end_matches('.').to_owned();
        let separated = plain.replace(". ", profile.date_separator);
        let forms = [text.clone(), plain, separated];
        let iso = || shown(day, "yyyy-mm-dd").filter(|text| reads_as(text, wanted));
        return forms.into_iter().find(|text| reads_as(text, wanted)).or_else(iso).or(Some(text));
    }
    let minutes = (now.fract() * 1_440.0 + 1e-6).floor() / 1_440.0;
    let zero = host.options().time_leading_zero.then_some("hh:mm");
    let forms = [zero, profile.system_time, Some("h:mm AM/PM"), Some("h:mm")];
    let texts = || forms.into_iter().flatten().filter_map(|code| shown(minutes, &code.replace(":ss", "")));
    // `11.59` is a time in Finland's form and a date or a number when it is typed.
    texts().find(|text| reads_as(text, minutes))
        .or_else(|| texts().map(|text| text.replace(profile.time_separator, ":")).find(|text| reads_as(text, minutes)))
}

/// The text of the cell `at` in which Find and Replace look: [`edited_text`], and a formula as the formula bar shows it, with
/// the `@` of an ordinary one.
pub fn sought_text(host: &HostState, at: CellKey, input: Option<&CellInput>) -> String {
    match input {
        Some(CellInput::Formula(_)) => host.shown_formula_text(at, &entry_text(input)),
        _ => edited_text(host, at, input),
    }
}

/// `input`, which replaces the formula `before` in the cell `at`, as an ordinary formula where that was one and its text
/// did not show each `@`: a macro reads `Range.Formula`, which has none, and some formulas are shown without.
fn of_the_same_kind(host: &HostState, at: CellKey, before: Option<&CellInput>, input: CellInput, by_program: bool) -> CellInput {
    use calc_doc_model::{FormulaForm, FormulaText};
    let (Some(CellInput::Formula(held)), CellInput::Formula(formula)) = (before, &input) else { return input };
    let model = host.model();
    if held.form() != FormulaForm::Legacy || model.array_containing(at).is_some() {
        return input;
    }
    let shown = crate::shown::shown_without_intersections(model, at, &entry_text(before));
    if !by_program && crate::shown::explicit_intersections(Some(model), at, &shown).is_some() {
        return input;
    }
    FormulaText::with_form(formula.text().clone(), FormulaForm::Legacy).map_or(input, CellInput::Formula)
}

/// The text of the cell `at` in the formula bar: [`edited_text`], and in the output of a PivotTable, where nothing was
/// entered, its value as if it had been.
pub fn formula_bar_text(host: &HostState, at: CellKey) -> String {
    let input = host.model().cell(at);
    let pivot = host.engine.pivot_results().cells.get(&at).filter(|_| input.is_none())
        .and_then(|(value, _)| crate::copy::value_input(value));
    edited_text(host, at, input.or(pivot.as_ref()))
}

/// Search live workbook projections using the caller's cell-to-text conversion.
///
/// Use [`entry_text`] to search authored entries. To search display values, use
/// the same value formatting as the host client. Search limits are reported in
/// [`SearchMatches::partial`].
///
/// # Errors
///
/// Returns an error for an unavailable worksheet, more than 1,024 selection
/// areas, or search text outside the supported length range.
pub fn find(
    host: &HostState,
    options: &SearchOptions,
    text_for: impl FnMut(&ProjectedCell) -> String,
) -> Result<SearchMatches, String> {
    find_ordered(host, options, SearchWalk::default(), text_for)
}

/// Search entries or displayed values in the requested order, with the same limits as [`find`].
pub fn find_ordered(
    host: &HostState,
    options: &SearchOptions,
    walk: SearchWalk,
    text_for: impl FnMut(&ProjectedCell) -> String,
) -> Result<SearchMatches, String> {
    let (candidates, partial) = candidate_cells(host, options, walk, !options.formulas, |sheet| {
        if options.formulas {
            host.input_cells(sheet)
                .into_iter()
                .map(GridArea::cell)
                .collect()
        } else {
            host.occupied_areas(sheet)
        }
    })?;
    match_cells(host, options, candidates, partial, walk.mode, text_for)
}

/// Search legacy note text, including notes attached to otherwise empty cells.
pub fn find_notes(host: &HostState, options: &SearchOptions) -> Result<SearchMatches, String> {
    find_notes_ordered(host, options, SearchWalk::default())
}

/// Search legacy notes in the same order as entries and displayed values.
pub fn find_notes_ordered(
    host: &HostState,
    options: &SearchOptions,
    walk: SearchWalk,
) -> Result<SearchMatches, String> {
    let definitions = host.model().definitions();
    let mut texts = BTreeMap::new();
    let (candidates, partial) = candidate_cells(host, options, walk, false, |sheet| {
        definitions
            .review_notes(sheet)
            .iter()
            .filter(|note| {
                !note.compatibility && !note.source.as_ref().is_some_and(|source| source.threaded())
            })
            .map(|note| {
                texts.insert(note.at, note.text.as_str());
                GridArea::cell(note.at)
            })
            .collect()
    })?;
    match_cells(host, options, candidates, partial, walk.mode, |cell| {
        texts
            .get(&cell.at())
            .copied()
            .unwrap_or_default()
            .to_owned()
    })
}

/// Whether Find passes a cell of `sheet` by: always in a row that a filter hides, and with `values`, in what the cells show, in
/// every other hidden row or column too (Excel 16.0.20729, 1 January 2027).
pub(crate) fn passed_by(host: &HostState, sheet: SheetId, values: bool) -> impl Fn(CellKey) -> bool {
    use calc_doc_model::value::{MAX_COLUMNS, MAX_ROWS};
    let definitions = host.model().definitions();
    let filtered = definitions.hidden_rows_count_as_filtered(sheet);
    let rows: std::collections::HashSet<u32> =
        if filtered || values { definitions.hidden_rows(sheet, 1, MAX_ROWS).map(|(row, _)| row).collect() } else { Default::default() };
    let columns: std::collections::HashSet<u32> = if values {
        definitions.visible_axis_layouts_for(sheet).bands(sheet, crate::Axis::Columns).filter(|(column, format)| *column <= MAX_COLUMNS && format.hidden()).map(|(column, _)| column).collect()
    } else {
        Default::default()
    };
    move |at| rows.contains(&at.row()) || columns.contains(&at.column())
}

fn candidate_cells(
    host: &HostState,
    options: &SearchOptions,
    walk: SearchWalk,
    values: bool,
    mut areas_for_sheet: impl FnMut(SheetId) -> Vec<GridArea>,
) -> Result<(Vec<CellKey>, bool), String> {
    if options.areas.len() > 1024 {
        return Err("Search supports at most1024 selection areas".into());
    }
    if options.text.is_empty() || options.text.chars().count() > 256 {
        return Err("Enter 1–256 search characters".into());
    }
    let sheet = options.sheet;
    if host.model().sheet_by_id(sheet).is_none() {
        return Err("The worksheet is unavailable".into());
    }
    let from = match walk.mode {
        SearchMode::Next(active) => Some(active),
        _ => None,
    };
    if from.is_some_and(|at| at.sheet() != sheet) {
        return Err("Start the search on the active worksheet".into());
    }
    let mut candidates = Vec::new();
    let mut start = 0;
    let mut partial = false;
    let mut visited = 0usize;
    'sheets: for entry in host.model().sheets() {
        if options.scope != SearchScope::Workbook && entry.id() != sheet {
            continue;
        }
        let mut cells = BTreeSet::new();
        let passed = passed_by(host, entry.id(), values);
        let areas = areas_for_sheet(entry.id());
        let areas = areas.into_iter().flat_map(|area| {
            if options.scope != SearchScope::Selection {
                return vec![area];
            }
            options
                .areas
                .iter()
                .filter_map(|selected| {
                    if selected.sheet() != area.sheet() {
                        return None;
                    }
                    let first = CellKey::new(
                        area.sheet(),
                        area.first().row().max(selected.first().row()),
                        area.first().column().max(selected.first().column()),
                    )
                    .ok()?;
                    let last = CellKey::new(
                        area.sheet(),
                        area.last().row().min(selected.last().row()),
                        area.last().column().min(selected.last().column()),
                    )
                    .ok()?;
                    if first.row() > last.row() || first.column() > last.column() {
                        return None;
                    }
                    GridArea::new(first, last).ok()
                })
                .collect()
        });
        for area in areas {
            for row in area.first().row()..=area.last().row() {
                for col in area.first().column()..=area.last().column() {
                    visited += 1;
                    if visited > SEARCH_CELLS {
                        partial = true;
                        break;
                    }
                    let at = CellKey::new(entry.id(), row, col).unwrap();
                    if passed(at) {
                        continue;
                    }
                    cells.insert(at);
                    if cells.len() + candidates.len() > SEARCH_CELLS {
                        partial = true;
                        break;
                    }
                }
                if partial {
                    break;
                }
            }
            if partial {
                break;
            }
        }
        let first = candidates.len();
        candidates.extend(cells.into_iter().take(SEARCH_CELLS - first));
        let on_sheet = &mut candidates[first..];
        let position = |at: &CellKey| {
            if walk.by_columns { (at.column(), at.row()) } else { (at.row(), at.column()) }
        };
        if walk.by_columns {
            on_sheet.sort_unstable_by_key(position);
        }
        // The active cell can be blank. Its insertion point still separates
        // earlier matches from later ones, even on a sheet with no candidates.
        if let Some(active) = from.filter(|at| at.sheet() == entry.id()) {
            start = first + on_sheet.partition_point(|at| position(at) < position(&active));
        }
        if partial {
            break 'sheets;
        }
    }
    candidates.rotate_left(start);
    Ok((candidates, partial))
}

fn match_cells(
    host: &HostState,
    options: &SearchOptions,
    candidates: Vec<CellKey>,
    mut partial: bool,
    mode: SearchMode,
    mut text_for: impl FnMut(&ProjectedCell) -> String,
) -> Result<SearchMatches, String> {
    let (mut rows, mut scanned, mut characters) = (Vec::new(), 0usize, 0u64);
    let mut total = 0;
    let pattern_work = options.text.chars().count().max(1) as u64;
    'cells: for candidates in candidates.chunks(SEARCH_STEP) {
        let page = crate::project(host, &ProjectionRequest { cells: candidates.to_vec() })
            .map_err(|e| e.to_string())?;
        for cell in page.cells() {
            let text = text_for(cell);
            characters = characters.saturating_add((text.chars().count() as u64).saturating_mul(pattern_work));
            if characters > SEARCH_CHARACTERS {
                partial = true;
                break 'cells;
            }
            scanned += 1;
            if matches(
                &text,
                &options.text,
                options.case_sensitive,
                options.whole,
                options.wildcards,
            ) {
                let index = total;
                total += 1;
                match mode {
                    SearchMode::List if rows.len() == SEARCH_HITS => {
                        partial = true;
                        break 'cells;
                    }
                    SearchMode::Page(offset) if index < offset || rows.len() == SEARCH_HITS => continue,
                    _ => {}
                }
                rows.push(cell.clone());
                if matches!(mode, SearchMode::Next(active) if cell.at() != active) {
                    break 'cells;
                }
            }
        }
    }
    Ok(SearchMatches {
        rows,
        total,
        scanned: scanned as u64,
        partial,
    })
}

/// Who replaces, and in which text of a formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplacedBy {
    /// A person, in the text of the formula bar.
    Person,
    /// A macro, in the text of `Range.Formula`.
    Formula,
    /// A macro with `FormulaVersion:=xlReplaceFormula2`, in the text of `Range.Formula2`.
    Formula2,
}

/// Prepare edits for a replacement in authored cell entries.
///
/// Pass `only` to restrict replacement to one matching cell, and `by_program` to write past data validation, which
/// is for what a person enters. An entry that
/// becomes empty produces a clear edit. Submit the returned edits together
/// to apply them as a workbook transaction.
///
/// # Errors
///
/// Returns an error for unsupported search options, partial results, protected
/// or macro sheets, or a replacement that fails entry parsing or validation.
pub fn replace_edits(
    host: &HostState,
    options: &SearchOptions,
    replacement: &str,
    only: Option<CellKey>,
    by: ReplacedBy,
) -> Result<Vec<CellEdit>, String> {
    if !options.formulas {
        return Err("Replace searches formulas and entries".into());
    }
    let pattern = options.wildcards.then(|| tokens(&options.text));
    if pattern.as_ref().is_some_and(|tokens| tokens.iter().any(|token| !token.supported_for_replacement())) {
        return Err("Use ~ only before *, ? or ~ in the replacement search".into());
    }
    // Recheck the requested entry in its original scope. Unrelated hits
    // must not exhaust the Find All list before we reach this cell.
    let mut single;
    let options = if let Some(at) = only {
        if (options.scope != SearchScope::Workbook && at.sheet() != options.sheet)
            || (options.scope == SearchScope::Selection && !options.areas.iter().any(|area| area.contains(at)))
        {
            return Err("The replacement cell is outside the search".into());
        }
        single = options.clone();
        single.sheet = at.sheet();
        single.scope = SearchScope::Selection;
        single.areas = vec![GridArea::cell(at)];
        &single
    } else {
        options
    };
    // A display page is not the scope of a replacement. Finish the same bounded
    // search before preparing any edits, even when only the first page is visible.
    let walk = SearchWalk { by_columns: false, mode: SearchMode::ReplaceAll };
    let by_program = by != ReplacedBy::Person;
    let own = if by_program { crate::automation::formula::own_function_names(host) } else { Vec::new() };
    let sought = |at, input: Option<&CellInput>| match input {
        Some(CellInput::Formula(_)) if by_program => crate::automation::formula::sought_by_macros(host, at, input, &own, by == ReplacedBy::Formula2).0,
        _ => sought_text(host, at, input),
    };
    let found = find_ordered(host, options, walk, |cell| sought(cell.at(), cell.input()))?;
    if found.partial {
        return Err(REPLACE_LIMIT.into());
    }
    let environment = host.entry_environment();
    let mut typed = Vec::new();
    let mut output_characters = 0usize;
    for row in found.rows {
        let at = row.at();
        let source = sought(at, row.input());
        let label = cell_label(host, at);
        if only.is_some_and(|only| only != at) {
            continue;
        }
        if host.loaded().sheet(at.sheet()).is_some_and(|s| s.is_macro_sheet())
            || host.sheet_edit_refused(at.sheet())
        {
            return Err(format!(
                "{} is on a protected or macro worksheet; nothing changed",
                label
            ));
        }
        let text = match &pattern {
            Some(_) if options.whole => replacement.to_owned(),
            Some(pattern) => replace_wildcards(&source, pattern, replacement, options.case_sensitive),
            None => replace_literal(&source, &options.text, replacement, options.case_sensitive, options.whole),
        };
        if text == source {
            continue;
        }
        // A short pattern can expand to a much larger replacement in every cell.
        output_characters = output_characters.saturating_add(text.chars().count());
        if output_characters > REPLACED_CHARACTERS {
            return Err(REPLACE_LIMIT.into());
        }
        // `+A1` stays text here, unlike when it is typed, and a Text cell takes numbers.
        let (input, format) = crate::entry::program_entry(&text, &environment).map_err(|e| e.to_string())?;
        let edit = match input {
            // What replaces the text of `Formula2` is entered as `Formula2`, unless we can't give that text.
            Some(input) if by == ReplacedBy::Formula2
                && crate::automation::formula::sought_by_macros(host, at, row.input(), &own, true).1 => CellEdit::Set { at, input },
            Some(input) => CellEdit::Set { at, input: of_the_same_kind(host, at, row.input(), input, by_program) },
            None => CellEdit::Clear {
                area: GridArea::cell(at),
            },
        };
        typed.push(crate::entry_format::TypedEntry {
            text,
            format,
            edits: vec![edit],
            route: crate::entry_format::EntryRoute::Replaced,
            alert: None,
        });
    }
    let entries: Vec<_> = typed
        .iter()
        .flat_map(|entry| &entry.edits)
        .filter_map(|edit| match edit {
            CellEdit::Set { at, input } => Some((*at, Some(input))),
            CellEdit::Clear { area } => Some((area.first(), None)),
            _ => None,
        })
        .collect();
    // Data validation is for what a person enters.
    let failed = if by_program { None } else { host.check_entries(&entries, &[]).into_iter().next() };
    if let Some((at, failure)) = failed {
        return Err(format!(
            "{}: {failure}. Enter this cell individually to choose a validation decision; nothing changed",
            cell_label(host, at)
        ));
    }
    let formats = crate::entry_format::prepare(host, &typed)?;
    Ok(typed.into_iter().flat_map(|entry| entry.edits).chain(formats).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn documented_wildcards_and_literal_utf8_replacements() {
        assert!(matches("North 2026", "north ??26", false, true, true));
        assert!(!matches("North 2026", "north ??26", true, true, true));
        assert!(matches("sum*?~", "sum~*~?~~", true, true, true));
        assert!(matches("before x after", "x", true, false, true));
        assert!(!matches("before x after", "x", true, true, true));
        assert!(!matches("anything", "", false, false, false));
        assert_eq!(
            replace_literal("Été éTÉ", "été", "été!", false, false),
            "été! été!"
        );
        assert_eq!(replace_literal("İ x", "i", "q", false, false), "İ x");
        assert_eq!(replace_literal("aaaa", "aa", "b", true, false), "bb");
        assert_eq!(replace_literal("aaaa", "aa", "b", true, true), "aaaa");
    }
}
