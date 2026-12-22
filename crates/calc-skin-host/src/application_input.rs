//! What a person typed or picked for `Application.InputBox`, read as its `Type` asks (dc-6jmhe).

use calc_doc_model::CellInput;
use calc_func::TextReference;
use calc_host::automation::qualified_address;
use calc_host::value::{CalcValue, CellKey, CoreRef, GridArea, WorksheetErrorCode};
use calc_host::{EntryRefusal, HostSession, HostState};
use calc_host_vba::DialogReply;
use calc_object_model::profile::worksheet_function::from_calc;
use calc_object_model::{AutoArray, AutoValue};
use calc_skin::grid::{Area, Sheet};
use calc_skin::{EntryFault, PromptValue, SourceRef, SurfaceFault};

/// The kinds of value `Type` sums (Microsoft Learn, Application.InputBox method).
const NUMBER: u16 = 1;
const TEXT: u16 = 2;
const LOGICAL: u16 = 4;
const RANGE: u16 = 8;
const ERROR: u16 = 16;
const ARRAY: u16 = 64;

/// What the prompt returns for an entry, as Excel 16.0.20625 does (the observations are on dc-6jmhe), or why it
/// stays open.
pub(crate) fn read(session: &HostSession, value: &PromptValue, mask: u16, alerts: bool) -> Result<PromptValue, SurfaceFault> {
    let PromptValue::Entry(text) = value else { return Err(SurfaceFault::WrongType) };
    let host = session.host();
    let at = session.selection().active.ok_or(SurfaceFault::WrongType)?;
    let fault = |why| SurfaceFault::Entry { why, silent: !alerts };
    let entered = match calc_host::interpret_entry_in(text, Some(&host.entry_environment())) {
        Ok(entered) => entered,
        Err(EntryRefusal::Rejected { .. } | EntryRefusal::EmptyFormula) => return Err(fault(formula_fault(text))),
        Err(_) => return Err(SurfaceFault::WrongType),
    };
    if text.is_empty() && mask & TEXT == 0 {
        return Err(fault(EntryFault::Formula));
    }
    let formula = text.strip_prefix('=');
    let r1c1 = formula.map(|formula| host.formula_text_r1c1(formula, at).ok_or_else(|| fault(formula_fault(text)))).transpose()?;
    if mask == 0 {
        return Ok(PromptValue::Text(match (r1c1, entered) {
            (Some(formula), _) => formula,
            (_, Some(CellInput::Number(number))) => format!("={}", calc_skin::clipboard::number_text(number.get())),
            (_, Some(CellInput::Logical(value))) => format!("={}", logical(value)),
            (_, Some(CellInput::Error(error))) => format!("={}", error.excel_spelling()),
            _ => format!("=\"{}\"", text.replace('"', "\"\"")),
        }));
    }
    let named = formula.unwrap_or(text);
    if mask & (RANGE | ARRAY) != 0
        && let Some((sheet, areas)) = areas(host, at, named)
    {
        if mask & RANGE != 0 {
            let areas = areas.into_iter().map(Area::of).collect();
            return Ok(PromptValue::Range(SourceRef::Cells { sheet, areas }));
        }
        let mut value = evaluate(host, at, named)?;
        if let [area] = areas[..] {
            // A formula reads an empty cell as zero; the array keeps it empty.
            let empty = |row: usize, column: usize| {
                CellKey::new(area.first().sheet(), area.first().row() + row as u32, area.first().column() + column as u32)
                    .is_ok_and(|at| host.model().cell(at).is_none() && host.spill_owner(at).is_none())
            };
            match &mut value {
                PromptValue::Array(rows) => {
                    for (row, values) in rows.iter_mut().enumerate() {
                        for (column, value) in values.iter_mut().enumerate() {
                            if empty(row, column) {
                                *value = PromptValue::Empty;
                            }
                        }
                    }
                }
                one if empty(0, 0) => *one = PromptValue::Empty,
                _ => {}
            }
        }
        return taken(value, mask).ok_or(fault(EntryFault::Array));
    }
    // Text typed as it stands is that text: 12 is 12 and 50% is 50%.
    if mask & (NUMBER | LOGICAL | ERROR | ARRAY) == 0 && formula.is_none() {
        return if mask & TEXT != 0 { Ok(PromptValue::Text(text.clone())) } else { Err(fault(EntryFault::Reference)) };
    }
    let value = match (formula, entered) {
        (Some(formula), _) => {
            let mut value = evaluate(host, at, formula)?;
            if matches!(value, PromptValue::Number(_) | PromptValue::Array(_))
                && mask & TEXT != 0
                && mask & (NUMBER | LOGICAL | ARRAY) == 0
            {
                // The text a formula makes of a number.
                value = evaluate(host, at, &format!("\"\"&({formula})"))?;
            }
            match value {
                PromptValue::Array(rows) if mask & ARRAY == 0 => {
                    rows.into_iter().flatten().next().ok_or(SurfaceFault::WrongType)?
                }
                // An error typed as it stands is text, and the error of a formula is not.
                PromptValue::Error(_) if mask & (ERROR | ARRAY) == 0 => return Err(fault(wrong(mask))),
                value => value,
            }
        }
        (None, Some(CellInput::Number(number))) => PromptValue::Number(number.get()),
        (None, Some(CellInput::Logical(value))) => PromptValue::Boolean(value),
        (None, Some(CellInput::Error(error))) => PromptValue::Error(error.excel_spelling().into()),
        _ => PromptValue::Text(text.clone()),
    };
    taken(value, mask).ok_or_else(|| fault(wrong(mask)))
}

/// The message for an entry that is none of the kinds in `mask`: that of the lowest.
fn wrong(mask: u16) -> EntryFault {
    match mask {
        _ if mask & NUMBER != 0 => EntryFault::Number,
        _ if mask & TEXT != 0 => EntryFault::Text,
        _ if mask & LOGICAL != 0 => EntryFault::Logical,
        _ if mask & RANGE != 0 => EntryFault::Reference,
        _ => EntryFault::Array,
    }
}

fn logical(value: bool) -> &'static str {
    if value { "TRUE" } else { "FALSE" }
}

/// `value` as one of the kinds in `mask`: as it is, or else converted.
fn taken(value: PromptValue, mask: u16) -> Option<PromptValue> {
    use PromptValue::{Array, Boolean, Empty, Error, Number, Text};
    if value.fits_type_mask(mask) {
        return Some(value);
    }
    let kind = |bit| mask & bit != 0;
    Some(match value {
        Boolean(value) if kind(NUMBER) => Number(f64::from(u8::from(value))),
        Empty if kind(NUMBER) => Number(0.0),
        Number(value) if kind(LOGICAL) => Boolean(value != 0.0),
        Empty if kind(LOGICAL) => Boolean(false),
        // One value typed is an array of one. A text alone is not.
        Number(_) | Boolean(_) | Error(_) if kind(ARRAY) => Array(vec![vec![value]]),
        Boolean(value) if kind(TEXT) => Text(logical(value).into()),
        Error(spelling) if kind(TEXT) => Text(spelling),
        Empty if kind(TEXT) => Text(String::new()),
        Number(_) | Boolean(_) | Text(_) | Empty if kind(ERROR) => Error(WorksheetErrorCode::Value.excel_spelling().into()),
        _ => return None,
    })
}

/// Which of the grid's two messages a formula that does not parse gets.
fn formula_fault(text: &str) -> EntryFault {
    if text.trim_end().ends_with(['+', '-', '*', '/', '^', '&', '<', '>', ',']) || (text.len() > 1 && text.trim_end().ends_with('=')) {
        EntryFault::Incomplete
    } else {
        EntryFault::Formula
    }
}

fn evaluate(host: &HostState, at: CellKey, formula: &str) -> Result<PromptValue, SurfaceFault> {
    host.evaluate_formula_text(formula, at).ok().as_ref().and_then(prompt_value).ok_or(SurfaceFault::WrongType)
}

/// The areas of one worksheet that `text` names.
fn areas(host: &HostState, at: CellKey, text: &str) -> Option<(Sheet, Vec<GridArea>)> {
    let mut areas = Vec::new();
    // Commas between references, but not in a quoted sheet name.
    let mut quoted = false;
    for part in text.split(|c| {
        quoted ^= c == '\'';
        c == ',' && !quoted
    }) {
        let TextReference::Area(area) = host.resolve_reference_text(at, part.trim()) else { return None };
        areas.push(area);
    }
    let sheet = areas.first()?.first().sheet();
    areas.iter().all(|area| area.first().sheet() == sheet).then(|| (Sheet::of(sheet), areas))
}

fn prompt_value(value: &CalcValue) -> Option<PromptValue> {
    Some(match value.core_ref() {
        CoreRef::Number(number) => PromptValue::Number(number),
        CoreRef::Text(text) => PromptValue::Text(text.to_string_lossy()),
        CoreRef::Logical(value) => PromptValue::Boolean(value),
        CoreRef::Error(error) => PromptValue::Error(error.excel_spelling().into()),
        CoreRef::Empty => PromptValue::Empty,
        CoreRef::Array(array) => {
            let values: Vec<_> = array.iter_row_major().map(prompt_value).collect::<Option<_>>()?;
            PromptValue::Array(values.chunks(array.shape().cols).map(<[_]>::to_vec).collect())
        }
        _ => return None,
    })
}

/// The value as the object model returns it to VBA.
pub(crate) fn reply(session: &HostSession, value: PromptValue) -> DialogReply {
    if let PromptValue::Range(source) = &value {
        let SourceRef::Cells { sheet, areas } = source else { return DialogReply::Unavailable };
        let Some(name) = session.host().model().sheet_by_id(sheet.id()).map(|sheet| sheet.name().text().to_string_lossy())
        else {
            return DialogReply::Unavailable;
        };
        let areas: Option<Vec<_>> = areas.iter().map(|area| area.area()).collect();
        return areas.map_or(DialogReply::Unavailable, |areas| DialogReply::Range(qualified_address(&name, &areas)));
    }
    automation(value).map_or(DialogReply::Unavailable, DialogReply::Value)
}

fn automation(value: PromptValue) -> Option<AutoValue> {
    Some(match value {
        PromptValue::Text(text) => AutoValue::text(&text),
        PromptValue::Number(number) => AutoValue::R8(number),
        PromptValue::Boolean(value) => AutoValue::Bool(value),
        PromptValue::Empty => AutoValue::Empty,
        PromptValue::Error(spelling) => {
            let error = WorksheetErrorCode::all().into_iter().find(|error| error.excel_spelling() == spelling)?;
            from_calc(&CalcValue::error(error)).ok()?
        }
        PromptValue::Array(rows) => {
            let (height, width) = (rows.len(), rows.first()?.len());
            let values = rows.into_iter().flatten().map(automation).collect::<Option<_>>()?;
            AutoValue::Array(Box::new(if (height, width) == (1, 1) {
                AutoArray::vector(1, values)
            } else {
                AutoArray::matrix(height as u32, width as u32, (1, 1), values)
            }))
        }
        PromptValue::Range(_) | PromptValue::Entry(_) => return None,
    })
}
