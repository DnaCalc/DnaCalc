//! The cells in which a revision of a loaded workbook's model differs from the loaded revision,
//! found page by page: a page the revision shares with the loaded root by pointer holds no change
//! and is not read.

use calc_doc_model::value::SheetId;
use calc_doc_model::{CellInput, CellPage, ModelRoot};
use std::collections::BTreeMap;
use std::sync::Arc;

/// One sheet's changed cells, by (row, column): the new input, or `None` for a cell the revision
/// emptied.
pub(super) type SheetChanges = BTreeMap<(u32, u32), Option<CellInput>>;

fn pages_by_block(root: &ModelRoot, sheet: SheetId) -> BTreeMap<(u32, u32), &Arc<CellPage>> {
    root.pages(sheet)
        .into_iter()
        .flatten()
        .map(|page| ((page.first_row(), page.first_column()), page))
        .collect()
}

/// The cells of `sheet` whose input in `model` is not the one in `base`, and, with
/// `literal_calls` (an XML save), every formula holding a literal-name call.
pub(super) fn sheet_changes(
    base: &ModelRoot,
    model: &ModelRoot,
    sheet: SheetId,
    literal_calls: bool,
) -> SheetChanges {
    let before = pages_by_block(base, sheet);
    let after = pages_by_block(model, sheet);
    let mut changes = SheetChanges::new();
    let mut blocks: Vec<&(u32, u32)> = before.keys().chain(after.keys()).collect();
    blocks.sort();
    blocks.dedup();
    for block in blocks {
        let (old, new) = (before.get(block), after.get(block));
        if let (Some(old), Some(new)) = (old, new)
            && Arc::ptr_eq(old, new)
        {
            continue;
        }
        let old: BTreeMap<(u32, u32), &CellInput> = old
            .map(|page| page.iter().map(|(r, c, input)| ((r, c), input)).collect())
            .unwrap_or_default();
        let new: BTreeMap<(u32, u32), &CellInput> = new
            .map(|page| page.iter().map(|(r, c, input)| ((r, c), input)).collect())
            .unwrap_or_default();
        for (at, input) in &new {
            if old.get(at) != Some(input) {
                changes.insert(*at, Some((*input).clone()));
            }
        }
        for at in old.keys() {
            if !new.contains_key(at) {
                changes.insert(*at, None);
            }
        }
    }
    // Equal plain text can carry different rich runs or phonetics. Source changes must
    // rewrite the cell even when its calculated input is unchanged.
    for at in base
        .definitions()
        .text_sources()
        .keys()
        .chain(model.definitions().text_sources().keys())
    {
        if at.sheet() == sheet
            && base.definitions().text_sources().get(at)
                != model.definitions().text_sources().get(at)
        {
            changes.insert((at.row(), at.column()), model.cell(*at).cloned());
        }
    }
    // A held literal-name call (`_xludf._xludf.X`: a typed `_xludf.X`, or a binary book's
    // literal name) is written as Excel's XML save writes it, `_xludf.X` (author.rs), so its cell
    // is written even when the revision left it as loaded (dc-snz.10).
    for page in model
        .pages(sheet)
        .into_iter()
        .flatten()
        .filter(|_| literal_calls)
    {
        for (row, column, input) in page.iter() {
            let CellInput::Formula(formula) = input else {
                continue;
            };
            // A shared member's call names are its block's (only references move), read
            // without expanding the member.
            let units = match formula.block() {
                Some(block) => block.source().source().utf16_code_units(),
                None => formula.text().utf16_code_units(),
            };
            if holds_literal_call(units) {
                changes
                    .entry((row, column))
                    .or_insert_with(|| Some(input.clone()));
            }
        }
    }
    changes
}

/// Whether formula text holds `_xludf._xludf.`, in any ASCII case.
fn holds_literal_call(units: &[u16]) -> bool {
    let prefix = calc_catalogue::USER_DEFINED_FUNCTION_PREFIX;
    let doubled: Vec<u16> = prefix.encode_utf16().chain(prefix.encode_utf16()).collect();
    units.windows(doubled.len()).any(|window| {
        window.iter().zip(&doubled).all(|(unit, wanted)| {
            u8::try_from(*unit).is_ok_and(|byte| byte.eq_ignore_ascii_case(&(*wanted as u8)))
        })
    })
}
