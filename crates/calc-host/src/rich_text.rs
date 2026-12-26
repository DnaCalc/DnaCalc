//! The looks of parts of a cell's text: what a macro reads and sets with `Range.Characters`, and what
//! happens to them when the whole cell gets a font or is copied.

use crate::{CellEdit, FormatPatch, HostState};
use calc_doc_model::{CellInput, Font, RichText, TextRun};
use calc_value::{CellKey, GridArea};
use std::collections::BTreeMap;
use std::sync::Arc;

impl HostState {
    /// The stretches of the text in `at` that have a font of their own, each up to where the next one
    /// starts. A stretch without a font has the cell's. Empty for a text with one look.
    pub fn text_runs(&self, at: CellKey) -> Vec<TextRun> {
        rich(self, at).map_or_else(Vec::new, |rich| rich.runs)
    }

    /// The font of cells in `style`.
    pub fn style_font(&self, style: u32) -> Option<&Font> {
        let styles = self.styles();
        let format = styles.cell_formats.get(style as usize);
        let id = format.and_then(|format| {
            format.font_id.or_else(|| styles.cell_style_formats.get(format.xf_id? as usize)?.font_id)
        });
        styles.fonts.get(id.unwrap_or(0) as usize)
    }
}

fn rich(host: &HostState, at: CellKey) -> Option<RichText> {
    let definitions = host.model().definitions();
    if definitions.text_sources().is_empty() {
        return None;
    }
    calc_doc::rich_text(definitions, at)
}

/// The text of a cell that holds a text, not a formula with one.
pub(crate) fn text(host: &HostState, at: CellKey) -> Option<Vec<u16>> {
    match host.model().cell(at)? {
        CellInput::Text(text) => Some(text.text().utf16_code_units().to_vec()),
        _ => None,
    }
}

/// The fonts of the characters `from..to` of the text in `at`, each once in a row.
pub(crate) fn fonts(host: &HostState, at: CellKey, from: u32, to: u32) -> Vec<Font> {
    let cell = host.style_font(host.cell_style(at)).cloned().unwrap_or_default();
    let runs = host.text_runs(at);
    // No characters have the look of the one before them, and those past the end that of the first (Excel 16.0.20729).
    let length = text(host, at).map_or(0, |text| text.len() as u32);
    let (from, to) = if from >= length { (0, 1) } else if from >= to { (from.saturating_sub(1), from.max(1)) } else { (from, to) };
    let mut found: Vec<Font> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let end = runs.get(index + 1).map_or(u32::MAX, |next| next.start);
        if run.start < to.max(from + 1) && end > from {
            let font = run.font.clone().unwrap_or_else(|| cell.clone());
            if found.last() != Some(&font) {
                found.push(font);
            }
        }
    }
    if found.is_empty() { vec![cell] } else { found }
}

/// The record of a text. Only its first stretch may follow the cell: Excel's own files state the font of the others.
fn record(text: &[u16], mut runs: Vec<TextRun>, cell: Option<&Font>) -> Arc<[u8]> {
    runs.dedup_by(|next, before| next.font == before.font);
    for run in runs.iter_mut().skip(1).filter(|run| run.font.is_none()) {
        run.font = cell.cloned();
    }
    calc_doc::rich_record(text, &runs).into()
}

fn phonetic() -> String {
    "The text has phonetic guides, which would be lost (dc-3zb90)".into()
}

/// Gives the characters `from..to` of the text in `at` the font that `patch` makes of theirs.
pub(crate) fn format_part(host: &HostState, at: CellKey, from: u32, to: u32, patch: &FormatPatch) -> Result<Vec<CellEdit>, String> {
    let text = text(host, at).ok_or("Only a cell with a text has characters of different looks")?;
    let to = to.min(text.len() as u32);
    if from >= to {
        return Ok(Vec::new());
    }
    let RichText { mut runs, phonetic: guides } = rich(host, at).unwrap_or_default();
    if guides {
        return Err(phonetic());
    }
    if runs.is_empty() {
        runs.push(TextRun { start: 0, font: None });
    }
    split(&mut runs, from);
    if to < text.len() as u32 {
        split(&mut runs, to);
    }
    let cell = host.style_font(host.cell_style(at)).cloned().unwrap_or_default();
    for run in runs.iter_mut().filter(|run| (from..to).contains(&run.start)) {
        run.font = Some(crate::format::apply_font_patch(run.font.as_ref().unwrap_or(&cell), patch)?);
    }
    let mut edits = Vec::new();
    if from == 0 {
        // The font of the first character is the cell's own (Excel 16.0.20729): a text entered later has it, and so has a
        // cell that gets this one's format.
        let mut table = (**host.styles()).clone();
        crate::format::restyle(host, &[GridArea::cell(at)], &mut table, &mut edits, |table, id| crate::format::patched_style(table, id, patch))?;
        if table != **host.styles() {
            edits.insert(0, CellEdit::Styles(Arc::new(table)));
        }
        for run in runs.iter_mut().skip(1).filter(|run| run.font.is_none()) {
            run.font = Some(cell.clone());
        }
        let first = crate::format::apply_font_patch(&cell, patch)?;
        if runs[0].font.as_ref() == Some(&first) {
            runs[0].font = None;
        }
    }
    edits.push(CellEdit::TextSources(BTreeMap::from([(at, record(&text, runs, Some(&cell)))])));
    Ok(edits)
}

/// Makes a stretch start at `at`.
fn split(runs: &mut Vec<TextRun>, at: u32) {
    let next = runs.partition_point(|run| run.start < at);
    if runs.get(next).is_none_or(|run| run.start != at) {
        let font = next.checked_sub(1).and_then(|before| runs[before].font.clone());
        runs.insert(next, TextRun { start: at, font });
    }
}

/// The edits that put `new` in place of the characters `from..to` of the text in `at`. They get the look
/// of the first one that they replace, or that of the one before where they replace none; the others keep theirs.
pub(crate) fn replace_part(host: &HostState, at: CellKey, from: u32, to: u32, new: &[u16]) -> Result<Vec<CellEdit>, String> {
    let RichText { mut runs, phonetic: guides } = rich(host, at).unwrap_or_default();
    if guides {
        return Err(phonetic());
    }
    let mut text = text(host, at).ok_or("The cell has no text")?;
    split(&mut runs, from);
    if to < text.len() as u32 {
        split(&mut runs, to);
    }
    text.splice(from as usize..to as usize, new.iter().copied());
    let look = runs.iter().rfind(|run| run.start < from || run.start == from && (to > from || from == 0)).and_then(|run| run.font.clone());
    runs.retain(|run| run.start < from || run.start >= to);
    for run in &mut runs {
        if run.start >= to {
            run.start = run.start - to + from + new.len() as u32;
        }
    }
    if !new.is_empty() {
        let place = runs.partition_point(|run| run.start < from);
        runs.insert(place, TextRun { start: from, font: look });
    }
    let whole = calc_doc_model::CellText::new(calc_value::ExcelText::from_utf16_code_units(text.clone()))
        .ok_or("The text is too long")?;
    Ok(vec![
        CellEdit::Set { at, input: CellInput::Text(whole) },
        CellEdit::TextSources(BTreeMap::from([(at, record(&text, runs, host.style_font(host.cell_style(at))))])),
    ])
}

/// A font for whole cells reaches the parts of their texts too.
pub(crate) fn format_whole(host: &HostState, areas: &[GridArea], patch: &FormatPatch) -> Result<Option<CellEdit>, String> {
    if host.model().definitions().text_sources().is_empty() {
        return Ok(None);
    }
    let mut changed = BTreeMap::new();
    for &at in host.model().definitions().text_sources().keys().filter(|at| areas.iter().any(|area| area.contains(**at))) {
        let (Some(rich), Some(text)) = (rich(host, at), text(host, at)) else { continue };
        let mut runs = rich.runs.clone();
        if patch.style.is_some() && !runs.is_empty() {
            // A cell style gives the whole text its font.
            runs = vec![TextRun { start: 0, font: None }];
        }
        for font in runs.iter_mut().filter_map(|run| run.font.as_mut()) {
            *font = crate::format::apply_font_patch(font, patch)?;
        }
        if runs == rich.runs {
            continue;
        }
        if rich.phonetic {
            return Err(phonetic());
        }
        changed.insert(at, record(&text, runs, host.style_font(host.cell_style(at))));
    }
    Ok((!changed.is_empty()).then_some(CellEdit::TextSources(changed)))
}

/// Clear Formats leaves a text with one look.
pub(crate) fn plain(host: &HostState, areas: &[GridArea]) -> Vec<CellEdit> {
    host.model().definitions().text_sources().keys()
        .filter(|at| areas.iter().any(|area| area.contains(**at)) && rich(host, **at).is_some_and(|rich| !rich.runs.is_empty() && !rich.phonetic))
        .filter_map(|at| Some(CellEdit::Set { at: *at, input: host.model().cell(*at)?.clone() }))
        .collect()
}

/// The record that takes the text of `source` in `model` to a cell of another place, or to one of another
/// workbook, whose shared strings are others.
pub(crate) fn copied(model: &calc_doc_model::ModelRoot, source: CellKey, foreign: bool) -> Option<Arc<[u8]>> {
    let definitions = model.definitions();
    let own = definitions.text_sources().get(&source)?;
    if !foreign {
        return Some(own.clone());
    }
    let rich = calc_doc::rich_text(definitions, source)?;
    let CellInput::Text(text) = model.cell(source)? else { return None };
    (!rich.runs.is_empty()).then(|| record(text.text().utf16_code_units(), rich.runs, None))
}
