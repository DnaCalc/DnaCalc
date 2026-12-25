//! Format Cells over CalcHost's style table: what the dialog reads and the edits it commits.

use crate::{State, grid_area, invalid, unavailable};
use calc_doc_model::{Border, BorderEdge, Fill, Font, StyleColor};
use calc_host::value::{CellKey, GridArea};
use calc_host::{
    CellEdit, EdgeChange, EdgeLine, FillColor, FiniteNumber, FormatPatch, HostState, InteriorPatch, RangeEdges,
    WorkbookCommand, decompose_edge,
};
use calc_skin::grid::{Area, Key};
use calc_skin::*;
use std::collections::{BTreeMap, BTreeSet};

const OWNER: &str = "dc-s2xup";

fn excel(reason: String) -> Refusal {
    Refusal::Excel { reason }
}

fn horizontal(value: HorizontalAlignment) -> &'static str {
    match value {
        HorizontalAlignment::General => "general",
        HorizontalAlignment::Left => "left",
        HorizontalAlignment::Center => "center",
        HorizontalAlignment::Right => "right",
        HorizontalAlignment::Fill => "fill",
        HorizontalAlignment::Justify => "justify",
        HorizontalAlignment::CenterAcrossSelection => "centerContinuous",
        HorizontalAlignment::Distributed => "distributed",
    }
}

const HORIZONTAL: [HorizontalAlignment; 8] = [
    HorizontalAlignment::General,
    HorizontalAlignment::Left,
    HorizontalAlignment::Center,
    HorizontalAlignment::Right,
    HorizontalAlignment::Fill,
    HorizontalAlignment::Justify,
    HorizontalAlignment::CenterAcrossSelection,
    HorizontalAlignment::Distributed,
];

fn vertical(value: VerticalAlignment) -> &'static str {
    match value {
        VerticalAlignment::Top => "top",
        VerticalAlignment::Center => "center",
        VerticalAlignment::Bottom => "bottom",
        VerticalAlignment::Justify => "justify",
        VerticalAlignment::Distributed => "distributed",
    }
}

const VERTICAL: [VerticalAlignment; 5] = [
    VerticalAlignment::Top,
    VerticalAlignment::Center,
    VerticalAlignment::Bottom,
    VerticalAlignment::Justify,
    VerticalAlignment::Distributed,
];

fn read_horizontal(alignment: &calc_doc_model::Alignment) -> Option<HorizontalAlignment> {
    let name = alignment.horizontal.as_deref().unwrap_or("general");
    HORIZONTAL.into_iter().find(|value| horizontal(*value) == name)
}

fn read_vertical(alignment: &calc_doc_model::Alignment) -> Option<VerticalAlignment> {
    let name = alignment.vertical.as_deref().unwrap_or("bottom");
    VERTICAL.into_iter().find(|value| vertical(*value) == name)
}

fn read_indent(alignment: &calc_doc_model::Alignment) -> Option<u16> {
    alignment.indent.as_deref().unwrap_or("0").parse().ok()
}

fn read_orientation(alignment: &calc_doc_model::Alignment) -> Option<TextOrientation> {
    match alignment.text_rotation.as_deref().unwrap_or("0").parse::<i16>().ok()? {
        value @ 0..=90 => Some(TextOrientation::Degrees(value)),
        value @ 91..=180 => Some(TextOrientation::Degrees(90 - value)),
        255 => Some(TextOrientation::Stacked),
        _ => None,
    }
}

pub(crate) fn grid_alignment(alignment: &calc_doc_model::Alignment) -> CellAlignment {
    use HorizontalAlignment as H;
    let horizontal = read_horizontal(alignment).unwrap_or(H::General);
    CellAlignment {
        horizontal,
        vertical: read_vertical(alignment).unwrap_or(VerticalAlignment::Bottom),
        indent: read_indent(alignment).unwrap_or_default(),
        shrink: alignment.shrink_to_fit && !alignment.wrap_text
            && alignment.text_rotation.as_deref().unwrap_or("0") == "0"
            && matches!(horizontal, H::General | H::Left | H::Center | H::Right),
        rotation: match read_orientation(alignment) {
            Some(TextOrientation::Degrees(degrees)) => degrees,
            Some(TextOrientation::Stacked) => CellAlignment::STACKED,
            None => 0,
        },
    }
}

fn underline(value: UnderlineStyle) -> &'static str {
    match value {
        UnderlineStyle::None => "none",
        UnderlineStyle::Single => "single",
        UnderlineStyle::Double => "double",
        UnderlineStyle::SingleAccounting => "singleAccounting",
        UnderlineStyle::DoubleAccounting => "doubleAccounting",
    }
}

const UNDERLINE: [UnderlineStyle; 5] = [
    UnderlineStyle::None,
    UnderlineStyle::Single,
    UnderlineStyle::Double,
    UnderlineStyle::SingleAccounting,
    UnderlineStyle::DoubleAccounting,
];

fn hex(rgb: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn fill_color(color: FormatColor) -> FillColor {
    match color {
        FormatColor::Automatic => FillColor::Automatic,
        FormatColor::Rgb(rgb) => FillColor::Rgb(hex(rgb)),
        FormatColor::Theme { index, .. } => FillColor::Theme(index),
    }
}

/// The tint of a theme color, from -1 to 1. Another color has none.
fn tint(color: Option<FormatColor>) -> Option<FiniteNumber> {
    let Some(FormatColor::Theme { tint, .. }) = color else { return None };
    FiniteNumber::new(f64::from(tint.max(-i16::MAX)) / f64::from(i16::MAX))
}

fn edge(stroke: Option<EdgeStroke>) -> Result<Option<EdgeChange>, Refusal> {
    let Some(stroke) = stroke else { return Ok(None) };
    if stroke.line == BorderLine::None {
        return Ok(Some(EdgeChange {
            line: Some(EdgeLine::None),
            ..Default::default()
        }));
    }
    let (line, weight) = decompose_edge(Some(stroke.line.name()))
        .ok_or_else(|| invalid("Choose a border line style"))?;
    Ok(Some(EdgeChange {
        line: Some(line),
        weight,
        color: Some(fill_color(stroke.color)),
        tint: tint(Some(stroke.color)),
    }))
}

/// The cells whose formats a border change may rewrite: the area and one cell around it.
fn reach(area: GridArea) -> (u32, u32, u32, u32) {
    let (first, last) = (area.first(), area.last());
    (
        first.row().saturating_sub(1),
        first.column().saturating_sub(1),
        last.row().saturating_add(1),
        last.column().saturating_add(1),
    )
}

/// A perimeter cannot cut a merge wholly inside the selection, including
/// the separate rows of Merge Across. Keep checking facing neighbours and
/// refuse internal lines that could pass through a merged cell.
pub(crate) fn check_border_merges(
    host: &HostState,
    selected: GridArea,
    affected: &[GridArea],
    merging: bool,
    allows: impl Fn(GridArea) -> bool,
) -> Result<(), Refusal> {
    let merges = host.merged_areas(selected.sheet());
    // The host mirrors a stroke onto the facing strip. Match each complete
    // side separately, so two Merge Across selections can meet row by row
    // without treating several short edges as one long merged side.
    let inside = |area: GridArea| selected.contains(area.first()) && selected.contains(area.last());
    // Key by grid line (vertical or horizontal) and span. Facing sides
    // use the same line, just beyond the last column or row of one cell.
    let sides = |area: GridArea| {
        let (top, left) = (area.first().row(), area.first().column());
        let (bottom, right) = (area.last().row() + 1, area.last().column() + 1);
        [
            ((true, left), top, bottom), ((true, right), top, bottom),
            ((false, top), left, right), ((false, bottom), left, right),
        ]
    };
    let mut perimeter = BTreeSet::new();
    if merging {
        // Format Cells can create the facing merge in this same edit.
        // Its outline replaces any shorter sides it absorbs.
        if selected.cell_count() > 1 && allows(selected) {
            perimeter.extend(sides(selected));
        }
    } else {
        for area in merges.iter().copied().filter(|area| inside(*area)) {
            for (edge, outer) in sides(area).into_iter().zip(sides(selected)) {
                if edge.0 == outer.0 {
                    perimeter.insert(edge);
                }
            }
        }
    }
    for merge in merges {
        if inside(merge) && allows(merge) {
            continue;
        }
        if affected.iter().any(|area| merge.intersection(*area).is_some()) {
            if merge.intersection(selected).is_none() && sides(merge).iter().any(|edge| perimeter.contains(edge)) {
                continue;
            }
            return Err(unavailable(OWNER, "Applying borders at merged cells"));
        }
    }
    Ok(())
}

/// A group repeats the same selection, once per worksheet in tab order.
/// The journal keeps these rectangles but does not restore the tab selection.
pub(crate) fn areas_per_sheet(areas: &[GridArea], selection: Option<&State>) -> Result<usize, Refusal> {
    let Some(first) = areas.first() else {
        return Err(invalid("Select cells to format"));
    };
    let count = areas.iter().take_while(|area| area.sheet() == first.sheet()).count();
    let corners = |area: &GridArea| (area.first().row(), area.first().column(), area.last().row(), area.last().column());
    if let Some(state) = selection {
        if state.grouped.is_empty() {
            return if count == areas.len() { Ok(count) } else { Err(Refusal::StaleSelection) };
        }
        if state.grouped.len().checked_mul(count) != Some(areas.len())
            || !state.selection.areas.iter().map(corners).eq(areas[..count].iter().map(corners))
        {
            return Err(Refusal::StaleSelection);
        }
    }
    let mut seen = BTreeSet::new();
    for (index, member) in areas.chunks(count).enumerate() {
        let sheet = member[0].sheet();
        if selection.is_some_and(|state| state.grouped[index].id() != sheet) {
            return Err(Refusal::StaleSelection);
        }
        if !seen.insert(sheet) || member.iter().any(|area| area.sheet() != sheet)
            || !member.iter().map(corners).eq(areas[..count].iter().map(corners))
        {
            return Err(invalid("Select the same cells on each grouped worksheet"));
        }
    }
    Ok(count)
}

/// The edits of one Format Cells commit, and the areas whose cells or formats they touch.
pub(crate) fn prepare(
    state: &State,
    selected: &[Area],
    format: &CellFormatting,
    selection_bound: bool,
) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let session = &state.session();
    let host = session.host();
    let mut areas = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    let per_sheet = areas_per_sheet(&areas, selection_bound.then_some(state))?;
    if per_sheet != areas.len() && format.merge.is_some() {
        return Err(unavailable("dc-971p.74", "Merging or unmerging grouped worksheets"));
    }
    // A single overlapping merge can move the retained cell outside the initial
    // selection (ww23). Format and invalidate the same rectangle the command merges.
    if format.merge == Some(true) && let [area] = areas.as_mut_slice() && area.cell_count() > 1 {
        *area = calc_skin::grid::expand_for_merges(*area, host.merged_areas(area.sheet()).into_iter());
    }
    if format.justify_distributed.is_some() {
        return Err(unavailable(OWNER, "Format Cells: Justify distributed"));
    }
    if format.direction.is_some() {
        return Err(unavailable(OWNER, "Format Cells: Text direction"));
    }
    let interior = (format.fill_color.is_some() || format.pattern.is_some() || format.pattern_color.is_some())
        .then(|| InteriorPatch {
            // No Color with no pattern chosen removes the fill, as the dialog's No Color does.
            pattern: match (format.pattern, format.fill_color) {
                (Some(pattern), _) => Some(pattern.name().into()),
                (None, Some(FormatColor::Automatic)) => Some("none".into()),
                (None, _) => None,
            },
            color: match (format.pattern, format.fill_color) {
                (None, Some(FormatColor::Automatic)) => None,
                (_, color) => color.map(fill_color),
            },
            pattern_color: format.pattern_color.map(fill_color),
            tint: tint(format.fill_color),
            pattern_tint: tint(format.pattern_color),
        });
    use calc_skin::NumberFormatShortcut;
    let regional = match format.number_shortcut {
        Some(NumberFormatShortcut::Date) => state.number_shortcuts.date.as_ref(),
        Some(NumberFormatShortcut::Time) => state.number_shortcuts.time.as_ref(),
        Some(NumberFormatShortcut::Currency) => state.number_shortcuts.currency.as_ref(),
        None => None,
    };
    let patch = FormatPatch {
        number_format: regional.or(format.number_format.as_ref()).cloned(),
        regional_red_currency: matches!(format.number_shortcut, Some(NumberFormatShortcut::Currency))
            && regional.is_some_and(|code| code.contains(";[Red]")),
        horizontal: format.horizontal.map(|value| horizontal(value).into()),
        vertical: format.vertical.map(|value| vertical(value).into()),
        wrap: format.wrap,
        shrink: format.shrink,
        rotation: format.orientation.map(|orientation| match orientation {
            TextOrientation::Degrees(degrees) => degrees,
            TextOrientation::Stacked => 255,
        }),
        indent: format.indent,
        font_name: format.font_name.clone(),
        font_size: format.font_size.clone(),
        bold: format.bold,
        italic: format.italic,
        underline_style: format.underline.map(|value| underline(value).into()),
        strike: format.strikethrough,
        superscript: format.superscript,
        subscript: format.subscript,
        font_color: format.font_color.and_then(|color| match color {
            FormatColor::Automatic => Some(String::new()),
            FormatColor::Rgb(rgb) => Some(hex(rgb)),
            FormatColor::Theme { .. } => None,
        }),
        font_color_theme: format.font_color.and_then(|color| match color {
            FormatColor::Theme { index, .. } => Some(index),
            _ => None,
        }),
        font_tint: tint(format.font_color),
        interior,
        locked: format.locked,
        hidden: format.hidden,
        ..Default::default()
    };
    patch.validate().map_err(invalid)?;
    let borders = RangeEdges {
        left: edge(format.borders.left)?,
        right: edge(format.borders.right)?,
        top: edge(format.borders.top)?,
        bottom: edge(format.borders.bottom)?,
        inside_horizontal: edge(format.borders.inside_horizontal)?,
        inside_vertical: edge(format.borders.inside_vertical)?,
        diagonal_up: edge(format.borders.diagonal_up)?,
        diagonal_down: edge(format.borders.diagonal_down)?,
    };
    let mut touched = areas.clone();
    if borders != RangeEdges::default() {
        for (index, area) in areas.iter().enumerate() {
            let (top, left, bottom, right) = reach(*area);
            if areas[..index].iter().rev().take_while(|other| other.sheet() == area.sheet()).any(|other| {
                let (first, last) = (other.first(), other.last());
                first.row() <= bottom && top <= last.row() && first.column() <= right && left <= last.column()
            }) {
                return Err(unavailable(OWNER, "Format Cells: borders on selected areas that touch"));
            }
            // Format Cells writes a facing edge only for a changed outside
            // border. An inside line never touches an adjacent merged cell.
            let mut affected = vec![*area];
            for (side, change) in [
                (BorderSide::Left, &borders.left),
                (BorderSide::Right, &borders.right),
                (BorderSide::Top, &borders.top),
                (BorderSide::Bottom, &borders.bottom),
            ] {
                if change.is_some() {
                    let strips = calc_host::border_affected_areas(*area, Some(side));
                    affected.extend(strips.into_iter().filter(|strip| area.intersection(*strip).is_none()));
                }
            }
            // Clearing hidden lines (including Format Cells > None) cannot
            // split a merge. Only a new stroke must follow merge boundaries,
            // unless this edit removes the merge too.
            let draws = |edge: Option<EdgeStroke>| edge.is_some_and(|stroke| stroke.line != BorderLine::None);
            check_border_merges(host, *area, &affected, format.merge == Some(true), |merge| {
                format.merge == Some(false)
                    || ((!draws(format.borders.inside_horizontal) || merge.row_count() == 1)
                        && (!draws(format.borders.inside_vertical) || merge.column_count() == 1)
                        && !draws(format.borders.diagonal_up)
                        && !draws(format.borders.diagonal_down))
            })?;
            for at in calc_host::format_samples(host, &affected).map_err(excel)? {
                let border = calc_host::border_for_style(host.styles(), host.cell_style(at)).map_err(excel)?;
                if border.is_some_and(|border| !border.other_children.is_empty()) {
                    return Err(unavailable(OWNER, "Format Cells: borders over unmodelled imported border fields"));
                }
            }
            touched.extend(affected.into_iter().skip(1));
        }
    }
    let mut edits = calc_host::prepare_format_cells(host, &areas, &patch, &borders).map_err(excel)?;
    if let Some(code) = patch.number_format.as_deref()
        && !code.eq_ignore_ascii_case("general")
        && format.merge != Some(true)
        && per_sheet == 1 && areas[0].cell_count() == 1
    {
        for area in &areas {
            if let Some(value) = current_number(host, area.first()) {
                edits.extend(widen_for_number(host, area.first(), &value, code, format.shrink));
            }
        }
    }
    if let Some(merge) = format.merge {
        let command = if merge {
            WorkbookCommand::MergeCells { areas: areas.clone(), across: false }
        } else {
            WorkbookCommand::UnmergeCells { areas: areas.clone() }
        };
        edits.extend(session.prepare_workbook_command(command).map_err(crate::batch::refusal)?);
    }
    Ok((edits, touched))
}

/// Increase or Decrease Indent over the selected areas, on each of the grouped sheets.
pub(crate) fn step_indent(state: &State, selected: &[Area], more: bool, selection_bound: bool) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let session = &state.session();
    let host = session.host();
    let areas = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    areas_per_sheet(&areas, selection_bound.then_some(state))?;
    let edits = match calc_host::indent_step(host, &areas, more).map_err(excel)? {
        Some(patch) => calc_host::prepare_format_cells(host, &areas, &patch, &RangeEdges::default()).map_err(excel)?,
        None => Vec::new(),
    };
    Ok((edits, areas))
}

/// The cells of `selected` in the cell style `style`.
pub(crate) fn apply_style(state: &State, selected: &[Area], style: &str, selection_bound: bool) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    let session = &state.session();
    let host = session.host();
    let areas = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    areas_per_sheet(&areas, selection_bound.then_some(state))?;
    Ok((calc_host::prepare_cell_style(host, &areas, style).map_err(excel)?, areas))
}

/// An entry of the Clear menu on the cells of one worksheet.
pub(crate) fn clear(state: &State, selected: &[Area], what: calc_skin::ClearWhat) -> Result<(Vec<CellEdit>, Vec<GridArea>), Refusal> {
    use calc_host::{ClearWhat, ProtectedEdit};
    let session = &state.session();
    let host = session.host();
    let areas = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    let range = calc_host::value::ReferenceLike::from_areas(areas.clone())
        .map_err(|_| invalid("Select cells of one worksheet to clear."))?;
    let what = match what {
        calc_skin::ClearWhat::All => ClearWhat::All,
        calc_skin::ClearWhat::Formats => ClearWhat::Formats,
        calc_skin::ClearWhat::Notes => ClearWhat::Notes,
        calc_skin::ClearWhat::Links => ClearWhat::Links,
        calc_skin::ClearWhat::LinksAndFormats => ClearWhat::LinksAndFormats,
        calc_skin::ClearWhat::ConditionalRules => ClearWhat::ConditionalRules,
    };
    // On a protected sheet Clear All takes the content of unlocked cells alone, and with "Format cells" ticked their
    // format too, which locks them (docs/research/protection-2026-12-22).
    if what == ClearWhat::All && host.protection_refuses(range.sheet(), ProtectedEdit::Sheet).map_err(excel)? {
        for &area in &areas {
            crate::batch::allowed(host, area, ProtectedEdit::Cells(&[area]))?;
        }
        let mut edits: Vec<_> = areas.iter().map(|&area| CellEdit::Clear { area }).collect();
        if !host.protection_refuses(range.sheet(), ProtectedEdit::Format).map_err(excel)? {
            edits.extend(calc_host::prepare_clear(host, &range, ClearWhat::Formats).map_err(excel)?);
        }
        return Ok((edits, areas));
    }
    // Formats go where the sheet lets a person format cells, notes where objects may be edited, and links, with the
    // format of their cells, from unlocked cells where links may be inserted. Everything else needs an unprotected sheet.
    let sheet = range.sheet();
    let edits: &[ProtectedEdit] = match what {
        ClearWhat::Formats => &[ProtectedEdit::Format],
        ClearWhat::Notes => &[ProtectedEdit::Objects],
        ClearWhat::Links | ClearWhat::LinksAndFormats => &[ProtectedEdit::Links, ProtectedEdit::Cells(&areas)],
        ClearWhat::All | ClearWhat::ConditionalRules => &[ProtectedEdit::Sheet],
    };
    let mut refused = host.loaded().sheet(sheet).is_some_and(|sheet| sheet.is_macro_sheet());
    for &edit in edits {
        refused |= host.protection_refuses(sheet, edit).map_err(excel)?;
    }
    if refused {
        return Err(Refusal::Protected(crate::batch::source_area(areas[0])));
    }
    Ok((calc_host::prepare_clear(host, &range, what).map_err(excel)?, areas))
}

/// Size the new format against the current result. Never recalculate for formatting
/// or let a stale or file-cached result change the saved column width.
fn current_number(host: &HostState, at: CellKey) -> Option<calc_host::value::CalcValue> {
    let request = calc_host::ProjectionRequest { cells: vec![at] };
    let projected = calc_host::project_values(host, &request).ok()?.next()?;
    crate::survey::current_value(&projected).filter(|value| value.as_number().is_some()).cloned()
}

/// Estimate the space a freshly applied number format needs in default-font characters.
/// The grid checks actual glyph widths at paint time. Never resize a user-sized column,
/// expose a hidden one, or change the width of one part of a merged cell.
fn widen_for_number(host: &HostState, at: CellKey, value: &calc_host::value::CalcValue, code: &str, shrink: Option<bool>) -> Vec<CellEdit> {
    let (sheet, column) = (at.sheet(), at.column());
    let axis = host.model().definitions().axis_layouts().get(sheet, calc_doc_model::Axis::Columns, column);
    if axis.hidden() || host.sheet_contents_protected(sheet)
        || host.merged_areas(sheet).iter().any(|area| area.contains(at))
        || shrink.unwrap_or_else(|| host.cell_alignment(at).is_some_and(|alignment| alignment.shrink_to_fit))
    {
        return Vec::new();
    }
    let digit = host.default_digit_px();
    let geometry = host.loaded().sheet(sheet).map(|sheet| sheet.geometry());
    let pixels = |width: Option<f64>| metrics::sheet_metrics(Some(metrics::SheetBands {
        default_column_width: width.or_else(|| geometry.and_then(|g| g.default_column_width)),
        base_column_width: geometry.and_then(|g| g.base_column_width),
        default_digit_px: Some(digit),
        ..Default::default()
    })).col_width;
    let current = pixels(axis.size());
    // Excel still reports UseStandardWidth after explicitly assigning the
    // standard width. Compare screen pixels after the file width conversion.
    if axis.custom() && !axis.best_fit() && current != pixels(None) {
        return Vec::new();
    }
    let text = if code.eq_ignore_ascii_case("general") && host.number_format(at).is_none() {
        calc_formula_kernel::result::shown(value, host.options().locale.as_ref())
    } else {
        sample_text(host, Some(value), code)
    };
    // dc-edciq, Excel 16.0.20625, 96 dpi. Estimate the run in whole
    // pixels before deciding to grow. The date and currency controls
    // fit a four-pixel punctuation advance and four extra pixels on
    // growth, in addition to the five already included by axis sizing.
    let mark = (digit / 2.).ceil();
    // A date like 18-May-03 needs more room than seven digits and two
    // dashes. It takes the advances and the padding that AutoFit uses.
    let month_name = digit == 7. && code.to_ascii_lowercase().contains("mmm");
    let mut ink = text.chars().map(|ch| match ch {
        ch if month_name =>
            u8::try_from(ch).ok().and_then(calc_skin::normal_label_advance).map(f64::from).unwrap_or(digit),
        '.' | ',' | '-' | '/' | ':' | ' ' => mark,
        '+' => digit + 1.,
        _ => digit,
    }).sum::<f64>();
    if ink + 5. <= current {
        return Vec::new();
    }
    // Reserve space for two-digit days, months and hours when sizing
    // a live entry. The sample clock can be in a single-digit field.
    if let Some(profile) = &host.options().locale
        && let Some(date) = code.strip_suffix(" h:mm").or_else(|| code.strip_suffix(" hh:mm"))
        && date.eq_ignore_ascii_case(profile.short_date_pattern)
    {
        ink += 12usize.saturating_sub(text.chars().filter(char::is_ascii_digit).count()) as f64 * digit;
    }
    // With those advances Excel leaves two more pixels, as in every fitted column
    // (52.5 pt for 18-May-03 at 96 dpi).
    let padding = if month_name { 2. } else { mark };
    let width = (ink + padding) / digit;
    if width > 255. {
        return Vec::new();
    }
    // A refusal to fit (for example a protected drawing) must not prevent the entry.
    // A fitted column has its own width (UseStandardWidth false) but
    // remains eligible for growth, e.g. when a phone format adds punctuation.
    let mut edits = calc_host::prepare_axis_sizes(host, sheet, false, &[(column, column)], width).unwrap_or_default();
    for edit in &mut edits {
        if let CellEdit::AxisFormat(band) = edit {
            let fitted = band.format().with_best_fit(true);
            *band = calc_doc_model::AxisFormatEdit::new(sheet, band.axis(), column, fitted)
                .expect("the prepared column is inside the worksheet");
        }
    }
    edits
}

/// Apply the clipboard properties to the styles the entry formatter prepared, including
/// the automatic date on TODAY(). Use one table and one point edit per changed cell.
pub(crate) fn style_entries(
    host: &HostState,
    styles: &BTreeMap<CellKey, clipboard::CellStyle>,
    formats: &mut Vec<CellEdit>,
) -> Result<(), Refusal> {
    use std::sync::Arc;
    let mut table = host.styles().clone();
    let mut points = BTreeMap::new();
    for edit in formats.drain(..) {
        match edit {
            CellEdit::Styles(next) => table = next,
            CellEdit::SetFormat { at, format: Some(id) } => { points.insert(at, id); }
            _ => return Err(unavailable("dc-971p.74", "Combining this entry format with clipboard styles")),
        }
    }
    for (&at, style) in styles {
        let old = points.get(&at).copied()
            .or_else(|| host.model().definitions().cell_format(at))
            .or_else(|| table.runs.get(at))
            .unwrap_or_else(|| host.cell_style(at));
        let patch = FormatPatch {
            bold: style.bold,
            italic: style.italic,
            strike: style.strike,
            underline_style: style.underline.map(|on| if on { "single".into() } else { "none".into() }),
            horizontal: style.horizontal.map(|value| horizontal(value).into()),
            vertical: style.vertical.map(|value| vertical(value).into()),
            wrap: style.wrap,
            font_name: style.font_name.clone(),
            font_size: style.font_size.clone(),
            // A code this workbook cannot hold leaves the cell its own format.
            number_format: style.number_format.clone().filter(|code| {
                FormatPatch { number_format: Some(code.clone()), ..Default::default() }.validate().is_ok()
            }),
            edges: (style.borders != [None; 4]).then_some(calc_host::EdgesPatch {
                top: edge(style.borders[0])?,
                right: edge(style.borders[1])?,
                bottom: edge(style.borders[2])?,
                left: edge(style.borders[3])?,
                ..Default::default()
            }),
            font_color: style.color.map(hex),
            interior: style.background.map(|rgb| InteriorPatch {
                pattern: Some("solid".into()),
                color: Some(FillColor::Rgb(hex(rgb))),
                ..Default::default()
            }),
            ..Default::default()
        };
        let next = calc_host::patched_style(Arc::make_mut(&mut table), old, &patch).map_err(excel)?;
        if next != old {
            points.insert(at, next);
        }
    }
    if &table != host.styles() {
        formats.push(CellEdit::Styles(table));
    }
    formats.extend(points.into_iter().map(|(at, id)| CellEdit::SetFormat { at, format: Some(id) }));
    Ok(())
}

/// The merged cells of a pasted table, with the block they stand in, for each worksheet.
pub(crate) fn clipboard_merges(
    host: &HostState,
    styles: &BTreeMap<CellKey, clipboard::CellStyle>,
    pasted: &[GridArea],
) -> Result<Vec<(GridArea, Vec<CellEdit>)>, Refusal> {
    let mut sheets: BTreeMap<_, Vec<GridArea>> = BTreeMap::new();
    for (at, style) in styles {
        let Some((rows, columns)) = style.merge else { continue };
        let corner = at.row().checked_add(rows).zip(at.column().checked_add(columns))
            .filter(|_| rows > 0 && columns > 0)
            .and_then(|(row, column)| CellKey::new(at.sheet(), row - 1, column - 1).ok())
            .and_then(|last| GridArea::new(*at, last).ok())
            .ok_or_else(|| invalid("A merged clipboard cell would extend outside the worksheet"))?;
        sheets.entry(at.sheet()).or_default().push(corner);
    }
    sheets.into_iter().map(|(sheet, merges)| {
        let cells = pasted.iter().filter(|area| area.sheet() == sheet);
        let (mut top, mut left, mut bottom, mut right) = (u32::MAX, u32::MAX, 1, 1);
        for area in cells {
            (top, left) = (top.min(area.first().row()), left.min(area.first().column()));
            (bottom, right) = (bottom.max(area.last().row()), right.max(area.last().column()));
        }
        let block = CellKey::new(sheet, top, left).ok().zip(CellKey::new(sheet, bottom, right).ok())
            .and_then(|(first, last)| GridArea::new(first, last).ok())
            .ok_or_else(|| invalid("The merged clipboard cells are outside the table"))?;
        let edits = calc_host::prepare_block_merges(host, block, merges).map_err(excel)?;
        Ok((block, edits))
    }).collect()
}

/// The entry formatter supplies the date or date-time code. The clock here is only a
/// sizing sample. The actual value is calculated and published by the engine.
pub(crate) fn entry_width(state: &State, typed: &[calc_host::TypedEntry], formats: &[CellEdit]) -> Vec<CellEdit> {
    use calc_doc_model::CellInput;
    let [entry] = typed else { return Vec::new() };
    let [CellEdit::Set { at, input }] = entry.edits.as_slice() else { return Vec::new() };
    let session = state.session();
    let host = session.host();
    let applied = formats.iter().find_map(|edit| match edit {
        CellEdit::Styles(table) => table.runs.get(*at).and_then(|style| host.style_number_format(table, style)),
        _ => None,
    });
    let (n, code) = match input {
        CellInput::Formula(_) => {
            let Some(code) = applied else { return Vec::new() };
            let Some(now) = state.wall_clock.and_then(|clock| clock()) else { return Vec::new() };
            (now, code)
        }
        CellInput::Number(n) => (n.get(), applied.or_else(|| host.number_format(*at)).unwrap_or("General")),
        _ => return Vec::new(),
    };
    widen_for_number(host, *at, &calc_host::value::CalcValue::number(n), code, None)
}

fn color(host: &HostState, color: Option<&StyleColor>) -> Option<FormatColor> {
    let Some(color) = color.filter(|color| !color.auto) else {
        return Some(FormatColor::Automatic);
    };
    let rgb = host.resolved_style_color(color)?;
    let digits = rgb.trim_start_matches('#');
    if !matches!(digits.len(), 6 | 8) {
        return None;
    }
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(FormatColor::Rgb([red, green, blue]))
}

fn stroke(host: &HostState, edge: Option<&BorderEdge>) -> Option<EdgeStroke> {
    let Some(edge) = edge.filter(|edge| edge.style.as_deref().is_some_and(|style| style != "none")) else {
        return Some(EdgeStroke::NONE);
    };
    Some(EdgeStroke {
        line: BorderLine::named(edge.style.as_deref()?)?,
        color: color(host, edge.color.as_ref())?,
    })
}

struct Records<'a> {
    font: Option<&'a Font>,
    fill: Option<&'a Fill>,
}

fn records(host: &HostState, style: u32) -> Records<'_> {
    let table = host.styles();
    let format = table.cell_formats.get(style as usize);
    let parent = format.and_then(|format| format.xf_id).and_then(|id| table.cell_style_formats.get(id as usize));
    let font = format.and_then(|format| format.font_id).or_else(|| parent.and_then(|parent| parent.font_id)).unwrap_or(0);
    let fill = format.and_then(|format| format.fill_id).or_else(|| parent.and_then(|parent| parent.fill_id)).unwrap_or(0);
    Records {
        font: table.fonts.get(font as usize),
        fill: table.fills.get(fill as usize),
    }
}

fn underline_style(font: &Font) -> Option<UnderlineStyle> {
    let name = font.underline.as_deref().unwrap_or("none");
    UNDERLINE.into_iter().find(|value| underline(*value) == name)
}

/// The parts of `text` in `at` that look different from one another; none where it has one look. `ink` is the
/// color of a number format or of a conditional format, which goes before the fonts'.
pub(crate) fn text_pieces(
    host: &HostState,
    at: CellKey,
    style: u32,
    text: &str,
    ink: Option<[u8; 3]>,
    look: Option<&calc_host::CellLook>,
) -> Vec<calc_skin::TextPiece> {
    let own = records(host, style).font;
    let mut runs = host.text_runs(at);
    // The cell's own font draws no small letters, so such a text is one piece.
    if runs.is_empty() && own.is_some_and(|font| font.vert_align.is_some()) {
        runs.push(calc_doc_model::TextRun { start: 0, font: None });
    }
    if runs.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let plain = Font::default();
    runs.iter().enumerate().filter_map(|(index, run)| {
        let end = runs.get(index + 1).map_or(units.len(), |next| (next.start as usize).min(units.len()));
        let part = units.get(run.start as usize..end).filter(|part| !part.is_empty())?;
        let font = run.font.as_ref().or(own).unwrap_or(&plain);
        let mut effects = font_effects(font);
        if let Some(look) = look {
            crate::query::dress_font(&mut effects, look);
        }
        Some(calc_skin::TextPiece {
            text: String::from_utf16_lossy(part),
            effects,
            face: face_of(host, font).map(Box::new),
            color: ink.or_else(|| match color(host, font.color.as_ref()) {
                Some(FormatColor::Rgb(rgb)) => Some(rgb),
                _ => None,
            }),
            script: match font.vert_align.as_deref() {
                Some("superscript") => Some(calc_skin::TextScript::Superscript),
                Some("subscript") => Some(calc_skin::TextScript::Subscript),
                _ => None,
            },
        })
    }).collect()
}

fn font_effects(font: &Font) -> CellFontEffects {
    CellFontEffects {
        bold: font.bold,
        italic: font.italic,
        underline: underline_style(font).filter(|style| *style != UnderlineStyle::None),
        strikethrough: font.strike,
    }
}

pub(crate) fn grid_style(host: &HostState, style: u32) -> (CellFontEffects, Option<[u8; 3]>, Option<[u8; 3]>) {
    let Records { font, fill } = records(host, style);
    let rgb = |value| match color(host, value) {
        Some(FormatColor::Rgb(rgb)) => Some(rgb),
        _ => None,
    };
    let ink = rgb(font.and_then(|font| font.color.as_ref()));
    let background = rgb(fill.filter(|fill| fill.pattern_type.as_deref() == Some("solid"))
        .and_then(|fill| fill.fg_color.as_ref()));
    let effects = font.map_or_else(CellFontEffects::default, font_effects);
    (effects, ink, background)
}

/// The pattern or gradient of cells in `style`, where the fill is not one plain colour.
pub(crate) fn fill_art(host: &HostState, style: u32) -> Option<calc_skin::FillArt> {
    use calc_skin::{FillArt, FillPattern, GradientShape};
    let fill = records(host, style).fill?;
    let rgb = |value| match color(host, value) {
        Some(FormatColor::Rgb(rgb)) => Some(rgb),
        _ => None,
    };
    let number = |text: &Option<String>| text.as_deref().and_then(|text| text.trim().parse::<f32>().ok()).filter(|n| n.is_finite());
    if let Some(gradient) = &fill.gradient {
        let stops: Vec<_> = gradient.stops.iter()
            .filter_map(|stop| Some((number(&stop.position)?.clamp(0., 1.), rgb(stop.color.as_ref())?))).collect();
        let shape = if gradient.kind.as_deref() == Some("path") {
            let at = |side: usize| number(&gradient.rectangle[side]).unwrap_or(0.).clamp(0., 1.);
            GradientShape::Path { left: at(0), top: at(2) }
        } else {
            GradientShape::Linear { degrees: number(&gradient.degree).unwrap_or(0.) }
        };
        return (stops.len() > 1).then_some(FillArt::Gradient { shape, stops });
    }
    let pattern = FillPattern::named(fill.pattern_type.as_deref()?)
        .filter(|pattern| !matches!(pattern, FillPattern::None | FillPattern::Solid))?;
    Some(FillArt::Pattern { pattern, ink: rgb(fill.fg_color.as_ref()), paper: rgb(fill.bg_color.as_ref()) })
}

/// Whether the cell's font has an effect the worksheet grid neither draws nor measures.
pub(crate) fn has_unmeasured_font(host: &HostState, style: u32) -> bool {
    records(host, style).font.is_some_and(|font| font.vert_align.is_some() || font.outline || font.shadow)
}

/// The face of the workbook's Normal style.
pub(crate) fn normal_face(host: &HostState) -> Option<CellFace> {
    host.default_font().map(|(name, size)| CellFace { name: name.to_owned(), size })
}

/// The face of cells in `style`, where it is not the Normal style's.
pub(crate) fn cell_face(host: &HostState, style: u32) -> Option<CellFace> {
    face_of(host, records(host, style).font?)
}

fn face_of(host: &HostState, font: &Font) -> Option<CellFace> {
    let normal = host.default_font();
    let name = font.name.as_deref().or(normal.map(|(name, _)| name))?;
    let size = font.size.as_deref().and_then(|size| size.trim().parse().ok())
        .filter(|size: &f64| size.is_finite() && *size > 0.).or(normal.map(|(_, size)| size))?;
    (normal != Some((name, size))).then(|| CellFace { name: name.to_owned(), size })
}

/// The format of one cell, every property stated. Borders are read per area, not here.
fn properties(host: &HostState, at: CellKey) -> CellFormatting {
    let style = host.cell_style(at);
    let Records { font, fill } = records(host, style);
    let font = font.cloned().unwrap_or_default();
    let alignment = host.cell_alignment(at).cloned().unwrap_or_default();
    let orientation = read_orientation(&alignment);
    let table = host.styles();
    let format = table.cell_formats.get(style as usize);
    let parent = format.and_then(|format| format.xf_id).and_then(|id| table.cell_style_formats.get(id as usize));
    let protection = format.and_then(|format| format.protection.as_ref())
        .or_else(|| parent.and_then(|parent| parent.protection.as_ref()));
    let pattern = fill.and_then(|fill| fill.pattern_type.as_deref()).unwrap_or("none");
    let (cell_color, marks) = match (fill, pattern) {
        (None, _) | (_, "none") => (Some(FormatColor::Automatic), Some(FormatColor::Automatic)),
        (Some(fill), "solid") => (color(host, fill.fg_color.as_ref()), Some(FormatColor::Automatic)),
        (Some(fill), _) => (color(host, fill.bg_color.as_ref()), color(host, fill.fg_color.as_ref())),
    };
    CellFormatting {
        number_format: Some(host.number_format(at).unwrap_or("General").into()),
        number_shortcut: None,
        horizontal: read_horizontal(&alignment),
        vertical: read_vertical(&alignment),
        indent: read_indent(&alignment),
        // The style model carries neither the distributed-justify flag nor the reading order.
        justify_distributed: None,
        wrap: Some(alignment.wrap_text),
        shrink: Some(alignment.shrink_to_fit),
        merge: None,
        direction: None,
        orientation,
        font_name: Some(font.name.clone().unwrap_or_else(|| "Calibri".into())),
        font_size: Some(font.size.clone().unwrap_or_else(|| "11".into())),
        bold: Some(font.bold),
        italic: Some(font.italic),
        underline: underline_style(&font),
        font_color: color(host, font.color.as_ref()),
        strikethrough: Some(font.strike),
        superscript: Some(font.vert_align.as_deref() == Some("superscript")),
        subscript: Some(font.vert_align.as_deref() == Some("subscript")),
        borders: RangeBorders::default(),
        fill_color: cell_color,
        pattern: FillPattern::named(pattern),
        pattern_color: marks,
        locked: Some(protection.and_then(|protection| protection.locked).unwrap_or(true)),
        hidden: Some(protection.and_then(|protection| protection.hidden).unwrap_or(false)),
    }
}

/// One border of the selection: the stroke every part shares, or `None` where they differ.
fn shared(
    host: &HostState,
    parts: &[(GridArea, fn(&Border) -> Option<&BorderEdge>)],
    work: &mut impl FnMut() -> Result<(), Refusal>,
) -> Result<Option<EdgeStroke>, Refusal> {
    let mut found: Option<Option<EdgeStroke>> = None;
    for (area, side) in parts {
        let mut styles = BTreeSet::new();
        for run in calc_host::format_regions(host, *area).map_err(excel)? {
            work()?;
            if !styles.insert(run.format) {
                continue;
            }
            let border = calc_host::border_for_style(host.styles(), run.format).map_err(excel)?;
            let next = stroke(host, border.and_then(|border| side(border)));
            match &found {
                None => found = Some(next),
                Some(first) if *first != next => return Ok(None),
                Some(_) => {}
            }
        }
    }
    Ok(found.flatten())
}

fn left(border: &Border) -> Option<&BorderEdge> {
    border.left.as_ref()
}
fn right(border: &Border) -> Option<&BorderEdge> {
    border.right.as_ref()
}
fn top(border: &Border) -> Option<&BorderEdge> {
    border.top.as_ref()
}
fn bottom(border: &Border) -> Option<&BorderEdge> {
    border.bottom.as_ref()
}
fn diagonal_up(border: &Border) -> Option<&BorderEdge> {
    border.diagonal.as_ref().filter(|_| border.diagonal_up)
}
fn diagonal_down(border: &Border) -> Option<&BorderEdge> {
    border.diagonal.as_ref().filter(|_| border.diagonal_down)
}

fn span(area: GridArea, rows: (u32, u32), columns: (u32, u32)) -> GridArea {
    let key = |row, column| CellKey::new(area.sheet(), row, column).expect("inside the selected area");
    GridArea::new(key(rows.0, columns.0), key(rows.1, columns.1)).expect("one worksheet")
}

fn borders(
    host: &HostState,
    areas: &[GridArea],
    mut work: impl FnMut() -> Result<(), Refusal>,
) -> Result<RangeBorders, Refusal> {
    type Side = fn(&Border) -> Option<&BorderEdge>;
    let mut parts: [Vec<(GridArea, Side)>; 8] = Default::default();
    let (mut rows, mut columns) = (false, false);
    for &area in areas {
        let (r1, c1, r2, c2) = (area.first().row(), area.first().column(), area.last().row(), area.last().column());
        parts[0].push((span(area, (r1, r2), (c1, c1)), left));
        parts[1].push((span(area, (r1, r2), (c2, c2)), right));
        parts[2].push((span(area, (r1, r1), (c1, c2)), top));
        parts[3].push((span(area, (r2, r2), (c1, c2)), bottom));
        if r1 != r2 {
            rows = true;
            parts[4].push((span(area, (r1, r2 - 1), (c1, c2)), bottom));
            parts[4].push((span(area, (r1 + 1, r2), (c1, c2)), top));
        }
        if c1 != c2 {
            columns = true;
            parts[5].push((span(area, (r1, r2), (c1, c2 - 1)), right));
            parts[5].push((span(area, (r1, r2), (c1 + 1, c2)), left));
        }
        parts[6].push((area, diagonal_down));
        parts[7].push((area, diagonal_up));
    }
    let mut read = |index: usize| shared(host, &parts[index], &mut work);
    Ok(RangeBorders {
        left: read(0)?,
        right: read(1)?,
        top: read(2)?,
        bottom: read(3)?,
        // A selection one row or one column deep has no inside line: the dialog disables it.
        inside_horizontal: if rows { read(4)? } else { Some(EdgeStroke::NONE) },
        inside_vertical: if columns { read(5)? } else { Some(EdgeStroke::NONE) },
        diagonal_down: read(6)?,
        diagonal_up: read(7)?,
    })
}

fn sample_text(host: &HostState, value: Option<&calc_host::value::CalcValue>, code: &str) -> String {
    let Some(value) = value else { return String::new() };
    let locale = host.options().locale.as_ref();
    let Some(profile) = locale else {
        return calc_formula_kernel::result::shown(value, locale);
    };
    let system = if host.declared_date1904() {
        calc_func::locale::DateSystem::System1904
    } else {
        calc_func::locale::DateSystem::System1900
    };
    match calc_func::cell_text(profile, system, value, code) {
        Ok(text) => text,
        Err(calc_func::CellFormatError::Unshowable) => "#####".into(),
        Err(calc_func::CellFormatError::NotModelled) => calc_formula_kernel::result::shown(value, locale),
    }
}

fn value_at(state: &State, at: CellKey, budget: Budget) -> Result<Option<calc_host::value::CalcValue>, Refusal> {
    let page = crate::query::project_areas(state.session().host(), &[GridArea::cell(at)], budget)?;
    Ok(page.cells().first().and_then(|cell| crate::query::shown_value(state, cell.value()).0))
}

pub(crate) fn facts(
    state: &State,
    selected: &[Area],
    active: Key,
    budget: Budget,
    mut work: impl FnMut() -> Result<(), Refusal>,
) -> Result<CellFormatFacts, Refusal> {
    let held = state.session(); let host = held.host();
    let areas = selected.iter().map(|area| grid_area(*area)).collect::<Result<Vec<_>, _>>()?;
    let at = crate::cell(active)?;
    if areas.is_empty() || !areas.iter().any(|area| area.contains(at)) {
        return Err(invalid("The active cell must be one of the selected cells"));
    }
    for area in &areas {
        crate::query::checked_sheet(host, calc_skin::grid::Sheet::of(area.sheet()))?;
    }
    let mut common = properties(host, at);
    let active_format = common.clone();
    let mut styles = BTreeSet::from([host.cell_style(at)]);
    for sample in calc_host::format_samples(host, &areas).map_err(excel)? {
        work()?;
        if !styles.insert(host.cell_style(sample)) {
            continue;
        }
        let next = properties(host, sample);
        macro_rules! intersect {
            ($($field:ident),*) => {$(if common.$field != next.$field { common.$field = None; })*};
        }
        intersect!(
            number_format, horizontal, vertical, indent, wrap, shrink, orientation, font_name, font_size, bold,
            italic, underline, font_color, strikethrough, superscript, subscript, fill_color, pattern,
            pattern_color, locked, hidden
        );
    }
    common.borders = borders(host, &areas, &mut work)?;
    // Merge cells is checked when every area is exactly one merged cell, clear when none of the
    // selection is merged, and mixed otherwise.
    let merges = host.merged_areas(areas[0].sheet());
    let meeting = merges.iter().filter(|merge| areas.iter().any(|area| merge.intersection(*area).is_some())).count();
    common.merge = if meeting == 0 {
        Some(false)
    } else if areas.iter().all(|area| merges.contains(area)) {
        Some(true)
    } else {
        None
    };
    let value = value_at(state, at, budget)?;
    let code = host.number_format(at).unwrap_or("General").to_owned();
    Ok(CellFormatFacts {
        common,
        active,
        sample: value.as_ref().map_or(RawValue::Blank, crate::query::raw),
        sample_text: sample_text(host, value.as_ref(), &code),
        custom_formats: host.styles().number_formats.iter().map(|format| format.code.clone()).collect(),
        normal_font: {
            let font = records(host, 0).font.cloned().unwrap_or_default();
            (font.name.unwrap_or_else(|| "Calibri".into()), font.size.unwrap_or_else(|| "11".into()))
        },
        date1904: host.declared_date1904(),
        merge_discards: calc_host::merge_discards(host, &areas, false),
        merge_across_discards: calc_host::merge_discards(host, &areas, true),
        active_format: Some(Box::new(active_format)),
    })
}

pub(crate) fn sample(state: &State, at: Key, code: &str, budget: Budget) -> Result<FormatSample, Refusal> {
    let held = state.session(); let host = held.host();
    let at = crate::cell(at)?;
    crate::query::checked_sheet(host, calc_skin::grid::Sheet::of(at.sheet()))?;
    FormatPatch { number_format: Some(code.into()), ..Default::default() }.validate().map_err(invalid)?;
    let value = value_at(state, at, budget)?;
    Ok(FormatSample { text: sample_text(host, value.as_ref(), code) })
}
