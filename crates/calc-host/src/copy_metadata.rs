//! Clipboard metadata follows the same authored batch and formula transforms as cell content.
use crate::copy::CopyShape;
use crate::{CellEdit, CopyRefusal, HostState, PasteMode};
use calc_doc_model::{
    ConditionalRuleSource, FormulaText, ModelRoot, ReviewNote, ReviewSource, Validation,
};
use calc_value::{CellKey, ExcelText, GridArea, ReferenceLike, SheetId};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
fn refusal(reason: &'static str) -> CopyRefusal {
    CopyRefusal::Metadata(reason)
}
pub(crate) fn areas(rule: &Validation, sheet: SheetId) -> Vec<GridArea> {
    rule.areas
        .iter()
        .filter_map(|&(t, l, b, r)| {
            GridArea::new(
                CellKey::new(sheet, t, l).ok()?,
                CellKey::new(sheet, b, r).ok()?,
            )
            .ok()
        })
        .collect()
}
pub(crate) fn tuples(areas: &[GridArea]) -> Vec<(u32, u32, u32, u32)> {
    areas
        .iter()
        .map(|a| {
            (
                a.first().row(),
                a.first().column(),
                a.last().row(),
                a.last().column(),
            )
        })
        .collect()
}
pub(crate) fn subtract(area: GridArea, clip: GridArea) -> Vec<GridArea> {
    let Some(i) = area.intersection(clip) else {
        return vec![area];
    };
    let mut out = Vec::new();
    let make = |t, l, b, r| {
        GridArea::new(
            CellKey::new(area.sheet(), t, l).unwrap(),
            CellKey::new(area.sheet(), b, r).unwrap(),
        )
        .unwrap()
    };
    let (a, b) = (area.first(), area.last());
    let (c, d) = (i.first(), i.last());
    if a.row() < c.row() {
        out.push(make(a.row(), a.column(), c.row() - 1, b.column()));
    }
    if d.row() < b.row() {
        out.push(make(d.row() + 1, a.column(), b.row(), b.column()));
    }
    if a.column() < c.column() {
        out.push(make(c.row(), a.column(), d.row(), c.column() - 1));
    }
    if d.column() < b.column() {
        out.push(make(c.row(), d.column() + 1, d.row(), b.column()));
    }
    out
}
/// What is left of `areas` without `removed`.
pub(crate) fn subtract_all(mut areas: Vec<GridArea>, removed: &[GridArea]) -> Vec<GridArea> {
    for &gone in removed {
        areas = areas.into_iter().flat_map(|area| subtract(area, gone)).collect();
    }
    areas
}
fn trim(mut areas: Vec<GridArea>, from: GridArea, to: GridArea, cut: bool) -> Vec<GridArea> {
    areas = areas.into_iter().flat_map(|a| subtract(a, to)).collect();
    if cut {
        areas = areas.into_iter().flat_map(|a| subtract(a, from)).collect();
    }
    areas
}
pub(crate) fn merge(mut areas: Vec<GridArea>) -> Vec<GridArea> {
    let key = |a: &GridArea| {
        (
            a.sheet(),
            a.first().row(),
            a.first().column(),
            a.last().row(),
            a.last().column(),
        )
    };
    loop {
        areas.sort_by_key(key);
        areas.dedup();
        let before = areas.len();
        let mut out: Vec<GridArea> = Vec::new();
        for a in areas {
            if let Some(last) = out.last_mut()
                && last.sheet() == a.sheet()
            {
                let horizontal = last.first().row() == a.first().row()
                    && last.last().row() == a.last().row()
                    && last.last().column().checked_add(1) == Some(a.first().column());
                let vertical = last.first().column() == a.first().column()
                    && last.last().column() == a.last().column()
                    && last.last().row().checked_add(1) == Some(a.first().row());
                if horizontal || vertical {
                    *last = GridArea::new(last.first(), a.last()).unwrap();
                    continue;
                }
            }
            out.push(a);
        }
        if out.len() == before {
            return out;
        }
        areas = out;
    }
}
pub(crate) fn map_area(a: GridArea, from: GridArea, tile: CellKey, transpose: bool) -> GridArea {
    let map = |at: CellKey| {
        CellKey::new(
            tile.sheet(),
            tile.row()
                + if transpose {
                    at.column() - from.first().column()
                } else {
                    at.row() - from.first().row()
                },
            tile.column()
                + if transpose {
                    at.row() - from.first().row()
                } else {
                    at.column() - from.first().column()
                },
        )
        .unwrap()
    };
    GridArea::new(map(a.first()), map(a.last())).unwrap()
}
fn copied_areas(
    source: &[GridArea],
    shape: &CopyShape,
    to: GridArea,
    transpose: bool,
) -> Result<Vec<GridArea>, CopyRefusal> {
    let from = shape.compact();
    let mut clipped = source
        .iter()
        .filter_map(|area| shape.project(*area))
        .collect::<Vec<_>>();
    clipped.sort_by_key(|a| {
        (
            a.first().row(),
            a.first().column(),
            a.last().row(),
            a.last().column(),
        )
    });
    clipped.dedup();
    let (rows, cols) = if transpose {
        (from.column_count(), from.row_count())
    } else {
        (from.row_count(), from.column_count())
    };
    let mut out = Vec::new();
    for row in (to.first().row()..=to.last().row()).step_by(rows as usize) {
        for col in (to.first().column()..=to.last().column()).step_by(cols as usize) {
            let tile = CellKey::new(to.sheet(), row, col).unwrap();
            for area in &clipped {
                // Partial final fill tiles are clipped before constructing a coordinate outside the grid.
                let source_bottom = if transpose {
                    from.first().row() + (to.last().column() - col).min(from.row_count() - 1)
                } else {
                    from.first().row() + (to.last().row() - row).min(from.row_count() - 1)
                };
                let source_right = if transpose {
                    from.first().column() + (to.last().row() - row).min(from.column_count() - 1)
                } else {
                    from.first().column() + (to.last().column() - col).min(from.column_count() - 1)
                };
                let tile_source = GridArea::new(
                    from.first(),
                    CellKey::new(from.sheet(), source_bottom, source_right).unwrap(),
                )
                .unwrap();
                if let Some(area) = area.intersection(tile_source) {
                    out.push(map_area(area, from, tile, transpose));
                }
                if out.len() > crate::COPY_LIMIT as usize {
                    return Err(refusal("Too many rule areas are produced by this paste"));
                }
            }
        }
    }
    Ok(merge(out))
}
pub(crate) fn relocate(
    model: &ModelRoot,
    text: &str,
    from: CellKey,
    to: CellKey,
) -> Result<String, CopyRefusal> {
    if from == to {
        return Ok(text.to_owned());
    }
    let formula = FormulaText::new(ExcelText::from_utf16_code_units(
        text.encode_utf16().collect(),
    ))
    .map_err(|_| CopyRefusal::Unrelocatable { at: from })?;
    Ok(calc_engine::relocate_formula(model, &formula, from, to)
        .ok_or(CopyRefusal::Unrelocatable { at: from })?
        .text()
        .to_string_lossy())
}
fn moved(
    model: &ModelRoot,
    text: &str,
    at: CellKey,
    from: GridArea,
    to: GridArea,
) -> Result<String, CopyRefusal> {
    let formula = FormulaText::new(ExcelText::from_utf16_code_units(
        text.encode_utf16().collect(),
    ))
    .map_err(|_| CopyRefusal::Unrelocatable { at })?;
    Ok(
        calc_engine::move_edit(model, from, to.first())
            .and_then(|edit| calc_engine::move_references(model, &formula, at, &edit))
            .unwrap_or(formula)
            .text()
            .to_string_lossy(),
    )
}
fn rule_texts(
    rule: &mut ConditionalRuleSource,
    mut transform: impl FnMut(&str) -> Result<String, CopyRefusal>,
) -> Result<(), CopyRefusal> {
    for f in rule.formulas.iter_mut().chain(&mut rule.threshold_formulas) {
        *f = transform(f)?;
    }
    Ok(())
}
fn valid_texts(
    rule: &mut Validation,
    mut transform: impl FnMut(&str) -> Result<String, CopyRefusal>,
) -> Result<(), CopyRefusal> {
    for f in [&mut rule.formula1, &mut rule.formula2]
        .into_iter()
        .flatten()
    {
        *f = transform(f)?;
    }
    Ok(())
}

/// Areas of one rule and what its texts say at the first cell of the first of them.
type Part = (Vec<GridArea>, Vec<String>);

/// `areas` in the parts between which a cell with `texts`, written for `origin`, reads the cut cells or the ones under
/// them in another way.
fn cut_pieces(model: &ModelRoot, texts: &[String], origin: CellKey, areas: &[GridArea], from: GridArea, to: GridArea) -> Vec<GridArea> {
    /// More parts than this stay one rule.
    const MOST: usize = 4_096;
    let (mut rows, mut columns) = (BTreeSet::new(), BTreeSet::new());
    let under = GridArea::new(to.first(), map_area(from, from, to.first(), false).last()).unwrap_or(to);
    for text in texts {
        for area in [from, under] {
            let (down, across) = calc_engine::reading_breaks(model, text, origin, area);
            rows.extend(down);
            columns.extend(across);
        }
    }
    let spans = |breaks: &BTreeSet<u32>, first: u32, last: u32| -> Vec<(u32, u32)> {
        let starts: Vec<u32> = std::iter::once(first).chain(breaks.range(first..=last).copied().filter(|at| *at > first)).collect();
        starts.iter().enumerate().map(|(at, start)| (*start, starts.get(at + 1).map_or(last, |next| next - 1))).collect()
    };
    let mut pieces = Vec::new();
    for area in areas {
        let (first, last) = (area.first(), area.last());
        let across = spans(&columns, first.column(), last.column());
        for (top, bottom) in spans(&rows, first.row(), last.row()) {
            for &(left, right) in &across {
                let corner = |row, column| CellKey::new(first.sheet(), row, column);
                if let (Ok(start), Ok(end)) = (corner(top, left), corner(bottom, right)) {
                    pieces.extend(GridArea::new(start, end));
                }
            }
        }
        if pieces.len() > MOST {
            return areas.to_vec();
        }
    }
    pieces
}

/// A rule after the cells of `from` were cut and put at `to`: `areas` are those of its cells that stay, or with
/// `moving` those in `from`, which go along. Each cell goes on reading the cells it read, so the rule falls apart where
/// some of its cells read the cut ones (Excel 16.0.20729, 26 December 2026).
fn after_cut(
    model: &ModelRoot,
    texts: &[String],
    origin: CellKey,
    areas: &[GridArea],
    from: GridArea,
    to: GridArea,
    moving: bool,
) -> Result<Vec<Part>, CopyRefusal> {
    let mut parts: Vec<Part> = Vec::new();
    for piece in cut_pieces(model, texts, origin, areas, from, to) {
        let at = piece.first();
        let said = texts
            .iter()
            .map(|text| moved(model, &relocate(model, text, origin, at)?, at, from, to))
            .collect::<Result<Vec<_>, _>>()?;
        let own = if moving { map_area(piece, from, to.first(), false) } else { piece };
        let like = parts.iter_mut().find(|(held, texts)| {
            texts.iter().zip(&said).all(|(text, new)| relocate(model, text, held[0].first(), own.first()).is_ok_and(|text| text == *new))
        });
        match like {
            Some((held, _)) => held.push(own),
            None => parts.push((vec![own], said)),
        }
    }
    for (areas, texts) in &mut parts {
        let first = areas[0].first();
        *areas = merge(std::mem::take(areas));
        if areas[0].first() != first {
            for text in texts {
                *text = relocate(model, text, first, areas[0].first())?;
            }
        }
    }
    Ok(parts)
}

fn placed_rule(rule: &ConditionalRuleSource, (areas, mut texts): Part) -> ConditionalRuleSource {
    let mut rule = rule.clone();
    rule.areas = areas;
    rule.threshold_formulas = texts.split_off(rule.formulas.len());
    rule.formulas = texts;
    rule
}

fn placed_validation(rule: &Validation, (areas, texts): Part) -> Validation {
    let mut rule = rule.clone();
    rule.areas = tuples(&areas);
    for (slot, text) in rule.formula1.iter_mut().chain(&mut rule.formula2).zip(texts) {
        *slot = text;
    }
    rule
}

/// `edits`, a paste that skips the blank cells `skipped` of its source, with the rules of those cells as they are.
pub(crate) fn keep_rules(host: &HostState, skipped: &[GridArea], edits: &mut Vec<CellEdit>) -> Result<(), CopyRefusal> {
    let Some(on) = skipped.first().map(|area| area.sheet()) else { return Ok(()) };
    let skipped = merge(skipped.to_vec());
    let within = |areas: &[GridArea]| -> Vec<GridArea> {
        areas.iter().flat_map(|area| skipped.iter().filter_map(|own| area.intersection(*own))).collect()
    };
    let model = host.model();
    let said = |texts: &[String], from: CellKey, to: CellKey| {
        texts.iter().map(|text| relocate(model, text, from, to)).collect::<Result<Vec<_>, _>>()
    };
    let conditional = |rule: &ConditionalRuleSource| -> Vec<String> { rule.formulas.iter().chain(&rule.threshold_formulas).cloned().collect() };
    let validation = |rule: &Validation| -> Vec<String> { rule.formula1.iter().chain(&rule.formula2).cloned().collect() };
    for edit in edits.iter_mut() {
        match edit {
            CellEdit::ConditionalRules { sheet, rules } if *sheet == on => {
                let mut next = Vec::new();
                for rule in rules.iter() {
                    let left = merge(subtract_all(rule.areas.clone(), &skipped));
                    if let (Some(origin), Some(first)) = (rule.origin(), left.first()) {
                        let texts = said(&conditional(rule), origin, first.first())?;
                        next.push(placed_rule(rule, (left, texts)));
                    }
                }
                // From the last rule up: one that no longer stands anywhere goes before the next that does.
                let mut before = next.len();
                for old in model.definitions().conditional_rules(on).iter().rev() {
                    let Some(origin) = old.origin() else { continue };
                    let kept = within(&old.areas);
                    let mut place = None;
                    for (index, rule) in next.iter().enumerate() {
                        let same = rule.source == old.source && rule.stop == old.stop
                            && rule.origin().is_some_and(|at| said(&conditional(old), origin, at).is_ok_and(|texts| texts == conditional(rule)));
                        if same {
                            place = Some(index);
                            break;
                        }
                    }
                    let mut areas = place.map(|index| next[index].areas.clone()).unwrap_or_default();
                    if kept.is_empty() {
                        before = place.unwrap_or(before);
                        continue;
                    }
                    areas.extend(kept);
                    let areas = merge(areas);
                    let texts = said(&conditional(old), origin, areas[0].first())?;
                    let rule = placed_rule(old, (areas, texts));
                    match place {
                        Some(index) => {
                            next[index] = rule;
                            before = index;
                        }
                        None => next.insert(before, rule),
                    }
                }
                for (index, rule) in next.iter_mut().enumerate() {
                    rule.priority = index as i64 + 1;
                }
                *rules = next;
            }
            CellEdit::Validations { sheet, rules } if *sheet == on => {
                let mut next: Vec<Validation> = Vec::new();
                for rule in rules.iter() {
                    let own = areas(rule, on);
                    let left = subtract_all(own.clone(), &skipped);
                    if let (Some(origin), Some(first)) = (own.first(), left.first()) {
                        let texts = said(&validation(rule), origin.first(), first.first())?;
                        next.push(placed_validation(rule, (left, texts)));
                    }
                }
                for old in model.definitions().validations(on) {
                    let own = areas(old, on);
                    let kept = within(&own);
                    let (Some(origin), Some(first)) = (own.first(), kept.first()) else { continue };
                    let same = next.iter_mut().find(|rule| {
                        let at = CellKey::new(on, rule.areas[0].0, rule.areas[0].1).expect("a validation's first cell");
                        said(&validation(old), origin.first(), at).is_ok_and(|texts| {
                            let mut alike = placed_validation(old, (Vec::new(), texts));
                            alike.areas.clone_from(&rule.areas);
                            alike == **rule
                        })
                    });
                    match same {
                        // The rule keeps its first cell, at which its formulas are said.
                        Some(rule) => rule.areas.extend(tuples(&kept)),
                        None => {
                            let texts = said(&validation(old), origin.first(), first.first())?;
                            next.push(placed_validation(old, (kept, texts)));
                        }
                    }
                }
                *rules = next;
            }
            _ => {}
        }
    }
    edits.retain(|edit| match edit {
        CellEdit::ConditionalRules { sheet, rules } if *sheet == on => rules != model.definitions().conditional_rules(on),
        CellEdit::Validations { sheet, rules } if *sheet == on => rules != model.definitions().validations(on),
        _ => true,
    });
    Ok(())
}

/// Remove the selected cells from the saved validation ranges.
/// Remove data validation from the cells of a Clear, keeping each rule on its other cells.
pub(crate) fn prepare_clear_validations(
    host: &HostState,
    selection: &ReferenceLike,
) -> Result<Vec<CellEdit>, CopyRefusal> {
    let sheet = selection.sheet();
    let originals = host.model().definitions().validations(sheet);
    let mut rules = Vec::with_capacity(originals.len());
    for original in originals {
        let original_areas = areas(original, sheet);
        let remaining = remaining_after_clear(original_areas.clone(), selection.areas())?;
        if remaining == original_areas {
            rules.push(original.clone());
            continue;
        }
        if original_areas.len() != original.areas.len() {
            return Err(refusal("The validation rule has an unread range"));
        }
        let Some(at) = remaining.first().map(|area| area.first()) else {
            continue;
        };
        if !calc_doc::validation_movement_supported(original) {
            return Err(refusal("The remaining validation source cannot be moved"));
        }
        let origin = original_areas[0].first();
        let mut rule = original.clone();
        rule.areas = tuples(&remaining);
        valid_texts(&mut rule, |formula| relocate(host.model(), formula, origin, at))?;
        rules.push(rule);
    }
    if rules == originals {
        return Ok(Vec::new());
    }
    Ok(vec![CellEdit::Validations { sheet, rules }])
}

/// Remove conditional formats from the cells of a Clear, keeping each rule on its other cells.
pub(crate) fn prepare_clear_conditional_rules(
    host: &HostState,
    selection: &ReferenceLike,
) -> Result<Vec<CellEdit>, CopyRefusal> {
    let sheet = selection.sheet();
    let original_rules = host.model().definitions().conditional_rules(sheet);
    let mut rules = Vec::with_capacity(original_rules.len());
    for original in original_rules {
        let remaining = remaining_after_clear(original.areas.clone(), selection.areas())?;
        if remaining == original.areas {
            rules.push(original.clone());
            continue;
        }
        let parsed = calc_doc::conditional_rule(original)
            .map_err(|_| refusal("A conditional rule cannot be interpreted"))?;
        if parsed.has_unheld_extension() {
            return Err(refusal("Clearing extension-backed conditional rules is unavailable"));
        }
        let Some(at) = remaining.first().map(|area| area.first()) else {
            continue;
        };
        let origin = original.origin().ok_or_else(|| refusal("A conditional rule has no origin"))?;
        let mut rule = original.clone();
        rule.areas = remaining;
        rule_texts(&mut rule, |formula| relocate(host.model(), formula, origin, at))?;
        rules.push(rule);
    }
    if rules == original_rules {
        return Ok(Vec::new());
    }
    Ok(vec![CellEdit::ConditionalRules { sheet, rules }])
}

/// Remove hyperlinks from the cells of a Clear, keeping each link on its other cells.
pub(crate) fn prepare_clear_links(
    host: &HostState,
    selection: &ReferenceLike,
) -> Result<Vec<CellEdit>, CopyRefusal> {
    let sheet = selection.sheet();
    let original_links = host.model().definitions().review_links(sheet);
    let mut links = Vec::with_capacity(original_links.len());
    for link in original_links {
        for area in remaining_after_clear(vec![link.area], selection.areas())? {
            let mut retained = link.clone();
            retained.area = area;
            links.push(retained);
        }
        if links.len() > original_links.len().max(10_000) {
            return Err(refusal("Clearing would leave too many hyperlink fragments"));
        }
    }
    if links == original_links {
        return Ok(Vec::new());
    }
    Ok(vec![CellEdit::ReviewLinks { sheet, links }])
}

fn remaining_after_clear(
    mut remaining: Vec<GridArea>,
    removed: &[GridArea],
) -> Result<Vec<GridArea>, CopyRefusal> {
    for &area in removed {
        remaining = remaining.into_iter().flat_map(|source| subtract(source, area)).collect();
        if remaining.len() > crate::COPY_LIMIT as usize {
            return Err(refusal("Clearing would produce too many range fragments"));
        }
    }
    Ok(remaining)
}

pub(crate) fn append(
    host: &HostState,
    source: &Arc<ModelRoot>,
    shape: &CopyShape,
    to: GridArea,
    mode: PasteMode,
    cut: bool,
    transpose: bool,
    edits: &mut Vec<CellEdit>,
) -> Result<(), CopyRefusal> {
    let from = shape.bounds;
    let merging = mode == PasteMode::AllMergingConditionalFormats;
    let mode = mode.base();
    if matches!(mode, PasteMode::Values | PasteMode::Formulas)
        || (!shape.is_packed()
            && from == to
            && source.same_lineage(host.model())
            && source.revision() == host.model().revision())
    {
        return Ok(());
    }
    // The rules and notes of another workbook become new ones here.
    let foreign = !source.same_lineage(host.model());
    let cf_on = matches!(mode, PasteMode::All | PasteMode::Formats);
    let dv_on = matches!(mode, PasteMode::All | PasteMode::Validation);
    if cf_on {
        for sheet in [from.sheet(), to.sheet()] {
            if host
                .loaded()
                .sheet(sheet)
                .is_some_and(|s| s.conditional_formats().iter().any(|b| b.unread_container))
            {
                return Err(refusal(
                    "This paste touches conditional metadata that cannot be edited yet",
                ));
            }
        }
    }
    let mut cf: BTreeMap<_, _> = host
        .model()
        .sheets()
        .iter()
        .map(|s| {
            (
                s.id(),
                host.model()
                    .definitions()
                    .conditional_rules(s.id())
                    .to_vec(),
            )
        })
        .collect();
    let mut dv: BTreeMap<_, _> = host
        .model()
        .sheets()
        .iter()
        .map(|s| {
            (
                s.id(),
                host.model().definitions().validations(s.id()).to_vec(),
            )
        })
        .collect();
    for (sheet, rules) in cf.iter_mut().filter(|_| cf_on) {
        let mut next = Vec::new();
        for original in rules.iter() {
            let Some(origin) = original.origin() else {
                next.push(original.clone());
                continue;
            };
            // Merging keeps the destination rule where it overlaps the paste (Excel ww22).
            let remaining = if merging && !cut {
                original.areas.clone()
            } else {
                trim(original.areas.clone(), from, to, cut)
            };
            let affected = remaining != original.areas;
            if !cut && !affected {
                next.push(original.clone());
                continue;
            }
            let parsed = calc_doc::conditional_rule(original)
                .map_err(|_| refusal("A conditional rule cannot be interpreted"))?;
            if parsed.has_unheld_extension() {
                if affected || cut {
                    return Err(refusal(
                        "Extension-backed conditional rules are preserved; this clipboard change is unavailable",
                    ));
                }
                next.push(original.clone());
                continue;
            }
            if cut {
                let texts: Vec<String> = original.formulas.iter().chain(&original.threshold_formulas).cloned().collect();
                let part = after_cut(host.model(), &texts, origin, &merge(remaining), from, to, false)?;
                next.extend(part.into_iter().map(|part| placed_rule(original, part)));
                continue;
            }
            let mut rule = original.clone();
            rule.areas = merge(remaining);
            let Some(at) = rule.origin() else {
                continue;
            };
            rule_texts(&mut rule, |f| relocate(host.model(), f, origin, at))?;
            next.push(rule);
        }
        *rules = next;
        let _ = sheet;
    }
    if dv_on {
        for (sheet, rules) in &mut dv {
            let mut next = Vec::new();
            for original in rules.iter() {
                let original_areas = areas(original, *sheet);
                let Some(origin) = original_areas.first().map(|a| a.first()) else {
                    next.push(original.clone());
                    continue;
                };
                let remaining = trim(original_areas, from, to, cut);
                let Some(at) = remaining.first().map(|a| a.first()) else {
                    continue;
                };
                if cut {
                    let texts: Vec<String> = original.formula1.iter().chain(&original.formula2).cloned().collect();
                    let part = after_cut(host.model(), &texts, origin, &remaining, from, to, false)?;
                    next.extend(part.into_iter().map(|part| placed_validation(original, part)));
                    continue;
                }
                let mut rule = original.clone();
                rule.areas = tuples(&remaining);
                valid_texts(&mut rule, |f| relocate(host.model(), f, origin, at))?;
                next.push(rule);
            }
            *rules = next;
        }
    }
    let mut styles = edits
        .iter()
        .rev()
        .find_map(|e| match e {
            CellEdit::Styles(s) => Some((**s).clone()),
            _ => None,
        })
        .unwrap_or_else(|| (**host.styles()).clone());
    let loaded_dxfs = host
        .loaded()
        .model()
        .definitions()
        .styles()
        .differential_formats
        .len();
    for original in source
        .definitions()
        .conditional_rules(from.sheet())
        .iter()
        .filter(|_| cf_on)
    {
        let target = copied_areas(&original.areas, shape, to, transpose)?;
        let elsewhere = |text: &String| crate::between_books::reads_another_sheet(text);
        // A rule that reads another worksheet does not go to another workbook.
        if target.is_empty() || foreign && original.formulas.iter().chain(&original.threshold_formulas).any(elsewhere) {
            continue;
        }
        let origin = original
            .origin()
            .ok_or_else(|| refusal("A conditional rule has no origin"))?;
        let parsed = calc_doc::conditional_rule(original)
            .map_err(|_| refusal("A conditional rule cannot be copied"))?;
        if parsed.has_unheld_extension() {
            return Err(refusal(
                "Copying extension-backed conditional rules is unavailable",
            ));
        }
        let copies = if cut {
            let texts: Vec<String> = original.formulas.iter().chain(&original.threshold_formulas).cloned().collect();
            let own: Vec<_> = original.areas.iter().filter_map(|area| area.intersection(from)).collect();
            after_cut(source, &texts, origin, &own, from, to, true)?.into_iter().map(|part| placed_rule(original, part)).collect()
        } else {
            let mut rule = original.clone();
            rule.areas = target;
            let at = rule.origin().unwrap();
            rule_texts(&mut rule, |f| relocate(source, f, origin, at))?;
            vec![rule]
        };
        for mut rule in copies {
            rule.authored = true;
            if merging {
                // The translated source rule goes first (Excel ww22).
                rule.priority = rule.priority.saturating_sub(1 << 20);
            }
            rule = calc_doc::copied_conditional_source(&rule)
                .map_err(|_| refusal("The conditional source cannot be copied"))?;
            if let Some(id) = parsed.dxf {
                let value = source
                    .definitions()
                    .styles()
                    .differential_formats
                    .get(id as usize)
                    .ok_or(CopyRefusal::StyleDefinitionsChanged)?;
                let new = if !foreign && (id as usize) < loaded_dxfs {
                    if styles.differential_formats.get(id as usize) != Some(value) {
                        return Err(CopyRefusal::StyleDefinitionsChanged);
                    }
                    id
                } else if let Some(index) = styles
                    .differential_formats
                    .iter()
                    .enumerate()
                    .skip(loaded_dxfs)
                    .find(|(_, v)| *v == value)
                    .map(|(i, _)| i)
                {
                    index as u32
                } else {
                    let id = styles.differential_formats.len() as u32;
                    styles.differential_formats.push(value.clone());
                    id
                };
                rule = calc_doc::conditional_with_dxf(&rule, new)
                    .map_err(|_| refusal("The copied differential format cannot be assigned"))?;
            }
            cf.entry(to.sheet()).or_default().push(rule);
        }
    }
    if dv_on {
        for original in source.definitions().validations(from.sheet()) {
            let source_areas = areas(original, from.sheet());
            let target = copied_areas(&source_areas, shape, to, transpose)?;
            let elsewhere = |text: &String| crate::between_books::reads_another_sheet(text);
            if target.is_empty() || foreign && original.formula1.iter().chain(&original.formula2).any(elsewhere) {
                continue;
            }
            let origin = source_areas.first().unwrap().first();
            let copies = if cut {
                let texts: Vec<String> = original.formula1.iter().chain(&original.formula2).cloned().collect();
                let own: Vec<_> = source_areas.iter().filter_map(|area| area.intersection(from)).collect();
                after_cut(source, &texts, origin, &own, from, to, true)?.into_iter().map(|part| placed_validation(original, part)).collect()
            } else {
                let at = target[0].first();
                let mut rule = original.clone();
                rule.areas = tuples(&target);
                valid_texts(&mut rule, |f| relocate(source, f, origin, at))?;
                vec![rule]
            };
            for rule in copies {
                let rule = calc_doc::copied_validation_source(&rule)
                    .map_err(|_| refusal("The validation source cannot be copied"))?;
                dv.entry(to.sheet()).or_default().push(rule);
            }
        }
    }
    if matches!(mode, PasteMode::All | PasteMode::Comments) {
        append_notes(host, source, shape, to, cut, transpose, edits)?;
    }
    if mode == PasteMode::All {
        append_links(host, source, shape, to, cut, transpose, edits)?;
    }
    for (sheet, mut rules) in cf {
        if rules.len() > 1024 {
            return Err(refusal("This paste would exceed 1,024 conditional rules"));
        }
        if sheet == to.sheet() && rules != host.model().definitions().conditional_rules(sheet) {
            rules.sort_by_key(|r| r.priority);
            for (index, rule) in rules.iter_mut().enumerate() {
                rule.priority = index as i64 + 1;
            }
        }
        if rules != host.model().definitions().conditional_rules(sheet) {
            edits.push(CellEdit::ConditionalRules { sheet, rules });
        }
    }
    if dv_on {
        for (sheet, rules) in dv {
            if rules.len() > 4096 {
                return Err(refusal("This paste would exceed 4,096 validation rules"));
            }
            if rules != host.model().definitions().validations(sheet) {
                edits.push(CellEdit::Validations { sheet, rules });
            }
        }
    }
    let current = edits
        .iter()
        .rev()
        .find_map(|e| match e {
            CellEdit::Styles(s) => Some(s.as_ref()),
            _ => None,
        })
        .unwrap_or(host.styles());
    if &styles != current {
        if let Some(CellEdit::Styles(value)) =
            edits.iter_mut().find(|e| matches!(e, CellEdit::Styles(_)))
        {
            *value = Arc::new(styles);
        } else {
            edits.insert(0, CellEdit::Styles(Arc::new(styles)));
        }
    }
    Ok(())
}
/// The notes and threaded comments of `source`, at the same cells of the sheet `added` that a copy makes,
/// under identities of their own.
pub(crate) fn copy_sheet_notes(
    own: &HostState,
    host: &HostState,
    source: SheetId,
    added: SheetId,
    edits: &mut Vec<CellEdit>,
) -> Result<(), CopyRefusal> {
    let cells = || host.model().definitions().review_notes(source).iter().map(|note| note.at);
    let (Some(top), Some(left)) = (cells().map(|at| at.row()).min(), cells().map(|at| at.column()).min())
    else {
        return Ok(());
    };
    let bottom = cells().map(|at| at.row()).max().unwrap_or(top);
    let right = cells().map(|at| at.column()).max().unwrap_or(left);
    let area = |sheet| {
        GridArea::new(
            CellKey::new(sheet, top, left).expect("a note's row and column"),
            CellKey::new(sheet, bottom, right).expect("a note's row and column"),
        )
        .expect("both corners are on one sheet")
    };
    append_notes(
        own,
        host.model(),
        &CopyShape::rectangle(area(source)),
        area(added),
        false,
        false,
        edits,
    )
}

/// The hyperlinks of the copied cells come with everything else, and those of the cells beneath go (Excel 16.0.20729,
/// 26 December 2026).
fn append_links(
    host: &HostState,
    source: &ModelRoot,
    shape: &CopyShape,
    to: GridArea,
    cut: bool,
    transpose: bool,
    edits: &mut Vec<CellEdit>,
) -> Result<(), CopyRefusal> {
    let from = shape.bounds;
    let definitions = host.model().definitions();
    let mut sheets = vec![to.sheet()];
    if cut && from.sheet() != to.sheet() {
        sheets.push(from.sheet());
    }
    for sheet in sheets {
        let before = definitions.review_links(sheet);
        let mut links = Vec::with_capacity(before.len());
        for link in before {
            // A link over several cells goes whole when some of them are pasted over.
            if link.area.intersection(to).is_some() {
                continue;
            }
            let left = trim(vec![link.area], from, to, cut);
            links.extend(left.into_iter().map(|area| calc_doc_model::ReviewLink { area, ..link.clone() }));
        }
        if sheet == to.sheet() {
            for link in source.definitions().review_links(from.sheet()) {
                // The cells there need their own element and relationship in the file.
                let placed = copied_areas(&[link.area], shape, to, transpose)?.into_iter();
                links.extend(placed.map(|area| calc_doc_model::ReviewLink { area, source: None, ..link.clone() }));
            }
        }
        if links != before {
            if links.len() > before.len().max(10_000) {
                return Err(refusal("This paste would leave too many hyperlinks"));
            }
            edits.push(CellEdit::ReviewLinks { sheet, links });
        }
    }
    Ok(())
}

fn append_notes(
    host: &HostState,
    source: &ModelRoot,
    shape: &CopyShape,
    to: GridArea,
    cut: bool,
    transpose: bool,
    edits: &mut Vec<CellEdit>,
) -> Result<(), CopyRefusal> {
    let from = shape.bounds;
    let foreign = !source.same_lineage(host.model());
    // A cut inside the workbook keeps the identities.
    let own = cut && !foreign;
    let mut all: BTreeMap<_, _> = host
        .model()
        .sheets()
        .iter()
        .map(|s| {
            (
                s.id(),
                host.model()
                    .definitions()
                    .review_notes(s.id())
                    .iter()
                    .filter(|n| !to.contains(n.at) && !(own && from.contains(n.at)))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let source_notes = source
        .definitions()
        .review_notes(from.sheet())
        .iter()
        .filter_map(|note| shape.project(GridArea::cell(note.at)).map(|area| (note, area.first())))
        .collect::<Vec<_>>();
    let mut used: BTreeSet<String> = host
        .loaded()
        .review_people()
        .keys()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    for (_, notes) in host
        .model()
        .definitions()
        .all_review_notes()
        .chain(host.loaded().model().definitions().all_review_notes())
        .chain(source.definitions().all_review_notes())
    {
        for n in notes {
            match &n.source {
                Some(ReviewSource::Thread { id, person, .. }) => {
                    used.insert(id.to_ascii_uppercase());
                    used.insert(person.to_ascii_uppercase());
                }
                Some(ReviewSource::NewNote { id, .. }) => {
                    used.insert(id.to_ascii_uppercase());
                }
                Some(ReviewSource::Note { uid: Some(id), .. }) => {
                    used.insert(id.to_ascii_uppercase());
                }
                _ => {}
            }
        }
    }
    let fresh = |used: &mut BTreeSet<String>| {
        let id = (1u64..)
            .map(|n| format!("{{D1ACA118-0000-4000-8000-{n:012X}}}"))
            .find(|id| !used.contains(id))
            .expect("review identity");
        used.insert(id.clone());
        id
    };
    // The people of another workbook who wrote comments: one keeps their identity unless it is somebody else's here.
    let mut people: BTreeMap<String, String> = BTreeMap::new();
    if foreign {
        let known = host.model().definitions().all_review_notes().flat_map(|(_, notes)| notes).filter_map(|note| match &note.source {
            Some(ReviewSource::Thread { person, .. }) => Some((person.to_ascii_lowercase(), note.author.clone())),
            _ => None,
        });
        let known: BTreeMap<String, String> = host.loaded().review_people().iter()
            .map(|(id, author)| (id.to_ascii_lowercase(), author.clone())).chain(known).collect();
        for (note, _) in &source_notes {
            if let Some(ReviewSource::Thread { person, .. }) = &note.source {
                let key = person.to_ascii_lowercase();
                let same = known.get(&key).is_none_or(|author| *author == note.author);
                people.entry(key).or_insert_with(|| if same { person.clone() } else { fresh(&mut used) });
            }
        }
    }
    let part = |threaded| {
        crate::review::part_for(
            host,
            to.sheet(),
            host.model().definitions().review_notes(to.sheet()),
            threaded,
        )
        .map_err(|_| refusal("The target review part cannot be edited"))
    };
    let (height, width) = shape.size();
    let (rows, cols) = if transpose { (width, height) } else { (height, width) };
    for row in (to.first().row()..=to.last().row()).step_by(rows as usize) {
        for col in (to.first().column()..=to.last().column()).step_by(cols as usize) {
            let tile = CellKey::new(to.sheet(), row, col).unwrap();
            let mut ids = BTreeMap::new();
            for (note, _) in &source_notes {
                if let Some(ReviewSource::Thread { id, .. }) = &note.source {
                    ids.insert(
                        id.to_ascii_lowercase(),
                        if own { id.clone() } else { fresh(&mut used) },
                    );
                }
            }
            for (original, compact) in &source_notes {
                let row_offset = compact.row() - from.first().row();
                let column_offset = compact.column() - from.first().column();
                let (target_row, target_col) = if transpose {
                    (row + column_offset, col + row_offset)
                } else {
                    (row + row_offset, col + column_offset)
                };
                if target_row > to.last().row() || target_col > to.last().column() {
                    continue;
                }
                let mut note = (*original).clone();
                note.at = CellKey::new(to.sheet(), target_row, target_col).unwrap();
                if foreign {
                    // Its record is the other file's. The text, its fonts and its box come along.
                    note.source_xml = None;
                    note.spans.iter_mut().for_each(|span| span.style.source = None);
                    if !note.compatibility && !matches!(original.source, Some(ReviewSource::Thread { .. })) {
                        (note.editable, note.annotated) = (true, false);
                    }
                }
                if !foreign && note.at == original.at && !cut {
                    all.entry(to.sheet()).or_default().push(note);
                    continue;
                }
                match &original.source {
                    Some(ReviewSource::Thread {
                        id,
                        parent,
                        person,
                        timestamp,
                        resolved,
                        ..
                    }) => {
                        if (foreign || !cut) && !original.editable {
                            return Err(refusal(
                                "Copying annotated threaded text needs mention-ID transforms; use Cut to preserve its identities",
                            ));
                        }
                        note.source = Some(ReviewSource::Thread {
                            part: part(true)?,
                            id: ids[&id.to_ascii_lowercase()].clone(),
                            parent: parent.as_ref().map(|p| {
                                ids.get(&p.to_ascii_lowercase())
                                    .cloned()
                                    .unwrap_or_else(|| p.clone())
                            }),
                            person: people.get(&person.to_ascii_lowercase()).unwrap_or(person).clone(),
                            timestamp: timestamp.clone(),
                            resolved: *resolved,
                        });
                    }
                    Some(source) => {
                        if original.compatibility {
                            let root = original
                                .author
                                .strip_prefix("tc=")
                                .and_then(|id| ids.get(&id.to_ascii_lowercase()))
                                .ok_or_else(|| {
                                    refusal("A threaded fallback has no root identity")
                                })?;
                            note.author = format!("tc={root}");
                        }
                        if own && to.sheet() == from.sheet() {
                            note.source = Some(source.clone());
                        } else {
                            let id = if own {
                                match source {
                                    ReviewSource::NewNote { id, .. } => id.clone(),
                                    ReviewSource::Note { uid: Some(id), .. } => id.clone(),
                                    _ => fresh(&mut used),
                                }
                            } else {
                                fresh(&mut used)
                            };
                            note.source = Some(ReviewSource::NewNote {
                                part: part(false)?,
                                id,
                            });
                        }
                    }
                    None => return Err(refusal("A note has no source identity")),
                }
                all.entry(to.sheet()).or_default().push(note);
            }
            let _ = tile;
        }
    }
    for (sheet, mut notes) in all {
        let positions: BTreeSet<_> = notes
            .iter()
            .filter(|n| n.compatibility)
            .map(|n| n.at)
            .collect();
        for at in positions {
            let threads = |n: &ReviewNote| {
                n.at == at && n.source.as_ref().is_some_and(ReviewSource::threaded)
            };
            if !notes.iter().filter(|n| threads(n)).eq(host
                .model()
                .definitions()
                .review_notes(sheet)
                .iter()
                .filter(|n| threads(n)))
            {
                crate::review::refresh_compatibility(&mut notes, at);
            }
        }
        if notes.len() > 10000 {
            return Err(refusal("This paste would exceed 10,000 review records"));
        }
        if notes != host.model().definitions().review_notes(sheet) {
            edits.push(CellEdit::ReviewNotes { sheet, notes });
        }
    }
    Ok(())
}
/// Apply one validated row permutation to authored metadata, using the same immutable source
/// as the cell snapshots. Metadata is replaced once, never independently for each copied row.
pub(crate) fn permute_rows(
    host: &HostState,
    data: GridArea,
    rows: &BTreeMap<u32, u32>,
    edits: &mut Vec<CellEdit>,
) -> Result<(), CopyRefusal> {
    if rows.iter().all(|(source, target)| source == target) {
        return Ok(());
    }
    let sheet = data.sheet();
    let sources = host.model().definitions().text_sources();
    let mut moved = BTreeMap::new();
    for (at, source) in sources {
        let target = if data.contains(*at) {
            CellKey::new(sheet, rows[&at.row()], at.column()).unwrap()
        } else {
            *at
        };
        moved.insert(target, source.clone());
    }
    if &moved != sources {
        edits.push(CellEdit::TextSources(moved));
    }
    let mut notes = host.model().definitions().review_notes(sheet).to_vec();
    for note in &mut notes {
        if data.contains(note.at) {
            let row = *rows
                .get(&note.at.row())
                .ok_or_else(|| refusal("The sort permutation omits a note row"))?;
            note.at = CellKey::new(sheet, row, note.at.column()).unwrap();
        }
    }
    if notes != host.model().definitions().review_notes(sheet) {
        host.loaded()
            .check_sorted_note_shapes(sheet, &notes)
            .map_err(|_| refusal("The original note boxes cannot follow this sort (dc-971p)"))?;
        edits.push(CellEdit::ReviewNotes { sheet, notes });
    }
    let mut links = Vec::new();
    let mut fragments = 0usize;
    for link in host.model().definitions().review_links(sheet) {
        let mut target = subtract(link.area, data);
        if let Some(intersection) = link.area.intersection(data) {
            fragments = fragments.saturating_add(intersection.row_count() as usize);
            if fragments > crate::COPY_LIMIT as usize {
                return Err(refusal("Too many sorted hyperlink fragments (dc-971p)"));
            }
            for source in intersection.first().row()..=intersection.last().row() {
                let row = *rows
                    .get(&source)
                    .ok_or_else(|| refusal("The sort omits a hyperlink row"))?;
                target.push(
                    GridArea::new(
                        CellKey::new(sheet, row, intersection.first().column()).unwrap(),
                        CellKey::new(sheet, row, intersection.last().column()).unwrap(),
                    )
                    .unwrap(),
                );
            }
        }
        for area in merge(target) {
            let mut next = link.clone();
            next.area = area;
            links.push(next);
        }
        if links.len() > 10000 {
            return Err(refusal("Too many sorted hyperlink records (dc-971p)"));
        }
    }
    if links != host.model().definitions().review_links(sheet) {
        host.loaded()
            .check_sorted_links(host.model(), sheet, &links)
            .map_err(|_| refusal("The original hyperlinks cannot follow this sort (dc-971p)"))?;
        edits.push(CellEdit::ReviewLinks { sheet, links });
    }
    permute_conditional_rows(host, data, rows, edits)?;
    let mut rules = Vec::new();
    let mut fragments = 0usize;
    for original in host.model().definitions().validations(sheet) {
        // Keep the inherited prompt-only source refusal. This increment moves active rules;
        // a type=none record has no condition whose relative origin can be checked here.
        if original.kind == "none" {
            return Err(refusal(
                "Sorting prompt-only validation records is unavailable (dc-971p)",
            ));
        }
        if !calc_doc::validation_movement_supported(original) {
            return Err(refusal(
                "Sorting unread validation source fields is unavailable (dc-971p)",
            ));
        }
        let original_areas = areas(original, sheet);
        let Some(origin) = original_areas.first().map(|a| a.first()) else {
            return Err(refusal("A validation rule has no complete range (dc-971p)"));
        };
        let mut target = Vec::new();
        for area in &original_areas {
            target.extend(subtract(*area, data));
            if let Some(intersection) = area.intersection(data) {
                fragments = fragments.saturating_add(intersection.row_count() as usize);
                if fragments > crate::COPY_LIMIT as usize {
                    return Err(refusal(
                        "This sort would produce too many validation row fragments (dc-971p)",
                    ));
                }
                for source in intersection.first().row()..=intersection.last().row() {
                    let row = *rows
                        .get(&source)
                        .ok_or_else(|| refusal("The sort permutation omits a validation row"))?;
                    target.push(
                        GridArea::new(
                            CellKey::new(sheet, row, intersection.first().column()).unwrap(),
                            CellKey::new(sheet, row, intersection.last().column()).unwrap(),
                        )
                        .unwrap(),
                    );
                }
            }
        }
        let target = merge(target);
        if target == original_areas {
            rules.push(original.clone());
            continue;
        }
        let mut rule = original.clone();
        let to = target
            .first()
            .ok_or_else(|| refusal("A sorted validation rule lost all ranges"))?
            .first();
        rule.areas = tuples(&target);
        valid_texts(&mut rule, |f| {
            let text = relocate(host.model(), f, origin, to)?;
            // The rule's first cell now stands so near the edge that a reference has no cell to name there.
            if text.matches("#REF!").count() > f.matches("#REF!").count() {
                return Err(refusal("A data-validation reference would be lost by sorting (dc-971p)"));
            }
            Ok(text)
        })?;
        rules.push(rule);
    }
    if rules != host.model().definitions().validations(sheet) {
        edits.push(CellEdit::Validations { sheet, rules });
    }
    Ok(())
}

/// Pointwise standard conditions can follow one row permutation. Population rules and unread
/// records retain their sort refusal rather than changing their statistical scope.
/// A sort of `data` leaves such a rule as it is: on every range it compares, each row stays one of its rows.
fn holds_every_row(rule: &calc_doc_model::ConditionalRuleSource, data: GridArea) -> bool {
    rule.areas
        .iter()
        .filter_map(|area| area.intersection(data))
        .all(|part| part.row_count() == data.row_count())
}

fn compares_its_range(rule: &calc_doc::ConditionalRule) -> bool {
    matches!(
        rule.kind.as_str(),
        "colorScale"
            | "dataBar"
            | "iconSet"
            | "top10"
            | "aboveAverage"
            | "duplicateValues"
            | "uniqueValues"
    )
}

/// Whether every conditional rule of the sheet is one a sort of `data` can keep right.
pub(crate) fn conditional_sort_supported(
    host: &HostState,
    sheet: calc_value::SheetId,
    data: Option<GridArea>,
) -> bool {
    let rules = host.model().definitions().conditional_rules(sheet);
    if rules.len() > 1024 {
        return false;
    }
    let mut priorities = std::collections::BTreeSet::new();
    for rule in rules {
        if rule.priority < 1
            || !priorities.insert(rule.priority)
            || !rule.threshold_formulas.is_empty()
            || rule.areas.iter().any(|a| a.sheet() != sheet)
        {
            return false;
        }
        let Ok(parsed) = calc_doc::conditional_rule(rule) else {
            return false;
        };
        if compares_its_range(&parsed)
            && (!parsed.unread || parsed.extension_id.is_some())
            && data.is_some_and(|data| holds_every_row(rule, data))
        {
            continue;
        }
        if parsed.unread
            || parsed.extension_id.is_some()
            || parsed.color_scale.is_some()
            || parsed.data_bar.is_some()
            || parsed.icon_set.is_some()
            || parsed.rank.is_some()
            || parsed.percent
            || parsed.bottom
            || !parsed.above_average
            || parsed.equal_average
            || parsed.std_dev.is_some()
            || parsed.time_period.is_some() && parsed.kind != "timePeriod"
            || parsed.dxf.is_some_and(|id| {
                id as usize
                    >= host
                        .model()
                        .definitions()
                        .styles()
                        .differential_formats
                        .len()
            })
        {
            return false;
        }
        let count = match parsed.kind.as_str() {
            "expression" if parsed.operator.is_none() && parsed.text.is_none() => 1,
            "cellIs" if parsed.text.is_none() => match parsed.operator.as_deref() {
                Some("between" | "notBetween") => 2,
                Some(
                    "equal" | "notEqual" | "lessThan" | "lessThanOrEqual" | "greaterThan"
                    | "greaterThanOrEqual",
                ) => 1,
                _ => return false,
            },
            // These standard pointwise rules store their executable condition in <formula>,
            // just as expression rules do. Preserve the type/text/operator source and rebase
            // that condition through the same relocator; never infer a replacement condition.
            // Standard operators: https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.spreadsheet.conditionalformattingoperatorvalues
            "containsText" | "notContainsText" | "beginsWith" | "endsWith"
                if parsed.text.is_some()
                    && parsed.operator.as_deref()
                        == Some(if parsed.kind == "notContainsText" {
                            "notContains"
                        } else {
                            parsed.kind.as_str()
                        }) =>
            {
                1
            }
            "containsBlanks" | "notContainsBlanks" | "containsErrors" | "notContainsErrors"
                if parsed.text.is_none() && parsed.operator.is_none() =>
            {
                1
            }
            // Standard calendar labels retain their stored executable predicate.
            // https://learn.microsoft.com/en-us/dotnet/api/documentformat.openxml.spreadsheet.timeperiodvalues
            "timePeriod"
                if parsed.text.is_none()
                    && parsed.operator.is_none()
                    && matches!(
                        parsed.time_period.as_deref(),
                        Some(
                            "today"
                                | "yesterday"
                                | "tomorrow"
                                | "last7Days"
                                | "thisMonth"
                                | "lastMonth"
                                | "nextMonth"
                                | "thisWeek"
                                | "lastWeek"
                                | "nextWeek"
                        )
                    ) =>
            {
                1
            }
            _ => return false,
        };
        if rule.formulas.len() != count {
            return false;
        }
        let Some(origin) = rule.origin() else {
            return false;
        };
        for text in &rule.formulas {
            let Ok(formula) = FormulaText::new(ExcelText::from_utf16_code_units(
                text.encode_utf16().collect(),
            )) else {
                return false;
            };
            if !crate::actions::sort_formula_references_supported(host, &formula, origin, true)
                || calc_engine::relocate_formula_losslessly(host.model(), &formula, origin, origin)
                    .is_none()
            {
                return false;
            }
        }
    }
    true
}
fn permute_conditional_rows(
    host: &HostState,
    data: GridArea,
    rows: &BTreeMap<u32, u32>,
    edits: &mut Vec<CellEdit>,
) -> Result<(), CopyRefusal> {
    let original = host.model().definitions().conditional_rules(data.sheet());
    if original.is_empty()
        || !original
            .iter()
            .any(|r| r.areas.iter().any(|a| a.intersection(data).is_some()))
    {
        return Ok(());
    }
    if !conditional_sort_supported(host, data.sheet(), Some(data)) {
        return Err(refusal(
            "Sorting unread or statistical conditional rules is unavailable (dc-971p)",
        ));
    }
    let mut ordered: Vec<_> = original.iter().collect();
    ordered.sort_by_key(|r| r.priority);
    let mut rules = Vec::new();
    let mut fragments = 0usize;
    for rule in ordered {
        if calc_doc::conditional_rule(rule).is_ok_and(|parsed| compares_its_range(&parsed)) {
            rules.push(rule.clone());
            continue;
        }
        let origin = rule.origin().unwrap();
        let mut outside = Vec::new();
        for area in &rule.areas {
            let pieces = subtract(*area, data);
            fragments = fragments.saturating_add(pieces.len());
            if fragments > crate::COPY_LIMIT as usize {
                return Err(refusal(
                    "This sort would produce too many conditional-format fragments (dc-971p)",
                ));
            }
            outside.extend(pieces);
        }
        let outside = merge(outside);
        let mut target = Vec::new();
        if !outside.is_empty() {
            target.push((outside, false));
        }
        for area in &rule.areas {
            if let Some(intersection) = area.intersection(data) {
                fragments = fragments.saturating_add(intersection.row_count() as usize);
                if fragments > crate::COPY_LIMIT as usize {
                    return Err(refusal(
                        "This sort would produce too many conditional-format fragments (dc-971p)",
                    ));
                }
                for source in intersection.first().row()..=intersection.last().row() {
                    let row = *rows.get(&source).ok_or_else(|| {
                        refusal("The sort permutation omits a conditional-format row")
                    })?;
                    target.push((
                        vec![
                            GridArea::new(
                                CellKey::new(data.sheet(), row, intersection.first().column())
                                    .unwrap(),
                                CellKey::new(data.sheet(), row, intersection.last().column())
                                    .unwrap(),
                            )
                            .unwrap(),
                        ],
                        true,
                    ));
                    if rules.len() + target.len() > 1024 {
                        return Err(refusal(
                            "This sort would exceed 1,024 conditional rules (dc-971p)",
                        ));
                    }
                }
            }
        }
        if fragments > crate::COPY_LIMIT as usize || rules.len() + target.len() > 1024 {
            return Err(refusal(
                "This sort would exceed the conditional-format fragment limit (dc-971p)",
            ));
        }
        for (areas, copied) in target {
            let mut next = rule.clone();
            next.areas = areas;
            let at = next.origin().unwrap();
            rule_texts(&mut next, |text| {
                let formula = FormulaText::new(ExcelText::from_utf16_code_units(
                    text.encode_utf16().collect(),
                ))
                .map_err(|_| CopyRefusal::Unrelocatable { at: origin })?;
                calc_engine::relocate_formula_losslessly(host.model(), &formula, origin, at)
                    .map(|f| f.text().to_string_lossy())
                    .ok_or_else(|| {
                        refusal("A conditional-format reference would be lost by sorting (dc-971p)")
                    })
            })?;
            if copied {
                next = calc_doc::copied_conditional_source(&next).map_err(|_| {
                    refusal("The conditional source cannot follow this sort (dc-971p)")
                })?;
            }
            next.authored = true;
            rules.push(next);
        }
    }
    for (index, rule) in rules.iter_mut().enumerate() {
        rule.priority = index as i64 + 1;
    }
    if rules != original {
        edits.push(CellEdit::ConditionalRules {
            sheet: data.sheet(),
            rules,
        });
    }
    Ok(())
}
