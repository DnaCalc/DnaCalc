//! Structural edits (L3, dc-m3u): the formula rewriter the model applies them with, and the
//! engine's share of them.
//!
//! [`ReferenceRewriter`] is the [`calc_doc_model::FormulaRewriter`] that
//! [`calc_doc_model::ModelRoot::apply_structural`] rewrites every formula and defined name with:
//! CalcFml's [`calc_fml::reference::transform_formula`] over the sheets of the root before the
//! edit. [`crate::prepare_edit`] stages a structural batch as a move of every formula node's
//! anchor (or its removal, when the edit deletes its cell or sheet), and [`crate::commit_edit`]
//! moves the nodes and their published results, keeps their IDs, and leaves every node unbound
//! and pending: the next recalculation binds each formula's rewritten text and calculates it.
//! Nothing of the graph is patched in place; that refinement (ceng-m4.1's) is not done.
//!
//! [`relocate_formula`] is the text a copy of a formula cell writes in another cell, and
//! [`move_references`] the text a move (cut and paste) of cells leaves a formula with (dc-09v).


use crate::read::SnapshotCatalog;
use calc_doc_model::{
    Axis, AxisChange, AxisEdit, FormulaRewriter, FormulaText, ModelRoot, NameScope, StructuralChange,
};
use calc_fml::reference::{
    EditAxis, ReferenceNotation, StructuralEdit, convert_notation, transform_formula,
    transform_name,
};
use calc_value::{CellKey, ExcelText, GridArea, SheetId};
use std::collections::BTreeSet;

/// The formula rewriter of structural edits: CalcFml's reference transform over the root before
/// the edit.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReferenceRewriter;

fn fml_edit(root: &ModelRoot, change: &StructuralChange) -> StructuralEdit {
    match change {
        StructuralChange::Axis(edit) => {
            let axis = match edit.axis() {
                Axis::Rows => EditAxis::Rows,
                Axis::Columns => EditAxis::Columns,
            };
            match edit.change() {
                AxisChange::Insert => StructuralEdit::Insert {
                    sheet: edit.sheet(),
                    axis,
                    first: edit.first(),
                    count: edit.count(),
                },
                AxisChange::Delete => StructuralEdit::Delete {
                    sheet: edit.sheet(),
                    axis,
                    first: edit.first(),
                    count: edit.count(),
                },
            }
        }
        StructuralChange::RenameSheet { sheet, name } => StructuralEdit::RenameSheet {
            sheet: *sheet,
            name: name.text().to_string_lossy(),
        },
        StructuralChange::MoveSheet { sheet, to } => StructuralEdit::MoveSheet {
            sheet: *sheet,
            order: root
                .sheets()
                .iter()
                .map(|entry| (entry.id(), entry.name().text().to_string_lossy()))
                .collect(),
            to: *to,
        },
        StructuralChange::RemoveSheet { sheet } => StructuralEdit::RemoveSheet {
            sheet: *sheet,
            order: root
                .sheets()
                .iter()
                .map(|entry| (entry.id(), entry.name().text().to_string_lossy()))
                .collect(),
        },
    }
}

/// Whether the references of the formula `text` of the cell `at` may change with inserted or deleted rows or columns, by a
/// look at its characters alone. An edit asks this for every formula of the workbook, and most stay as they are: those of
/// another sheet that name no sheet, and those whose numbers, or columns, all lie before the edit.
fn axis_edit_may_reach(text: &str, at: CellKey, edit: AxisEdit) -> bool {
    // A structured reference loses a column that goes.
    if text.contains('[') {
        return true;
    }
    if at.sheet() != edit.sheet() && !text.contains('!') {
        return false;
    }
    let bytes: Vec<u8> = text.bytes().filter(|byte| *byte != b' ').collect();
    let mut start = 0;
    while start < bytes.len() {
        let byte = bytes[start];
        let same = |own: &u8| match edit.axis() {
            Axis::Rows => own.is_ascii_digit(),
            Axis::Columns => own.is_ascii_alphabetic(),
        };
        if !same(&byte) {
            start += 1;
            continue;
        }
        let end = start + bytes[start..].iter().take_while(|own| same(own)).count();
        let run = &bytes[start..end];
        let position = match edit.axis() {
            Axis::Rows => run.iter().try_fold(0_u32, |value, digit| value.checked_mul(10)?.checked_add(u32::from(digit - b'0'))),
            Axis::Columns => {
                let next = bytes[end..].iter().find(|own| **own != b'$');
                let before = bytes[..start].iter().rev().find(|own| **own != b'$');
                let part = next.is_some_and(|own| own.is_ascii_digit() || *own == b':') || before == Some(&b':');
                if part {
                    run.iter().try_fold(0_u32, |value, letter| value.checked_mul(26)?.checked_add(u32::from(letter.to_ascii_uppercase() - b'A') + 1))
                } else {
                    Some(0)
                }
            }
        };
        if position.is_none_or(|position| position >= edit.first()) {
            return true;
        }
        start = end;
    }
    false
}

/// `text` without the tables that go with the worksheet `change` removes; `None` when it names none of them.
fn without_lost_tables(root: &ModelRoot, change: &StructuralChange, text: &str) -> Option<String> {
    let StructuralChange::RemoveSheet { sheet } = change else {
        return None;
    };
    let mut lost: Option<String> = None;
    for table in root.definitions().tables().iter().filter(|table| table.sheet == *sheet) {
        let held = lost.as_deref().unwrap_or(text);
        if let Some(next) = calc_fml::reference::lose_table(held, &table.display_name) {
            lost = Some(next);
        }
    }
    lost
}

impl FormulaRewriter for ReferenceRewriter {
    fn relocate(
        &self,
        root: &ModelRoot,
        formula: &FormulaText,
        from: CellKey,
        to: CellKey,
    ) -> Option<FormulaText> {
        relocate_formula(root, formula, from, to)
    }

    fn formula(
        &self,
        root: &ModelRoot,
        formula: &FormulaText,
        at: CellKey,
        change: &StructuralChange,
    ) -> Option<FormulaText> {
        let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
        if let StructuralChange::Axis(edit) = change
            && formula.block().is_none()
            && !axis_edit_may_reach(&text, at, *edit)
        {
            debug_assert_eq!(
                transform_formula(&text, at, &fml_edit(root, change), &SnapshotCatalog::new(root).for_formula(formula)),
                None,
                "{text} changes"
            );
            return None;
        }
        // A qualifier unbound at entry names no sheet of this workbook: deleting a sheet of that
        // name leaves it as typed (dc-s2nf4).
        let rewritten = transform_formula(
            &text,
            at,
            &fml_edit(root, change),
            &SnapshotCatalog::new(root).for_formula(formula),
        );
        let rewritten = without_lost_tables(root, change, rewritten.as_deref().unwrap_or(&text)).or(rewritten);
        // A structural edit may split one group's reference occurrences differently. The
        // first slice materializes it before moving any member, even for constant formulas.
        let rewritten = match rewritten {
            Some(text) => text,
            None if formula.block().is_some() => text,
            None => return None,
        };
        formula
            .rewritten(ExcelText::from_utf16_code_units(rewritten.encode_utf16().collect()))
            .ok()
    }

    fn name(
        &self,
        root: &ModelRoot,
        formula: &str,
        scope: NameScope,
        change: &StructuralChange,
    ) -> Option<String> {
        let sheet = match scope {
            NameScope::Sheet(sheet) => sheet,
            NameScope::Workbook => root.sheets().first()?.id(),
        };
        let text = formula.strip_prefix('=').unwrap_or(formula);
        let rewritten = transform_name(
            text,
            sheet,
            &fml_edit(root, change),
            &SnapshotCatalog::new(root),
        );
        without_lost_tables(root, change, rewritten.as_deref().unwrap_or(text)).or(rewritten)
    }
}

/// The formula `text` (without `=`) of the cell `at` spelled in the other reference notation, bound
/// against the workbook's sheets: Excel's `Range.FormulaR1C1` is this with `from` R1C1 and `to` A1.
/// `None` when the text does not parse.
pub fn convert_formula_notation(
    root: &ModelRoot,
    text: &str,
    at: CellKey,
    from: ReferenceNotation,
    to: ReferenceNotation,
) -> Option<String> {
    convert_notation(text, at, from, to, &SnapshotCatalog::new(root))
}

/// The A1 text of the formula `text` (without `=`) typed in the cell `at` read in R1C1 notation,
/// bound against the workbook's sheets, as Excel's entry reads a formula that does not read in A1
/// ([`calc_fml::reference::read_entry_in_r1c1`]); `None` when it does not read in R1C1 either.
pub fn read_entry_in_r1c1(root: &ModelRoot, text: &str, at: CellKey) -> Option<String> {
    calc_fml::reference::read_entry_in_r1c1(text, at, &SnapshotCatalog::new(root))
}

/// The formula `text` (without `=`) with `sheet` in front of each reference that names no worksheet; unchanged where every
/// reference names one.
pub fn with_own_sheet(root: &ModelRoot, text: &str, sheet: SheetId) -> String {
    let named = root.sheet_by_id(sheet).map(|sheet| sheet.name().text().to_string_lossy());
    let at = CellKey::new(sheet, 1, 1).expect("A1 is a cell");
    named.and_then(|name| calc_fml::reference::with_own_sheet(text, at, &name, &SnapshotCatalog::new(root)))
        .unwrap_or_else(|| text.to_owned())
}

/// Convert an invariant R1C1 defined-name formula into the document's A1 notation.
pub fn convert_defined_name_r1c1(root: &ModelRoot, text: &str, sheet: SheetId) -> Option<String> {
    calc_fml::reference::convert_defined_name_r1c1(text, sheet, &SnapshotCatalog::new(root))
}

/// Convert the types and notation of references against the current workbook's sheets.
pub fn convert_formula_reference_type(
    root: &ModelRoot,
    text: &str,
    at: CellKey,
    from: ReferenceNotation,
    to: ReferenceNotation,
    reference_type: Option<calc_fml::reference::ReferenceType>,
) -> Option<String> {
    calc_fml::reference::convert_notation_with_type(
        text, at, from, to, reference_type, &SnapshotCatalog::new(root),
    )
}

/// The formula a copy of the cell `from` writes in the cell `to`, as Excel's copy and paste and its
/// fill write it ("Move or copy cells"): every relative row or column keeps its offset from the
/// formula's cell and every absolute one (`$`) stays ([`calc_fml::reference::relocated`]); a
/// relative reference the copy moves off the grid is `#REF!`. A reference qualified with a sheet
/// keeps its sheet. `None` when the formula's text does not parse (dc-09v).
pub fn relocate_formula(
    root: &ModelRoot,
    formula: &FormulaText,
    from: CellKey,
    to: CellKey,
) -> Option<FormulaText> {
    placed(root, formula, |text, catalog| calc_fml::reference::relocated(text, from, to, catalog))
}

/// [`relocate_formula`] for one of many copies, which reads each formula of `copies` in full once.
pub fn relocate_formula_among(
    copies: &mut calc_fml::reference::Relocator,
    root: &ModelRoot,
    formula: &FormulaText,
    from: CellKey,
    to: CellKey,
) -> Option<FormulaText> {
    placed(root, formula, |text, catalog| {
        copies.relocated(text, from, to, || calc_fml::reference::relocated(text, from, to, catalog))
    })
}

/// [`relocate_formula_among`] for a formula that a sort moves: references that name a sheet stay, and a range that goes
/// past the edge of the sheet with one end keeps its part on the sheet.
pub fn relocate_formula_sorted(
    copies: &mut calc_fml::reference::Relocator,
    root: &ModelRoot,
    formula: &FormulaText,
    from: CellKey,
    to: CellKey,
) -> Option<FormulaText> {
    placed(root, formula, |text, catalog| {
        copies.relocated(text, from, to, || calc_fml::reference::relocated_sorted(text, from, to, catalog))
    })
}

/// [`relocate_formula`] for a copy of the cells `source` that is pasted with rows and columns exchanged.
pub fn relocate_formula_transposed(
    root: &ModelRoot, formula: &FormulaText, source: GridArea, from: CellKey, to: CellKey,
) -> Option<FormulaText> {
    placed(root, formula, |text, catalog| calc_fml::reference::relocated_transposed(text, source, from, to, catalog))
}

fn placed(
    root: &ModelRoot,
    formula: &FormulaText,
    place: impl FnOnce(&str, &dyn calc_fml::reference::ReferenceCatalog) -> Option<String>,
) -> Option<FormulaText> {
    let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
    let catalog = SnapshotCatalog::new(root).for_formula(formula);
    let placed = place(&text, &catalog)?;
    // A copy keeps the source's unbound qualifiers (dc-s2nf4).
    formula
        .rewritten(ExcelText::from_utf16_code_units(placed.encode_utf16().collect()))
        .ok()
}

/// CalcFml's move of the cells of `area` so that its top-left cell is `to`, with the two sheets'
/// names from `root`; `None` when `root` holds either sheet no more.
/// The move of the cells of `area` to `to` with the names of their sheets, for [`move_references`] and [`move_name`].
pub fn move_edit(root: &ModelRoot, area: GridArea, to: CellKey) -> Option<StructuralEdit> {
    let name = |sheet| {
        root.sheet_by_id(sheet)
            .map(|entry| entry.name().text().to_string_lossy())
    };
    Some(StructuralEdit::MoveCells {
        area,
        to,
        source_name: name(area.sheet())?,
        target_name: name(to.sheet())?,
    })
}

/// The text a move of the cells of `area` to `to` (cut and paste, on one sheet or to another)
/// leaves the formula in the cell `at` with, as Excel's move adjusts references (CalcFml's
/// [`StructuralEdit::MoveCells`]): a reference to the moved cells follows them, one to cells the
/// paste writes over is `#REF!`, and a formula moved to another sheet keeps reading the cells it
/// read; `at` is the formula's cell before the move. `None` when no reference of it changes
/// (dc-09v, dc-gf0).
pub fn move_references(
    root: &ModelRoot,
    formula: &FormulaText,
    at: CellKey,
    edit: &StructuralEdit,
) -> Option<FormulaText> {
    let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
    let moved = transform_formula(
        &text,
        at,
        edit,
        &SnapshotCatalog::new(root).for_formula(formula),
    )?;
    formula
        .rewritten(ExcelText::from_utf16_code_units(moved.encode_utf16().collect()))
        .ok()
}

/// The text of a formula of `root` as another workbook holds it, with every qualifier as `qualify` gives it. It was in
/// the cell `at`, which `moving` takes to the other workbook when it is a cut. `None` when it stays as it is.
pub fn formula_for_workbook(
    root: &ModelRoot,
    formula: &FormulaText,
    at: CellKey,
    moving: Option<&StructuralEdit>,
    qualify: calc_fml::reference::Qualify<'_>,
) -> Option<FormulaText> {
    let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
    let catalog = SnapshotCatalog::new(root).for_formula(formula);
    let next = calc_fml::reference::transform_for_workbook(&text, at, moving, &catalog, qualify)?;
    formula.rewritten(ExcelText::from_utf16_code_units(next.encode_utf16().collect())).ok()
}

/// [`formula_for_workbook`] for what the defined name of `scope` refers to.
pub fn name_for_workbook(
    root: &ModelRoot,
    formula: &str,
    scope: NameScope,
    moving: Option<&StructuralEdit>,
    qualify: calc_fml::reference::Qualify<'_>,
) -> Option<String> {
    let sheet = match scope {
        NameScope::Sheet(sheet) => sheet,
        NameScope::Workbook => root.sheets().first()?.id(),
    };
    let text = formula.strip_prefix('=').unwrap_or(formula);
    calc_fml::reference::transform_name_for_workbook(text, sheet, moving, &SnapshotCatalog::new(root), qualify)
}

/// The formula a move of the cells of `area` to `to` leaves the defined name of `scope` with,
/// whose formula is `formula` (as the model holds it): its reference moves only when every
/// coordinate it holds is absolute (CalcFml's [`transform_name`]). `None` when it does not change
/// (dc-gf0).
pub fn move_name(
    root: &ModelRoot,
    formula: &str,
    scope: NameScope,
    edit: &StructuralEdit,
) -> Option<String> {
    let sheet = match scope {
        NameScope::Sheet(sheet) => sheet,
        NameScope::Workbook => root.sheets().first()?.id(),
    };
    let text = formula.strip_prefix('=').unwrap_or(formula);
    transform_name(
        text,
        sheet,
        edit,
        &SnapshotCatalog::new(root),
    )
}

/// The text a formula of `source` has on the sheet's copy `name`: a reference that names the source names
/// the copy (CalcFml's [`StructuralEdit::CopySheet`], dc-99tlz). `None` when it does not change.
pub fn copied_sheet_formula(
    root: &ModelRoot,
    formula: &FormulaText,
    source: SheetId,
    name: &str,
) -> Option<FormulaText> {
    let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
    let copied = copied_text(root, &text, source, name, &SnapshotCatalog::new(root).for_formula(formula))?;
    formula
        .rewritten(ExcelText::from_utf16_code_units(copied.encode_utf16().collect()))
        .ok()
}

/// [`copied_sheet_formula`] for the text of a defined name, a rule or a chart series, with or without `=`.
pub fn copied_sheet_text(root: &ModelRoot, text: &str, source: SheetId, name: &str) -> Option<String> {
    let (sign, body) = text.strip_prefix('=').map_or(("", text), |body| ("=", body));
    copied_text(root, body, source, name, &SnapshotCatalog::new(root)).map(|copied| format!("{sign}{copied}"))
}

fn copied_text(
    root: &ModelRoot,
    text: &str,
    source: SheetId,
    name: &str,
    catalog: &SnapshotCatalog<'_>,
) -> Option<String> {
    root.sheet_by_id(source)?;
    let at = CellKey::new(source, 1, 1).ok()?;
    let edit = StructuralEdit::CopySheet { sheet: source, name: name.to_owned() };
    transform_formula(text, at, &edit, catalog)
}

/// Reference rewrite for a rectangular cell shift, after checking the supported contract.
pub fn shift_formula(
    root: &ModelRoot,
    formula: &str,
    at: CellKey,
    area: GridArea,
    down: bool,
    insert: bool,
    name: bool,
) -> Result<Option<String>, &'static str> {
    let text = formula.strip_prefix('=').unwrap_or(formula);
    let catalog = SnapshotCatalog::new(root);
    if !calc_fml::reference::shift_formula_supported(text, at, area, down, name, &catalog) {
        return Err(
            "cell shifts with 3D references or relative names need Excel readings (dc-971p)",
        );
    }
    let edit = StructuralEdit::ShiftCells { area, down, insert };
    Ok(if name {
        transform_name(text, at.sheet(), &edit, &catalog)
    } else {
        transform_formula(text, at, &edit, &catalog)
    })
}

/// The references of `formula`, entered at `at` with its `=`: where each stands, in UTF-16 code units, and its cells.
pub fn reference_sites(root: &ModelRoot, formula: &str, at: CellKey) -> Vec<(usize, usize, GridArea)> {
    use calc_fml::reference::{FormulaAnchor, bind_references};
    let catalog = SnapshotCatalog::new(root);
    let tree = calc_fml::parse_formula(formula);
    let anchor = FormulaAnchor::new(at);
    bind_references(&tree, ReferenceNotation::A1, anchor, &catalog)
        .into_iter()
        .filter(|site| !site.structured)
        .filter_map(|site| {
            let area = site.binding.ok()?.instantiate(anchor).ok()?;
            Some((site.span.start as usize, site.span.end() as usize, area))
        })
        .collect()
}

/// The rows and the columns at which a cell that has the relative formula `formula` of the cell `at` begins or ends to
/// read a row or a column of `area`: between two of them all cells read `area` alike.
pub fn reading_breaks(root: &ModelRoot, formula: &str, at: CellKey, area: GridArea) -> (BTreeSet<u32>, BTreeSet<u32>) {
    use calc_fml::reference::{AxisRef, FormulaAnchor, ReferenceShape, bind_references};
    let whole = format!("={}", formula.strip_prefix('=').unwrap_or(formula));
    let (mut rows, mut columns) = (BTreeSet::new(), BTreeSet::new());
    let add = |into: &mut BTreeSet<u32>, axis: AxisRef, first: u32, last: u32| {
        if let AxisRef::Relative(offset) = axis {
            into.extend([first, last + 1].into_iter().filter_map(|edge| u32::try_from(i64::from(edge) - i64::from(offset)).ok()));
        }
    };
    let (first, last) = (area.first(), area.last());
    let sites = bind_references(&calc_fml::parse_formula(&whole), ReferenceNotation::A1, FormulaAnchor::new(at), &SnapshotCatalog::new(root));
    for shape in sites.into_iter().filter_map(|site| Some(site.binding.ok()?.shape)) {
        let (down, across) = match shape {
            ReferenceShape::Cell(cell) => (vec![cell.row], vec![cell.column]),
            ReferenceShape::Area { first, last } => (vec![first.row, last.row], vec![first.column, last.column]),
            ReferenceShape::Rows { first, last } => (vec![first, last], Vec::new()),
            ReferenceShape::Columns { first, last } => (Vec::new(), vec![first, last]),
            ReferenceShape::Deleted => continue,
        };
        down.into_iter().for_each(|axis| add(&mut rows, axis, first.row(), last.row()));
        across.into_iter().for_each(|axis| add(&mut columns, axis, first.column(), last.column()));
    }
    (rows, columns)
}

/// Whether a reference of `formula`, entered at `at`, a table's name too, has cells of `area`.
pub fn refers_to(root: &ModelRoot, formula: &str, at: CellKey, area: GridArea) -> bool {
    use calc_fml::reference::{FormulaAnchor, bind_references};
    let whole = format!("={}", formula.strip_prefix('=').unwrap_or(formula));
    let anchor = FormulaAnchor::new(at);
    bind_references(&calc_fml::parse_formula(&whole), ReferenceNotation::A1, anchor, &SnapshotCatalog::new(root))
        .into_iter()
        .filter_map(|site| site.binding.ok()?.instantiate(anchor).ok())
        .any(|found| found.intersection(area).is_some())
}

/// `formula` with every reference to all rows of `data`, in some of its columns, reaching `count` rows further, or less far when it is negative; `None`
/// when it has none. With `header` a reference that begins in the row above `data` is one of them.
pub fn reach_new_rows(root: &ModelRoot, formula: &str, at: CellKey, data: GridArea, header: bool, count: i64) -> Option<String> {
    if !formula.contains(':') {
        return None;
    }
    let whole = format!("={}", formula.strip_prefix('=').unwrap_or(formula));
    let mut units: Vec<u16> = whole.encode_utf16().collect();
    let mut found: Vec<(usize, usize)> = reference_sites(root, &whole, at)
        .into_iter()
        // A reference to one cell stays, `A2:A2` is a range (Excel 16.0.20729, engine cases other-tablereach-*).
        .filter(|(start, end, area)| {
            units[*start..*end].contains(&u16::from(b':')) && area.last().row() == data.last().row() && data.contains(area.last())
                && (data.first().column()..=data.last().column()).contains(&area.first().column())
                && (area.first().row() == data.first().row() || header && area.first().row() + 1 == data.first().row())
        })
        .map(|(start, end, _)| (start, end))
        .collect();
    if found.is_empty() {
        return None;
    }
    found.sort_unstable();
    let digits = |unit: &u16| (u16::from(b'0')..=u16::from(b'9')).contains(unit);
    let last = (i64::from(data.last().row()) + count).to_string();
    // Where the row that ends at `end` begins, and the row: a file can say `A3:A2`, whose lower row comes first.
    let row = |units: &[u16], start: usize, end: usize| {
        let from = end - units[start..end].iter().rev().take_while(|unit| digits(unit)).count();
        Some((from, String::from_utf16(&units[from..end]).ok()?.parse::<u32>().ok()?))
    };
    for (start, end) in found.into_iter().rev() {
        let colon = start + units[start..end].iter().rposition(|unit| *unit == u16::from(b':')).expect("a range");
        let (Some((first, above)), Some((second, below))) = (row(&units, start, colon), row(&units, colon + 1, end)) else { continue };
        let lower = if above > below { first..colon } else { second..end };
        units.splice(lower, last.encode_utf16());
    }
    String::from_utf16(&units[1..]).ok()
}

/// Relocate through the ordinary copy route only when every grid reference binds, its canonical
/// relative spelling survives, and the copy's references bind to the same sheets, offsets and
/// absolute cells: two texts can lose the same part of a reference and still be equal (dc-pt9uz). This refuses off-grid rebases that would collapse
/// a relative reference to a literal #REF! for subsequent conditional-format areas.
pub fn relocate_formula_losslessly(
    root: &ModelRoot,
    formula: &FormulaText,
    from: CellKey,
    to: CellKey,
) -> Option<FormulaText> {
    use calc_fml::reference::{FormulaAnchor, bind_references};
    let catalog = SnapshotCatalog::new(root);
    let relative = |formula: &FormulaText, at: CellKey| {
        let text = String::from_utf16(formula.text().utf16_code_units()).ok()?;
        let tree = calc_fml::parse_formula(&format!("={text}"));
        if !tree.diagnostics().is_empty() {
            return None;
        }
        let anchor = FormulaAnchor::new(at);
        let bound = bind_references(&tree, ReferenceNotation::A1, anchor, &catalog)
            .into_iter()
            .map(|site| site.binding.ok())
            .collect::<Option<Vec<_>>>()?;
        let spelled = convert_notation(
            &text,
            at,
            ReferenceNotation::A1,
            ReferenceNotation::R1C1,
            &catalog,
        )?;
        Some((bound, spelled))
    };
    let before = relative(formula, from)?;
    let placed = relocate_formula(root, formula, from, to)?;
    (relative(&placed, to)? == before).then_some(placed)
}
