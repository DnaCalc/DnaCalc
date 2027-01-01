//! What the menu of a filter arrow shows: the column's values, what they are, their colors and the filter it has.
use super::*;
use std::collections::HashMap;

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
    /// The value as a criterion states it: the shown text, or a date as `2026-01-05 00:00:00`.
    pub text: String,
    /// The value as its first cell shows it.
    pub label: String,
    /// Whether the column's filter lets it through.
    pub chosen: bool,
    /// Year, month and day of a date, with hour, minute and second where a cell of that day has a time.
    pub date: Vec<u16>,
    /// Whether the filters of the other columns leave a row with it. Slicers ask for this; elsewhere it is true.
    pub has_data: bool,
}

/// A color of the column with the first cell that shows it. No color is No Fill, or the automatic font color.
pub type ColumnColor = (Option<String>, CellKey);

/// An icon of the column, by its set's name in the file and its place in the set, with the first cell that shows it.
/// No icon stands for the cells without one.
pub type ColumnIcon = (Option<(String, usize)>, CellKey);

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
    /// The icons of conditional formats, likewise.
    pub icons: Vec<ColumnIcon>,
    /// Why the colors and icons are unknown, when they are.
    pub colors_unread: Option<String>,
    /// The column's filter.
    pub criteria: Option<FilterCriteria>,
    /// The color of a filter by color.
    pub color: Option<String>,
}

/// The menu of the filter arrow in the header cell `at`.
pub fn filter_menu(host: &HostState, at: CellKey) -> Result<FilterMenu, String> {
    let (filter, table) = filter_on_header(host, at).ok_or("Select an AutoFilter header first")?;
    let listed = collect_filter_values(host, filter, table, at.column())?;
    let cells: Vec<_> = (filter.area.first().row() + 1..=reached(host, filter.area, table).last().row())
        .map(|row| CellKey::new(at.sheet(), row, at.column()).unwrap())
        .collect();
    let colors = |kind| -> Result<Vec<ColumnColor>, String> {
        let mut colors: Vec<ColumnColor> = Vec::new();
        for (mark, &cell) in cell_marks(host, at.sheet(), &cells, kind)?.into_iter().zip(&cells) {
            let CellMark::Color(color) = mark else { continue };
            if colors.iter().all(|(known, _)| *known != color) {
                colors.push((color, cell));
            }
        }
        // No Fill, or the automatic color, stands last (Excel, dc-2y7n7).
        colors.sort_by_key(|(color, _)| color.is_none());
        Ok(colors)
    };
    let icons = || -> Result<Vec<ColumnIcon>, String> {
        let mut icons: Vec<ColumnIcon> = Vec::new();
        for (mark, &cell) in cell_marks(host, at.sheet(), &cells, MarkKind::Icon)?.into_iter().zip(&cells) {
            let CellMark::Icon(icon) = mark else { continue };
            if icons.iter().all(|(known, _)| *known != icon) {
                icons.push((icon, cell));
            }
        }
        // The icons of a set from the lowest up, the cells without one last (Excel, dc-2y7n7).
        icons.sort_by(|(a, _), (b, _)| a.is_none().cmp(&b.is_none()).then_with(|| a.cmp(b)));
        Ok(icons)
    };
    let looks = colors(MarkKind::Fill).and_then(|fills| Ok((fills, colors(MarkKind::Font)?, icons()?)));
    let (fills, fonts, icons, colors_unread) = match looks {
        Ok((fills, fonts, icons)) => (fills, fonts, icons, None),
        Err(reason) => (Vec::new(), Vec::new(), Vec::new(), Some(reason)),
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
                font_color(host, format.and_then(|format| format.font.as_ref()))?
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
        icons,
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
    let revision = host.revision().get();
    if let Some((_, table)) = filter_on_header(host, at) {
        return prepare_for(host, at.sheet(), revision, table, FilterChange::Column { column: at.column(), criteria });
    }
    // A slicer filters a table whose filter buttons are off, too.
    let (area, table) = slicer_filter(host, at).ok_or("Select an AutoFilter header first")?;
    prepare_for(host, at.sheet(), revision, Some(table), FilterChange::EnableColumn { area, column: at.column(), criteria })
}

/// Year, month, day, hour, minute and second of a serial date from the first day of the calendar on.
pub(super) fn date_parts(host: &HostState, serial: f64) -> Option<[u16; 6]> {
    let system = if host.declared_date1904() {
        calc_func::locale::DateSystem::System1904
    } else {
        calc_func::locale::DateSystem::System1900
    };
    if !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    // A time within half a second of midnight is the next day, as for HOUR and DAY: 46022.999997 is 1 January at 0 hours
    // (Excel 16.0.20729, 1 January 2027).
    let seconds = (serial.fract() * 86_400.0).round() as i64;
    let (year, month, day) = calc_func::locale::ymd_from_excel_serial(system, serial.floor() + (seconds / 86_400) as f64)?;
    let seconds = seconds % 86_400;
    let parts = [year, month, day, seconds / 3600, seconds / 60 % 60, seconds % 60];
    // A time without a date is day 0, which is no date.
    (day > 0).then(|| parts.map(|part| part as u16))
}

/// The criterion that lets the `chosen` values through. A year, month or day whose every listed date is chosen is one
/// group, as Excel saves it.
pub(super) fn chosen_criteria(listed: &[FilterValue], chosen: Vec<String>, blank: bool) -> FilterCriteria {
    let wanted: BTreeSet<&str> = chosen.iter().map(String::as_str).collect();
    let dates = || listed.iter().filter(|value| !value.date.is_empty());
    let mut whole: HashMap<&[u16], bool> = HashMap::new();
    for value in dates() {
        for length in 1..=value.date.len() {
            *whole.entry(&value.date[..length]).or_insert(true) &= wanted.contains(value.text.as_str());
        }
    }
    let mut groups = BTreeSet::new();
    let mut grouped = BTreeSet::new();
    for value in dates().filter(|value| wanted.contains(value.text.as_str())) {
        // Two moments of one second share their parts, so a group may let a value through that was not chosen.
        let length = (1..=value.date.len()).find(|&length| whole[&value.date[..length]]).unwrap_or(value.date.len());
        groups.insert(value.date[..length].to_vec());
        grouped.insert(value.text.clone());
    }
    if groups.is_empty() {
        return FilterCriteria::Values { values: chosen, blank };
    }
    let values = chosen.into_iter().filter(|value| !grouped.contains(value)).collect();
    FilterCriteria::Dates { groups: groups.into_iter().collect(), values, blank }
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
