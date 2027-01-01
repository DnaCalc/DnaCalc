//! Rectangular cell insertion/deletion. Sparse inputs and styles use the existing command route.
use crate::{CellEdit, HostState};
use calc_doc_model::value::{CellKey, ExcelText, GridArea, MAX_COLUMNS, MAX_ROWS};
use calc_doc_model::{CellInput, FormulaText};
use std::collections::{BTreeMap, BTreeSet};

const NOT_MODELLED: &str = "Shifting cells with merged, array, table, rule, chart, hidden or unloaded metadata is not modelled (dc-971p); nothing changed";

/// Prepares a single command. Rich layout metadata is refused before any edit is submitted.
pub fn shift_cell_edits(
    host: &HostState,
    area: GridArea,
    down: bool,
    insert: bool,
) -> Result<Vec<CellEdit>, String> {
    shift_cell_edits_from(host, area, down, insert, false)
}

/// [`shift_cell_edits`] with the choice of where inserted cells take their format from: the cells left of
/// or above (`from_after` false) or right of or below (`from_after` true) the inserted area.
pub(crate) fn shift_cell_edits_from(
    host: &HostState,
    area: GridArea,
    down: bool,
    insert: bool,
    from_after: bool,
) -> Result<Vec<CellEdit>, String> {
    prepare_shift(host, area, down, insert, from_after, None)
}

/// Shift a table row or column together with the caller's table definition edit.
pub(crate) fn shift_table_cells(
    host: &HostState,
    area: GridArea,
    table: &calc_doc_model::Table,
    down: bool,
    insert: bool,
) -> Result<Vec<CellEdit>, String> {
    prepare_shift(host, area, down, insert, false, Some(table))
}

fn prepare_shift(
    host: &HostState,
    area: GridArea,
    down: bool,
    insert: bool,
    from_after: bool,
    table: Option<&calc_doc_model::Table>,
) -> Result<Vec<CellEdit>, String> {
    let model = host.model();
    if model.sheet_by_id(area.sheet()).is_none() {
        return Err("The worksheet is unavailable".into());
    }
    let loaded = host.loaded().sheet(area.sheet());
    // A program's Insert or Delete has met Range.Insert/Delete's protection rule (guard_shift) already.
    let edit = match host.editor() {
        crate::Editor::Person => crate::ProtectedEdit::Shift { area, insert },
        crate::Editor::Program => crate::ProtectedEdit::Checked,
    };
    if host
        .protection_refuses(area.sheet(), edit)
        .unwrap_or(true)
    {
        return Err("Cell shifts on protected worksheets are unavailable (dc-971p)".into());
    }
    // Each new cell gets a format; a delete goes by the occupied cells, counted below.
    if table.is_none() && insert && area.cell_count() > 1_000_000 {
        return Err("Insert at most 1000000 cells at once".into());
    }
    let end = CellKey::new(
        area.sheet(),
        if down { MAX_ROWS } else { area.last().row() },
        if down {
            area.last().column()
        } else {
            MAX_COLUMNS
        },
    )
    .unwrap();
    let tail = GridArea::new(area.first(), end).unwrap();
    // A delete over a pivot's row label hides that item, an insert adds a calculated item (dc-8wp.16).
    if table.is_none()
        && let Some(prepared) = crate::pivot::prepare_item_by_shift(host, area, down, insert)
    {
        return prepared;
    }
    let pivots_checked = crate::pivot::cell_shift_beside_pivots(host, area, tail, down, table)?;
    // A new first row or column of a table is like the one after it, not like the header or the cells outside.
    let from_after = from_after || insert && table.is_some_and(|table| {
        if down {
            area.first().row() == table.area.first().row() + table.header_rows
        } else {
            area.first().column() == table.area.first().column()
        }
    });
    // Rules, merged areas, objects, links and notes go with the cells, whether a table's command moves them or
    // Range.Insert and Range.Delete (Excel 16.0.20729, ExcelQuestions4 of 25 December 2026).
    let rules = shifted_rules(host, area, down, insert, from_after)?;
    let merges = shifted_merges(&host.merged_areas(area.sheet()), area, tail, down, insert)?;
    // Whole tables under a table go down or up with its rows; its command moves their tables.
    let follows = |other: GridArea| table.is_some() && down && tail.contains(other.first()) && tail.contains(other.last());
    let objects = shifted_objects(host, area, tail, down, insert, pivots_checked)?;
    let edit = calc_fml::reference::StructuralEdit::ShiftCells { area, down, insert };
    // An array formula goes with its cells when they all move or all go (Excel 16.0.20729, engine case
    // creator-shift-anchor): `None` when only part of them does, and an area of its own when they stay together. A dynamic
    // one goes with its first cell, and what was entered where it reached in the file goes as any other entry.
    let moved_whole = |array: GridArea| -> Option<Option<GridArea>> {
        if !tail.contains(array.first()) || !tail.contains(array.last()) {
            return None;
        }
        match (edit.cell(array.first()), edit.cell(array.last())) {
            (Some(first), Some(last)) => GridArea::new(first, last).ok().map(Some),
            (None, None) => Some(None),
            _ => None,
        }
    };
    if model
            .layout()
            .blocks()
            .iter()
            .any(|b| b.anchor().is_some_and(|a| intersects(a, tail)))
        || model
            .definitions()
            .tables()
            .iter()
            .any(|t| table.is_none_or(|selected| selected.part != t.part) && intersects(t.area, tail) && !follows(t.area))
        || (model.definitions().arrays_meeting(tail))
            .any(|array| array.kind() == calc_doc_model::ArrayKind::Legacy && moved_whole(array.area()).is_none())
        || host.engine.standing_spills().any(|s| intersects(s.area(), tail) && !tail.contains(s.anchor()))
        || model.definitions().unloaded_in(tail).next().is_some()
        // The table command maintains its own filtered rows through a horizontal shift.
        || model
            .definitions()
            .hidden_rows(area.sheet(), tail.first().row(), tail.last().row())
            .any(|(row, why)| {
                // A row that was hidden by hand stays hidden where it is: only its cells move.
                why == calc_doc_model::RowHidden::Filtered && !table
                    .and_then(|table| table.filter.as_ref())
                    .is_some_and(|filter| filter.filtered_rows.contains(&row))
            })
    {
        return Err(NOT_MODELLED.into());
    }
    let mut positions: BTreeSet<CellKey> = model
        .cells(tail)
        .into_iter()
        .flatten()
        .map(|(at, _)| at)
        .collect();
    positions.extend(
        model
            .definitions()
            .cell_formats()
            .filter_map(|(at, _)| tail.contains(at).then_some(at)),
    );
    if let Some(sheet) = loaded {
        positions.extend(sheet.explicit_styles().filter_map(|(row, col, _)| {
            let mut at = CellKey::new(area.sheet(), row, col).ok()?;
            for axis in &host.axis_edits {
                at = calc_doc_model::moved_cell(*axis, at)?;
            }
            tail.contains(at).then_some(at)
        }));
    }
    // A table's own command moves as many cells as the table and what is under it have.
    if table.is_none() && positions.len() > 1_000_000 {
        return Err("Shift at most 1000000 occupied or styled cells at once".into());
    }
    if insert && positions.iter().any(|at| edit.cell(*at).is_none()) {
        return Err(crate::tables::says::OFF_THE_SHEET.into());
    }
    let of_table = table.is_some();
    // Move the sparse style plane through the same edit as the inputs. Resetting
    // the tail also shadows imported styles at their old coordinates.
    let mut table = (**host.styles()).clone();
    let source = crate::format_regions(host, tail)?;
    table.runs.assign(calc_doc_model::StyleRun {
        area: tail,
        format: 0,
    });
    let count = if down {
        area.last().row() - area.first().row() + 1
    } else {
        area.last().column() - area.first().column() + 1
    };
    for run in source {
        let start = if down {
            run.area.first().row()
        } else {
            run.area.first().column()
        };
        let end = if down {
            run.area.last().row()
        } else {
            run.area.last().column()
        };
        let cut = if down {
            area.last().row()
        } else {
            area.last().column()
        };
        let limit = if down { MAX_ROWS } else { MAX_COLUMNS };
        let (a, b) = if insert {
            (
                start.saturating_add(count),
                end.saturating_add(count).min(limit),
            )
        } else {
            (
                start.max(cut + 1).saturating_sub(count),
                end.saturating_sub(count),
            )
        };
        if (!insert && end <= cut) || a > b || a == 0 || a > limit {
            continue;
        }
        let first = CellKey::new(
            area.sheet(),
            if down { a } else { run.area.first().row() },
            if down { run.area.first().column() } else { a },
        )
        .unwrap();
        let last = CellKey::new(
            area.sheet(),
            if down { b } else { run.area.last().row() },
            if down { run.area.last().column() } else { b },
        )
        .unwrap();
        table.runs.assign(calc_doc_model::StyleRun {
            area: GridArea::new(first, last).unwrap(),
            format: run.format,
        });
    }
    let mut edits = vec![
        CellEdit::Styles(std::sync::Arc::new(table)),
        CellEdit::Clear { area: tail },
    ];
    edits.extend(rules);
    edits.extend(objects);
    edits.extend(merges.map(|areas| CellEdit::Merges { sheet: area.sheet(), areas }));
    let mut styles: BTreeMap<CellKey, Option<u32>> = BTreeMap::new();
    for at in positions {
        styles.insert(at, None);
        if let Some(to) = edit.cell(at) {
            styles.entry(to).or_insert(None);
        }
        // Inputs, including formulas outside the stripe, are rewritten together below.
        if model
            .cell(at)
            .is_some_and(|input| !matches!(input, CellInput::Formula(_)))
        {
            if let Some(to) = edit.cell(at) {
                edits.push(CellEdit::Set {
                    at: to,
                    input: model.cell(at).unwrap().clone(),
                });
            }
        }
    }
    if insert {
        for row in area.first().row()..=area.last().row() {
            for col in area.first().column()..=area.last().column() {
                let at = CellKey::new(area.sheet(), row, col).unwrap();
                let source = match (down, from_after) {
                    (true, false) => area
                        .first()
                        .row()
                        .checked_sub(1)
                        .filter(|r| *r > 0)
                        .and_then(|r| CellKey::new(area.sheet(), r, col).ok()),
                    (false, false) => area
                        .first()
                        .column()
                        .checked_sub(1)
                        .filter(|c| *c > 0)
                        .and_then(|c| CellKey::new(area.sheet(), row, c).ok()),
                    // A new first row or column of a table: the one that was first.
                    (true, true) if of_table => CellKey::new(area.sheet(), area.first().row(), col).ok(),
                    (false, true) if of_table => CellKey::new(area.sheet(), row, area.first().column()).ok(),
                    // The first cell past the inserted area, as it was before the shift.
                    (true, true) => CellKey::new(area.sheet(), area.last().row() + 1, col).ok(),
                    (false, true) => CellKey::new(area.sheet(), row, area.last().column() + 1).ok(),
                };
                styles.insert(at, Some(source.map_or(0, |at| host.cell_style(at))));
            }
        }
    }
    edits.extend(
        styles
            .into_iter()
            .map(|(at, format)| CellEdit::SetFormat { at, format }),
    );
    for sheet in model.sheets() {
        for (at, input) in model.sheet_cells(sheet.id()).into_iter().flatten() {
            let CellInput::Formula(formula) = input else {
                continue;
            };
            let Some(to) = edit.cell(at) else {
                continue;
            };
            let text = String::from_utf16(formula.text().utf16_code_units())
                .map_err(|_| "The formula cannot be rewritten")?;
            let rewritten = calc_engine::shift_formula(model, &text, at, area, down, insert, false)
                .map_err(str::to_owned)?;
            if let Some(array) = model.definitions().array(at) {
                let moved = match array.kind() {
                    calc_doc_model::ArrayKind::Legacy => moved_whole(array.area()).flatten(),
                    _ => tail.contains(at).then(|| moved_whole(host.array_extent(array)).flatten().unwrap_or(GridArea::cell(to))),
                };
                if moved.is_none() && rewritten.is_none() {
                    continue;
                }
                let text = rewritten.unwrap_or(text);
                let formula = FormulaText::with_form(ExcelText::from_utf16_code_units(text.encode_utf16().collect()), formula.form())
                    .map_err(|e| e.to_string())?;
                let array = moved.map_or_else(|| array.clone(), |area| calc_doc_model::ArrayFormula::new(area, array.kind()));
                edits.push(CellEdit::SetArray { array, formula });
                continue;
            }
            if tail.contains(at) || rewritten.is_some() {
                let input = rewritten
                    .map(|text| {
                        FormulaText::with_form(
                            ExcelText::from_utf16_code_units(text.encode_utf16().collect()),
                            formula.form(),
                        )
                        .map(CellInput::Formula)
                    })
                    .transpose()
                    .map_err(|e| e.to_string())?
                    .unwrap_or_else(|| input.clone());
                edits.push(CellEdit::Set { at: to, input });
            }
        }
    }
    // The looks of parts of a text go with it.
    let texts: BTreeMap<_, _> = model
        .definitions()
        .text_sources()
        .iter()
        .filter(|(at, _)| tail.contains(**at) && matches!(model.cell(**at), Some(CellInput::Text(_))))
        .filter_map(|(at, look)| Some((edit.cell(*at)?, look.clone())))
        .collect();
    if !texts.is_empty() {
        edits.push(CellEdit::TextSources(texts));
    }
    // A what-if table outside the shifted cells follows its input cell, or loses it.
    for held in model.definitions().data_tables().iter().filter(|held| held.area().sheet() == area.sheet()) {
        edits.extend(held.moved(Some, |at| edit.cell(at)).filter(|moved| moved != held).map(CellEdit::SetDataTable));
    }
    // A table's own command keeps its formulas itself.
    if !of_table {
        crate::tables::kept_formulas_follow(host, &[], &mut edits, |at, formula| {
            calc_engine::shift_formula(model, &formula.text().to_string_lossy(), at, area, down, insert, false).map_err(str::to_owned)
        })?;
    }
    for name in model.definitions().name_table().definitions() {
        let sheet = match name.scope {
            calc_doc_model::NameScope::Workbook => model.sheets()[0].id(),
            calc_doc_model::NameScope::Sheet(sheet) => sheet,
        };
        if let Some(formula) = calc_engine::shift_formula(
            model,
            &name.formula,
            CellKey::new(sheet, 1, 1).unwrap(),
            area,
            down,
            insert,
            true,
        )
        .map_err(str::to_owned)?
        {
            edits.push(CellEdit::SetName {
                name: name.name.clone(),
                scope: name.scope,
                formula: Some(formula),
            });
        }
    }
    Ok(edits)
}

/// The merged areas of the sheet after the shift, where one changes. One that stands whole on deleted cells goes; one
/// that the shift would tear stops it.
fn shifted_merges(merged: &[GridArea], area: GridArea, tail: GridArea, down: bool, insert: bool) -> Result<Option<Vec<GridArea>>, String> {
    if !merged.iter().any(|merge| intersects(*merge, tail)) {
        return Ok(None);
    }
    let edit = calc_fml::reference::StructuralEdit::ShiftCells { area, down, insert };
    let mut kept = Vec::with_capacity(merged.len());
    for &merge in merged {
        if !intersects(merge, tail) {
            kept.push(merge);
        } else if !insert && area.contains(merge.first()) && area.contains(merge.last()) {
        } else if !tail.contains(merge.first()) || !tail.contains(merge.last()) || !insert && intersects(merge, area) {
            return Err(crate::tables::says::TEARS_A_MERGE.into());
        } else {
            let moved = edit.cell(merge.first()).zip(edit.cell(merge.last()));
            let (first, last) = moved.ok_or(crate::tables::says::OFF_THE_SHEET)?;
            kept.push(GridArea::new(first, last).map_err(|_| NOT_MODELLED)?);
        }
    }
    Ok(Some(kept))
}

/// What a shift does to the charts, links and notes of the workbook, or why it can't: an object, a setting or
/// a reference that would have to follow the cells, in content the model does not hold.
fn shifted_objects(
    host: &HostState,
    area: GridArea,
    tail: GridArea,
    down: bool,
    insert: bool,
    pivots_checked: bool,
) -> Result<Vec<CellEdit>, String> {
    let (model, loaded) = (host.model(), host.loaded());
    let sheet = area.sheet();
    let refuse = |what: &str| Err(format!("Shifting these cells: {what} (dc-p1ef1.16); nothing changed"));
    if loaded.sheets().iter().any(|s| s.is_macro_sheet()) {
        return refuse("the formulas of a macro sheet may refer to them");
    }
    if loaded.defined_names_outside_model() != 0 {
        return refuse("the workbook has a name that belongs to no sheet");
    }
    if !pivots_checked && !loaded.sheet_reference_metadata_supported() && loaded.sheet_reference_metadata_supported_beside_pivots() {
        return refuse("a PivotTable's data can't be read");
    }
    let mut names: Vec<String> = [model, loaded.model()]
        .iter()
        .filter_map(|model| model.sheet_by_id(sheet))
        .map(|entry| entry.name().text().to_string_lossy())
        .collect();
    names.dedup();
    for other in loaded.sheets().iter().filter(|other| model.sheet_by_id(other.id()).is_some()) {
        if let Some(what) = loaded.unread_cell_reference(other.id(), &names) {
            return refuse(&format!("{what} on another place refers to the sheet"));
        }
    }
    if let Some(what) = loaded.unread_workbook_sheet_reference(&names) {
        return refuse(&format!("{what} refers to the sheet"));
    }
    if !loaded.table_position_metadata_supported(sheet) {
        return refuse("a table's definition can't be read");
    }
    let Some(places) = loaded.sheet_places(sheet) else {
        return refuse("the sheet has drawings or settings that could not be read");
    };
    if objects_outside_model(host, sheet, &places).iter().any(|at| tail.contains(at.first())) {
        return refuse("a picture, shape, chart or control stands on cells that would move");
    }
    if host.current_areas(sheet, &places.settings).iter().any(|at| intersects(*at, tail)) {
        return refuse("a setting such as a sparkline or a data bar covers cells that would move");
    }
    let definitions = model.definitions();
    let axis = shift_edit(area, down, insert)?;
    let carried = |anchor: &calc_doc_model::ChartAnchor, edit_as: Option<&str>| carried(anchor, edit_as, tail, axis);
    if definitions.auto_filter(sheet).is_some_and(|filter| intersects(filter.area, tail)) {
        return refuse("a filtered range is among the cells that would move");
    }
    if definitions.scenarios(sheet).is_some() {
        return refuse("the sheet has scenarios");
    }
    let origin = CellKey::new(sheet, 1, 1).expect("the first cell of a sheet");
    let shifted = |text: &str| calc_engine::shift_formula(model, text, origin, area, down, insert, false).map_err(str::to_owned);
    for text in definitions.all_sparklines().flat_map(|(_, groups)| groups)
        .flat_map(|group| group.dates.iter().chain(group.sparklines.iter().map(|sparkline| &sparkline.data)))
    {
        if shifted(text)?.is_some() {
            return refuse("a sparkline shows cells that would move");
        }
    }
    let mut edits = Vec::new();
    let mut shapes = definitions.shapes(sheet).to_vec();
    let mut changed = false;
    for shape in shapes.iter_mut().filter(|shape| shape.kept.is_none()) {
        let edit_as = shape.edit_as.clone();
        let anchor = if shape.made {
            carried(&shape.anchor, edit_as.as_deref())
        } else {
            crate::shapes::carried_anchor(host, sheet, &shape.anchor, edit_as.as_deref(), |now| carried(now, edit_as.as_deref()))
                .map_err(|why| format!("Shifting these cells: {why} (dc-p1ef1.16); nothing changed"))?
        };
        if let Some(anchor) = anchor {
            shape.anchor = anchor;
            changed = true;
        }
    }
    if changed {
        edits.push(CellEdit::Shapes { sheet, shapes: shapes.clone() });
    }
    for (on, held) in definitions.all_shapes().filter(|(_, held)| held.iter().any(calc_doc_model::Shape::shows_a_cell)) {
        let mut held = if on == sheet { shapes.clone() } else { held.to_vec() };
        let mut changed = false;
        for shape in &mut held {
            // The stored text of a shape from the file still means the cells before the rows or columns moved.
            let stored = !shape.made && !host.axis_edits.is_empty();
            if stored {
                let mut others = shape.clone();
                others.current_text_links_mut().into_iter().for_each(String::clear);
                for text in others.text_links_mut().into_iter().filter(|text| !text.is_empty()) {
                    if shifted(text)?.is_some() {
                        return refuse("a shape shows them after rows or columns were inserted or deleted; save and reopen first");
                    }
                }
            }
            for text in if stored { shape.current_text_links_mut() } else { shape.text_links_mut() } {
                if let Some(moved) = shifted(text)? {
                    *text = moved;
                    changed = true;
                }
            }
        }
        if changed {
            edits.push(CellEdit::Shapes { sheet: on, shapes: held });
        }
    }
    edits.extend(shifted_charts(host, area, tail, down, insert)?);
    // The rules and sparklines in the worksheets' extension lists, beyond the validation rules the model has.
    let known: BTreeSet<String> = definitions.all_validations().flat_map(|(_, rules)| rules).flat_map(|rule| rule.formula1.iter().chain(&rule.formula2)).cloned().collect();
    let Some(references) = loaded.extension_references() else {
        return refuse("a worksheet's settings could not be read");
    };
    for text in references.iter().filter(|text| !known.contains(*text) && calc_doc::names_a_sheet(text, &names)) {
        // A relative reference means other cells for each cell of the rule.
        if !matches!(calc_engine::shift_formula(model, text, origin, area, down, insert, true), Ok(None)) {
            return refuse("a rule or a sparkline refers to cells that would move");
        }
    }
    let edit = calc_fml::reference::StructuralEdit::ShiftCells { area, down, insert };
    let review = host.sheet_review(sheet);
    if !review.unsupported.is_empty() && review.links.iter().map(|link| link.area).chain(review.notes.iter().map(|note| GridArea::cell(note.at))).any(|at| intersects(at, tail)) {
        return refuse("links or notes among them can't be read in full");
    }
    // A note or a link stands on its cell also where that is empty.
    if insert && review.links.iter().map(|link| link.area.last()).chain(review.notes.iter().map(|note| note.at))
        .any(|at| tail.contains(at) && edit.cell(at).is_none())
    {
        return Err(crate::tables::says::OFF_THE_SHEET.into());
    }
    if review.links.iter().any(|link| intersects(link.area, tail)) {
        let mut links = Vec::with_capacity(review.links.len());
        for link in &review.links {
            if !intersects(link.area, tail) {
                links.push(link.clone());
                continue;
            }
            let pieces = shifted_area(link.area, area, down, insert, false);
            // New cells carry no link, as they carry no text.
            if link.area.cell_count() == 1 {
                if let Some(at) = edit.cell(link.area.first()) {
                    links.push(calc_doc_model::ReviewLink { area: GridArea::cell(at), ..link.clone() });
                }
            } else if let [piece] = &pieces[..] {
                links.push(calc_doc_model::ReviewLink { area: piece.area, ..link.clone() });
            } else {
                return refuse("a link covers some of them and other cells");
            }
        }
        if loaded.check_sorted_links(model, sheet, &links).is_err() {
            return refuse("their links can't be read in full");
        }
        edits.push(CellEdit::ReviewLinks { sheet, links });
    }
    if review.notes.iter().any(|note| tail.contains(note.at)) {
        if host.axis_edits.iter().any(|e| e.sheet() == sheet) {
            return refuse("notes stand on them after rows or columns were inserted or deleted; save and reopen first");
        }
        let notes: Vec<_> = review.notes.iter()
            .filter_map(|note| {
                let at = if tail.contains(note.at) { edit.cell(note.at)? } else { note.at };
                Some(calc_doc_model::ReviewNote { at, ..note.clone() })
            })
            .collect();
        if loaded.check_sorted_note_shapes(sheet, &notes).is_err() {
            return refuse("their notes can't be read in full");
        }
        edits.push(CellEdit::ReviewNotes { sheet, notes });
    }
    Ok(edits)
}

/// The cells under the file's own objects that the model doesn't hold, such as slicers and controls: they have no place
/// that could move.
pub(crate) fn objects_outside_model(host: &HostState, sheet: calc_doc_model::value::SheetId, places: &calc_doc::SheetPlaces) -> Vec<GridArea> {
    let mut unknown = places.objects.clone();
    let stored = host.loaded().model().definitions();
    for anchor in stored.shapes(sheet).iter().filter(|shape| shape.kept.is_none()).map(|shape| &shape.anchor)
        .chain(stored.charts(sheet).iter().map(|chart| &chart.anchor))
    {
        if let Some(under) = anchor_area(sheet, anchor)
            && let Some(at) = unknown.iter().position(|&(top, left, _, _)| (top, left) == (under.first().row(), under.first().column()))
        {
            unknown.swap_remove(at);
        }
    }
    host.current_areas(sheet, &unknown)
}

/// Excel moves an object along in a sort that lies within one row of the sorted cells (one column in a sort `across`); a
/// larger one can't follow its rows, and stays.
pub(crate) fn on_one_line(object: GridArea, data: GridArea, across: bool) -> bool {
    (if across { object.column_count() } else { object.row_count() }) == 1 && data.contains(object.first()) && data.contains(object.last())
}

/// The shapes and charts that go along when the rows of `data` (its columns in a sort `across`) go where `lines` says.
pub(crate) fn sorted_objects(
    host: &HostState,
    data: GridArea,
    lines: &std::collections::BTreeMap<u32, u32>,
    across: bool,
) -> Result<Vec<CellEdit>, String> {
    let sheet = data.sheet();
    let carry = |anchor: &calc_doc_model::ChartAnchor, edit_as: Option<&str>| {
        // One that is stored by its corner and size covers the same cells as one with two corners.
        let corners = match anchor {
            calc_doc_model::ChartAnchor::OneCell { .. } => {
                let (left, top, width, height) = host.anchor_rectangle(sheet, anchor);
                &host.rectangle_anchor(sheet, [left, top, width, height])
            }
            _ => anchor,
        };
        let under = anchor_area(sheet, corners).filter(|under| edit_as != Some("absolute") && on_one_line(*under, data, across))?;
        let was = if across { under.first().column() } else { under.first().row() };
        let now = *lines.get(&was).filter(|now| **now != was)?;
        let put = |point: &mut calc_doc_model::DrawingPoint| if across { point.column = now - 1 } else { point.row = now - 1 };
        let mut moved = anchor.clone();
        match &mut moved {
            calc_doc_model::ChartAnchor::TwoCell { from, to } => { put(from); put(to) }
            calc_doc_model::ChartAnchor::OneCell { from, .. } => put(from),
            calc_doc_model::ChartAnchor::Absolute { .. } => {}
        }
        Some(moved)
    };
    let placed = |anchor: &calc_doc_model::ChartAnchor, edit_as: Option<&str>, made: bool| {
        if made {
            return Ok(carry(anchor, edit_as));
        }
        crate::shapes::carried_anchor(host, sheet, anchor, edit_as, |now| carry(now, edit_as))
            .map_err(|why| format!("Sorting these cells: {why} (dc-971p); nothing changed"))
    };
    let definitions = host.model().definitions();
    let mut edits = Vec::new();
    let mut shapes = definitions.shapes(sheet).to_vec();
    for shape in shapes.iter_mut().filter(|shape| shape.kept.is_none()) {
        if let Some(anchor) = placed(&shape.anchor, shape.edit_as.as_deref(), shape.made)? {
            shape.anchor = anchor;
        }
    }
    if shapes != definitions.shapes(sheet) {
        edits.push(CellEdit::Shapes { sheet, shapes });
    }
    let mut charts = definitions.charts(sheet).to_vec();
    for chart in &mut charts {
        if let Some(anchor) = placed(&chart.anchor, chart.edit_as.as_deref(), chart.made)? {
            chart.anchor = anchor;
        }
    }
    if charts != definitions.charts(sheet) {
        edits.push(CellEdit::Charts { sheet, charts });
    }
    // What a scenario changes goes with its row (Excel 16.0.20729, 1 January 2027).
    if let Some(held) = definitions.scenarios(sheet) {
        let mut records = held.clone();
        for input in records.entries.iter_mut().flat_map(|entry| &mut entry.inputs).filter(|input| data.contains(input.at)) {
            let (row, column) = (input.at.row(), input.at.column());
            if let Some(now) = lines.get(if across { &column } else { &row }) {
                let (row, column) = if across { (row, *now) } else { (*now, column) };
                input.at = CellKey::new(sheet, row, column).map_err(|error| format!("{error:?}"))?;
            }
        }
        if records != *held {
            edits.push(CellEdit::Scenarios { sheet, records: Some(records) });
        }
    }
    Ok(edits)
}

/// The rows or columns that the shift of `area` adds or takes away under the objects that go with it.
fn shift_edit(area: GridArea, down: bool, insert: bool) -> Result<calc_doc_model::AxisEdit, String> {
    let (first, last) = (area.first(), area.last());
    calc_doc_model::AxisEdit::new(
        area.sheet(),
        if down { calc_doc_model::Axis::Rows } else { calc_doc_model::Axis::Columns },
        if insert { calc_doc_model::AxisChange::Insert } else { calc_doc_model::AxisChange::Delete },
        if down { first.row() } else { first.column() },
        if down { last.row() - first.row() + 1 } else { last.column() - first.column() + 1 },
    ).map_err(|error| format!("{error:?}"))
}

/// Where an object goes with the cell under its top left corner, also where it reaches past the moving cells (Excel
/// 16.0.20625); `None` where it stays.
fn carried(
    anchor: &calc_doc_model::ChartAnchor,
    edit_as: Option<&str>,
    tail: GridArea,
    axis: calc_doc_model::AxisEdit,
) -> Option<calc_doc_model::ChartAnchor> {
    let at = anchor_area(tail.sheet(), anchor)?;
    tail.contains(at.first()).then(|| calc_doc_model::moved_anchor(axis, anchor, edit_as))?.filter(|moved| moved != anchor)
}

/// The charts whose cells or whose frame go with the shifted cells.
fn shifted_charts(host: &HostState, area: GridArea, tail: GridArea, down: bool, insert: bool) -> Result<Vec<CellEdit>, String> {
    let model = host.model();
    let definitions = model.definitions();
    let sheet = area.sheet();
    let refuse = |why: &str| Err(format!("Shifting these cells: {why} (dc-p1ef1.16); nothing changed"));
    let axis = shift_edit(area, down, insert)?;
    let carried = |anchor: &calc_doc_model::ChartAnchor, edit_as: Option<&str>| carried(anchor, edit_as, tail, axis);
    let origin = CellKey::new(sheet, 1, 1).expect("the first cell of a sheet");
    let shifted = |text: &str| calc_engine::shift_formula(model, text, origin, area, down, insert, false).map_err(str::to_owned);
    let mut edits = Vec::new();
    for (on, charts) in definitions.all_charts() {
        let mut charts = charts.to_vec();
        let mut changed = false;
        for chart in &mut charts {
            let made = chart.made;
            if on == sheet {
                let edit_as = chart.edit_as.clone();
                let anchor = if made {
                    carried(&chart.anchor, edit_as.as_deref())
                } else {
                    crate::shapes::carried_anchor(host, sheet, &chart.anchor, edit_as.as_deref(), |now| carried(now, edit_as.as_deref()))
                        .map_err(|why| format!("Shifting these cells: {why} (dc-p1ef1.16); nothing changed"))?
                };
                if let Some(anchor) = anchor {
                    chart.anchor = anchor;
                    changed = true;
                }
            }
            let mut now = host.current_chart(on, chart).into_owned();
            let mut follows = false;
            for formula in now.formulas_mut() {
                if let Some(text) = shifted(formula)? {
                    *formula = text;
                    follows = true;
                }
            }
            if follows {
                *chart = now;
                changed = true;
            }
        }
        if changed {
            edits.push(CellEdit::Charts { sheet: on, charts });
        }
    }
    let Some(references) = crate::chart::unheld_references(host) else {
        return refuse("a chart could not be read");
    };
    for text in &references {
        if !matches!(shifted(text), Ok(None)) {
            return refuse("a chart that isn't read in full shows cells that would move");
        }
    }
    Ok(edits)
}

/// The cells under an object that moves with them.
fn anchor_area(sheet: calc_doc_model::value::SheetId, anchor: &calc_doc_model::ChartAnchor) -> Option<GridArea> {
    let cell = |point: &calc_doc_model::DrawingPoint| CellKey::new(sheet, point.row + 1, point.column + 1).ok();
    match anchor {
        calc_doc_model::ChartAnchor::TwoCell { from, to } => GridArea::new(cell(from)?, cell(to)?).ok(),
        calc_doc_model::ChartAnchor::OneCell { from, .. } => cell(from).map(GridArea::cell),
        calc_doc_model::ChartAnchor::Absolute { .. } => None,
    }
}

/// The part of a rule that keeps one text through a shift: one of its cells before the shift, where that cell stands
/// after it, and the area that the part covers then.
struct Piece {
    was: CellKey,
    now: CellKey,
    area: GridArea,
}

/// Where the cells of `source` stand after the shift of `area`. Inserted cells are like the ones before them, or after
/// them with `from_after`. A source that reaches past the shifted rows or columns comes apart at the shift (Excel
/// 16.0.20625, dc-2cy35).
fn shifted_area(source: GridArea, area: GridArea, down: bool, insert: bool, from_after: bool) -> Vec<Piece> {
    let limit = if down { MAX_ROWS } else { MAX_COLUMNS };
    let line = |at: CellKey| if down { at.row() } else { at.column() };
    let key = |at: CellKey, line: u32| {
        if down { CellKey::new(at.sheet(), line, at.column()) } else { CellKey::new(at.sheet(), at.row(), line) }.expect("a cell of the sheet")
    };
    let span = |of: GridArea, first: u32, last: u32| GridArea::new(key(of.first(), first), key(of.last(), last)).expect("an area of the sheet");
    let still = |area: GridArea| Piece { was: area.first(), now: area.first(), area };
    let (edge, end) = (line(area.first()), line(area.last()));
    let count = end - edge + 1;
    let (top, bottom) = (line(source.first()), line(source.last()));
    let inherits = insert && if from_after { (top..=bottom).contains(&edge) } else { (top..=bottom).contains(&(edge - 1)) };
    let Some(inside) = source.intersection(span(area, 1, limit)).filter(|_| bottom >= edge || inherits) else {
        return vec![still(source)];
    };
    let mut pieces = Vec::new();
    let mut moving = inside;
    if inside != source && top < edge {
        pieces.push(still(span(source, top, bottom.min(edge - 1))));
        if bottom < edge {
            // Only the new cells are added to what stands before them.
            moving = span(inside, edge - 1, edge - 1);
            pieces.push(Piece { was: moving.first(), now: moving.first(), area: span(inside, edge, end) });
            return pieces;
        }
        moving = span(inside, edge, bottom);
    }
    let (top, bottom) = (line(moving.first()), line(moving.last()));
    let moved = if insert {
        let now = if top >= edge { top + count } else { top };
        let first = if top == edge && inherits { edge } else { now };
        (first <= limit && now <= limit).then_some((top, now, first, if bottom >= edge || inherits { bottom.saturating_add(count).min(limit) } else { bottom }))
    } else {
        let was = if (edge..=end).contains(&top) { end + 1 } else { top };
        let first = if top > end { top - count } else { top.min(edge) };
        let last = if bottom > end { bottom - count } else { bottom.min(edge - 1) };
        (first <= last).then_some((was, first, first, last))
    };
    pieces.extend(moved.map(|(was, now, first, last)| Piece {
        was: key(moving.first(), was),
        now: key(moving.first(), now),
        area: span(moving, first, last),
    }));
    let beside = if pieces.first().is_some_and(|piece| piece.now == source.first() && piece.area != inside) && line(source.first()) < edge {
        span(source, edge, line(source.last()))
    } else {
        source
    };
    pieces.extend(crate::copy_metadata::subtract(beside, span(area, 1, limit)).into_iter().map(still));
    pieces
}

/// Whether a rule's `texts` at `from` say what `own` say at `to`.
fn agree(texts: &[String], from: CellKey, own: &[String], to: CellKey, relocated: &impl Fn(&str, CellKey, CellKey) -> Result<String, String>) -> Result<bool, String> {
    for (text, own) in texts.iter().zip(own) {
        if relocated(text, from, to)? != *own {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Where the cell that stands at `at` after the shift of `area` stood before it, and where that one stands now. A new
/// cell is like the one before it, or after it with `from_after`.
fn stood_at(at: CellKey, area: GridArea, down: bool, insert: bool, from_after: bool) -> (CellKey, CellKey) {
    let (line, across) = if down { (at.row(), at.column()) } else { (at.column(), at.row()) };
    let (edge, end, sides) = if down {
        (area.first().row(), area.last().row(), area.first().column()..=area.last().column())
    } else {
        (area.first().column(), area.last().column(), area.first().row()..=area.last().row())
    };
    if at.sheet() != area.sheet() || line < edge || !sides.contains(&across) {
        return (at, at);
    }
    let count = end - edge + 1;
    let key = |line: u32| if down { CellKey::new(at.sheet(), line, across) } else { CellKey::new(at.sheet(), across, line) }.unwrap_or(at);
    match insert {
        true if line > end => (key(line - count), at),
        true if from_after || edge == 1 => (key(edge), key(end + 1)),
        true => (key(edge - 1), key(edge - 1)),
        false => (key(line + count), at),
    }
}

/// `piece`, an area after the shift of `area`, in the part before the shift, with new cells that are like it, and the
/// part that moved.
fn parts_of_piece(piece: GridArea, area: GridArea, down: bool, insert: bool, from_after: bool) -> Vec<GridArea> {
    let (from, to) = (piece.first(), piece.last());
    let line = |at: CellKey| if down { at.row() } else { at.column() };
    let moved = if insert && !from_after { line(area.last()) + 1 } else { line(area.first()) };
    let beside = if down {
        to.column() < area.first().column() || from.column() > area.last().column()
    } else {
        to.row() < area.first().row() || from.row() > area.last().row()
    };
    if beside || piece.sheet() != area.sheet() || !(line(from) + 1..=line(to)).contains(&moved) {
        return vec![piece];
    }
    let cell = |row, column| CellKey::new(piece.sheet(), row, column).expect("a cell of the piece");
    let (before, after) = if down {
        (cell(moved - 1, to.column()), cell(moved, from.column()))
    } else {
        (cell(to.row(), moved - 1), cell(from.row(), moved))
    };
    vec![GridArea::new(from, before).expect("the part before"), GridArea::new(after, to).expect("the part after")]
}

/// The data validation and conditional formats of every worksheet after the shift. A rule comes apart only where its own
/// cells do, and each part reads on from its first cell (Excel 16.0.20625, 25 December 2026, table-edges.tsv).
fn shifted_rules(host: &HostState, area: GridArea, down: bool, insert: bool, from_after: bool) -> Result<Vec<CellEdit>, String> {
    let model = host.model();
    let formula = |text: &str| {
        FormulaText::new(ExcelText::from_utf16_code_units(text.encode_utf16().collect())).map_err(|error| error.to_string())
    };
    let relocated = |text: &str, from: CellKey, to: CellKey| -> Result<String, String> {
        if from == to {
            return Ok(text.to_owned());
        }
        let moved = calc_engine::relocate_formula(model, &formula(text)?, from, to).ok_or("A rule's formula cannot be moved")?;
        Ok(moved.text().to_string_lossy().trim_start_matches('=').to_owned())
    };
    // The areas and texts of a rule with `areas` and `texts`, one entry for each rule it becomes.
    let shifted = |sheet: calc_doc_model::value::SheetId, areas: &[GridArea], texts: &[String]| -> Result<Vec<(Vec<GridArea>, Vec<String>)>, String> {
        let Some(origin) = areas.first().map(|area| area.first()) else { return Ok(Vec::new()) };
        let pieces: Vec<Piece> = if sheet == area.sheet() {
            areas.iter().flat_map(|&source| shifted_area(source, area, down, insert, from_after)).collect()
        } else {
            areas.iter().map(|&area| Piece { was: area.first(), now: area.first(), area }).collect()
        };
        // The texts of the cell that stands at `was` before the shift and at `now` after it, as they read at `at`.
        let texts_at = |was: CellKey, now: CellKey, at: CellKey| texts.iter().map(|text| {
            let text = relocated(text, origin, was)?;
            let rewritten = calc_engine::shift_formula(model, &text, was, area, down, insert, false).map_err(str::to_owned)?;
            let text = rewritten.map_or(text, |text| text.trim_start_matches('=').to_owned());
            relocated(&text, now, at)
        }).collect::<Result<Vec<String>, String>>();
        let mut split: Vec<(GridArea, Vec<String>)> = Vec::new();
        for piece in pieces {
            let mut whole = Vec::new();
            for part in if sheet == area.sheet() { parts_of_piece(piece.area, area, down, insert, from_after) } else { vec![piece.area] } {
                let at = part.first();
                let (was, now) = if at == piece.area.first() { (piece.was, piece.now) } else { stood_at(at, area, down, insert, from_after) };
                let own = texts_at(was, now, at)?;
                whole.push((part, own));
            }
            if let [(first, held), (second, own)] = &whole[..] && agree(held, first.first(), own, second.first(), &relocated)? {
                whole = vec![(piece.area, held.clone())];
            }
            split.extend(whole);
        }
        let mut out: Vec<(Vec<GridArea>, Vec<String>)> = Vec::new();
        for (part, own) in split {
            let mut same = None;
            for (index, (areas, texts)) in out.iter().enumerate() {
                if agree(texts, areas[0].first(), &own, part.first(), &relocated)? {
                    same = Some(index);
                    break;
                }
            }
            match same {
                Some(index) => out[index].0.push(part),
                None => out.push((vec![part], own)),
            }
        }
        Ok(out)
    };
    let mut edits = Vec::new();
    for (sheet, rules) in model.definitions().all_validations() {
        let mut next = Vec::with_capacity(rules.len());
        for rule in rules {
            let areas = crate::copy_metadata::areas(rule, sheet);
            if areas.len() != rule.areas.len() {
                return Err(NOT_MODELLED.into());
            }
            let texts: Vec<String> = rule.formula1.iter().chain(&rule.formula2).cloned().collect();
            for (areas, texts) in shifted(sheet, &areas, &texts)? {
                let mut rule = rule.clone();
                rule.areas = crate::copy_metadata::tuples(&areas);
                for (slot, text) in rule.formula1.iter_mut().chain(&mut rule.formula2).zip(texts) {
                    *slot = text;
                }
                next.push(rule);
            }
        }
        if next != rules {
            edits.push(CellEdit::Validations { sheet, rules: next });
        }
    }
    for (sheet, rules) in model.definitions().all_conditional_rules() {
        if !rules.is_empty() && host.loaded().sheet(sheet).is_some_and(|s| s.conditional_formats().iter().any(|format| format.unread_container)) {
            return Err(NOT_MODELLED.into());
        }
        let mut next = Vec::with_capacity(rules.len());
        for rule in rules {
            let texts: Vec<String> = rule.formulas.iter().chain(&rule.threshold_formulas).cloned().collect();
            let mut parts = shifted(sheet, &rule.areas, &texts)?;
            let unchanged = matches!(&parts[..], [(areas, own)] if *areas == rule.areas && *own == texts);
            if unchanged {
                next.push(rule.clone());
                continue;
            }
            let parsed = calc_doc::conditional_rule(rule).map_err(|_| NOT_MODELLED)?;
            // A color scale or a top ten counts over all of its cells, and an extension record has its own copy.
            if parsed.has_unheld_extension() || parts.len() > 1 && !rule.threshold_formulas.is_empty() {
                return Err(NOT_MODELLED.into());
            }
            for (areas, mut texts) in parts.drain(..) {
                let mut rule = rule.clone();
                rule.areas = areas;
                rule.threshold_formulas = texts.split_off(rule.formulas.len());
                rule.formulas = texts;
                next.push(rule);
            }
        }
        if next != rules {
            edits.push(CellEdit::ConditionalRules { sheet, rules: next });
        }
    }
    Ok(edits)
}

/// The place of `other`, which stands whole under the first row of `area`, after its rows are inserted or deleted.
pub(crate) fn moved_rows(other: GridArea, area: GridArea, insert: bool) -> Result<GridArea, String> {
    let count = area.row_count();
    let to = |at: CellKey| {
        let row = if insert { at.row().checked_add(count) } else { at.row().checked_sub(count) };
        row.and_then(|row| CellKey::new(at.sheet(), row, at.column()).ok()).ok_or("There is no room to move the cells below")
    };
    if !insert && other.first().row() <= area.last().row() {
        return Err(NOT_MODELLED.into());
    }
    GridArea::new(to(other.first())?, to(other.last())?).map_err(|_| NOT_MODELLED.into())
}

fn intersects(a: GridArea, b: GridArea) -> bool {
    a.sheet() == b.sheet()
        && a.first().row() <= b.last().row()
        && b.first().row() <= a.last().row()
        && a.first().column() <= b.last().column()
        && b.first().column() <= a.last().column()
}
