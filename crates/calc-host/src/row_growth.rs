//! Rows that keep the height of their letters: a row that nobody gave a height grows when a cell in it gets a larger
//! font, more lines or parts with letters of their own, and shrinks back when they go (Excel 16.0.20729, dc-3zb90).
use crate::{CellEdit, HostState};
use calc_doc_model::value::{CellKey, MAX_COLUMNS, SheetId};
use calc_doc_model::{Axis, AxisFormatEdit, CellInput, ModelRoot, StyleRun, StyleRuns, StyleTable};
use calc_value::GridArea;
use std::collections::{BTreeSet, HashSet};

/// The most rows that one step fits to their letters. A format for more, such as whole columns, leaves the rows.
const MOST: usize = 2_000;

/// The height in points of one line of letters of this size, in whole pixels at 96 dpi.
fn line_height(size: f64) -> f64 {
    (size * 1.3 / 0.75 - 1e-9).ceil() * 0.75
}

/// The height of one line in the font of a style, where Excel was asked for that font.
fn measured_height(styles: &StyleTable, style: u32) -> Option<f64> {
    let format = styles.cell_formats.get(style as usize);
    let id = format.and_then(|format| format.font_id.or_else(|| styles.cell_style_formats.get(format.xf_id? as usize)?.font_id));
    let font = styles.fonts.get(id.unwrap_or(0) as usize)?;
    crate::font_measures::row_points(font.name.as_deref()?, font.size.as_deref()?.trim().parse().ok()?)
}

/// The size of the letters of a style, and whether it wraps its text.
fn letters(styles: &StyleTable, style: u32) -> Option<(f64, bool)> {
    let format = styles.cell_formats.get(style as usize);
    let id = format.and_then(|format| format.font_id.or_else(|| styles.cell_style_formats.get(format.xf_id? as usize)?.font_id));
    let size = styles.fonts.get(id.unwrap_or(0) as usize)?.size.as_deref()?.trim().parse::<f64>().ok().filter(|size| (1.0..=409.0).contains(size))?;
    Some((size, crate::facts::alignment(styles, style).is_some_and(|alignment| alignment.wrap_text)))
}

/// What makes a cell's letters take more room than their size says.
#[derive(Clone, Copy, Default, PartialEq)]
struct Special {
    /// From -90 to 90, or 255 for letters below each other.
    turn: Option<i16>,
    superscript: bool,
    subscript: bool,
    /// Underlined as accountants do, a little lower.
    accounting: bool,
}

fn special(styles: &StyleTable, style: u32) -> Special {
    let format = styles.cell_formats.get(style as usize);
    let id = format.and_then(|format| format.font_id.or_else(|| styles.cell_style_formats.get(format.xf_id? as usize)?.font_id));
    let font = styles.fonts.get(id.unwrap_or(0) as usize);
    let script = |name: &str| font.is_some_and(|font| font.vert_align.as_deref() == Some(name));
    let turn = crate::facts::alignment(styles, style).and_then(|own| own.text_rotation.as_deref()?.trim().parse::<i16>().ok());
    Special {
        turn: turn.and_then(|turn| match turn {
            1..=90 | 255 => Some(turn),
            91..=180 => Some(90 - turn),
            _ => None,
        }),
        superscript: script("superscript"),
        subscript: script("subscript"),
        accounting: font.and_then(|font| font.underline.as_deref()).is_some_and(|line| line.ends_with("Accounting")),
    }
}

/// The height of a row in points for turned text in letters of this size, whose upright line has `line` points.
fn turned_height(text: &str, number: bool, degrees: i16, size: f64, digit: Option<f64>, line: f64) -> f64 {
    let advance = |ch: char| {
        let pixels = u8::try_from(ch).ok().and_then(calc_session_types::metrics::normal_label_advance).unwrap_or(8);
        (f64::from(pixels) * size / 11.0).round()
    };
    let lines: Vec<&str> = text.split('\n').collect();
    calc_session_types::metrics::TurnedText {
        ink: lines.iter().map(|line| line.chars().map(advance).sum()).fold(0.0, f64::max),
        letters: lines.iter().map(|line| line.chars().count()).max().unwrap_or(0),
        lines: lines.len(),
        line: (line / 0.75).round(),
        digit: digit.unwrap_or((7.0 * size / 11.0).round()),
        normal_digit: 7.0,
    }.size(degrees, number).1 * 0.75
}

impl HostState {
    /// Whether the row grew with its letters in this session. A row of the file keeps the height that the file says.
    pub fn row_grew(&self, sheet: SheetId, row: u32) -> bool {
        let of = |root: &ModelRoot| root.definitions().axis_layouts().get(sheet, Axis::Rows, row);
        let now = of(self.model());
        now.best_fit() && now != of(self.loaded().model())
    }
}

/// The rows that `edits` can make higher or lower: those with letters of another size, or with several lines, in what
/// changes, and those that grew before.
pub(crate) fn touched(host: &HostState, edits: &[CellEdit]) -> BTreeSet<(SheetId, u32)> {
    let mut rows = BTreeSet::new();
    let mut sized = BTreeSet::new();
    let layouts = host.model().definitions().axis_layouts();
    let grown = |sheet, row| layouts.get(sheet, Axis::Rows, row).best_fit();
    let styles = edits.iter().rev().find_map(|edit| match edit { CellEdit::Styles(styles) => Some(styles), _ => None });
    let (held, table) = (host.styles(), styles.unwrap_or(host.styles()));
    let normal = crate::facts::default_font(table).map_or(11.0, |(_, size)| size);
    let other = |style: u32| letters(table, style).is_some_and(|(size, wraps)| size != normal || wraps) || special(table, style) != Special::default();
    // A change adds its runs at the end, so most of them stand where they stood.
    let kept = styles.map_or(0, |styles| held.runs.iter().zip(styles.runs.iter()).take_while(|(old, new)| old == new).count());
    let same: HashSet<StyleRun> = if styles.is_some() { held.runs.iter().skip(kept).collect() } else { HashSet::new() };
    for run in styles.iter().flat_map(|styles| styles.runs.iter().skip(kept)).filter(|run| !same.contains(run)) {
        if run.area.row_count() as usize > MOST {
            continue;
        }
        let (sheet, all) = (run.area.sheet(), other(run.format));
        rows.extend((run.area.first().row()..=run.area.last().row()).filter(|row| all || grown(sheet, *row)).map(|row| (sheet, row)));
    }
    // A named style that got letters of another size takes the rows of its cells along.
    let resized: HashSet<u32> = styles.map_or_else(HashSet::new, |styles| (0..held.cell_formats.len().min(styles.cell_formats.len()) as u32)
        .filter(|style| held.cell_formats[*style as usize].font_id != styles.cell_formats[*style as usize].font_id
            && letters(held, *style).map(|(size, _)| size) != letters(styles, *style).map(|(size, _)| size))
        .collect());
    if !resized.is_empty() {
        for sheet in host.sheets() {
            let id = sheet.id();
            let (Ok(first), Ok(last)) = (CellKey::new(id, 1, 1), CellKey::new(id, calc_value::MAX_ROWS, MAX_COLUMNS)) else { continue };
            let Ok(all) = GridArea::new(first, last) else { continue };
            let entered = host.model().cells(all).into_iter().flatten().map(|(at, _)| (at, host.cell_style(at)));
            let formatted = host.model().definitions().cell_formats_in(all).into_iter();
            rows.extend(entered.chain(formatted).filter(|(_, style)| resized.contains(style)).map(|(at, _)| (id, at.row())).take(MOST));
        }
        for run in held.runs.iter().filter(|run| resized.contains(&run.format) && run.area.row_count() as usize <= MOST) {
            rows.extend((run.area.first().row()..=run.area.last().row()).map(|row| (run.area.sheet(), row)));
        }
    }
    for edit in edits {
        match edit {
            CellEdit::SetFormat { at, format } => {
                if format.is_some_and(other) || grown(at.sheet(), at.row()) {
                    rows.insert((at.sheet(), at.row()));
                }
            }
            CellEdit::Set { at, .. } => {
                if grown(at.sheet(), at.row()) || other(host.cell_style(*at)) {
                    rows.insert((at.sheet(), at.row()));
                }
            }
            CellEdit::Clear { area } => {
                let sheet = area.sheet();
                rows.extend((area.first().row()..=area.last().row()).take(MOST).filter(|row| grown(sheet, *row)).map(|row| (sheet, row)));
            }
            CellEdit::AxisFormat(band) if band.axis() == Axis::Rows => {
                sized.insert((band.sheet(), band.index()));
            }
            // Other steps bring the rows along themselves.
            CellEdit::Axis(_) | CellEdit::Sheet(_) => return BTreeSet::new(),
            _ => {}
        }
        if rows.len() > MOST {
            return BTreeSet::new();
        }
    }
    rows.retain(|row| !sized.contains(row));
    rows
}

/// How many lines `text` takes in a cell this many points wide, whose letters have this size.
fn lines(text: &str, width: f64, size: f64) -> u32 {
    let advance = |ch: char| {
        let pixels = u8::try_from(ch).ok().and_then(calc_session_types::metrics::normal_label_advance).unwrap_or(8);
        f64::from(pixels) * 0.75 * size / 11.0
    };
    let room = (width - 3.75).max(1.0);
    text.split('\n').map(|paragraph| {
        let (mut count, mut at) = (1u32, 0.0f64);
        for word in paragraph.split_inclusive(' ') {
            let ink: f64 = word.trim_end().chars().map(advance).sum();
            if at > 0.0 && at + ink > room {
                (count, at) = (count + 1, 0.0);
            }
            // A word wider than the cell is broken.
            let broken = ((ink / room).ceil() as u32).saturating_sub(1);
            count += broken;
            at += ink - f64::from(broken) * room + word.chars().rev().take_while(|ch| *ch == ' ').map(advance).sum::<f64>();
        }
        count
    }).sum()
}

/// The rows that take another height once `after` is the workbook.
pub(crate) fn follow_letters(host: &HostState, after: &ModelRoot, rows: &BTreeSet<(SheetId, u32)>) -> Vec<CellEdit> {
    let definitions = after.definitions();
    let styles = definitions.styles();
    let normal = crate::facts::default_font(styles).map_or(11.0, |(_, size)| size);
    let mut grown = Vec::new();
    for &(sheet, row) in rows {
        let held = definitions.axis_layouts().get(sheet, Axis::Rows, row);
        // A height that a person or a macro gave stays.
        if held.hidden() || held.size().is_some() && !held.best_fit() {
            continue;
        }
        let (Ok(first), Ok(last)) = (CellKey::new(sheet, row, 1), CellKey::new(sheet, row, MAX_COLUMNS)) else { continue };
        let Ok(area) = GridArea::new(first, last) else { continue };
        let base = host.default_row_points(sheet);
        let of = |size: f64, lines: u32| if size == normal { base } else { line_height(size) } * f64::from(lines);
        let size_of = |style: u32| letters(styles, style).map(|(size, _)| size);
        let one_line = |style: u32| {
            let line = match (size_of(style), measured_height(styles, style)) {
                (Some(size), Some(height)) if size != normal => height,
                (size, _) => size.map_or(0.0, |size| of(size, 1)),
            };
            let own = special(styles, style);
            let pixels = line / 0.75;
            0.75 * match own {
                Special { superscript: true, .. } => (pixels * 1.12).round(),
                Special { subscript: true, .. } => pixels + (pixels / 7.0).round().max(4.0),
                _ => pixels,
            } + if own.accounting { 2.25 } else { 0.0 }
        };
        let style_of = |at: CellKey| host.cell_style_after(styles, Some(definitions.cell_format(at)), at);
        // The formats that the session gave, also to empty cells.
        let mut height = base;
        let given = StyleRuns::regions(area, styles.runs.iter().filter(|run| run.area.sheet() == sheet));
        for run in given.iter().filter(|run| run.format != 0) {
            height = height.max(one_line(run.format));
        }
        let merged = host.merged_areas(sheet);
        for (at, style) in definitions.cell_formats_in(area) {
            if !merged.iter().any(|area| area.contains(at)) {
                height = height.max(one_line(style));
            }
        }
        for (at, input) in after.cells(area).into_iter().flatten() {
            if merged.iter().any(|area| area.contains(at)) {
                continue;
            }
            let style = style_of(at);
            let Some(mut size) = size_of(style) else { continue };
            if let Some(degrees) = special(styles, style).turn {
                let (text, number) = match input {
                    CellInput::Text(text) => (text.text().to_string_lossy(), false),
                    CellInput::Number(number) => (number.get().to_string(), true),
                    _ => continue,
                };
                let line = match (measured_height(styles, style), size_of(style)) {
                    (Some(height), _) => height,
                    (None, size) => size.map_or(base, |size| of(size, 1)),
                };
                height = height.max(turned_height(&text, number, degrees, size, None, line));
                continue;
            }
            let mut count = 1;
            if let CellInput::Text(text) = input {
                if let Some(rich) = calc_doc::rich_text(definitions, at).filter(|_| !definitions.text_sources().is_empty()) {
                    size = rich.runs.iter().map(|run| run.font.as_ref().and_then(|font| font.size.as_deref()?.trim().parse().ok()).unwrap_or(size)).fold(0.0, f64::max).max(1.0);
                }
                if letters(styles, style).is_some_and(|(_, wraps)| wraps) {
                    count = lines(&text.text().to_string_lossy(), host.column_points(sheet, at.column()), size);
                }
            }
            height = height.max(if count == 1 && size_of(style) == Some(size) { one_line(style) } else { of(size, count) });
        }
        let height = height.min(409.5);
        let now = if height > base {
            held.with_size(Some(height), false).map(|format| format.with_best_fit(true))
        } else {
            held.with_size(None, false)
        };
        if let Some(now) = now.filter(|now| *now != held)
            && let Some(edit) = AxisFormatEdit::new(sheet, Axis::Rows, row, now)
        {
            let edit = CellEdit::AxisFormat(edit);
            grown.push(edit);
        }
    }
    let mut by_sheet: std::collections::BTreeMap<SheetId, Vec<CellEdit>> = Default::default();
    for edit in grown {
        if let CellEdit::AxisFormat(band) = &edit {
            by_sheet.entry(band.sheet()).or_default().push(edit);
        }
    }
    by_sheet.into_iter().flat_map(|(sheet, mut edits)| {
        edits.extend(crate::shapes::kept_sizes(host, sheet, &edits));
        edits
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::{line_height, lines};

    #[test]
    fn dc_3zb90__a_line_is_as_high_as_in_excel() {
        for (size, height) in [(11., 15.), (12., 15.75), (14., 18.75), (18., 24.), (20., 26.25), (24., 31.5), (30., 39.)] {
            assert_eq!(line_height(size), height, "{size}");
        }
        assert_eq!(lines("one\ntwo", 48., 11.), 2);
        assert_eq!(lines("one two three four five six seven", 48., 11.), 4);
    }
}
