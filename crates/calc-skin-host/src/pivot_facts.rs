//! A PivotTable as its tabs and its field list show it, and the arrangement they ask for.

use calc_doc_model::pivot::{PivotCache, PivotDataField, PivotItem, PivotTable};
use calc_host::{CellEdit, HostState, PivotBaseItem, PivotDesign, PivotShowAs, PivotValueChange, PivotValueField};
use calc_host::value::{CellKey, GridArea};
use calc_skin::grid::Area;
use calc_skin::{FilterContent, PivotArrangement, PivotBase, PivotCalculatedField, PivotItemFormulas, PivotBaseField, PivotCalculation, PivotCell, PivotCellItem, PivotCellSort, PivotEdit, PivotFacts, PivotFieldFacts, PivotFieldSettings, PivotFieldSubtotals, PivotForm, PivotGroupEdit, PivotGrouping, PivotOption, PivotPages, PivotPeriod, PivotPlace, PivotRanges, PivotSettings, PivotShown, PivotSubtotals, PivotSummary, PivotValue, PivotValueFacts, Refusal};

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

const CALCULATIONS: [(PivotCalculation, PivotShowAs); 15] = [
    (PivotCalculation::None, PivotShowAs::Normal),
    (PivotCalculation::PercentOfTotal, PivotShowAs::PercentOfTotal),
    (PivotCalculation::PercentOfColumn, PivotShowAs::PercentOfColumn),
    (PivotCalculation::PercentOfRow, PivotShowAs::PercentOfRow),
    (PivotCalculation::PercentOf, PivotShowAs::PercentOf),
    (PivotCalculation::PercentOfParentRow, PivotShowAs::PercentOfParentRow),
    (PivotCalculation::PercentOfParentColumn, PivotShowAs::PercentOfParentColumn),
    (PivotCalculation::PercentOfParent, PivotShowAs::PercentOfParent),
    (PivotCalculation::Difference, PivotShowAs::Difference),
    (PivotCalculation::PercentDifference, PivotShowAs::PercentDifference),
    (PivotCalculation::RunningTotal, PivotShowAs::RunningTotal),
    (PivotCalculation::PercentOfRunningTotal, PivotShowAs::PercentOfRunningTotal),
    (PivotCalculation::RankAscending, PivotShowAs::RankAscending),
    (PivotCalculation::RankDescending, PivotShowAs::RankDescending),
    (PivotCalculation::Index, PivotShowAs::Index),
];

/// What the cell `at` shows and, where `sorts`, what Sort orders from there.
pub(crate) fn cell(host: &HostState, at: CellKey, sorts: bool) -> Option<PivotCell> {
    let held = calc_host::pivot_cell(host, at)?;
    let sort = held.sort.filter(|_| sorts).and_then(|sort| Some(PivotCellSort {
        field: u32::try_from(sort.field).ok()?,
        content: match sort.content {
            calc_host::ColumnContent::Text => FilterContent::Text,
            calc_host::ColumnContent::Number => FilterContent::Number,
            calc_host::ColumnContent::Date => FilterContent::Date,
        },
        sorted: sort.sorted,
    }));
    let value_sorts = if sorts { calc_host::pivot_value_sorts(host, at) } else { Vec::new() };
    let value_sorts = value_sorts.into_iter().filter_map(|sort| Some(calc_skin::PivotValueSort {
        across: sort.across, field: u32::try_from(sort.field).ok()?, sorted: sort.sorted, items: sort.items,
    })).collect();
    let shown = held.value.and_then(|value| calc_host::pivot_value_look(host, at, value))
        .and_then(|look| CALCULATIONS.iter().find(|(_, show)| *show == look.show.0).map(|(calculation, _)| *calculation));
    let item = held.label.and_then(|_| calc_host::pivot_item_label(host, at)).map(|item| PivotCellItem {
        name: item.name,
        expanded: item.expanded,
        back: item.moves.0,
        forward: item.moves.1,
        filtered: item.filtered,
        ranges: calc_host::pivot_grouping(host, at).map(|held| grouping(host, &held)),
    });
    Some(PivotCell { value: held.value, heading: held.heading, shown, label: held.label, sort, item, value_sorts })
}

const PERIODS: [(PivotPeriod, calc_host::GroupUnit); 7] = [
    (PivotPeriod::Seconds, calc_host::GroupUnit::Seconds),
    (PivotPeriod::Minutes, calc_host::GroupUnit::Minutes),
    (PivotPeriod::Hours, calc_host::GroupUnit::Hours),
    (PivotPeriod::Days, calc_host::GroupUnit::Days),
    (PivotPeriod::Months, calc_host::GroupUnit::Months),
    (PivotPeriod::Quarters, calc_host::GroupUnit::Quarters),
    (PivotPeriod::Years, calc_host::GroupUnit::Years),
];

fn grouping(host: &HostState, held: &calc_host::PivotGrouping) -> PivotGrouping {
    let text = |number: f64| calc_host::pivot_bound_text(host, number, held.dates);
    let periods = held.now.periods.as_deref().unwrap_or_default();
    PivotGrouping {
        dates: held.dates,
        first: text(held.first),
        last: text(held.last),
        now: PivotRanges {
            start: held.now.start.map(text),
            end: held.now.end.map(text),
            step: held.now.step.map(|step| calc_host::pivot_bound_text(host, step, false)),
            periods: PERIODS.iter().filter(|(_, unit)| periods.contains(unit)).map(|(period, _)| *period).collect(),
        },
    }
}

/// The edits of Group and Ungroup for the labels in `areas`, or for the one at `at`.
pub(crate) fn grouped(host: &HostState, at: CellKey, areas: &[GridArea], edit: &PivotGroupEdit) -> Result<Vec<calc_host::CellEdit>, String> {
    let own = [GridArea::cell(at)];
    let (areas, edit) = match edit {
        PivotGroupEdit::Items => (areas, calc_host::PivotGroupEdit::Items),
        PivotGroupEdit::Ungroup => (areas, calc_host::PivotGroupEdit::Ungroup),
        PivotGroupEdit::Ranges(asked) => {
            let dates = calc_host::pivot_grouping(host, at).is_some_and(|held| held.dates);
            let typed = |text: &Option<String>, dates| text.as_deref().map(|text| calc_host::typed_pivot_bound(host, text, dates)).transpose();
            (&own[..], calc_host::PivotGroupEdit::Ranges(calc_host::PivotRanges {
                start: typed(&asked.start, dates)?,
                end: typed(&asked.end, dates)?,
                step: typed(&asked.step, false)?,
                periods: dates.then(|| PERIODS.iter().filter(|(period, _)| asked.periods.contains(period)).map(|(_, unit)| *unit).collect()),
            }))
        }
    };
    let areas = if areas.is_empty() { &own[..] } else { areas };
    calc_host::prepare_pivot_group(host, areas, &edit)
}

pub(crate) fn value_facts(host: &HostState, at: CellKey, value: u32) -> Option<PivotValueFacts> {
    let look = calc_host::pivot_value_look(host, at, value)?;
    let (show, field, item) = look.show;
    Some(PivotValueFacts {
        number_format: look.number_format,
        shown: PivotShown {
            calculation: CALCULATIONS.iter().find(|(_, own)| *own == show).map_or(PivotCalculation::None, |(own, _)| *own),
            field,
            item: item.map(|item| match item {
                PivotBaseItem::Previous => PivotBase::Previous,
                PivotBaseItem::Next => PivotBase::Next,
                PivotBaseItem::Item(item) => PivotBase::Item(item),
            }),
        },
        bases: look.bases.into_iter().map(|(field, name, items)| PivotBaseField { field, name, items }).collect(),
    })
}

pub(crate) fn pages(host: &HostState, at: CellKey) -> Vec<PivotPages> {
    let names: Vec<_> = facts(host, at).map(|facts| facts.fields.into_iter().map(|field| field.name).collect()).unwrap_or_default();
    calc_host::pivot_filter_pages(host, at).into_iter()
        .map(|(field, items)| PivotPages { field, name: names.get(field as usize).cloned().unwrap_or_default(), items }).collect()
}

pub(crate) fn item_formulas(host: &HostState, at: CellKey) -> Result<Option<PivotItemFormulas>, String> {
    let own = |(name, formula)| PivotCalculatedField { name, formula };
    Ok(calc_host::pivot_item_formulas(host, at)?.map(|held| PivotItemFormulas {
        field: held.field.map(|field| field as u32),
        items: held.items.into_iter().map(own).collect(),
        order: held.order.into_iter().map(|(name, formula)| own((name, Some(formula)))).collect(),
    }))
}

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
            name: own_name(table, at).unwrap_or(&field.name).clone(),
            source: own_name(table, at).map(|_| field.name.clone()),
            formula: field.attributes.get("formula").cloned(),
            numeric: calc_host::pivot_field_is_numeric(cache, at),
            filtered: table.fields.get(at).is_some_and(|field| field.items.iter().any(|item| item.hidden))
                || table.filters.iter().any(|filter| filter.field as usize == at),
            settings: PivotFieldSettings { caption: own_name(table, at).unwrap_or(&field.name).clone(), ..settings(table, at) },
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
        settings: whole(table),
        fixed: (!table.unsupported.is_empty() || cache.source_type != "worksheet")
            .then(|| "The fields of this PivotTable cannot be moved here.".to_owned()),
    })
}

/// PivotTable Options.
fn whole(table: &PivotTable) -> PivotSettings {
    let held = calc_host::pivot_settings(table);
    PivotSettings {
        indent: held.indent,
        merge_labels: held.merge_labels,
        filters_across: held.filters_across,
        filters_per_line: held.filters_per_line,
        empty: held.empty,
        error: held.error,
        row_totals: held.row_totals,
        column_totals: held.column_totals,
        several_filters: held.several_filters,
        custom_lists: held.custom_lists,
        field_headers: held.field_headers,
        show_details: held.show_details,
        buttons: held.buttons,
        autofit: held.autofit,
    }
}

fn own_name(table: &PivotTable, field: usize) -> Option<&String> {
    table.fields.get(field)?.attributes.get("name")
}

fn settings(table: &PivotTable, field: usize) -> PivotFieldSettings {
    let Some(look) = calc_host::pivot_field_look(table, field) else { return PivotFieldSettings::default() };
    PivotFieldSettings {
        caption: String::new(),
        subtotals: match look.subtotals {
            calc_host::PivotFieldSubtotals::Automatic => PivotFieldSubtotals::Automatic,
            calc_host::PivotFieldSubtotals::Off => PivotFieldSubtotals::None,
            calc_host::PivotFieldSubtotals::Chosen(chosen) => PivotFieldSubtotals::Custom(
                SUMMARIES.iter().filter(|(_, token)| chosen.contains(token)).map(|(summary, _)| *summary).collect()),
        },
        form: match look.form {
            calc_host::PivotForm::Compact => PivotForm::Compact,
            calc_host::PivotForm::Outline => PivotForm::Outline,
            calc_host::PivotForm::Tabular => PivotForm::Tabular,
        },
        subtotals_on_top: look.subtotals_on_top,
        repeat_labels: look.repeats_labels,
        blank_rows: look.blank_rows,
        show_empty: look.shows_empty,
    }
}

fn host_form(form: PivotForm) -> calc_host::PivotForm {
    match form {
        PivotForm::Compact => calc_host::PivotForm::Compact,
        PivotForm::Outline => calc_host::PivotForm::Outline,
        PivotForm::Tabular => calc_host::PivotForm::Tabular,
    }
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
        PivotEdit::Value { value, summary, caption, shown, number_format } => {
            let change = PivotValueChange {
                subtotal: summary.map(|summary| token(summary).to_owned()),
                caption: caption.clone(),
                number_format: number_format.clone(),
                show: shown.map(|shown| (
                    CALCULATIONS.iter().find(|(own, _)| *own == shown.calculation).map_or(PivotShowAs::Normal, |(_, show)| *show),
                    shown.field,
                    shown.item.map(|item| match item {
                        PivotBase::Previous => PivotBaseItem::Previous,
                        PivotBase::Next => PivotBaseItem::Next,
                        PivotBase::Item(item) => PivotBaseItem::Item(item),
                    }),
                )),
            };
            return calc_host::prepare_pivot_value(host, at, *value, &change).map_err(crate::invalid);
        }
        PivotEdit::SourceText(text) => {
            let records = calc_host::PivotRecords::Named { text: text.clone(), at };
            return calc_host::prepare_pivot_source(host, at, records).map_err(crate::invalid);
        }
        PivotEdit::Settings { name, settings } => {
            let wanted = calc_host::PivotSettings {
                name: name.clone(),
                indent: settings.indent,
                merge_labels: settings.merge_labels,
                filters_across: settings.filters_across,
                filters_per_line: settings.filters_per_line,
                empty: settings.empty.clone(),
                error: settings.error.clone(),
                row_totals: settings.row_totals,
                column_totals: settings.column_totals,
                several_filters: settings.several_filters,
                custom_lists: settings.custom_lists,
                field_headers: settings.field_headers,
                show_details: settings.show_details,
                buttons: settings.buttons,
                autofit: settings.autofit,
            };
            return calc_host::prepare_pivot_settings(host, at, &wanted).map_err(crate::invalid);
        }
        PivotEdit::Source(source) => {
            return calc_host::prepare_pivot_source(host, at, crate::grid_area(*source)?).map_err(crate::invalid);
        }
        PivotEdit::Field { field, settings } => {
            let look = calc_host::PivotFieldLook {
                caption: (!settings.caption.is_empty()).then(|| settings.caption.clone()),
                subtotals: match &settings.subtotals {
                    PivotFieldSubtotals::Automatic => calc_host::PivotFieldSubtotals::Automatic,
                    PivotFieldSubtotals::None => calc_host::PivotFieldSubtotals::Off,
                    PivotFieldSubtotals::Custom(chosen) => calc_host::PivotFieldSubtotals::Chosen(chosen.iter().map(|summary| token(*summary)).collect()),
                },
                form: host_form(settings.form),
                subtotals_on_top: settings.subtotals_on_top,
                repeats_labels: settings.repeat_labels,
                blank_rows: settings.blank_rows,
                shows_empty: settings.show_empty,
            };
            return calc_host::prepare_pivot_field(host, at, *field, &look).map_err(crate::invalid);
        }
        PivotEdit::Form(form) => PivotDesign::Form(host_form(*form)),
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
