//! A cell given where a member takes a number or a name: `Cells(Range("A1"), 2)` (Excel 16.0.20729, 28 December 2026,
//! calc-host-vba/tests/fixtures/real-macros-2, dc-3zb90).
use super::ownership::class_name;
use super::*;

/// What a member makes of a cell.
#[derive(Clone, Copy, PartialEq)]
enum Taken {
    /// Its number: a text that is no number is a type mismatch, and an empty cell is 0.
    Number,
    /// What stands in it.
    Value,
    /// Nothing: Excel refuses the cell.
    Nothing,
}

fn taken(target: &ObjectRef, call: &Call<'_>) -> Option<Taken> {
    match (class_name(target).trim_start_matches('_'), call.member.name.as_str()) {
        ("Range", "Offset" | "Resize" | "Item" | "_Default" | "Cells" | "Rows" | "Columns" | "End" | "AutoFilter")
        | ("Worksheet" | "Application" | "Global", "Cells" | "Rows" | "Columns" | "Worksheets" | "Sheets" | "Workbooks")
        | ("Workbook", "Worksheets" | "Sheets")
        | ("Sheets" | "Worksheets" | "Workbooks", "Item" | "_Default") => Some(Taken::Number),
        ("Shapes", "Item" | "_Default") | ("Range", "Insert") => Some(Taken::Value),
        ("Names", "Item" | "_Default") => Some(Taken::Nothing),
        // With one cell alone it is the address in it that counts: `Range(Range("A6"))`.
        ("Worksheet" | "Application" | "Global", "Range") if call.args.len() == 1 || call.arg(1).is_missing() => Some(Taken::Value),
        _ => None,
    }
}

fn is_range(value: &AutoValue) -> bool {
    matches!(value, AutoValue::Object(ObjectRef { key: ObjectKey::Range(_) | ObjectKey::RangeView { .. }, .. }))
}

impl WorkbookAutomation {
    /// `call` with the values of the cells it was given, where its member takes no cells.
    pub(super) fn with_cell_values<'a>(&self, target: &ObjectRef, call: &Call<'a>) -> Result<Option<Call<'a>>, AutoError> {
        // `AutoFilter` has its number first; the criteria behind it are read by itself.
        let numbers = if call.member.name == "AutoFilter" { 1 } else { usize::MAX };
        if !call.args.iter().take(numbers).any(is_range) {
            return Ok(None);
        }
        let Some(taken) = taken(target, call) else { return Ok(None) };
        let mut args = call.args.clone();
        for value in args.iter_mut().take(numbers) {
            let AutoValue::Object(cells) = &*value else { continue };
            if !is_range(value) {
                continue;
            }
            *value = match (self.invoke_named(cells, "Value2", InvokeKind::Get, &[])?, taken) {
                (AutoValue::Array(_) | AutoValue::Error(_), _) => return Err(geometry::type_mismatch()),
                (_, Taken::Nothing) => return Err(AutoError::excel(1004, "Application-defined or object-defined error")),
                (held, Taken::Value) => held,
                (AutoValue::Empty, _) => AutoValue::I4(0),
                (AutoValue::Text(text), _) => {
                    AutoValue::R8(geometry::text_number(&text.to_string_lossy()).ok_or_else(geometry::type_mismatch)?)
                }
                (held, _) => held,
            };
        }
        Ok(Some(call.with(args)))
    }
}
