//! `Range.Find`, `Range.FindNext` and `Range.FindPrevious` (dc-oxh8w.15), one handler each. The search
//! visits the cells of the range in SearchOrder, starting after `After` (default: the range's first cell,
//! which is therefore visited last) and wrapping round; matching is `search::matches` (Excel's `*`, `?`
//! and `~` syntax, always on for Find). LookIn, LookAt and SearchOrder are saved between calls the way
//! Excel saves them, and FindNext / FindPrevious repeat the last What. A miss is Nothing.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

const XL_FORMULAS: i64 = -4123;
const XL_VALUES: i64 = -4163;
/// xlComments, the notes, and xlCommentsThreaded.
const XL_NOTES: i64 = -4144;
const XL_THREADS: i64 = -4184;
const XL_WHOLE: i64 = 1;
const XL_PART: i64 = 2;
const XL_BY_ROWS: i64 = 1;
const XL_BY_COLUMNS: i64 = 2;
const XL_NEXT: i64 = 1;
const XL_PREVIOUS: i64 = 2;
const FIND_CELLS: u64 = 1_048_576;

/// What a Find call leaves for the next one.
#[derive(Clone, Debug)]
pub(crate) struct FindState {
    look_in: i64,
    look_at: i64,
    order: i64,
    what: Option<String>,
    match_case: bool,
    /// In the text of `Formula2`, for a Replace.
    formula2: bool,
    /// Only cells with `Application.FindFormat`, which `FindNext` does not ask for again.
    format: bool,
}

impl Default for FindState {
    fn default() -> Self {
        // Excel's initial settings: look in formulas, at part of the cell, by rows.
        Self {
            look_in: XL_FORMULAS,
            look_at: XL_PART,
            order: XL_BY_ROWS,
            what: None,
            match_case: false,
            formula2: false,
            format: false,
        }
    }
}

/// What the Find settings hold, for a face that shares them (the page's Find dialog).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindSettings {
    /// The last Find what (`None` before any).
    pub what: Option<String>,
    /// LookIn is xlFormulas (False: xlValues).
    pub formulas: bool,
    /// LookAt is xlWhole.
    pub whole: bool,
    /// SearchOrder is xlByColumns.
    pub by_columns: bool,
    /// MatchCase.
    pub match_case: bool,
}

impl HostRuntime {
    /// The Find settings Excel keeps between Find calls (dialog and `Range.Find` alike).
    pub fn find_settings(&self) -> FindSettings {
        let state = self.app.find.borrow();
        FindSettings {
            what: state.what.clone(),
            formulas: state.look_in == XL_FORMULAS,
            whole: state.look_at == XL_WHOLE,
            by_columns: state.order == XL_BY_COLUMNS,
            match_case: state.match_case,
        }
    }
    /// A Find through a face other than `Range.Find` leaves its settings for the next `FindNext`.
    pub fn remember_find(&self, settings: FindSettings) {
        *self.app.find.borrow_mut() = FindState {
            look_in: if settings.formulas { XL_FORMULAS } else { XL_VALUES },
            look_at: if settings.whole { XL_WHOLE } else { XL_PART },
            order: if settings.by_columns { XL_BY_COLUMNS } else { XL_BY_ROWS },
            what: settings.what,
            match_case: settings.match_case,
            formula2: false,
            format: false,
        };
    }
}

fn error_1004() -> AutoError {
    AutoError::excel(1004, "Application-defined or object-defined error")
}

/// The texts of the notes or of the threaded comments of a sheet, by cell. `None` for a search in the cells themselves.
fn comment_texts(model: &calc_doc_model::ModelRoot, sheet: SheetId, look_in: i64) -> Option<BTreeMap<CellKey, Vec<String>>> {
    let threads = match look_in { XL_NOTES => false, XL_THREADS => true, _ => return None };
    let mut texts: BTreeMap<CellKey, Vec<String>> = BTreeMap::new();
    for note in model.definitions().review_notes(sheet) {
        if !note.compatibility && note.source.as_ref().is_some_and(|source| source.threaded()) == threads {
            texts.entry(note.at).or_default().push(note.text.clone());
        }
    }
    Some(texts)
}

impl WorkbookAutomation {
    pub(super) fn register_find(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "Find", InvokeKind::Method, Self::range_find);
        handlers.on(
            "Range",
            "FindNext",
            InvokeKind::Method,
            Self::range_find_next,
        );
        handlers.on(
            "Range",
            "FindPrevious",
            InvokeKind::Method,
            Self::range_find_previous,
        );
    }

    fn range_find(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 9 {
            return Err(geometry::bad_count());
        }
        let given = |index: usize| {
            !call.arg(index).is_missing() && !matches!(call.arg(index), AutoValue::Empty)
        };
        let number = |index: usize, default: i64| -> Result<i64, AutoError> {
            if given(index) {
                geometry::integer(call.arg(index))
            } else {
                Ok(default)
            }
        };
        let flag = |index: usize| geometry::flag(call.arg(index), false);
        let what = match call.arg(0) {
            AutoValue::Missing => return Err(error_1004()),
            // Empty looks for empty cells as a text of no letters does (Excel 16.0.20729).
            other => Self::entry_of(other)?,
        };
        let saved = self.runtime().app.find.borrow().clone();
        let look_in = number(2, saved.look_in)?;
        let look_at = number(3, saved.look_at)?;
        let order = number(4, saved.order)?;
        let direction = number(5, XL_NEXT)?;
        let match_case = flag(6)?;
        if !matches!(look_in, XL_FORMULAS | XL_VALUES | XL_NOTES | XL_THREADS) {
            return Err(AutoError::excel(9, "Subscript out of range"));
        }
        if look_at != XL_WHOLE && look_at != XL_PART || !matches!(order, XL_BY_ROWS | XL_BY_COLUMNS)
        {
            return Err(error_1004());
        }
        if direction != XL_NEXT && direction != XL_PREVIOUS {
            return Err(error_1004());
        }
        if flag(7)? {
            return Err(AutoError::not_modelled("Range.Find MatchByte", OWNER));
        }
        let state = FindState {
            look_in,
            look_at,
            order,
            what: Some(what),
            match_case,
            formula2: false,
            format: flag(8)?,
        };
        *self.runtime().app.find.borrow_mut() = FindState { format: false, ..state.clone() };
        self.find_from(target, call.arg(1), &state, direction == XL_PREVIOUS)
    }

    fn range_find_next(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.find_again(target, call, false)
    }
    fn range_find_previous(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.find_again(target, call, true)
    }
    fn find_again(&self, target: &ObjectRef, call: &Call<'_>, previous: bool) -> Reply {
        if call.args.len() > 1 {
            return Err(geometry::bad_count());
        }
        let state = self.runtime().app.find.borrow().clone();
        // In a worksheet function Excel's Find finds, and what comes next is Nothing.
        let mut in_function = false;
        self.with_target(target, |access, _| {
            in_function = matches!(access, Access::Invocation(_));
            Ok(AutoValue::Empty)
        })?;
        if in_function || state.what.is_none() {
            return Ok(AutoValue::Empty);
        }
        self.find_from(target, call.arg(0), &state, previous)
    }

    /// The first match visiting the range's cells from `after` (exclusive, wrapping), forwards or backwards.
    fn find_from(
        &self,
        target: &ObjectRef,
        after: &AutoValue,
        state: &FindState,
        previous: bool,
    ) -> Reply {
        let hits = self.find_hits(target, after, state, previous, state.format)?;
        let mut hit = None;
        for at in hits {
            if !state.format || self.has_sought_format(target, at)? {
                hit = Some(at);
                break;
            }
        }
        match hit {
            None => Ok(AutoValue::Empty),
            Some(at) => self.with_target(target, |access, _| {
                self.acquire(
                    access,
                    &ReferenceLike::area(GridArea::cell(at)),
                    RangeAxis::Cells,
                )
            }),
        }
    }

    /// The cells of the range with the text and the format that Replace looks for.
    pub(super) fn sought_cells(&self, target: &ObjectRef, settings: &FindSettings, formula2: bool, format: bool) -> Result<Vec<CellKey>, AutoError> {
        let state = FindState {
            look_in: XL_FORMULAS,
            look_at: if settings.whole { XL_WHOLE } else { XL_PART },
            order: XL_BY_ROWS,
            what: settings.what.clone(),
            match_case: settings.match_case,
            formula2,
            format,
        };
        let mut cells = Vec::new();
        for at in self.find_hits(target, &AutoValue::Missing, &state, false, true)? {
            if !format || self.has_sought_format(target, at)? {
                cells.push(at);
            }
        }
        cells.sort_unstable_by_key(|at| (at.row(), at.column()));
        Ok(cells)
    }

    /// The first cell with the text, or every one, in the order of the search. Without a text to look for, and only then,
    /// a search for a format visits the empty cells of the used range too.
    fn find_hits(
        &self,
        target: &ObjectRef,
        after: &AutoValue,
        state: &FindState,
        previous: bool,
        every: bool,
    ) -> Result<Vec<CellKey>, AutoError> {
        let what = state.what.clone().unwrap_or_default();
        let any = what.is_empty() && state.format;
        // Without a text and a format, Find looks for the empty cells.
        let blank = what.is_empty() && !any && matches!(state.look_in, XL_FORMULAS | XL_VALUES);
        let mut hits = Vec::new();
        let mut unread = Vec::new();
        self.with_range(target, |access, meta, range, _| {
            // One area after another.
            let areas = range.areas();
            let sheet = areas[0].sheet();
            // After: one cell of the searched range.
            let start = match after {
                AutoValue::Missing | AutoValue::Empty => areas[0].first(),
                AutoValue::Object(ObjectRef {
                    key:
                        ObjectKey::Range(held)
                        | ObjectKey::RangeView {
                            reference: held, ..
                        },
                    ..
                }) => {
                    let cell = self.resolve(access, held)?;
                    let inside = cell.area_count() == 1
                        && cell.areas()[0].cell_count() == 1
                        && areas.iter().any(|area| area.contains(cell.areas()[0].first()));
                    if !inside {
                        return Err(geometry::type_mismatch());
                    }
                    cell.areas()[0].first()
                }
                _ => return Err(geometry::type_mismatch()),
            };
            // A worksheet function reads each cell as its other members do, so that the formula depends on it.
            let host = match access {
                Access::Session(session, _) => Some(session.host()),
                Access::Invocation(_) if any => {
                    return Err(AutoError::not_modelled("Range.Find of a format inside a worksheet function", OWNER));
                }
                Access::Invocation(_) if blank => {
                    return Err(AutoError::not_modelled("Range.Find of an empty cell inside a worksheet function", OWNER));
                }
                Access::Invocation(_) => None,
            };
            let key = |area: usize, at: CellKey| {
                if state.order == XL_BY_ROWS {
                    (area, at.row(), at.column())
                } else {
                    (area, at.column(), at.row())
                }
            };
            let comments = (!any).then(|| comment_texts(&meta.model, sheet, state.look_in)).flatten();
            // The occupied cells of the range, in search order.
            let mut cells: BTreeSet<(usize, u32, u32)> = BTreeSet::new();
            let mut candidates: Vec<GridArea> = Vec::new();
            if let Some(comments) = &comments {
                candidates.extend(comments.keys().map(|at| GridArea::cell(*at)));
            } else {
                match host {
                    None => candidates.extend(meta.model.sheet_cells(sheet).into_iter().flatten().map(|(at, _)| GridArea::cell(at))),
                    Some(host) if any => candidates.extend(host.used_extent(sheet)),
                    Some(host) if state.look_in == XL_FORMULAS && !blank => {
                        candidates.extend(host.input_cells(sheet).into_iter().map(GridArea::cell));
                    }
                    Some(host) => candidates.extend(host.occupied_areas(sheet)),
                }
            }
            let beyond = host.filter(|_| !any && !blank && comments.is_none())
                .map(|host| crate::search::out_of_reach(host, sheet, state.look_in == XL_VALUES));
            let mut count = 0u64;
            for (number, part) in areas.iter().enumerate().flat_map(|(number, area)| {
                candidates.iter().filter_map(move |occupied| Some((number, occupied.intersection(*area)?)))
            }) {
                for row in part.first().row()..=part.last().row() {
                    for column in part.first().column()..=part.last().column() {
                        count += 1;
                        if count > FIND_CELLS {
                            return Err(AutoError::not_modelled("Range.Find materialization limit", OWNER));
                        }
                        // A cell of two areas is found in the first of them.
                        let at = CellKey::new(sheet, row, column).expect("cell in valid area");
                        if areas[..number].iter().any(|area| area.contains(at)) || beyond.as_ref().is_some_and(|beyond| beyond(at)) {
                            continue;
                        }
                        cells.insert(key(number, at));
                    }
                }
            }
            let to_cell = |(_, a, b): (usize, u32, u32)| {
                let (row, column) = if state.order == XL_BY_ROWS {
                    (a, b)
                } else {
                    (b, a)
                };
                CellKey::new(sheet, row, column).expect("cell in valid area")
            };
            let pivot = key(areas.iter().position(|area| area.contains(start)).unwrap_or(0), start);
            let mut order: Vec<(usize, u32, u32)> = cells
                .range((std::ops::Bound::Excluded(pivot), std::ops::Bound::Unbounded))
                .copied()
                .collect();
            order.extend(cells.range(..=pivot).copied());
            if previous {
                // Before the start cell, nearest first, then the rest of the range from its end, the start cell last.
                let mut backwards: Vec<(usize, u32, u32)> = cells.range(..pivot).rev().copied().collect();
                backwards.extend(cells.range(pivot..).rev().copied());
                order = backwards;
            }
            if any {
                hits = order.iter().map(|&k| to_cell(k)).collect();
                return Ok(AutoValue::Empty);
            }
            if let Some(comments) = &comments {
                let found = order.iter().map(|&k| to_cell(k)).filter(|at| {
                    comments[at].iter().any(|text| crate::search::matches(text, &what, state.match_case, state.look_at == XL_WHOLE, true))
                });
                hits = found.take(if every { usize::MAX } else { 1 }).collect();
                return Ok(AutoValue::Empty);
            }
            let Some(host) = host else {
                for &k in &order {
                    let at = to_cell(k);
                    unread.push((at, self.acquire(access, &ReferenceLike::area(GridArea::cell(at)), RangeAxis::Cells)?));
                }
                return Ok(AutoValue::Empty);
            };
            let projected = crate::project(
                host,
                &ProjectionRequest {
                    cells: order.iter().map(|&k| to_cell(k)).collect(),
                },
            )
            .map_err(|e| AutoError::not_modelled(e.to_string(), OWNER))?;
            let own = super::formula::own_function_names(host);
            if blank {
                // Empty cells are found down to the row under the used range, in every column (Excel 16.0.20729).
                let under = host.used_extent(sheet).map_or(1, |used| used.last().row() + 1).min(calc_value::MAX_ROWS);
                let asked = areas.iter().position(|area| area.contains(start)).expect("After is one of the cells");
                let (before, below) = (areas[..asked].iter().filter(|area| area.first().row() <= under).count(), areas[asked].first().row() > under);
                let areas: Vec<GridArea> = areas.iter().filter(|area| area.first().row() <= under).map(|area| {
                    let last = CellKey::new(sheet, area.last().row().min(under), area.last().column()).expect("a cell of the area");
                    GridArea::new(area.first(), last).expect("one sheet")
                }).collect();
                if areas.is_empty() {
                    return Ok(AutoValue::Empty);
                }
                // From a cell under the searched rows the way goes on where it stands: down the columns in its own column,
                // along the rows after the last row.
                let by_rows = state.order == XL_BY_ROWS;
                let pivot = if below {
                    // Its whole area is under them: from the areas beside it.
                    if previous {
                        let next = before % areas.len();
                        key(next, areas[next].first())
                    } else {
                        let last = before.checked_sub(1).unwrap_or(areas.len() - 1);
                        key(last, areas[last].last())
                    }
                } else if start.row() <= under || !by_rows {
                    key(before, start)
                } else if previous {
                    (before, areas[before].last().row() + 1, areas[before].first().column())
                } else {
                    key(before, areas[before].last())
                };
                let areas = &areas[..];
                let mut full = BTreeSet::new();
                // The cells under a merged one are no empty cells.
                for merge in host.merged_areas(sheet).iter() {
                    for (number, part) in areas.iter().enumerate().filter_map(|(number, area)| Some((number, merge.intersection(*area)?))) {
                        let rows = part.first().row()..=part.last().row();
                        let places = rows.flat_map(|row| (part.first().column()..=part.last().column()).map(move |column| (row, column)));
                        full.extend(places.filter_map(|(row, column)| CellKey::new(sheet, row, column).ok()).filter(|at| *at != merge.first()).map(|at| key(number, at)));
                    }
                }
                for (cell, &k) in projected.cells().iter().zip(&order) {
                    let entered = state.look_in == XL_FORMULAS && !super::formula::formula_entry_text(cell.input(), &own).is_empty();
                    if entered || !Self::text_of_cell(host, cell, to_cell(k))?.is_empty() {
                        // The cell may stand in several of the areas.
                        let (at, (_, line, place)) = (to_cell(k), k);
                        full.extend(areas.iter().enumerate().filter(|(_, area)| area.contains(at)).map(|(number, _)| (number, line, place)));
                    }
                }
                hits.extend(first_gap(areas, by_rows, pivot, previous, &full).map(to_cell));
                return Ok(AutoValue::Empty);
            }
            // Projection answers in the order asked; match each cell's text.
            for (cell, &k) in projected.cells().iter().zip(&order) {
                let at = to_cell(k);
                let text = if state.look_in == XL_FORMULAS {
                    super::formula::sought_by_macros(host, at, cell.input(), &own, state.formula2).0
                } else {
                    Self::text_of_cell(host, cell, at)?
                };
                if text.is_empty() {
                    continue;
                }
                if crate::search::matches(
                    &text,
                    &what,
                    state.match_case,
                    state.look_at == XL_WHOLE,
                    true,
                ) {
                    hits.push(at);
                    if !every {
                        break;
                    }
                }
            }
            Ok(AutoValue::Empty)
        })?;
        let member = if state.look_in == XL_FORMULAS { "Formula" } else { "Text" };
        for (at, cell) in unread {
            let AutoValue::Object(cell) = cell else { continue };
            let text = self.invoke_named(&cell, member, InvokeKind::Get, &[])?;
            let text = text.as_text().unwrap_or_default();
            if !text.is_empty() && crate::search::matches(&text, &what, state.match_case, state.look_at == XL_WHOLE, true) {
                hits.push(at);
                if !every {
                    break;
                }
            }
        }
        Ok(hits)
    }
}

/// The first place that is not in `full`, on the way through the areas from `start`, which comes last or lies under them.
fn first_gap(
    areas: &[GridArea],
    by_rows: bool,
    start: (usize, u32, u32),
    previous: bool,
    full: &BTreeSet<(usize, u32, u32)>,
) -> Option<(usize, u32, u32)> {
    // The lines of an area and the places in a line: rows and columns, or the other way about.
    let spans = |area: usize| {
        let (first, last) = (areas[area].first(), areas[area].last());
        let (rows, columns) = ((first.row(), last.row()), (first.column(), last.column()));
        if by_rows { (rows, columns) } else { (columns, rows) }
    };
    let mut at = start;
    let cells: u64 = areas.iter().map(|area| area.cell_count()).sum();
    for _ in 0..cells {
        let (area, line, place) = at;
        let (lines, places) = spans(area);
        at = if previous {
            if place > places.0 {
                (area, line, place - 1)
            } else if line > lines.0 {
                (area, line - 1, places.1)
            } else {
                let area = area.checked_sub(1).unwrap_or(areas.len() - 1);
                let (lines, places) = spans(area);
                (area, lines.1, places.1)
            }
        } else if place < places.1 {
            (area, line, place + 1)
        } else if line < lines.1 {
            (area, line + 1, places.0)
        } else {
            let area = (area + 1) % areas.len();
            let (lines, places) = spans(area);
            (area, lines.0, places.0)
        };
        if !full.contains(&at) {
            return Some(at);
        }
    }
    None
}
