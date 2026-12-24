//! A PivotTable as its tabs and its field list show it, and the arrangement they ask for.

use calc_doc_model::pivot::{PivotCache, PivotDataField, PivotItem, PivotTable};
use calc_host::{CellEdit, HostState, PivotDesign, PivotValueField};
use calc_host::value::{CellKey, GridArea};
use calc_skin::grid::Area;
use calc_skin::{PivotArrangement, PivotEdit, PivotFacts, PivotFieldFacts, PivotForm, PivotOption, PivotPlace, PivotSubtotals, PivotSummary, PivotValue, Refusal};

/// The place of the value fields' names in a file's list of row or column fields.
const VALUES: i32 = -2;

const SUMMARIES: [(PivotSummary, &str); 11] = [
    (PivotSummary::Sum, "sum"),
    (PivotSummary::Count, "count"),
    (PivotSummary::Average, "average"),
    (PivotSummary::Max, "max"),
    (PivotSummary::Min, "min"),
    (PivotSummary::Product, "product"),
    (PivotSummary::CountNumbers, "countNums"),
    (PivotSummary::StdDev, "stdDev"),
    (PivotSummary::StdDevP, "stdDevp"),
    (PivotSummary::Var, "var"),
    (PivotSummary::VarP, "varp"),
];

fn token(summary: PivotSummary) -> &'static str {
    SUMMARIES.iter().find(|(own, _)| *own == summary).map_or("sum", |(_, token)| token)
}

/// The PivotTable with a cell at `at`, one of its report filters included.
pub(crate) fn table_at(host: &HostState, at: CellKey) -> Option<&PivotTable> {
    let pivots = host.model().definitions().pivots();
    let tables = &pivots.sheet(at.sheet())?.tables;
    tables.iter().find(|table| table.area.contains(at)).or_else(|| tables.iter().find(|table| filters(table).is_some_and(|area| area.contains(at))))
}

/// The cells of the report filters: one under the other in the first two columns, with a blank row before the table.
fn filters(table: &PivotTable) -> Option<GridArea> {
    let count = u32::try_from(table.page_fields.len()).ok().filter(|count| *count > 0)?;
    let first = table.area.first();
    let bottom = first.row().checked_sub(2)?;
    let cell = |row, column| CellKey::new(first.sheet(), row, column).ok();
    GridArea::new(cell(bottom.checked_sub(count - 1)?, first.column())?, cell(bottom, first.column() + 1)?).ok()
}

/// Whether the field's records are all numbers or blank. Without records its list of items says it: a field of numbers
/// alone has none.
fn numeric(cache: &PivotCache, field: usize) -> bool {
    let number = |item: &PivotItem| match item {
        PivotItem::Index(at) => cache.fields[field].items.get(*at as usize).map(|item| matches!(item, PivotItem::Number(_))),
        PivotItem::Missing => None,
        other => Some(matches!(other, PivotItem::Number(_))),
    };
    let own = &cache.fields[field];
    if own.group.is_some() {
        return false;
    }
    let mut kinds = match &cache.snapshot {
        Some(snapshot) => snapshot.records.iter().filter_map(|record| record.get(field)).filter_map(number).collect::<Vec<_>>(),
        None => own.items.iter().filter_map(number).collect(),
    }.into_iter().peekable();
    kinds.peek().is_some() && kinds.all(|number| number)
}

fn value((held, data): (usize, &PivotDataField)) -> PivotValue {
    PivotValue {
        held: u32::try_from(held).ok(),
        field: data.field,
        summary: SUMMARIES.iter().find(|(_, token)| *token == data.subtotal).map_or(PivotSummary::Sum, |(summary, _)| *summary),
        caption: data.name.clone().unwrap_or_default(),
    }
}

pub(crate) fn facts(host: &HostState, at: CellKey) -> Option<PivotFacts> {
    let table = table_at(host, at)?;
    let pivots = host.model().definitions().pivots();
    let cache = pivots.caches.caches.get(&table.cache_id)?;
    let places = |fields: &[i32]| fields.iter().filter_map(|&field| match u32::try_from(field) {
        Ok(field) => Some(PivotPlace::Field(field)),
        Err(_) => (field == VALUES).then_some(PivotPlace::Values),
    }).collect();
    let source = cache.source_name.clone().or_else(|| {
        let range = cache.source_range.as_ref()?;
        Some(cache.source_sheet.as_ref().map_or_else(|| range.clone(), |sheet| format!("{}!{range}", calc_skin::address::quoted_sheet(sheet))))
    });
    Some(PivotFacts {
        name: table.name.clone(),
        area: Area::of(table.area),
        source,
        fields: cache.fields.iter().enumerate().map(|(at, field)| PivotFieldFacts {
            name: field.name.clone(),
            numeric: numeric(cache, at),
            filtered: table.fields.get(at).is_some_and(|field| field.items.iter().any(|item| item.hidden))
                || table.filters.iter().any(|filter| filter.field as usize == at),
        }).collect(),
        arrangement: PivotArrangement {
            rows: places(&table.row_fields),
            columns: places(&table.column_fields),
            filters: table.page_fields.iter().map(|page| page.field).collect(),
            values: table.data_fields.iter().enumerate().map(value).collect(),
        },
        style: attribute(table, "name").map(str::to_owned),
        options: [
            ("showRowHeaders", PivotOption::RowHeaders),
            ("showColHeaders", PivotOption::ColumnHeaders),
            ("showRowStripes", PivotOption::BandedRows),
            ("showColStripes", PivotOption::BandedColumns),
        ].into_iter().filter(|(name, _)| matches!(attribute(table, name), Some("1" | "true"))).map(|(_, option)| option).collect(),
        fixed: (!table.unsupported.is_empty() || cache.source_type != "worksheet")
            .then(|| "The fields of this PivotTable cannot be moved here.".to_owned()),
    })
}

/// One attribute of a PivotTable's style.
fn attribute<'a>(table: &'a PivotTable, name: &str) -> Option<&'a str> {
    table.style.as_ref()?.attributes.get(name).map(String::as_str)
}

/// The arrangement as the workbook command takes it: the rows, the columns, the report filters and the values.
pub(crate) fn axes(wanted: &PivotArrangement) -> (Vec<i32>, Vec<i32>, Vec<u32>, Vec<PivotValueField>) {
    let places = |places: &[PivotPlace]| places.iter().map(|place| match place {
        PivotPlace::Field(field) => i32::try_from(*field).unwrap_or(i32::MAX),
        PivotPlace::Values => VALUES,
    }).collect();
    let values = wanted.values.iter().map(|value| PivotValueField {
        existing: value.held,
        field: value.field,
        subtotal: token(value.summary).to_owned(),
        caption: value.caption.clone(),
    }).collect();
    (places(&wanted.rows), places(&wanted.columns), wanted.filters.clone(), values)
}

/// A cell as the host's PivotTable commands take it, with its worksheet.
pub(crate) fn reference(host: &HostState, at: CellKey) -> Result<String, Refusal> {
    let sheet = host.model().sheet_by_id(at.sheet()).ok_or_else(|| crate::invalid("Choose a worksheet for the PivotTable"))?;
    let name = sheet.name().text().to_string_lossy();
    Ok(format!("{}!{}", calc_skin::address::quoted_sheet(&name), calc_skin::address::address(at.row(), at.column())))
}

/// The edits for one change of the PivotTable Analyze and Design tabs.
pub(crate) fn change(host: &HostState, at: CellKey, change: &PivotEdit) -> Result<Vec<CellEdit>, Refusal> {
    let design = match change {
        PivotEdit::Name(name) => return calc_host::prepare_pivot_rename(host, at, name).map_err(crate::invalid),
        PivotEdit::Form(form) => PivotDesign::Form(match form {
            PivotForm::Compact => calc_host::PivotForm::Compact,
            PivotForm::Outline => calc_host::PivotForm::Outline,
            PivotForm::Tabular => calc_host::PivotForm::Tabular,
        }),
        PivotEdit::RepeatLabels(on) => PivotDesign::RepeatLabels(*on),
        PivotEdit::Subtotals(place) => PivotDesign::Subtotals(match place {
            PivotSubtotals::Hidden => calc_host::PivotSubtotals::Off,
            PivotSubtotals::Bottom => calc_host::PivotSubtotals::Bottom,
            PivotSubtotals::Top => calc_host::PivotSubtotals::Top,
        }),
        PivotEdit::GrandTotals { rows, columns } => PivotDesign::GrandTotals { rows: *rows, columns: *columns },
        PivotEdit::BlankRows(on) => PivotDesign::BlankRows(*on),
        PivotEdit::Style(name) => PivotDesign::Style(name.clone()),
        PivotEdit::Option { option, on } => {
            let look = calc_host::pivot_look(host, at).ok_or_else(|| crate::invalid("Choose a cell inside the PivotTable"))?;
            let with = |own, is| if *option == own { *on } else { is };
            PivotDesign::StyleOptions {
                row_headers: with(PivotOption::RowHeaders, look.row_headers),
                column_headers: with(PivotOption::ColumnHeaders, look.column_headers),
                banded_rows: with(PivotOption::BandedRows, look.banded_rows),
                banded_columns: with(PivotOption::BandedColumns, look.banded_columns),
            }
        }
    };
    calc_host::prepare_pivot_design(host, at, &design).map_err(crate::invalid)
}
