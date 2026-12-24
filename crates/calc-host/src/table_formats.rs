//! The format a table keeps for each of its columns (`dataDxfId`), which the rows that it takes in get.
//!
//! Excel 16.0.20625 (24 December 2026, dc-7agsh): a table made over cells keeps, for each column, what its cells
//! have in common, and so does a format given to all cells of a column. A row that joins the table as someone types
//! under it, or resizes it, gets that format and no other: the cells above it are not asked. What the new cells have
//! already stays, except their number format. A row that is inserted takes the row above it instead.

use crate::{CellEdit, CellInput, HostState};
use crate::value::{CellKey, GridArea};
use calc_doc_model::{
    Alignment, Border, CellFormat, DifferentialFormat, Fill, Font, NumberFormat, Protection, StyleColor, StyleRun, StyleTable, Table,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a cell format shows, with what it takes from its cell style.
#[derive(Clone, PartialEq)]
struct Look {
    number_format: NumberFormat,
    font: Font,
    fill: Fill,
    border: Border,
    alignment: Alignment,
    protection: Protection,
    checkbox: bool,
}

impl Look {
    fn of(styles: &StyleTable, id: u32) -> Self {
        let format = styles.cell_formats.get(id as usize).cloned().unwrap_or_default();
        let parent = format.xf_id.and_then(|id| styles.cell_style_formats.get(id as usize)).cloned().unwrap_or_default();
        fn record<T: Clone + Default>(records: &[T], own: Option<u32>, parent: Option<u32>) -> T {
            records.get(own.or(parent).unwrap_or(0) as usize).cloned().unwrap_or_default()
        }
        let protection = format.protection.or(parent.protection).unwrap_or_default();
        Self {
            number_format: NumberFormat {
                id: format.number_format_id.or(parent.number_format_id).unwrap_or(0),
                code: styles.number_format_code(id).unwrap_or("General").to_owned(),
            },
            font: record(&styles.fonts, format.font_id, parent.font_id),
            fill: record(&styles.fills, format.fill_id, parent.fill_id),
            border: record(&styles.borders, format.border_id, parent.border_id),
            alignment: format.alignment.or(parent.alignment).unwrap_or_default(),
            protection: Protection {
                locked: Some(protection.locked.unwrap_or(true)),
                hidden: Some(protection.hidden.unwrap_or(false)),
            },
            checkbox: format.checkbox,
        }
    }
}

/// A solid fill as a differential format holds it, and back: there its color is the background.
fn swapped(fill: &Fill) -> Fill {
    match fill.pattern_type.as_deref() {
        Some("solid") => Fill { fg_color: fill.bg_color.clone(), bg_color: fill.fg_color.clone(), ..fill.clone() },
        _ => fill.clone(),
    }
}

/// Puts what `looks` have in common, where `change`, which is asked with a comparison of one attribute, says so, into the format of a column. An
/// attribute as in a cell without a format is left out.
fn keep(format: &mut DifferentialFormat, looks: &[Look], normal: &Look, change: impl Fn(&dyn Fn(&Look, &Look) -> bool) -> bool) {
    let Some(first) = looks.first() else { return };
    macro_rules! attribute {
        ($field:ident, $value:expr) => {
            let same = |a: &Look, b: &Look| a.$field == b.$field;
            if looks.iter().all(|look| same(look, first)) && change(&same) {
                format.$field = (first.$field != normal.$field).then_some($value);
            }
        };
    }
    attribute!(number_format, first.number_format.clone());
    if first.font.other_children.is_empty() {
        attribute!(font, font_difference(&first.font, &normal.font));
    }
    if first.fill.gradient.is_none() && first.fill.other_children.is_empty() {
        attribute!(fill, swapped(&first.fill));
    }
    if first.border.other_children.is_empty() {
        attribute!(border, first.border.clone());
    }
    attribute!(alignment, first.alignment.clone());
    attribute!(protection, first.protection.clone());
    let same = |a: &Look, b: &Look| a.checkbox == b.checkbox;
    if looks.iter().all(|look| same(look, first)) && change(&same) {
        format.checkbox = first.checkbox;
    }
}

/// What `font` has other than `normal`, as a differential format says it.
fn font_difference(font: &Font, normal: &Font) -> Font {
    let other = |a: &Option<String>, b: &Option<String>| a.clone().filter(|_| a != b);
    Font {
        name: other(&font.name, &normal.name),
        size: other(&font.size, &normal.size),
        family: other(&font.family, &normal.family),
        scheme: other(&font.scheme, &normal.scheme),
        color: font.color.clone().filter(|_| font.color != normal.color),
        bold: font.bold,
        bold_off: normal.bold && !font.bold,
        italic: font.italic,
        italic_off: normal.italic && !font.italic,
        underline: font.underline.clone().or_else(|| normal.underline.as_ref().map(|_| "none".to_owned())),
        strike: font.strike,
        outline: font.outline,
        shadow: font.shadow,
        vert_align: font.vert_align.clone(),
        other_children: Vec::new(),
    }
}

fn font_with(normal: &Font, difference: &Font) -> Font {
    let or = |a: &Option<String>, b: &Option<String>| a.clone().or_else(|| b.clone());
    Font {
        name: or(&difference.name, &normal.name),
        size: or(&difference.size, &normal.size),
        family: or(&difference.family, &normal.family),
        // Another font is not one of the theme's.
        scheme: if difference.name.is_some() { difference.scheme.clone() } else { or(&difference.scheme, &normal.scheme) },
        color: difference.color.clone().or_else(|| normal.color.clone()),
        bold: difference.bold || (normal.bold && !difference.bold_off),
        italic: difference.italic || (normal.italic && !difference.italic_off),
        underline: or(&difference.underline, &normal.underline).filter(|line| line != "none"),
        strike: difference.strike || normal.strike,
        outline: difference.outline || normal.outline,
        shadow: difference.shadow || normal.shadow,
        vert_align: or(&difference.vert_align, &normal.vert_align),
        ..normal.clone()
    }
}

fn place<T: PartialEq>(records: &mut Vec<T>, record: T) -> Result<(u32, bool), String> {
    let held = records.iter().position(|held| *held == record);
    let id = u32::try_from(held.unwrap_or(records.len())).map_err(|_| "Too many cell formats")?;
    if held.is_none() {
        records.push(record);
    }
    Ok((id, held.is_none()))
}

/// The cell format `id` with the format of a table's column over it.
fn over(styles: &mut StyleTable, id: u32, column: &DifferentialFormat) -> Result<u32, String> {
    crate::format::defaults(styles);
    let (look, normal) = (Look::of(styles, id), Look::of(styles, 0));
    let mut format: CellFormat = styles.cell_formats.get(id as usize).ok_or("The source cell format is unavailable")?.clone();
    if let Some(number) = &column.number_format {
        // Excel's own formats go by their number, whose code differs between regions.
        let number = if (1..164).contains(&number.id) { number.id } else { crate::format::number_format_id(styles, &number.code)? };
        format.number_format_id = Some(number);
        format.apply_number_format = true;
    }
    if let Some(font) = column.font.as_ref().filter(|_| look.font == normal.font) {
        let (font, new) = place(&mut styles.fonts, font_with(&normal.font, font))?;
        if new {
            styles.sources.fonts.insert(font, styles.cell_formats[0].font_id.unwrap_or(0));
        }
        format.font_id = Some(font);
        format.apply_font = true;
    }
    if let Some(fill) = column.fill.as_ref().filter(|_| look.fill == normal.fill) {
        // A differential format may leave out that its fill is solid.
        let solid = fill.pattern_type.is_none() && fill.gradient.is_none();
        let mut fill = swapped(&Fill { pattern_type: if solid { Some("solid".into()) } else { fill.pattern_type.clone() }, ..fill.clone() });
        if fill.pattern_type.as_deref() == Some("solid") {
            fill.bg_color = fill.bg_color.or(Some(StyleColor { indexed: Some("64".into()), ..Default::default() }));
        }
        format.fill_id = Some(place(&mut styles.fills, fill)?.0);
        format.apply_fill = true;
    }
    if let Some(border) = column.border.as_ref().filter(|_| look.border == normal.border) {
        format.border_id = Some(place(&mut styles.borders, border.clone())?.0);
        format.apply_border = true;
    }
    if let Some(alignment) = column.alignment.as_ref().filter(|_| look.alignment == normal.alignment) {
        format.alignment = Some(alignment.clone());
        format.apply_alignment = true;
    }
    if let Some(protection) = column.protection.as_ref().filter(|_| look.protection == normal.protection) {
        format.protection = Some(protection.clone());
        format.apply_protection = true;
    }
    format.checkbox |= column.checkbox;
    if format == styles.cell_formats[id as usize] {
        return Ok(id);
    }
    let (next, new) = place(&mut styles.cell_formats, format)?;
    if new {
        styles.sources.cell_formats.insert(next, id);
    }
    Ok(next)
}

fn column_area(table: &Table, index: usize, top: u32, bottom: u32) -> Option<GridArea> {
    let column = table.area.first().column() + index as u32;
    GridArea::new(CellKey::new(table.sheet, top, column).ok()?, CellKey::new(table.sheet, bottom, column).ok()?).ok()
}

/// The first and last data row of a table.
fn data_rows(table: &Table) -> (u32, u32) {
    (table.area.first().row() + table.header_rows, table.area.last().row() - table.totals_rows)
}

/// The formats of the rows from `first` to `last`, new in `table`, and FALSE in their empty checkboxes.
pub(crate) fn new_rows(host: &HostState, table: &Table, first: u32, last: u32) -> Result<Vec<CellEdit>, String> {
    let mut styles = StyleTable::clone(host.styles());
    let (mut edits, mut ticks) = (Vec::new(), Vec::new());
    for index in 0..table.columns.len() {
        let column = table.column_formats.get(index).copied().flatten();
        let Some(column) = column.and_then(|id| host.styles().differential_formats.get(id as usize)) else { continue };
        let Some(area) = column_area(table, index, first, last) else { continue };
        crate::format::restyle(host, &[area], &mut styles, &mut edits, |styles, id| over(styles, id, column))?;
        if column.checkbox && table.column_formulas.get(index).is_none_or(Option::is_none) {
            ticks.extend(empty_ticks(host, area));
        }
    }
    if styles != **host.styles() {
        edits.insert(0, CellEdit::Styles(Arc::new(styles)));
    }
    edits.extend(ticks);
    Ok(edits)
}

fn empty_ticks(host: &HostState, area: GridArea) -> impl Iterator<Item = CellEdit> + '_ {
    let column = area.first().column();
    (area.first().row()..=area.last().row())
        .filter_map(move |row| CellKey::new(area.sheet(), row, column).ok())
        .filter(|at| host.model().cell(*at).is_none())
        .map(|at| CellEdit::Set { at, input: CellInput::Logical(false) })
}

/// Has each column of the new table `table` keep what its cells, now in the rows from `first` to `last`, have in
/// common. `styles` takes the formats.
pub(crate) fn keep_all(host: &HostState, table: &mut Table, first: u32, last: u32, styles: &mut StyleTable) -> Result<(), String> {
    let normal = Look::of(host.styles(), 0);
    table.column_formats = vec![None; table.columns.len()];
    for index in 0..table.columns.len() {
        let Some(area) = column_area(table, index, first, last) else { continue };
        let looks = looks(host.styles(), &crate::format::regions(host, area));
        let mut format = DifferentialFormat::default();
        keep(&mut format, &looks, &normal, |_| true);
        table.column_formats[index] = kept(styles, format)?;
    }
    Ok(())
}

fn looks(styles: &StyleTable, runs: &[StyleRun]) -> Vec<Look> {
    let mut ids: Vec<u32> = runs.iter().map(|run| run.format).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().map(|id| Look::of(styles, id)).collect()
}

fn kept(styles: &mut StyleTable, format: DifferentialFormat) -> Result<Option<u32>, String> {
    if format == DifferentialFormat::default() {
        return Ok(None);
    }
    Ok(Some(place(&mut styles.differential_formats, format)?.0))
}

/// Has the tables keep the formats that `edits` give to all cells of a column. One cell of several is not a column,
/// also when it was the last one that differed.
pub(crate) fn follow_formats(host: &HostState, edits: &mut Vec<CellEdit>) -> Result<(), String> {
    let tables = host.model().definitions().tables();
    let formats = edits.iter().any(|edit| matches!(edit, CellEdit::Styles(_) | CellEdit::SetFormat { .. }));
    // A change of more than cells and their formats decides about the tables itself.
    if tables.is_empty() || !formats || edits.iter().any(|edit| !matches!(edit,
        CellEdit::Styles(_) | CellEdit::SetFormat { .. } | CellEdit::Set { .. } | CellEdit::Clear { .. } | CellEdit::View(_)))
    {
        return Ok(());
    }
    let held_at = edits.iter().rposition(|edit| matches!(edit, CellEdit::Styles(_)));
    let styles = match held_at.map(|at| &edits[at]) {
        Some(CellEdit::Styles(styles)) => Arc::clone(styles),
        _ => Arc::clone(host.styles()),
    };
    let points: BTreeMap<CellKey, Option<u32>> = edits.iter().filter_map(|edit| match edit {
        CellEdit::SetFormat { at, format } => Some((*at, *format)),
        _ => None,
    }).collect();
    let before: std::collections::HashSet<StyleRun> = host.styles().runs.iter().collect();
    let changed: Vec<GridArea> = styles.runs.iter().filter(|run| !before.contains(run)).map(|run| run.area)
        .chain(points.keys().map(|at| GridArea::cell(*at))).collect();
    let normal = Look::of(&styles, 0);
    let (mut next, mut after) = (tables.to_vec(), StyleTable::clone(&styles));
    for table in &mut next {
        let (first, last) = data_rows(table);
        for index in 0..table.columns.len() {
            let Some(area) = column_area(table, index, first, last) else { continue };
            let touched: u64 = changed.iter().filter_map(|run| run.intersection(area)).map(|part| part.cell_count()).sum();
            if touched < area.cell_count().min(2) {
                continue;
            }
            let was = crate::format::regions(host, area);
            let now = crate::format::regions_after(host, &styles, &points, area);
            let mut pairs = Vec::new();
            for (old, new) in was.iter().flat_map(|old| now.iter().map(move |new| (old, new))) {
                if old.format != new.format && let Some(part) = old.area.intersection(new.area) {
                    pairs.push((Look::of(host.styles(), old.format), Look::of(&styles, new.format), part.cell_count()));
                }
            }
            let held = table.column_formats.get(index).copied().flatten().and_then(|id| after.differential_formats.get(id as usize)).cloned().unwrap_or_default();
            let mut format = held.clone();
            keep(&mut format, &looks(&styles, &now), &normal, |same| {
                pairs.iter().filter(|(old, new, _)| !same(old, new)).map(|(_, _, cells)| cells).sum::<u64>() >= area.cell_count().min(2)
            });
            if format != held {
                table.column_formats.resize(table.columns.len(), None);
                table.column_formats[index] = kept(&mut after, format)?;
            }
        }
    }
    if next != tables {
        if after != *styles {
            let edit = CellEdit::Styles(Arc::new(after));
            match held_at {
                Some(at) => edits[at] = edit,
                None => edits.push(edit),
            }
        }
        edits.push(CellEdit::Tables(next));
    }
    Ok(())
}
