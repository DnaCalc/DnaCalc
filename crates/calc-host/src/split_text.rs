//! Data > Text to Columns: the texts of one column become fields beside each other.

use crate::{CellEdit, EntryRoute, FormatPatch, HostSession, TypedEntry};
use calc_doc_model::{CellInput, CellText};
use calc_session_types::{SPLIT_REPLACES, SplitColumn, TextSplit};
use calc_value::{CellKey, ExcelText, GridArea};

/// One field and the cell it goes into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitField {
    pub at: CellKey,
    /// What to enter: a field read as a date is written `2026-12-23`.
    pub text: String,
    /// The field is kept as it is, in a cell with the Text format.
    pub as_text: bool,
    /// Whether the field was read as a date.
    pub as_date: bool,
}

/// What stops a field at a cell of an array formula or of a what-if table: they don't change in part, and nobody is asked
/// (Excel 16.0.20729, set 37 of 2 January 2027).
fn part_of_an_array(host: &crate::HostState, at: CellKey) -> Option<String> {
    let (model, engine) = (host.model(), &host.engine);
    if let Some(table) = model.definitions().data_table_containing(at) {
        return Some(calc_doc::EditError::DataTablePart { operation: 0, anchor: table.area().first() }.to_string());
    }
    let fixed = model.array_containing(at).is_some_and(|array| array.kind() == calc_doc_model::ArrayKind::Legacy && array.area().cell_count() > 1);
    let filled = engine.spill_covering(at).or(engine.cached_array_covering(at)).is_some_and(|spill| spill.anchor() != at);
    (fixed || filled).then(|| crate::tables::says::PART_OF_AN_ARRAY.into())
}

impl HostSession {
    /// The fields of the texts that the cells of `column` show, from `to` on. A field that would stand in a cell that
    /// holds something, other than the text it comes from, stops it unless `replace`.
    pub fn split_fields(
        &self,
        column: GridArea,
        to: CellKey,
        split: &TextSplit,
        reads: &[SplitColumn],
        replace: bool,
    ) -> Result<Vec<SplitField>, String> {
        if column.column_count() != 1 {
            return Err("Select cells of one column. They are split one column at a time.".into());
        }
        let host = self.host();
        let used = host.used_area(column.sheet()).and_then(|used| used.intersection(column))
            .ok_or("The selected cells are empty.")?;
        let first = used.first();
        let cells = (first.row()..=used.last().row())
            .map(|row| CellKey::new(used.sheet(), row, first.column()).expect("inside the column"))
            .collect();
        let page = crate::project(host, &crate::ProjectionRequest { cells }).map_err(|error| error.to_string())?;
        let (mut fields, mut asks) = (Vec::new(), false);
        for cell in page.cells() {
            // Left out, it would leave what stood in the row before as if it were new.
            if !matches!(cell.value(), crate::ProjectedValue::Empty) && cell.value().shown().is_none() {
                return Err(format!(
                    "The cell {}{} has no result: it is still being calculated, or DNA Calc cannot calculate it.",
                    calc_session_types::address::column_letters(cell.at().column()), cell.at().row(),
                ));
            }
            let text = crate::shown_text(host, cell);
            if text.is_empty() {
                continue;
            }
            let row = to.row() + (cell.at().row() - column.first().row());
            let kept = split.fields(&text).into_iter().enumerate()
                .map(|(index, field)| (field, reads.get(index).copied().unwrap_or_default()))
                .filter(|(_, read)| *read != SplitColumn::Skip);
            for (next, (field, read)) in (to.column()..).zip(kept) {
                let at = CellKey::new(to.sheet(), row, next).map_err(|_| "The fields do not fit on the worksheet.")?;
                if let Some(reason) = part_of_an_array(host, at) {
                    return Err(reason);
                }
                asks |= !replace && at != cell.at() && host.model().cell(at).is_some();
                let date = match read {
                    SplitColumn::Date(order) => order.read(&field),
                    _ => None,
                };
                let as_text = read == SplitColumn::Text && !field.is_empty();
                fields.push(SplitField { at, as_date: date.is_some(), text: date.unwrap_or(field), as_text });
            }
        }
        if asks { Err(SPLIT_REPLACES.into()) } else { Ok(fields) }
    }

    /// A field read as a date, for a cell formatted as Text: it becomes a date there too, and the cell gets the format
    /// [`crate::SHORT_DATE`] (Excel 16.0.20729, set 37 of 2 January 2027). `None` for another cell.
    pub fn date_in_text_cell(&self, at: CellKey, date: &str) -> Option<TypedEntry> {
        if self.host().number_format(at) != Some("@") {
            return None;
        }
        let input = crate::interpret_entry_in(date, Some(&self.host().entry_environment())).ok()?.filter(|input| matches!(input, CellInput::Number(_)))?;
        Some(TypedEntry { text: date.into(), format: calc_fml::EntryFormat::General, edits: vec![CellEdit::Set { at, input }], route: EntryRoute::Pasted, alert: None })
    }

    /// The edits that put `fields` into their cells, with the formats the entries ask for.
    pub fn prepare_split_text(&self, fields: &[SplitField]) -> Result<Vec<CellEdit>, String> {
        let (mut edits, mut typed, mut texts, mut dates) = (Vec::new(), Vec::<TypedEntry>::new(), Vec::new(), Vec::new());
        for field in fields {
            if field.as_text {
                let text = CellText::new(ExcelText::from_utf16_code_units(field.text.encode_utf16().collect())).ok_or("The text is too long for a cell.")?;
                edits.push(CellEdit::Set { at: field.at, input: CellInput::Text(text) });
                texts.push(GridArea::cell(field.at));
            } else if let Some(entry) = field.as_date.then(|| self.date_in_text_cell(field.at, &field.text)).flatten() {
                edits.extend(entry.edits);
                dates.push(GridArea::cell(field.at));
            } else {
                let entry = self.prepare_pasted(field.at, &field.text).map_err(|error| error.to_string())?;
                debug_assert_eq!(entry.route, EntryRoute::Pasted);
                edits.extend(entry.edits.iter().cloned());
                typed.push(entry);
            }
        }
        edits.extend(self.prepare_entry_formats(&typed).map_err(|error| error.to_string())?);
        let format = |code: &str| FormatPatch { number_format: Some(code.into()), ..Default::default() };
        let (text, date) = (format("@"), format(crate::SHORT_DATE));
        let groups: Vec<_> = [(texts.as_slice(), &text), (dates.as_slice(), &date)].into_iter().filter(|(areas, _)| !areas.is_empty()).collect();
        if !groups.is_empty() {
            edits.extend(crate::format::prepare_groups(self.host(), groups)?);
        }
        Ok(edits)
    }
}
