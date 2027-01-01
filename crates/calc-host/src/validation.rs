//! Data validation (dc-6yw): the rule that applies to a cell, the items of a list's drop-down, and
//! whether an entry is one the rule allows, as Excel 16.0.20430 decides it (measured through
//! `Range.Validation.Value`: tests/fixtures/dc_6yw/dv-excel.txt).
//!
//! - A rule whose error message is off (`showErrorMessage="0"`) allows every entry, as Excel does.
//! - A blank entry is allowed when the rule allows blanks.
//! - Whole number, decimal, date and time: the entry must be a number (a whole one for a whole
//!   number rule) that meets the operator against the rule's formulas, which are evaluated at the
//!   cell by the one evaluator ([`calc_engine::DetachedFormula`]); text length: the entry's
//!   length as text.
//! - A list: the entry must be one of its items. A list written in the rule (`"Red,Green,Blue"`)
//!   matches text exactly, case included (`green` is refused); a list read from cells matches
//!   regardless of case (`north` is allowed against North), as Excel's measurements show.
//!
//! [`crate::HostSession`] refuses an entry a stop rule does not allow
//! ([`crate::IntentError::Validation`]); a warning or information rule's message is the caller's
//! to show before the entry is kept. Custom rules and formula entries use a disposable authored
//! candidate and the ordinary evaluator, including its dependent formulas. A rule that reads no formula
//! that the entry changes is decided from the values on show, without that calculation. Unavailable
//! candidate calculations return a Stop refusal naming their owner; nothing commits.
//!
//! What a macro or an add-in writes is not checked: validation is for what a person types (Microsoft's
//! support page "Apply data validation to cells").

use crate::conditional::projected_value;
use crate::state::HostState;
use crate::{ProjectionRequest, project};
use calc_doc::Validation;
use calc_doc_model::{CellInput, ModelRoot};
use calc_doc_model::value::{CalcValue, CellKey, CoreRef, GridArea, SheetId};
use calc_engine::{DetachedEvaluationContext, DetachedReadPolicy};
use std::fmt;

/// How Excel answers an entry a rule does not allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorStyle {
    /// The entry is refused.
    Stop,
    /// The user is asked whether to keep it.
    Warning,
    /// The user is told, and it is kept.
    Information,
}

/// The rule that applies to a cell, as a skin shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationRule {
    /// The workbook's validation kind, such as `list` or `whole`.
    pub kind: String,
    /// How the client should report a rejected entry.
    pub style: ErrorStyle,
    /// Whether the cell shows a drop-down (a list whose file does not hide it).
    pub dropdown: bool,
    /// Whether the rule reports an invalid entry.
    pub show_error: bool,
    /// Whether the rule permits clearing the entry.
    pub allow_blank: bool,
    /// The input message, when the rule shows one: its title and text.
    pub prompt: Option<(String, String)>,
}

/// Why an entry is not allowed: the rule's style, and the title and message Excel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationFailure {
    /// Whether the entry is blocked or can be accepted by the user.
    pub style: ErrorStyle,
    /// Heading for the validation error message.
    pub title: String,
    /// Text explaining why the entry failed validation.
    pub message: String,
}

impl fmt::Display for ValidationFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.title, self.message)
    }
}

/// The most items a drop-down lists.
pub const LIST_LIMIT: usize = 32_767;
/// The most empty items a drop-down list shows at its end.
const SHOWN_BLANKS: usize = 1_000;
/// The most cells one source of a chart reads: a whole column.
pub(crate) const CHART_LIMIT: u64 = 1 << 20;

fn style_of(validation: &Validation) -> ErrorStyle {
    match validation.error_style.as_str() {
        "warning" => ErrorStyle::Warning,
        "information" => ErrorStyle::Information,
        _ => ErrorStyle::Stop,
    }
}

fn unavailable(reason: &str) -> ValidationFailure {
    ValidationFailure {
        style: ErrorStyle::Stop,
        title: "Validation unavailable (dc-971p)".into(),
        message: reason.into(),
    }
}

/// The items of a list written in the rule: the text between its quotes, split at commas.
fn literal_items(formula: &str) -> Option<Vec<String>> {
    Some(
        literal_source(formula)?
            .split(',')
            .map(|item| item.trim().to_owned())
            .collect(),
    )
}

fn literal_source(formula: &str) -> Option<String> {
    let inner = formula.trim().strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\"\"", "\""))
}

/// Whether a rule's fields can be rewritten without losing metadata of the workbook file.
pub fn validation_editable(rule: &Validation) -> bool {
    calc_doc::validation_movement_supported(rule)
}

/// A validation rule's formula, as the file keeps it, in the form a person reads, with its `=`.
pub fn validation_formula_shown(formula: &str) -> String {
    calc_fml::assist::display_formula(&format!("={formula}"))
}

/// The source of a native validation list whose formula can be replaced without losing
/// workbook metadata.
pub fn editable_validation_list(rule: &Validation) -> Option<String> {
    if rule.kind != "list" || !calc_doc::validation_movement_supported(rule) {
        return None;
    }
    literal_source(rule.formula1.as_deref()?)
}

/// An audit never treats unavailable values or rules as valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationStatus {
    /// The current cell value passes validation.
    Valid,
    /// The current value fails the applicable rule.
    Invalid(ValidationFailure),
    /// The audit could not determine whether the value passes.
    Unavailable {
        /// Why the audit could not complete the check.
        reason: &'static str,
        /// Work package that owns the unavailable behavior.
        owner: &'static str,
    },
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
/// Results of auditing worksheet data validation rules.
pub struct ValidationScan {
    /// Locations of cells whose values failed validation.
    pub invalid: Vec<CellKey>,
    /// Total number of distinct cells checked.
    pub checked: u32,
    /// Number of cells that passed the audit.
    pub valid: u32,
    /// Number of cells for which no verdict was available.
    pub unavailable: u32,
    /// Whether the audit stopped at the 10,000-cell limit.
    pub truncated: bool,
    /// Counts of unavailable verdicts by reason, ordered by reason.
    pub reasons: Vec<(String, u32)>,
}

fn failure_of(validation: &Validation) -> ValidationFailure {
    ValidationFailure {
        style: style_of(validation),
        title: validation
            .error_title
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Microsoft Excel".into()),
        message: validation
            .error
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                "This value doesn't match the data validation restrictions defined for this cell."
                    .into()
            }),
    }
}

/// Areas with validation rules in a worksheet selection, including empty cells. A single
/// selected cell searches the whole worksheet, as in Go To Special.
pub fn validation_areas(model: &ModelRoot, selection: &[GridArea]) -> Vec<GridArea> {
    let Some(first) = selection.first() else {
        return Vec::new();
    };
    let sheet = first.sheet();
    let whole_sheet = [GridArea::full_sheet(sheet)];
    let scope = if selection.len() == 1 && first.cell_count() == 1 {
        &whole_sheet
    } else {
        selection
    };
    let mut found = Vec::new();
    for (top, left, bottom, right) in model
        .definitions()
        .validations(sheet)
        .iter()
        .flat_map(|rule| rule.areas.iter().copied())
    {
        let (Ok(first), Ok(last)) = (CellKey::new(sheet, top, left), CellKey::new(sheet, bottom, right))
        else {
            continue;
        };
        let area = GridArea::new(first, last).expect("both keys are on the same worksheet");
        for overlap in scope.iter().filter_map(|clip| area.intersection(*clip)) {
            if !found.contains(&overlap) {
                found.push(overlap);
            }
        }
    }
    found
}

impl HostState {
    /// The validation that applies to `at` (the first that holds it), with the areas moved by the
    /// session's row and column edits, and the cell its formulas are relative to.
    fn validation_of(&self, at: CellKey) -> Option<(&Validation, CellKey)> {
        self.model
            .definitions()
            .validations(at.sheet())
            .iter()
            .find_map(|validation| {
                let areas = validation
                    .areas
                    .iter()
                    .filter_map(|&(t, l, b, r)| {
                        calc_value::GridArea::new(
                            CellKey::new(at.sheet(), t, l).ok()?,
                            CellKey::new(at.sheet(), b, r).ok()?,
                        )
                        .ok()
                    })
                    .collect::<Vec<_>>();
                areas
                    .iter()
                    .any(|area| area.contains(at))
                    .then(|| (validation, areas[0].first()))
            })
    }

    /// The data validation rule of the cell `at`, `None` when none applies.
    pub fn validation(&self, at: CellKey) -> Option<ValidationRule> {
        let (validation, _) = self.validation_of(at)?;
        if validation.kind == "none" {
            return None;
        }
        Some(ValidationRule {
            kind: validation.kind.clone(),
            style: style_of(validation),
            dropdown: validation.kind == "list" && validation.in_cell_dropdown,
            show_error: validation.show_error,
            allow_blank: validation.allow_blank,
            prompt: validation
                .show_input
                .then(|| {
                    (
                        validation.prompt_title.clone().unwrap_or_default(),
                        validation.prompt.clone().unwrap_or_default(),
                    )
                })
                .filter(|(title, text)| !title.is_empty() || !text.is_empty()),
        })
    }

    /// The items that the cell's drop-down list shows, in order: the values a list written in the rule names (as text),
    /// or those of the cells its formula refers to; `None` when no list rule applies or its formula gives no list. A
    /// blank cell of the source is an empty item, whose choice empties the cell (Excel 16.0.20729, 1 January 2027); of
    /// more than [`SHOWN_BLANKS`] of them at the end, as where the source is a whole column, none is shown.
    pub fn validation_list(&self, at: CellKey) -> Option<Vec<CalcValue>> {
        let mut items = self.validation_items(at, true, None)?;
        let filled = items.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
        if items.len() - filled > SHOWN_BLANKS {
            items.truncate(filled);
        }
        Some(items.into_iter().map(|item| item.unwrap_or_else(CalcValue::empty)).collect())
    }

    /// Whether the cell's list rule has its items written in the rule. Excel enters a choice from
    /// such a list as if it had been typed; from a list of cells it copies the cell's value.
    pub fn validation_list_is_typed(&self, at: CellKey) -> bool {
        self.typed_items(at).is_some()
    }

    fn typed_items(&self, at: CellKey) -> Option<Vec<String>> {
        let (validation, _) = self.validation_of(at)?;
        literal_items(validation.formula1.as_deref().filter(|_| validation.kind == "list")?)
    }

    /// The values that the cell's list rule allows: a blank cell of the source allows nothing.
    fn validation_list_in(
        &self,
        at: CellKey,
        caches: bool,
        context: Option<&DetachedEvaluationContext<'_>>,
    ) -> Option<Vec<CalcValue>> {
        Some(self.validation_items(at, caches, context)?.into_iter().flatten().collect())
    }

    fn validation_items(
        &self,
        at: CellKey,
        caches: bool,
        context: Option<&DetachedEvaluationContext<'_>>,
    ) -> Option<Vec<Option<CalcValue>>> {
        let (validation, origin) = self.validation_of(at)?;
        if validation.kind != "list" {
            return None;
        }
        let formula = validation.formula1.as_deref()?;
        if let Some(items) = literal_items(formula) {
            return Some(
                items
                    .into_iter()
                    .map(|item| {
                        Some(CalcValue::text(calc_doc_model::value::ExcelText::from_utf16_code_units(
                            item.encode_utf16().collect(),
                        )))
                    })
                    .collect(),
            );
        }
        self.formula_values_in(formula, origin, at, caches, context)
    }

    /// A formula that a person or a macro wrote for a validation rule on `sheet`, without its `=`, as the file keeps it: a
    /// function newer than Excel 2007 takes the prefix without which it is an unknown name, and `A1#` is a call.
    pub fn validation_formula_filed(&self, sheet: SheetId, formula: &str) -> String {
        let formula = formula.trim();
        let text = calc_doc_model::value::ExcelText::from_utf16_code_units(formula.encode_utf16().collect());
        let form = calc_doc_model::FormulaText::new(text).ok()
            .and_then(|text| calc_doc::file_form_on_sheet(&text, &self.model, sheet).ok());
        form.and_then(|form| String::from_utf16(&form.text).ok()).unwrap_or_else(|| formula.to_owned())
    }

    /// Whether `formula`, a bound of a rule about numbers, dates, times or lengths, names several cells, which Excel
    /// refuses; it takes a function that gives them (16.0.20625, 25 December 2026, dc-971p.40).
    pub fn names_several_cells(&self, formula: &str) -> bool {
        let whole = format!("={}", formula.trim().trim_start_matches('='));
        let sheet = self.model.sheets().first().map(|sheet| sheet.id());
        let Some(at) = sheet.and_then(|sheet| CellKey::new(sheet, 1, 1).ok()) else { return false };
        let sites = calc_engine::reference_sites(&self.model, &whole, at);
        matches!(&sites[..], [(1, end, area)] if *end == whole.encode_utf16().count() && area.cell_count() > 1)
    }

    /// The cells a chart's formula reads, area by area; none for one that is not a reference.
    pub(crate) fn chart_areas(&self, formula: &str, origin: CellKey) -> Vec<calc_value::GridArea> {
        match self.chart_formula(formula, origin) {
            Some(value) => match value.core_ref() {
                CoreRef::Reference(reference) => reference.areas().to_vec(),
                _ => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    /// What a chart's formula gives, a reference as itself.
    fn chart_formula(&self, formula: &str, origin: CellKey) -> Option<CalcValue> {
        let context = DetachedEvaluationContext::new(&self.engine, &self.model, DetachedReadPolicy::PublishedValues).ok()?;
        let formula = context
            .compile(formula.trim().trim_start_matches('='), origin, calc_fml::FormulaForm::Dynamic)
            .ok()?;
        formula.with_reference_result().evaluate_in(&context, origin).ok()
    }

    /// The points a chart reads with a formula, and whether some are values the file saved that nothing here
    /// calculated: a reference's cells in order, area by area and row by row, without those that `layouts` hides (`None`
    /// for a blank cell or one without a value), an array's values, or the one value. `None` when the formula does not
    /// evaluate or reads more than [`CHART_LIMIT`] cells.
    pub(crate) fn chart_values(
        &self,
        formula: &str,
        origin: CellKey,
        layouts: Option<&calc_doc_model::AxisLayouts>,
    ) -> Option<(Vec<Option<CalcValue>>, bool)> {
        let value = self.chart_formula(formula, origin)?;
        let reference = match value.core_ref() {
            CoreRef::Reference(reference) => reference,
            CoreRef::Array(array) => return Some((array.iter_row_major().cloned().map(Some).collect(), false)),
            _ => return Some((vec![Some(value)], false)),
        };
        let cells = reference.areas().iter().map(|area| area.cell_count()).sum::<u64>();
        if cells > CHART_LIMIT {
            return None;
        }
        let mut points = Vec::with_capacity(cells as usize);
        let mut saved = false;
        for area in reference.areas() {
            // Of a large area only the part in use is read; the rest is blank.
            let used = if cells > LIST_LIMIT as u64 { self.used_area(area.sheet()) } else { Some(*area) };
            let mut read = Vec::new();
            for row in area.first().row()..=area.last().row() {
                for column in area.first().column()..=area.last().column() {
                    let at = CellKey::new(area.sheet(), row, column).ok()?;
                    if layouts.is_none_or(|layouts| layouts.cell_visible(at)) {
                        if used.is_some_and(|used| used.contains(at)) {
                            read.push((points.len(), at));
                        }
                        points.push(None);
                    }
                }
            }
            for read in read.chunks(LIST_LIMIT) {
                let page = project(self, &ProjectionRequest { cells: read.iter().map(|(_, at)| *at).collect() }).ok()?;
                for ((point, _), cell) in read.iter().zip(page.cells()) {
                    saved |= matches!(cell.value(), crate::ProjectedValue::FileCached(_));
                    points[*point] = projected_value(cell.value());
                }
            }
        }
        Some((points, saved))
    }

    /// Whether a cell that a chart's source reads has a formula that could not be calculated. Its point is no blank.
    pub(crate) fn chart_reads_refused(&self, formula: &str, origin: CellKey) -> bool {
        let Some(value) = self.chart_formula(formula, origin) else { return false };
        let CoreRef::Reference(reference) = value.core_ref() else { return false };
        reference.areas().iter().any(|area| {
            let cells: Vec<_> = self.formula_cells(area.sheet()).into_iter().filter(|at| area.contains(*at)).collect();
            cells.chunks(LIST_LIMIT).any(|cells| {
                project(self, &ProjectionRequest { cells: cells.to_vec() })
                    .is_ok_and(|page| page.cells().iter().any(|cell| matches!(cell.value(), crate::ProjectedValue::NotModeled { .. })))
            })
        })
    }

    /// The values a formula gives at `at` (relative to `origin`), evaluated by the one evaluator
    /// ([`calc_engine::DetachedFormula`], in its dynamic-array form): a reference's cells in
    /// order, area by area and row by row (`None` for a blank cell or one without a value; at most
    /// [`LIST_LIMIT`]), an array's values row by row, or the one value. `None` when the formula
    /// does not compile or evaluate. A validation list reads every referenced cell.
    fn formula_values_in(
        &self,
        formula: &str,
        origin: CellKey,
        at: CellKey,
        caches: bool,
        context: Option<&DetachedEvaluationContext<'_>>,
    ) -> Option<Vec<Option<CalcValue>>> {
        let owned;
        let context = match context {
            Some(context) => context,
            None => {
                owned = if caches {
                    DetachedEvaluationContext::new(
                        &self.engine,
                        &self.model,
                        DetachedReadPolicy::DisplayedValues,
                    )
                } else {
                    DetachedEvaluationContext::new_with_numeric_mode(
                        &self.engine,
                        &self.model,
                        DetachedReadPolicy::CurrentValues,
                        &self.options.numeric,
                    )
                }
                .ok()?;
                &owned
            }
        };
        let compiled = context
            .compile(
                formula.trim_start_matches('='),
                origin,
                calc_fml::FormulaForm::Dynamic,
            )
            .ok()?;
        // A reference as itself: among its values a blank cell would read as 0, which the list does not have.
        let value = compiled.with_reference_result().evaluate_in(context, at).ok()?;
        match value.core_ref() {
            CoreRef::Reference(reference) => {
                if !caches
                    && reference
                        .areas()
                        .iter()
                        .try_fold(LIST_LIMIT as u64, |remaining, area| {
                            remaining.checked_sub(area.cell_count())
                        })
                        .is_none()
                {
                    return None;
                }
                let mut cells = Vec::new();
                'areas: for area in reference.areas() {
                    for row in area.first().row()..=area.last().row() {
                        for column in area.first().column()..=area.last().column() {
                            if cells.len() >= LIST_LIMIT {
                                break 'areas;
                            }
                            if let Ok(cell) = CellKey::new(area.sheet(), row, column) {
                                cells.push(cell);
                            }
                        }
                    }
                }
                if !caches {
                    return cells
                        .into_iter()
                        .map(|at| {
                            context.read_cell(at).ok().map(|value| {
                                (!matches!(value.core_ref(), CoreRef::Empty)).then_some(value)
                            })
                        })
                        .collect();
                }
                let page = project(self, &ProjectionRequest { cells }).ok()?;
                Some(
                    page.cells()
                        .iter()
                        .map(|cell| projected_value(cell.value()))
                        .collect(),
                )
            }
            CoreRef::Array(array) => Some(array.iter_row_major().cloned().map(Some).collect()),
            _ => Some(vec![Some(value)]),
        }
    }

    /// Whether the cell's rule allows `input` as its entry (`None` for a blank entry); the failure
    /// when it does not.
    pub fn check_entry(
        &self,
        at: CellKey,
        input: Option<&CellInput>,
    ) -> Result<(), ValidationFailure> {
        self.check_entries(&[(at, input)], &[]).into_iter().next().map_or(Ok(()), |(_, failure)| Err(failure))
    }

    /// [`Self::check_entry`] for cells that are entered together, as by one paste that also empties the areas
    /// `cleared`: a rule that reads other cells sees all of them changed. The cells whose rule does not allow them.
    pub fn check_entries(
        &self,
        entries: &[(CellKey, Option<&CellInput>)],
        cleared: &[calc_value::GridArea],
    ) -> Vec<(CellKey, ValidationFailure)> {
        let mut failures = Vec::new();
        let mut calculated = Vec::new();
        for &(at, input) in entries {
            if let Some((rule, origin)) = self.calculated_rule(at, input) {
                calculated.push((at, rule, origin));
            } else if let Err(failure) = self.check_entry_rule(at, input, true, None) {
                failures.push((at, failure));
            }
        }
        if let Some(&(first, ..)) = calculated.first() {
            let calculated_now = self.engine.stale_cells(&self.model).is_some_and(|stale| stale.is_empty());
            if calculated_now && let Some(found) = self.check_unaffected(entries, cleared, &calculated) {
                failures.extend(found);
                return failures;
            }
            match self.candidate(entries, cleared) {
                Ok((model, engine)) => failures.extend(calculated.into_iter().filter_map(|(at, rule, origin)| {
                    self.check_candidate(&model, &engine, DetachedReadPolicy::CurrentValues, at, rule, origin)
                        .and_then(|allowed| if allowed { Ok(()) } else { Err(failure_of(rule)) })
                        .err()
                        .map(|failure| (at, failure))
                })),
                Err(failure) => match self.check_unaffected(entries, cleared, &calculated) {
                    Some(found) => failures.extend(found),
                    None => failures.push((first, failure)),
                },
            }
        }
        failures
    }

    /// What the rules of `area` say of one array formula entered in all of it: each cell is checked by the value that it
    /// will show.
    pub(crate) fn check_array_entry(&self, area: GridArea, input: &CellInput) -> Vec<ValidationFailure> {
        let cells = || (area.first().row()..=area.last().row())
            .flat_map(|row| (area.first().column()..=area.last().column()).filter_map(move |column| CellKey::new(area.sheet(), row, column).ok()));
        if !cells().any(|at| self.validation_of(at).is_some_and(|(rule, _)| rule.show_error)) {
            return Vec::new();
        }
        let values = (area.cell_count() > 1).then(|| self.array_values(area, input)).flatten();
        let failures = match &values {
            Some(values) => {
                let entries: Vec<_> = cells().zip(values.iter().map(Some)).collect();
                self.check_entries(&entries, &[])
            }
            None => cells().filter_map(|at| Some((at, self.check_entry(at, Some(input)).err()?))).collect(),
        };
        failures.into_iter().map(|(_, failure)| failure).collect()
    }

    /// The values that an array formula gives the cells of `area`, row by row. One row or column repeats, and a cell past
    /// the others has #N/A. `None` when the formula can't be calculated here.
    fn array_values(&self, area: GridArea, input: &CellInput) -> Option<Vec<CellInput>> {
        let CellInput::Formula(formula) = input else { return None };
        let at = area.first();
        let text = crate::session::HostSession::authored_formula(self, at, formula).text().to_string_lossy();
        let context = DetachedEvaluationContext::new_with_numeric_mode(
            &self.engine,
            &self.model,
            if self.shows_waiting_values() { DetachedReadPolicy::DisplayedValues } else { DetachedReadPolicy::CurrentValues },
            &self.options.numeric,
        )
        .ok()?;
        let value = context.compile(text.trim_start_matches('='), at, calc_fml::FormulaForm::Dynamic).ok()?.evaluate_in(&context, at).ok()?;
        let (rows, columns) = extent_of(&value)?;
        let mut values = Vec::new();
        for row in 0..area.row_count() {
            for column in 0..area.column_count() {
                let (row, column) = (if rows == 1 { 0 } else { row }, if columns == 1 { 0 } else { column });
                values.push(if row < rows && column < columns {
                    shown_input(&context, &value, row, column)?
                } else {
                    CellInput::Error(calc_doc_model::value::WorksheetErrorCode::NA)
                });
            }
        }
        Some(values)
    }

    /// [`Self::check_entries`] in the workbook as `after` has it, a table with one more row and the entries in it.
    pub fn check_entries_in(
        &self,
        after: &std::sync::Arc<calc_doc_model::ModelRoot>,
        entries: &[(CellKey, Option<&CellInput>)],
    ) -> Vec<(CellKey, ValidationFailure)> {
        let mut host = self.isolated_at(after.clone());
        // What stands where it stood keeps its value.
        host.engine = self.engine.rebuilt_holding_results(after, &|at| (self.model.cell(at) == after.cell(at)).then_some(at)).into();
        host.functions = self.functions.clone();
        host.check_entries(entries, &[])
    }

    /// Whether `input` is an item of the typed list of the cell at `at`, which is allowed in whatever form typing it
    /// gives: 50% is a number, 1/2 a date.
    fn is_typed_item(&self, at: CellKey, input: Option<&CellInput>) -> bool {
        let (Some(input), Some(items)) = (input, self.typed_items(at)) else { return false };
        let environment = self.entry_environment();
        items.iter().any(|item| {
            matches!(crate::entry::interpret_entry_at(item, Some(&environment), self.model(), at), Ok(Some(entered)) if entered == *input)
        })
    }

    /// The rule of the cell at `at` and its first cell, when the entry has to be calculated to be checked.
    fn calculated_rule(&self, at: CellKey, input: Option<&CellInput>) -> Option<(&Validation, CellKey)> {
        let (validation, origin) = self.validation_of(at)?;
        if validation.kind == "none"
            || !validation.show_error
            || input.is_none() && validation.allow_blank
            || self.is_typed_item(at, input)
        {
            return None;
        }
        // Under Manual calculation an entry is compared with the values the cells show, as the drop-down lists them,
        // before the next calculation (Excel 16.0.20625, dc-agj9n; measured for a list).
        if self.shows_waiting_values() && validation.kind != "custom" && !matches!(input, Some(CellInput::Formula(_))) {
            return None;
        }
        let formula_criteria = if validation.kind == "list" {
            validation
                .formula1
                .as_deref()
                .is_some_and(|f| literal_items(f).is_none())
        } else {
            [&validation.formula1, &validation.formula2]
                .into_iter()
                .flatten()
                .any(|f| f.trim().parse::<f64>().is_err())
        };
        (validation.kind == "custom" || formula_criteria || matches!(input, Some(CellInput::Formula(_))))
            .then_some((validation, origin))
    }

    fn check_entry_rule(
        &self,
        at: CellKey,
        input: Option<&CellInput>,
        alerts: bool,
        context: Option<&DetachedEvaluationContext<'_>>,
    ) -> Result<(), ValidationFailure> {
        let Some((validation, origin)) = self.validation_of(at) else {
            return Ok(());
        };
        if validation.kind == "none" || (alerts && !validation.show_error) || self.is_typed_item(at, input) {
            return Ok(());
        }
        let fail = || failure_of(validation);
        // The check of what a cell holds takes a blank as 0 where the rule does not ignore it, and as no length at all;
        // in a list of cells it is right beside a 0 (Excel 16.0.20729, 1 January 2027). An entry form still asks for a value.
        let blank = match validation.kind.as_str() {
            _ if alerts || validation.allow_blank => None,
            "whole" | "decimal" | "date" | "time" => calc_doc_model::FiniteNumber::new(0.).map(CellInput::Number),
            "list" if validation.formula1.as_deref().is_some_and(|list| literal_items(list).is_none()) => {
                calc_doc_model::FiniteNumber::new(0.).map(CellInput::Number)
            }
            "textLength" => calc_doc_model::CellText::new(calc_doc_model::value::ExcelText::from_interop_assignment("")).map(CellInput::Text),
            _ => None,
        };
        let Some(input) = input.or(blank.as_ref()) else {
            return if validation.allow_blank {
                Ok(())
            } else {
                Err(fail())
            };
        };
        let number = |input: &CellInput| match input {
            CellInput::Number(n) => Some(n.get()),
            _ => None,
        };
        let bound = |text: &Option<String>| self.validation_bound(text, origin, at, context);
        let meets = |value: f64| -> Option<bool> {
            meets(&validation.operator, value, bound(&validation.formula1)?, || bound(&validation.formula2), &self.options.numeric)
        };
        if matches!(input, CellInput::Formula(_)) {
            return Ok(());
        }
        let allowed = match validation.kind.as_str() {
            "whole" => number(input).is_some_and(|n| n.fract() == 0.0 && meets(n).unwrap_or(true)),
            "decimal" | "date" | "time" => number(input).is_some_and(|n| meets(n).unwrap_or(true)),
            "textLength" => {
                let text = match input {
                    CellInput::Text(text) => text.text().to_string_lossy(),
                    CellInput::Number(n) => {
                        let n = n.get();
                        if n.fract() == 0.0 && n.abs() < 1e15 {
                            format!("{}", n as i64)
                        } else {
                            format!("{n}")
                        }
                    }
                    CellInput::Logical(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
                    _ => String::new(),
                };
                meets(text.encode_utf16().count() as f64).unwrap_or(true)
            }
            "list" => {
                let literal = validation
                    .formula1
                    .as_deref()
                    .is_some_and(|f| f.trim().starts_with('"'));
                match self.validation_list_in(at, context.is_none(), context) {
                    Some(items) => items.iter().any(|item| matches(item, input, literal)),
                    None => true,
                }
            }
            _ => true,
        };
        if allowed { Ok(()) } else { Err(fail()) }
    }
    /// What the rules of `calculated` say of the entries where they read no formula that the entries change, so that
    /// nothing has to be calculated and no function of the workbook is called: a list in cells that the entry leaves
    /// alone, or a condition about the entry itself. `None` when a rule needs more than that.
    fn check_unaffected(
        &self,
        entries: &[(CellKey, Option<&CellInput>)],
        cleared: &[GridArea],
        calculated: &[(CellKey, &Validation, CellKey)],
    ) -> Option<Vec<(CellKey, ValidationFailure)>> {
        // A formula goes in as the value it gives, or the values where it fills more cells.
        let context = DetachedEvaluationContext::new(&self.engine, &self.model, DetachedReadPolicy::PublishedValues).ok()?;
        let mut given = Vec::with_capacity(entries.len());
        for &(at, input) in entries {
            let Some(CellInput::Formula(formula)) = input else {
                given.push((at, input.cloned()));
                continue;
            };
            // In the form that the cell will hold it in: most typed formulas read whole ranges.
            let formula = crate::session::HostSession::authored_formula(self, at, formula);
            let text = formula.text().to_string_lossy();
            let formula = context.compile(text.trim_start_matches('='), at, formula.form()).ok()?;
            let value = formula.evaluate_in(&context, at).ok()?;
            let (rows, columns) = extent_of(&value)?;
            if u64::from(rows) * u64::from(columns) > LIST_LIMIT as u64 {
                return None;
            }
            for (row, column) in (0..rows).flat_map(|row| (0..columns).map(move |column| (row, column))) {
                let cell = CellKey::new(at.sheet(), at.row() + row, at.column() + column).ok()?;
                // Cells in the way leave the formula with #SPILL!, which only a calculation finds.
                let here = GridArea::cell(cell);
                if cell != at
                    && (self.merged_areas(at.sheet()).iter().any(|merged| merged.intersection(here).is_some())
                        || self.model.definitions().tables().iter().any(|table| table.area.intersection(here).is_some())
                        || self.model.cell(cell).is_some()
                        || !matches!(context.read_cell(cell).ok()?.core_ref(), CoreRef::Empty)
                        || entries.iter().any(|&(other, _)| other == cell))
                {
                    return None;
                }
                given.push((cell, Some(shown_input(&context, &value, row, column)?)));
            }
        }
        let changed = given.iter().map(|&(at, _)| GridArea::cell(at)).chain(cleared.iter().copied());
        let mut affected = std::collections::BTreeSet::new();
        let mut waiting: Vec<GridArea> = changed.collect();
        while let Some(area) = waiting.pop() {
            for reader in self.engine.readers_of_area(&self.model, area) {
                if affected.insert(reader) {
                    waiting.push(self.engine.spill(reader).map_or(GridArea::cell(reader), |spill| spill.area()));
                }
            }
        }
        let given: Vec<_> = given.iter().map(|(at, input)| (*at, input.as_ref())).collect();
        let model = self.candidate_model(&given, cleared).ok()?;
        // What an entry changes has no value here, so a rule that reads it gives no answer.
        let engine = self.engine.rebuilt_holding_results(&model, &|at| (!affected.contains(&at)).then_some(at));
        let mut failures = Vec::new();
        for &(at, rule, origin) in calculated {
            if !self.check_candidate(&model, &engine, DetachedReadPolicy::PublishedValues, at, rule, origin).ok()? {
                failures.push((at, failure_of(rule)));
            }
        }
        Some(failures)
    }

    /// The workbook with the proposed entries, calculated in a disposable engine through the ordinary
    /// calculation path. The live model, results and history are never modified. Dependent
    /// formulas see the candidate too; no file cache supplies a validation value.
    fn candidate(
        &self,
        entries: &[(CellKey, Option<&CellInput>)],
        cleared: &[calc_value::GridArea],
    ) -> Result<(std::sync::Arc<calc_doc_model::ModelRoot>, calc_engine::EngineState), ValidationFailure> {
        // Providers can carry mutable state shared by their Rc. A scratch engine must not call
        // them as a side effect of an entry that may be rejected.
        // The host's own routes (fetch, import, RTD) are registered in every page; only a workbook
        // that calls a registered function, or a registered add-in or VBA function, is refused.
        if self.functions.names().any(|name| name != calc_uncertain::FUNCTION) || self.engine.has_user_calls() {
            return Err(unavailable(
                "Candidate validation with registered user functions is unavailable.",
            ));
        }
        if self.engine.nodes().take(4097).count() > 4096 {
            return Err(unavailable(
                "Candidate validation currently checks workbooks with at most 4,096 formulas.",
            ));
        }
        let model = self.candidate_model(entries, cleared)?;
        let mut engine = self.engine.rebuilt(&model);
        engine.set_tables_deferred(false);
        engine.set_workbook_facts(Some(self.workbook_facts()));
        let mut work = calc_engine::begin_recalc(&mut engine, &model, self.options.numeric.clone())
            .map_err(|_| unavailable("The candidate calculation cannot start."))?
            .with_external_inputs(self.rtd_inputs.clone());
        if engine.has_user_calls() {
            return Err(unavailable(
                "Candidate validation with registered user functions is unavailable.",
            ));
        }
        if calc_engine::step(
            &engine,
            &model,
            &mut work,
            calc_engine::WorkBudget::evaluations(32768),
            &mut calc_engine::Unobserved,
        ) != calc_engine::RecalcProgress::Complete
        {
            return Err(unavailable(
                "The candidate calculation needs more work or an external input.",
            ));
        }
        calc_engine::finish(&mut engine, &model, work)
            .map_err(|_| unavailable("The candidate calculation did not finish."))?;
        if !engine.circular_cells().is_empty() {
            return Err(unavailable(
                "Candidate validation of circular calculations is unavailable.",
            ));
        }
        Ok((model, engine))
    }

    /// The authored workbook with the proposed entries.
    fn candidate_model(
        &self,
        entries: &[(CellKey, Option<&CellInput>)],
        cleared: &[calc_value::GridArea],
    ) -> Result<std::sync::Arc<calc_doc_model::ModelRoot>, ValidationFailure> {
        use calc_doc_model::{ArrayFormula, ArrayKind, FormulaText, OpBatch, WorkbookOp};
        let operation = |(at, input): (CellKey, Option<&CellInput>)| Ok(match input {
            Some(CellInput::Formula(f)) => {
                let file = calc_doc::file_form_on_sheet(f, &self.model, at.sheet())
                    .map_err(|_| unavailable("The candidate formula cannot be read."))?;
                let f = FormulaText::with_form(
                    calc_value::ExcelText::from_utf16_code_units(file.text),
                    f.form(),
                )
                .map_err(|_| unavailable("The candidate formula cannot be read."))?;
                if file.dynamic {
                    WorkbookOp::SetArray {
                        array: ArrayFormula::new(
                            calc_value::GridArea::cell(at),
                            ArrayKind::Dynamic { collapsed: false },
                        ),
                        input: CellInput::Formula(f),
                    }
                } else {
                    WorkbookOp::SetCell {
                        at,
                        input: CellInput::Formula(f),
                    }
                }
            }
            Some(input) => WorkbookOp::SetCell {
                at,
                input: input.clone(),
            },
            None => WorkbookOp::Clear {
                area: calc_value::GridArea::cell(at),
            },
        });
        let mut operations: Vec<_> = cleared.iter().map(|&area| WorkbookOp::Clear { area }).collect();
        for &entry in entries {
            operations.push(operation(entry)?);
        }
        let batch = OpBatch {
            base: self.model.revision(),
            operations,
        };
        Ok(calc_doc::prepare_edit(&self.model, &batch)
            .map_err(|_| unavailable("The entry cannot be applied to its cells."))?
            .into_model())
    }

    /// Whether `rule` allows what the cell at `at` holds in the calculated candidate.
    fn check_candidate(
        &self,
        model: &calc_doc_model::ModelRoot,
        engine: &calc_engine::EngineState,
        policy: DetachedReadPolicy,
        at: CellKey,
        rule: &Validation,
        origin: CellKey,
    ) -> Result<bool, ValidationFailure> {
        let context = DetachedEvaluationContext::new_with_numeric_mode(
            engine,
            model,
            policy,
            &self.options.numeric,
        )
        .map_err(|_| unavailable("The candidate snapshot is unavailable."))?;
        let values = CandidateValues { context };
        let value = values
            .cell(at)
            .ok_or_else(|| unavailable("The candidate has no calculated value."))?;
        if matches!(value.core_ref(), CoreRef::Empty) && rule.allow_blank {
            return Ok(true);
        }
        let bound = |f: &Option<String>| -> Option<f64> {
            match values.single(f.as_deref()?, origin, at)?.core_ref() {
                CoreRef::Number(n) => Some(n),
                _ => None,
            }
        };
        let meets = |v: f64| -> Option<bool> {
            meets(&rule.operator, v, bound(&rule.formula1)?, || bound(&rule.formula2), &self.options.numeric)
        };
        match rule.kind.as_str() {
            "custom" => values
                .first(
                    rule.formula1
                        .as_deref()
                        .ok_or_else(|| unavailable("The validation formula is missing."))?,
                    origin,
                    at,
                )
                .and_then(|v| match v.core_ref() {
                    CoreRef::Logical(b) => Some(b),
                    CoreRef::Number(n) => Some(n != 0.),
                    CoreRef::Error(_) | CoreRef::Empty => Some(false),
                    _ => None,
                }),
            "whole" | "decimal" | "date" | "time" => match value.core_ref() {
                CoreRef::Number(n) => {
                    if rule.kind == "whole" && n.fract() != 0. {
                        Some(false)
                    } else {
                        meets(n)
                    }
                }
                _ => Some(false),
            },
            "textLength" => meets(crate::chart::text_of(&value).encode_utf16().count() as f64),
            "list" => rule.formula1.as_deref().and_then(|f| {
                let literal = literal_items(f);
                let is_literal = literal.is_some();
                let items = if let Some(items) = literal {
                    Some(
                        items
                            .into_iter()
                            .map(|s| {
                                Some(CalcValue::text(
                                    calc_value::ExcelText::from_utf16_code_units(
                                        s.encode_utf16().collect(),
                                    ),
                                ))
                            })
                            .collect(),
                    )
                } else {
                    values.formula(f, origin, at)
                }?;
                let input = value_input(&value)?;
                Some(
                    items
                        .into_iter()
                        .flatten()
                        .any(|item| matches(&item, &input, is_literal)),
                )
            }),
            _ => None,
        }
        .ok_or_else(|| unavailable("The validation criteria have no current calculated value."))
    }

    fn shows_waiting_values(&self) -> bool {
        self.calc_mode() == calc_doc::CalcMode::Manual
    }

    /// Whether a custom rule entered now for the cell at `at` gives an error or is a range of several cells, with which
    /// Excel's `Validation.Add` refuses it (Excel 16.0.20625 and 16.0.20729, 25 and 26 December 2026).
    pub(crate) fn custom_rule_gives_an_error(&self, rule: &Validation, at: CellKey) -> bool {
        let Some(text) = rule.formula1.as_deref().filter(|_| rule.kind == "custom") else { return false };
        let context = DetachedEvaluationContext::new_with_numeric_mode(
            &self.engine, &self.model, DetachedReadPolicy::CurrentValues, &self.options.numeric,
        );
        let Ok(context) = context else { return false };
        let formula = context.compile(text.trim_start_matches('='), at, calc_fml::FormulaForm::Dynamic);
        let Some(value) = formula.ok().and_then(|formula| formula.evaluate_in(&context, at).ok()) else { return false };
        let several = matches!(value.core_ref(), CoreRef::Reference(range) if range.areas().iter().map(|area| area.cell_count()).sum::<u64>() > 1);
        several || first_of(value, |at| context.read_cell(at).ok()).is_some_and(|value| matches!(value.core_ref(), CoreRef::Error(_)))
    }

    fn validation_bound(
        &self,
        text: &Option<String>,
        origin: CellKey,
        at: CellKey,
        context: Option<&DetachedEvaluationContext<'_>>,
    ) -> Option<f64> {
        let text = text.as_deref()?.trim_start_matches('=');
        if let Ok(n) = text.trim().parse::<f64>() {
            return n.is_finite().then_some(n);
        }
        match self.criterion(text, origin, at, context)?.core_ref() {
            CoreRef::Number(n) if n.is_finite() => Some(n),
            _ => None,
        }
    }

    /// The value of a rule's formula `text` for the cell `at`.
    fn criterion(&self, text: &str, origin: CellKey, at: CellKey, context: Option<&DetachedEvaluationContext<'_>>) -> Option<CalcValue> {
        let text = text.trim_start_matches('=');
        let owned;
        let context = match context {
            Some(context) => context,
            None => {
                owned = if self.shows_waiting_values() {
                    DetachedEvaluationContext::new(&self.engine, &self.model, DetachedReadPolicy::DisplayedValues)
                } else {
                    DetachedEvaluationContext::new_with_numeric_mode(
                        &self.engine,
                        &self.model,
                        DetachedReadPolicy::CurrentValues,
                        &self.options.numeric,
                    )
                }
                .ok()?;
                &owned
            }
        };
        let formula = context
            .compile(text, origin, calc_fml::FormulaForm::Legacy)
            .ok()?;
        formula.evaluate_in(context, at).ok()
    }

    /// Inspect the current published cell, independent of whether its entry alert is enabled.
    /// File caches, stale or refused calculations and unavailable criteria remain counted apart.
    pub fn validation_status(&self, at: CellKey) -> Option<ValidationStatus> {
        let context = DetachedEvaluationContext::new_with_numeric_mode(
            &self.engine,
            &self.model,
            DetachedReadPolicy::CurrentValues,
            &self.options.numeric,
        )
        .ok()?;
        self.validation_status_in(at, &context, false)
    }

    /// Whether the cell `at` keeps its rule by the values that the sheets show, which are what a macro reads: in Manual
    /// those that were calculated last, with which an entry is compared too, and those that the file saved. The error says
    /// why the rule cannot be judged.
    pub(crate) fn shows_valid(&self, at: CellKey) -> Result<bool, &'static str> {
        let context = DetachedEvaluationContext::new_with_numeric_mode(
            &self.engine,
            &self.model,
            DetachedReadPolicy::DisplayedValues,
            &self.options.numeric,
        )
        .map_err(|_| "The workbook has no current values")?;
        match self.validation_status_in(at, &context, true) {
            Some(ValidationStatus::Invalid(_)) => Ok(false),
            Some(ValidationStatus::Unavailable { reason, .. }) => Err(reason),
            Some(ValidationStatus::Valid) | None => Ok(true),
        }
    }

    /// With `calls`, a custom rule runs the workbook's own functions too.
    fn validation_status_in(
        &self,
        at: CellKey,
        context: &DetachedEvaluationContext<'_>,
        calls: bool,
    ) -> Option<ValidationStatus> {
        let (rule, origin) = self.validation_of(at)?;
        if rule.kind == "none" {
            return None;
        }
        let unavailable = |reason| {
            Some(ValidationStatus::Unavailable {
                reason,
                owner: "dc-971p",
            })
        };
        let current = match context.read_cell(at) {
            Ok(value) => value,
            Err(_) => return unavailable("The cell has no current calculated value"),
        };
        let value = (!matches!(current.core_ref(), CoreRef::Empty)).then_some(&current);
        if self
            .merged_areas(at.sheet())
            .iter()
            .any(|area| area.contains(at) && area.first() != at)
        {
            return unavailable("Validation on a covered merged cell cannot be checked");
        }
        let blank = value.is_none_or(|v| matches!(v.core_ref(), CoreRef::Empty));
        if blank && rule.allow_blank {
            return Some(ValidationStatus::Valid);
        }
        if rule.kind == "custom" {
            let Some(formula) = rule.formula1.as_deref().and_then(|f| {
                context
                    .compile(
                        f.trim_start_matches('='),
                        origin,
                        calc_fml::FormulaForm::Dynamic,
                    )
                    .ok()
            }) else {
                return unavailable("The custom validation formula is unavailable");
            };
            let value = if calls { formula.evaluate_asked(context, at, &self.functions) } else { formula.evaluate_in(context, at) };
            let Some(value) = value.ok().and_then(|value| first_of(value, |at| context.read_cell(at).ok())) else {
                return unavailable("The custom validation formula has no current value");
            };
            let allowed = match value.core_ref() {
                CoreRef::Logical(b) => b,
                CoreRef::Number(n) => n != 0.,
                // An error allows nothing: Circle Invalid Data circles the cell (Excel 16.0.20625, 25 December 2026).
                CoreRef::Error(_) | CoreRef::Empty => false,
                _ => return unavailable("The custom validation formula has no truth value"),
            };
            return Some(if allowed {
                ValidationStatus::Valid
            } else {
                ValidationStatus::Invalid(failure_of(rule))
            });
        }
        // A bound that is an error, such as a cell that is gone, allows nothing (Excel 16.0.20729, 1 January 2027).
        let is_error = |text: &Option<String>, only: Option<calc_value::WorksheetErrorCode>| {
            let value = text.as_deref().and_then(|text| self.criterion(text, origin, at, Some(context)));
            value.is_some_and(|value| matches!(value.core_ref(), CoreRef::Error(error) if only.is_none_or(|only| only == error)))
        };
        let two = matches!(rule.operator.as_str(), "between" | "notBetween" | "");
        match rule.kind.as_str() {
            "whole" | "decimal" | "date" | "time" | "textLength" => {
                if is_error(&rule.formula1, None) || two && is_error(&rule.formula2, None) {
                    return Some(ValidationStatus::Invalid(failure_of(rule)));
                }
                if !matches!(
                    rule.operator.as_str(),
                    "" | "between"
                        | "notBetween"
                        | "equal"
                        | "notEqual"
                        | "greaterThan"
                        | "lessThan"
                        | "greaterThanOrEqual"
                        | "lessThanOrEqual"
                ) {
                    return unavailable("This validation comparison is unavailable");
                }
                if self
                    .validation_bound(&rule.formula1, origin, at, Some(context))
                    .is_none()
                    || (two
                        && self
                            .validation_bound(&rule.formula2, origin, at, Some(context))
                            .is_none())
                {
                    return unavailable("A validation bound has no current value");
                }
            }
            "list" => {
                if self.validation_list_in(at, false, Some(context)).is_none() {
                    // Read as one cell, a range can give #VALUE!, which says nothing of the list.
                    if is_error(&rule.formula1, Some(calc_value::WorksheetErrorCode::Ref)) {
                        return Some(ValidationStatus::Invalid(failure_of(rule)));
                    }
                    return unavailable("The validation list has no current values");
                }
            }
            _ => return unavailable("This validation type is unavailable"),
        }
        let input = match value.map(|v| v.core_ref()) {
            None | Some(CoreRef::Empty) => None,
            Some(CoreRef::Number(n)) => match calc_doc_model::FiniteNumber::new(n) {
                Some(n) => Some(CellInput::Number(n)),
                None => return unavailable("The cell number cannot be checked"),
            },
            Some(CoreRef::Text(t)) => match calc_doc_model::CellText::new(t.clone()) {
                Some(t) => Some(CellInput::Text(t)),
                None => return unavailable("The cell text is too long to check"),
            },
            Some(CoreRef::Logical(b)) => Some(CellInput::Logical(b)),
            Some(CoreRef::Error(e)) => Some(CellInput::Error(e)),
            _ => return unavailable("This cell value cannot be checked"),
        };
        Some(
            match self.check_entry_rule(at, input.as_ref(), false, Some(context)) {
                Ok(()) => ValidationStatus::Valid,
                Err(f) => ValidationStatus::Invalid(f),
            },
        )
    }

    /// Bounded, deduplicated worksheet audit. Unchecked cells are explicit, never counted valid.
    pub fn scan_validation(&self, sheet: calc_doc_model::value::SheetId) -> ValidationScan {
        const LIMIT: usize = 10_000;
        let mut report = ValidationScan::default();
        let mut keys = std::collections::BTreeSet::new();
        {
            'rules: for rule in self
                .model
                .definitions()
                .validations(sheet)
                .iter()
                .filter(|r| r.kind != "none")
            {
                for area in rule.areas.iter().filter_map(|&(t, l, b, r)| {
                    calc_value::GridArea::new(
                        CellKey::new(sheet, t, l).ok()?,
                        CellKey::new(sheet, b, r).ok()?,
                    )
                    .ok()
                }) {
                    for row in area.first().row()..=area.last().row() {
                        for col in area.first().column()..=area.last().column() {
                            let at = CellKey::new(sheet, row, col).expect("valid validation area");
                            if keys.contains(&at) {
                                continue;
                            }
                            if keys.len() == LIMIT {
                                report.truncated = true;
                                break 'rules;
                            }
                            keys.insert(at);
                        }
                    }
                }
            }
        }
        let mut reasons = std::collections::BTreeMap::<String, u32>::new();
        let context = DetachedEvaluationContext::new_with_numeric_mode(
            &self.engine,
            &self.model,
            DetachedReadPolicy::CurrentValues,
            &self.options.numeric,
        )
        .expect("host model and engine share a revision");
        for at in keys {
            report.checked += 1;
            match self.validation_status_in(at, &context, false) {
                Some(ValidationStatus::Invalid(_)) => report.invalid.push(at),
                Some(ValidationStatus::Unavailable { reason, .. }) => {
                    report.unavailable += 1;
                    *reasons.entry(reason.into()).or_default() += 1;
                }
                _ => report.valid += 1,
            }
        }
        report.reasons = reasons.into_iter().collect();
        report
    }
}

/// Whether `value` keeps to a limit `one`, and to the other limit where the operator has two. The numbers are compared as
/// `=115<=C2` compares them, to 15 digits (Excel 16.0.20729, 1 January 2027).
fn meets(operator: &str, value: f64, one: f64, two: impl FnOnce() -> Option<f64>, mode: &calc_value::NumericMode) -> Option<bool> {
    let against = |limit: f64| calc_func::number_order(value, limit, mode).unwrap_or_else(|| value.total_cmp(&limit));
    Some(match operator {
        "equal" => against(one).is_eq(),
        "notEqual" => against(one).is_ne(),
        "greaterThan" => against(one).is_gt(),
        "lessThan" => against(one).is_lt(),
        "greaterThanOrEqual" => against(one).is_ge(),
        "lessThanOrEqual" => against(one).is_le(),
        _ => {
            let two = two()?;
            let inside = against(one.min(two)).is_ge() && against(one.max(two)).is_le();
            inside != (operator == "notBetween")
        }
    })
}

/// Whether a list item matches an entry: a number by value (an item written as text read as a
/// number when it is one), a text exactly for a list written in the rule and regardless of case
/// for one read from cells, a logical by value.
fn matches(item: &CalcValue, input: &CellInput, literal: bool) -> bool {
    match (item.core_ref(), input) {
        (CoreRef::Number(a), CellInput::Number(b)) => a == b.get(),
        (CoreRef::Text(a), CellInput::Number(b)) => a
            .to_string_lossy()
            .trim()
            .parse::<f64>()
            .is_ok_and(|a| a == b.get()),
        (CoreRef::Text(a), CellInput::Text(b)) => {
            let (a, b) = (a.to_string_lossy(), b.text().to_string_lossy());
            if literal {
                a == b
            } else {
                a.to_lowercase() == b.to_lowercase()
            }
        }
        (CoreRef::Logical(a), CellInput::Logical(b)) => a == *b,
        _ => false,
    }
}

struct CandidateValues<'a> {
    context: DetachedEvaluationContext<'a>,
}
impl CandidateValues<'_> {
    fn cell(&self, at: CellKey) -> Option<CalcValue> {
        self.context.read_cell(at).ok()
    }
    /// The one value a limit has in its cell: of a range, the cell in the same row or column.
    fn single(&self, text: &str, origin: CellKey, at: CellKey) -> Option<CalcValue> {
        let formula = self.context.compile(text.trim_start_matches('='), origin, calc_fml::FormulaForm::Legacy).ok()?;
        formula.evaluate_in(&self.context, at).ok()
    }
    /// The one value by which a custom condition judges.
    fn first(&self, text: &str, origin: CellKey, at: CellKey) -> Option<CalcValue> {
        let formula = self.context.compile(text.trim_start_matches('='), origin, calc_fml::FormulaForm::Dynamic).ok()?;
        first_of(formula.evaluate_in(&self.context, at).ok()?, |at| self.cell(at))
    }
    fn formula(&self, text: &str, origin: CellKey, at: CellKey) -> Option<Vec<Option<CalcValue>>> {
        let formula = self
            .context
            .compile(
                text.trim_start_matches('='),
                origin,
                calc_fml::FormulaForm::Dynamic,
            )
            .ok()?;
        let value = formula.with_reference_result().evaluate_in(&self.context, at).ok()?;
        match value.core_ref() {
            CoreRef::Reference(r) => {
                let mut values = Vec::new();
                for area in r.areas() {
                    if values.len() as u64 + area.cell_count() > LIST_LIMIT as u64 {
                        return None;
                    }
                    for row in area.first().row()..=area.last().row() {
                        for col in area.first().column()..=area.last().column() {
                            values.push(Some(self.cell(CellKey::new(area.sheet(), row, col).ok()?)?));
                        }
                    }
                }
                Some(values)
            }
            CoreRef::Array(a) => Some(a.iter_row_major().cloned().map(Some).collect()),
            _ => Some(vec![Some(value)]),
        }
    }
}
/// The value by which a condition over several cells judges: that of the first (Excel 16.0.20729, 26 December 2026).
fn first_of(value: CalcValue, read: impl FnOnce(CellKey) -> Option<CalcValue>) -> Option<CalcValue> {
    match value.core_ref() {
        CoreRef::Reference(reference) => read(reference.areas().first()?.first()),
        CoreRef::Array(array) => array.iter_row_major().next().cloned(),
        _ => Some(value),
    }
}
/// The rows and columns of a formula's result.
fn extent_of(value: &CalcValue) -> Option<(u32, u32)> {
    Some(match value.core_ref() {
        CoreRef::Array(array) => (array.shape().rows.try_into().ok()?, array.shape().cols.try_into().ok()?),
        CoreRef::Reference(reference) => match reference.areas() {
            [area] => (area.row_count(), area.column_count()),
            _ => return None,
        },
        _ => (1, 1),
    })
}
/// What the cell shows that takes the given row and column of a formula's result. A blank shows as 0.
fn shown_input(context: &DetachedEvaluationContext<'_>, value: &CalcValue, row: u32, column: u32) -> Option<CellInput> {
    let value = match value.core_ref() {
        CoreRef::Array(array) => array.get(row as usize, column as usize)?.clone(),
        CoreRef::Reference(reference) => {
            let first = reference.areas().first()?.first();
            context.read_cell(CellKey::new(first.sheet(), first.row() + row, first.column() + column).ok()?).ok()?
        }
        _ => value.clone(),
    };
    if matches!(value.core_ref(), CoreRef::Empty) { value_input(&CalcValue::number(0.)) } else { value_input(&value) }
}
fn value_input(v: &CalcValue) -> Option<CellInput> {
    match v.core_ref() {
        CoreRef::Number(n) => Some(CellInput::Number(calc_doc_model::FiniteNumber::new(n)?)),
        CoreRef::Text(t) => Some(CellInput::Text(calc_doc_model::CellText::new(t.clone())?)),
        CoreRef::Logical(b) => Some(CellInput::Logical(b)),
        CoreRef::Error(e) => Some(CellInput::Error(e)),
        _ => None,
    }
}
