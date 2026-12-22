//! What a person typed or picked for `Application.InputBox`, read as its `Type` asks (dc-6jmhe).

use calc_doc_model::CellInput;
use calc_func::TextReference;
use calc_host::automation::qualified_address;
use calc_host::value::{CalcValue, CellKey, CoreRef, GridArea, WorksheetErrorCode};
use calc_host::{HostSession, HostState};
use calc_host_vba::DialogReply;
use calc_object_model::profile::worksheet_function::from_calc;
use calc_object_model::{AutoArray, AutoValue};
use calc_skin::grid::{Area, Sheet};
use calc_skin::{PromptValue, SourceRef};

/// The kinds of value `Type` sums (Microsoft Learn, Application.InputBox method).
const NUMBER: u16 = 1;
const TEXT: u16 = 2;
const RANGE: u16 = 8;

/// `None` when the prompt does not take the entry.
pub(crate) fn read(session: &HostSession, value: &PromptValue, mask: u16) -> Option<PromptValue> {
    let PromptValue::Entry(text) = value else { return None };
    let host = session.host();
    let at = session.selection().active?;
    // 0 is a formula, returned as text.
    if mask == 0 {
        return Some(PromptValue::Text(text.clone()));
    }
    let formula = text.strip_prefix('=');
    if mask & RANGE != 0
        && let Some((sheet, areas)) = areas(host, at, formula.unwrap_or(text))
    {
        let areas = areas.into_iter().map(Area::of).collect();
        return Some(PromptValue::Range(SourceRef::Cells { sheet, areas }));
    }
    let read = match formula {
        Some(formula) => prompt_value(&host.evaluate_formula_text(formula, at).ok()?),
        None => match calc_host::interpret_entry_in(text, Some(&host.entry_environment())).ok()? {
            Some(CellInput::Number(number)) => Some(PromptValue::Number(number.get())),
            Some(CellInput::Logical(value)) => Some(PromptValue::Boolean(value)),
            Some(CellInput::Error(error)) => Some(PromptValue::Error(error.excel_spelling().into())),
            _ => None,
        },
    };
    match read {
        Some(value) if value.fits_type_mask(mask) => Some(value),
        // One value is an array of one.
        Some(value) if mask & 64 != 0 && !matches!(value, PromptValue::Array(_)) => {
            Some(PromptValue::Array(vec![vec![value]]))
        }
        _ => (mask & TEXT != 0).then(|| PromptValue::Text(text.clone())),
    }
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
        // Excel's empty cell reads as zero in a formula's result.
        CoreRef::Empty => PromptValue::Number(0.0),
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
        PromptValue::Error(spelling) => {
            let error = WorksheetErrorCode::all().into_iter().find(|error| error.excel_spelling() == spelling)?;
            from_calc(&CalcValue::error(error)).ok()?
        }
        PromptValue::Array(rows) => {
            let (height, width) = (rows.len(), rows.first()?.len());
            let values = rows.into_iter().flatten().map(automation).collect::<Option<_>>()?;
            AutoValue::Array(Box::new(AutoArray::matrix(height as u32, width as u32, (1, 1), values)))
        }
        PromptValue::Range(_) | PromptValue::Entry(_) => return None,
    })
}
