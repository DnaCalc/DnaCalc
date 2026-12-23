//! What the menu of a filter arrow shows: the column's values, what they are, their colors and the filter it has.
use super::*;

/// What most of a column's cells hold, which decides between Excel's Text, Number and Date Filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnContent {
    /// Texts, or as many texts as numbers.
    Text,
    /// Numbers that are no dates, or as many as dates; TRUE and FALSE count with them.
    Number,
    /// Numbers with a date or time format.
    Date,
}

/// One entry of the list of values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterValue {
    /// The value as a criterion states it.
    pub text: String,
    /// The value as its first cell shows it.
    pub label: String,
    /// Whether the column's filter lets it through.
    pub chosen: bool,
}

/// A color of the column with the first cell that shows it. No color is No Fill, or the automatic font color.
pub type ColumnColor = (Option<String>, CellKey);

/// The menu of one filter arrow.
#[derive(Clone, Debug)]
pub struct FilterMenu {
    /// The header's text, or `Column B` for an empty header.
    pub name: String,
    /// Its values, numbers by size and then texts.
    pub values: Vec<FilterValue>,
    /// Whether blank cells are let through, when the column has any.
    pub blank: Option<bool>,
    /// What most of its cells hold.
    pub content: ColumnContent,
    /// The fills the column shows, in the order of its cells, No Fill last.
    pub fills: Vec<ColumnColor>,
    /// The font colors, likewise.
    pub fonts: Vec<ColumnColor>,
    /// Why the colors are unknown, when they are.
    pub colors_unread: Option<String>,
    /// The column's filter.
    pub criteria: Option<FilterCriteria>,
    /// The color of a filter by color.
    pub color: Option<String>,
}

const AUTOMATIC: &str = "#000000";

/// The menu of the filter arrow in the header cell `at`.
pub fn filter_menu(host: &HostState, at: CellKey) -> Result<FilterMenu, String> {
    let (filter, table) = filter_on_header(host, at).ok_or("Select an AutoFilter header first")?;
    let listed = collect_filter_values(host, filter, table, at.column())?;
    let cells: Vec<_> = (filter.area.first().row() + 1..=filter.area.last().row())
        .map(|row| CellKey::new(at.sheet(), row, at.column()).unwrap())
        .collect();
    let colors = |kind| -> Result<Vec<ColumnColor>, String> {
        let mut colors: Vec<ColumnColor> = Vec::new();
        for (mark, &cell) in cell_marks(host, at.sheet(), &cells, kind)?.into_iter().zip(&cells) {
            let CellMark::Color(color) = mark else { continue };
            let color = color.filter(|color| kind == MarkKind::Fill || color != AUTOMATIC);
            if colors.iter().all(|(known, _)| *known != color) {
                colors.push((color, cell));
            }
        }
        // No Fill, or the automatic color, stands last (Excel, dc-2y7n7).
        colors.sort_by_key(|(color, _)| color.is_none());
        Ok(colors)
    };
    let (fills, fonts, colors_unread) = match (colors(MarkKind::Fill), colors(MarkKind::Font)) {
        (Ok(fills), Ok(fonts)) => (fills, fonts, None),
        (Err(reason), _) | (_, Err(reason)) => (Vec::new(), Vec::new(), Some(reason)),
    };
    let header = crate::project(host, &ProjectionRequest { cells: vec![at] }).map_err(|e| e.to_string())?;
    let name = crate::shown_text(host, &header.cells()[0]);
    let criteria = filter.columns.get(&at.column()).cloned();
    let color = match &criteria {
        Some(FilterCriteria::Color { dxf_id, cell_color }) => {
            let format = host.styles().differential_formats.get(*dxf_id as usize);
            if *cell_color {
                fill_color(host, format.and_then(|format| format.fill.as_ref()))?
            } else {
                font_color(host, format.and_then(|format| format.font.as_ref()))?.filter(|color| color != AUTOMATIC)
            }
        }
        _ => None,
    };
    Ok(FilterMenu {
        name: if name.trim().is_empty() {
            format!("Column {}", label(at).trim_end_matches(char::is_numeric))
        } else {
            name
        },
        values: listed.values,
        blank: listed.has_blank.then_some(listed.blank),
        content: listed.content,
        fills,
        fonts,
        colors_unread,
        criteria,
        color,
    })
}

/// Give the column of the filter header `at` this criterion, or none.
pub fn prepare_filter_criteria(
    host: &HostState,
    at: CellKey,
    criteria: Option<FilterCriteria>,
) -> Result<Vec<CellEdit>, String> {
    let (_, table) = filter_on_header(host, at).ok_or("Select an AutoFilter header first")?;
    prepare_for(host, at.sheet(), host.revision().get(), table, FilterChange::Column { column: at.column(), criteria })
}

/// A typed value of a custom filter as the file keeps it: a number, date or time as its plain number.
pub fn filter_operand(host: &HostState, typed: &str) -> String {
    match crate::interpret_entry_in(typed, Some(&host.entry_environment())) {
        Ok(Some(calc_doc_model::CellInput::Number(number))) => number.get().to_string(),
        _ => typed.to_owned(),
    }
}

/// The other way: a kept number as the column of the filter header `at` shows its numbers.
pub fn shown_filter_operand(host: &HostState, at: CellKey, kept: &str) -> String {
    let Some((filter, _)) = filter_on_header(host, at) else { return kept.to_owned() };
    let Ok(number) = kept.parse::<f64>() else { return kept.to_owned() };
    let dated = (filter.area.first().row() + 1..=filter.area.last().row())
        .filter_map(|row| CellKey::new(at.sheet(), row, at.column()).ok())
        .find(|&cell| crate::copy::date_format(host.number_format(cell).unwrap_or("")));
    dated
        .and_then(|cell| {
            let value = crate::value::CalcValue::number(number);
            crate::automation::WorkbookAutomation::value_in_width(host, &value, cell, None).ok()
        })
        .unwrap_or_else(|| kept.to_owned())
}
