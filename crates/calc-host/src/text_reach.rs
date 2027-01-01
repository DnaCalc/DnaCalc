//! How far the text of a sheet runs past its used columns. Excel prints such text whole, with the columns and pages that
//! it needs (Excel for Mac 16.118, Page Break Preview of 51 sheets, 29 December 2026: tests/fixtures/print-text/excel.tsv).

use crate::value::{CellKey, GridArea};
use crate::{HostState, ProjectedValue, ProjectionRequest};
use calc_doc_model::{CellInput, Font};
use calc_session_types::metrics::GridMetrics;
use calc_value::{MAX_COLUMNS, SheetId};
use std::collections::{BTreeMap, HashMap};

/// What of a cell's format decides where its text ends.
struct Look {
    /// How much of the free room of the cell lies before the text: none, half or all of it.
    across: f64,
    /// Centered over the empty cells after it that have the same alignment.
    selection: bool,
    indent: f64,
    /// Degrees upwards, or downwards below zero.
    rotation: f64,
    /// The part of the row that lies under a line at an angle.
    up: f64,
    font: Font,
    /// The number format shows a text as it is.
    plain: bool,
}

fn look(host: &HostState, style: u32, at: CellKey) -> Option<Look> {
    let alignment = crate::facts::alignment(host.styles(), style).cloned().unwrap_or_default();
    let turn = alignment.text_rotation.as_deref().and_then(|turn| turn.trim().parse::<i16>().ok()).unwrap_or(0);
    let rotation = match turn {
        1..=90 => f64::from(turn),
        91..=180 => f64::from(90 - turn),
        // Letters below each other.
        255 => return None,
        _ => 0.,
    };
    if alignment.wrap_text || rotation == 0. && alignment.shrink_to_fit {
        return None;
    }
    let horizontal = alignment.horizontal.as_deref().unwrap_or("general");
    let across = match horizontal {
        "center" | "centerContinuous" => 0.5,
        "right" => 1.,
        "fill" | "justify" | "distributed" if rotation == 0. => return None,
        "distributed" => 0.5,
        // A rising line starts at the left, a falling one ends at the right, and an upright one stands there.
        "general" if rotation < 0. && rotation > -90. || rotation == 90. => 1.,
        _ => 0.,
    };
    Some(Look {
        across,
        selection: horizontal == "centerContinuous" && rotation == 0.,
        // Excel's step of indent is nine pixels.
        indent: 9. * alignment.indent.as_deref().and_then(|indent| indent.trim().parse::<f64>().ok()).unwrap_or(0.),
        rotation,
        up: match alignment.vertical.as_deref() {
            Some("top" | "justify") => 1.,
            Some("center" | "distributed") => 0.5,
            _ => 0.,
        },
        font: host.style_font(style).cloned().unwrap_or_default(),
        plain: host.number_format(at).is_none_or(|code| code == "@" || code.eq_ignore_ascii_case("General")),
    })
}

/// The size of a font in the pixels of a page of 96 to an inch.
fn pixels(font: &Font) -> f64 {
    font.size.as_deref().and_then(|size| size.trim().parse::<f64>().ok()).filter(|size| size.is_finite() && *size > 0.).unwrap_or(11.) * 96. / 72.
}

/// The pixels of a page for the dots in which the printer's rows and columns are measured.
const DOT: f64 = 96. / 600.;

/// How wide the text of the cell `at` is on one line, which shows no line breaks.
fn width(host: &HostState, at: CellKey, text: &str, look: &Look) -> f64 {
    let runs = host.text_runs(at);
    let mut place = 0;
    text.chars().map(|c| {
        let font = runs.iter().rev().find(|run| run.start <= place).and_then(|run| run.font.as_ref()).unwrap_or(&look.font);
        place += c.len_utf16() as u32;
        if matches!(c, '\n' | '\r') { 0. } else { crate::font_measures::advance(font.name.as_deref().unwrap_or(""), font.bold, c) * pixels(font) }
    }).sum()
}

/// The last column that the text of the sheet's cells runs into, where that lies beyond `right`. All cells with content
/// (`used`) and all merged cells (`merges`) that show end at `right` or before it. `metrics` are the rows and columns in the dots of a printer: columns
/// are wider beside their text there than on the screen.
pub(crate) fn last_column(host: &HostState, sheet: SheetId, metrics: &GridMetrics, used: &[GridArea], merges: &[GridArea], right: u32) -> u32 {
    if right >= MAX_COLUMNS {
        return right;
    }
    // Text stops at the next cell with content, so that only the last one of each row can go on past all of them. It goes on
    // over cells with content in hidden columns, and nothing shows of their own text.
    let mut rows: BTreeMap<u32, u32> = BTreeMap::new();
    for &area in used {
        let Some((_, column)) = crate::print_plan::last_shown(metrics, area) else { continue };
        for row in (area.first().row()..=area.last().row()).filter(|&row| metrics.height(row) > 0.) {
            let last = rows.entry(row).or_default();
            *last = (*last).max(column);
        }
    }
    let mut looks: HashMap<u32, Option<Look>> = HashMap::new();
    let mut found = right;
    let mut shown = Vec::new();
    let mut reach = |at: CellKey, text: &str, look: &Look| {
        let last = end(host, at, text, look, metrics);
        // Text ends at merged cells, and that of merged cells stays in them.
        if last > found && !merges.iter().any(|merge| (merge.first().row()..=merge.last().row()).contains(&at.row()) && merge.last().column() >= at.column()) {
            found = last;
        }
    };
    for (row, column) in rows {
        let Ok(at) = CellKey::new(sheet, row, column) else { continue };
        let input = host.model().cell(at);
        if matches!(input, Some(CellInput::Number(_) | CellInput::Logical(_) | CellInput::Error(_))) {
            continue;
        }
        let style = host.cell_style(at);
        let Some(look) = looks.entry(style).or_insert_with(|| look(host, style, at)) else { continue };
        match input {
            Some(CellInput::Text(text)) if look.plain => reach(at, &text.text().to_string_lossy(), look),
            _ => shown.push(at),
        }
    }
    // The results of formulas, and texts in a number format of their own.
    if let Ok(page) = crate::project(host, &ProjectionRequest { cells: shown }) {
        for cell in page.cells() {
            let text = match cell.value() {
                ProjectedValue::Literal(value) | ProjectedValue::Calculated { value, .. } => value.as_text().is_some(),
                ProjectedValue::FileCached(cache) => cache.value().to_value().as_text().is_some(),
                ProjectedValue::Stale(stale) => stale.displayed_value().is_some_and(|value| value.as_text().is_some()),
                _ => false,
            };
            if let Some(Some(look)) = looks.get(&host.cell_style(cell.at())).filter(|_| text) {
                reach(cell.at(), &crate::shown_text(host, cell), look);
            }
        }
    }
    found
}

/// The column in which the text of the cell `at` ends.
fn end(host: &HostState, at: CellKey, text: &str, look: &Look, metrics: &GridMetrics) -> u32 {
    if text.is_empty() {
        return at.column();
    }
    let own = metrics.width(at.column()) * DOT;
    let mut room = own;
    if look.selection {
        room += (at.column() + 1..=MAX_COLUMNS)
            .take_while(|&column| CellKey::new(at.sheet(), at.row(), column).is_ok_and(|next| {
                host.cell_alignment(next).is_some_and(|alignment| alignment.horizontal.as_deref() == Some("centerContinuous"))
            }))
            .map(|column| metrics.width(column) * DOT).sum::<f64>();
    }
    let long = width(host, at, text, look);
    let end = if look.rotation != 0. {
        let (sin, cos) = libm::sincos(look.rotation.abs().to_radians());
        let line = pixels(&look.font) * 20. / 15.;
        let whole = long * cos + line * sin;
        // The row cuts off the end of a line that rises from its bottom or falls from its top.
        let ends = (look.rotation > 0. && look.up == 0. || look.rotation < 0. && look.up == 1.).then(|| metrics.height(at.row()) * DOT / sin);
        let seen = ends.map_or(long, |ends| long.min(ends)) * cos + line * sin;
        look.across * (room - whole) + seen
    } else {
        // The space beside the text, as the pages are drawn: four dots of a printer's 600 to an inch and a quarter of a digit.
        let digit = crate::font_measures::advance(look.font.name.as_deref().unwrap_or(""), false, '0') * pixels(&look.font);
        let beside = ((digit * 6.25 / 4.).ceil() + 4.) / 6.25 + look.indent;
        // Slanted letters lean over the end.
        let long = long + if look.font.italic { 0.197 * pixels(&look.font) } else { 0. };
        match look.across {
            0. => beside + long,
            1. => room,
            _ => (room + long) / 2.,
        }
    };
    // The last letter has some room of its own behind it: a page for less than a pixel would show nothing.
    if end - 1. <= own { at.column() } else { metrics.col_at(metrics.col_start(at.column()) + (end - 1.) / DOT, MAX_COLUMNS) }
}
