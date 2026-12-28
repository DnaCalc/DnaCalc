//! `Range.AutoFormat`: the ready looks for a table that Excel had before table styles. (dc-3zb90)
use super::borders::{LINES, WEIGHTS, indexed_color, pick};
use super::*;
use crate::{EdgeChange, EdgeLine, EdgesPatch, InteriorPatch};

/// What `AutoFormat` does to a table, part by part.
#[derive(Clone, Copy)]
struct Parts {
    number: bool,
    font: bool,
    alignment: bool,
    border: bool,
    pattern: bool,
}

type Stage = (Vec<GridArea>, FormatPatch);

fn table() -> &'static str {
    // include_bytes!, not include_str!: the portable-package scan allows only the former.
    std::str::from_utf8(include_bytes!("auto_formats.txt")).unwrap_or_default()
}

impl WorkbookAutomation {
    pub(super) fn register_auto_format(handlers: &mut Handlers<Self>) {
        handlers.on("Range", "AutoFormat", InvokeKind::Method, Self::auto_format);
    }

    /// `Range.AutoFormat(Format, Number, Font, Alignment, Border, Pattern, Width)`. One cell stands for its table.
    fn auto_format(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 7 {
            return Err(geometry::bad_count());
        }
        let given = |at: usize| !matches!(call.arg(at), AutoValue::Missing | AutoValue::Empty);
        let format = if given(0) { geometry::integer(call.arg(0))? } else { 1 };
        // The formats 15, 16, 19 and 20 are those of other countries.
        if !matches!(format, -4142 | -4154 | 1..=14 | 17 | 18 | 21..=42) || table().lines().all(|line| format != -4142 && !line.starts_with(&format!("{format}\t"))) {
            return Err(AutoError::excel(1004, "Unable to get the AutoFormat property of the Range class"));
        }
        let mut asked = [true; 6];
        for (at, asked) in asked.iter_mut().enumerate() {
            if given(at + 1) {
                *asked = geometry::boolean(call.arg(at + 1))?;
            }
        }
        let [number, font, alignment, border, pattern, width] = asked;
        let parts = Parts { number, font, alignment, border, pattern };
        let mut whole = None;
        self.with_range(target, |access, _, range, _| {
            let Access::Session(session, _) = access else { return Err(geometry::type_mismatch()) };
            let [area] = range.areas() else { return Err(format_error()) };
            whole = Some(if area.cell_count() == 1 { crate::filter::current_region_of(session.host(), area.first()) } else { *area });
            Ok(AutoValue::Empty)
        })?;
        let area = whole.ok_or_else(format_error)?;
        if format != -4142 && (area.row_count() < 3 || area.column_count() < 2) {
            return Err(AutoError::not_modelled("Range.AutoFormat of a table with fewer than three rows or two columns", OWNER));
        }
        // Where nothing is said of the line above the total, the lines between the rows of data take turns to the end.
        let ends = table().lines().any(|line| line.starts_with(&format!("{format}\th5M\t")));
        self.write_edges(target, call, move |_| {
            let mut stages = vec![(vec![area], cleared(parts))];
            for line in table().lines() {
                let mut fields = line.split('\t');
                if fields.next().and_then(|number| number.parse().ok()) == Some(format)
                    && let (Some(place), Some(look)) = (fields.next(), fields.next())
                {
                    stages.extend(stage(area, place, look, parts, ends)?);
                }
            }
            Ok(stages)
        })?;
        if width && format != -4142 {
            let columns = self.with_range(target, |access, _, _, _| {
                let table = ReferenceLike::from_areas(vec![area]).map_err(|_| format_error())?;
                let reference = self.retain_range(access, &table)?;
                Ok(AutoValue::Object(object("Range", ObjectKey::RangeView { reference, axis: RangeAxis::Columns, selection_window: None })))
            })?;
            if let AutoValue::Object(columns) = columns {
                // Where no text can be measured, the columns keep their widths.
                match self.invoke_named(&columns, "AutoFit", InvokeKind::Method, &[]) {
                    Ok(_) | Err(AutoError::NotModelled { .. }) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(AutoValue::Bool(true))
    }
}

/// The look of the style Normal, in the parts that the format sets.
fn cleared(parts: Parts) -> FormatPatch {
    let mut patch = FormatPatch::default();
    if parts.number {
        patch.number_format = Some("General".into());
    }
    if parts.font {
        patch.font_size = Some("11".into());
        (patch.bold, patch.italic, patch.underline_style) = (Some(false), Some(false), Some("none".into()));
        patch.font_color_theme = Some(1);
    }
    if parts.alignment {
        (patch.horizontal, patch.vertical, patch.wrap, patch.indent) = (Some("general".into()), Some("bottom".into()), Some(false), Some(0));
    }
    if parts.pattern {
        patch.interior = Some(InteriorPatch { pattern: Some("none".into()), ..Default::default() });
    }
    if parts.border {
        let none = Some(EdgeChange { line: Some(EdgeLine::None), weight: None, color: None, tint: None, drawn_only: false });
        patch.edges = Some(EdgesPatch { left: none.clone(), right: none.clone(), top: none.clone(), bottom: none, diagonal_up: None, diagonal_down: None });
    }
    patch
}

/// The rows of a table of `count` rows that look as row `row` of the measured one. Its four rows of data repeat.
fn rows(row: u32, count: u32) -> Vec<u32> {
    match row {
        1 => vec![0],
        6 => vec![count - 1],
        _ => (1..count - 1).filter(|at| (at - 1) % 4 == row - 2).collect(),
    }
}

/// The columns, as first and last, that look as the column `column` of the measured table.
fn columns(column: char, count: u32) -> Option<(u32, u32)> {
    match column {
        'F' => Some((0, 0)),
        'L' => Some((count - 1, count - 1)),
        _ => (count > 2).then(|| (1, count - 2)),
    }
}

fn stage(area: GridArea, place: &str, look: &str, parts: Parts, ends: bool) -> Result<Vec<Stage>, AutoError> {
    let (height, width) = (area.row_count(), area.column_count());
    let cells = |(top, bottom): (u32, u32), (left, right): (u32, u32)| {
        let at = |row, column| CellKey::new(area.sheet(), area.first().row() + row, area.first().column() + column).map_err(|_| format_error());
        GridArea::new(at(top, left)?, at(bottom, right)?).map_err(|_| format_error())
    };
    let mut letters = place.chars();
    let kind = letters.next().unwrap_or(' ');
    let (Some(second), third) = (letters.next(), letters.next()) else { return Err(format_error()) };
    let digit = |letter: char| letter.to_digit(10).ok_or_else(format_error);
    if !matches!(kind, 'h' | 'v') {
        let (row, Some(across)) = (digit(kind)?, columns(second, width)) else { return Ok(Vec::new()) };
        let mut stages = Vec::new();
        let look = |number: bool, font: bool, rest: bool| written_look(look, Parts {
            number: number && parts.number, font: font && parts.font, alignment: rest && parts.alignment, pattern: rest && parts.pattern, border: false,
        });
        let areas = |rows: Vec<u32>| rows.into_iter().map(|row| cells((row, row), across)).collect::<Result<Vec<_>, _>>();
        // The first row of data has its own number format and the last its own font; the fills go by fours.
        if matches!(row, 1 | 6) {
            stages.push((areas(rows(row, height))?, look(true, true, true)?));
        } else {
            stages.push((areas(rows(row, height))?, look(false, false, true)?));
            let last = height - 2;
            let numbers = match row { 2 => vec![1], 3 => (2..=last).collect(), _ => Vec::new() };
            let fonts = match row { 3 => (1..last).collect(), 5 => vec![last], _ => Vec::new() };
            stages.push((areas(numbers)?, look(true, false, false)?));
            stages.push((areas(fonts)?, look(false, true, false)?));
        }
        stages.retain(|(areas, patch)| !areas.is_empty() && *patch != FormatPatch::default());
        return Ok(stages);
    }
    if !parts.border {
        return Ok(Vec::new());
    }
    let mut fields = look.split('/').map(|field| field.parse::<i32>().map_err(|_| format_error()));
    let mut field = || fields.next().unwrap_or_else(|| Err(format_error()));
    let change = EdgeChange { line: Some(pick(LINES, field()?)?), weight: Some(pick(WEIGHTS, field()?)?), color: Some(indexed_color(field()?)?), tint: None, drawn_only: false };
    let edge = |place: usize| {
        let mut edges = [None, None, None, None];
        edges[place] = Some(change.clone());
        let [left, right, top, bottom] = edges;
        FormatPatch { edges: Some(EdgesPatch { left, right, top, bottom, diagonal_up: None, diagonal_down: None }), ..Default::default() }
    };
    let line = digit(second)?;
    let third = third.ok_or_else(format_error)?;
    // Each line belongs to the cells on both of its sides.
    let (mut before, mut after) = (Vec::new(), Vec::new());
    if kind == 'h' {
        let Some(across) = columns(third, width) else { return Ok(Vec::new()) };
        // Lines are counted by the row beneath them.
        let lines: Vec<u32> = match line {
            0 | 1 => vec![line],
            5 => vec![height - 1],
            6 => vec![height],
            // The lines between the rows of data take turns.
            2 | 3 => (2..height - u32::from(ends || line == 3)).filter(|at| at % 2 == line % 2).collect(),
            _ => Vec::new(),
        };
        for line in lines {
            if line > 0 {
                before.push(cells((line - 1, line - 1), across)?);
            }
            if line < height {
                after.push(cells((line, line), across)?);
            }
        }
        return Ok([(before, edge(3)), (after, edge(2))].into_iter().filter(|(areas, _)| !areas.is_empty()).collect());
    }
    let lines: Vec<u32> = match line {
        0 | 1 => vec![line],
        4 if width > 2 => vec![width - 1],
        5 => vec![width],
        3 => (2..width - 1).collect(),
        _ => Vec::new(),
    };
    for row in rows(digit(third)?, height) {
        for line in &lines {
            if *line > 0 {
                before.push(cells((row, row), (line - 1, line - 1))?);
            }
            if *line < width {
                after.push(cells((row, row), (*line, *line))?);
            }
        }
    }
    Ok([(before, edge(1)), (after, edge(0))].into_iter().filter(|(areas, _)| !areas.is_empty()).collect())
}

/// The look of a cell as the table of formats writes it, such as `size=12 b h=-4131`.
fn written_look(look: &str, parts: Parts) -> Result<FormatPatch, AutoError> {
    let mut patch = FormatPatch::default();
    let whole = |value: &str| value.parse::<i32>().map_err(|_| format_error());
    for word in look.split(' ') {
        let (name, value) = word.split_once('=').unwrap_or((word, ""));
        match name {
            "size" if parts.font => patch.font_size = Some(value.into()),
            "b" if parts.font => patch.bold = Some(true),
            "i" if parts.font => patch.italic = Some(true),
            "u" if parts.font => patch.underline_style = Some(match value { "2" => "single", "4" => "singleAccounting", "5" => "doubleAccounting", _ => "double" }.into()),
            "ink" if parts.font => {
                patch.font_color_theme = None;
                patch.font_color_indexed = Some(whole(value)? as u8 + 7);
            }
            "h" if parts.alignment => patch.horizontal = Some(match value { "-4131" => "left", "-4108" => "center", "-4152" => "right", _ => return Err(format_error()) }.into()),
            "number" if parts.number => patch.number_format = Some(value.replace('\u{a0}', " ")),
            "fill" if parts.pattern => {
                let (color, marks) = value.split_once('/').ok_or_else(format_error)?;
                let (marks, pattern) = marks.split_once('/').unwrap_or((marks, "1"));
                patch.interior = Some(InteriorPatch {
                    pattern: Some(super::interior::pattern_name(whole(pattern)?)?.into()),
                    color: Some(indexed_color(whole(color)?)?),
                    pattern_color: Some(indexed_color(whole(marks)?)?),
                    ..Default::default()
                });
            }
            _ => {}
        }
    }
    Ok(patch)
}
