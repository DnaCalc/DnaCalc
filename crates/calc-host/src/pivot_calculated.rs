//! Calculated fields of a PivotTable's records: value fields whose formula reads the sums of other fields. All tables on
//! the same cache have them (dc-2y7n7.1). Calculated items: items of a field whose formula reads the field's other items
//! (dc-2y7n7).
use crate::pivot::{changed_table, free_caption, new_value_field, place_values, relayout_all};
use crate::pivot_groups::{drop_fields, fill_records, mark_axes, tables};
use crate::{CellEdit, HostState};
use calc_value::CellKey;
use calc_doc_model::pivot::{PivotCache, PivotCacheField, PivotCalculatedItem, PivotField, PivotFieldItem, PivotItem, PivotState, PivotTable};
use calc_engine::pivot::{FormulaIssue, kept_formula, kept_item_formula};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PivotCalculatedEdit {
    /// A new field, which no table shows yet.
    Add { name: String, formula: String },
    /// Another formula for the calculated field of this number.
    Formula { field: usize, formula: String },
    Delete { field: usize },
    /// A new item of a field.
    AddItem { field: usize, name: String, formula: String },
    /// Another formula for the calculated item of this number in its field.
    ItemFormula { field: usize, item: u32, formula: String },
    DeleteItem { field: usize, item: u32 },
}

pub(crate) const NAME_TAKEN: &str = "PivotTable field name already exists.";
pub(crate) const WRONG_FORMULA: &str = FormulaIssue::Wrong.text();

/// Excel's words where a field can't take a calculated item (16.0.20729, dc-2y7n7).
const NO_ROOM: &str = "The item cannot be added or modified. There may not be enough memory, the maximum number of items allowed in a field may have been reached, or if a Visual Basic macro is performing the operation, the macro may be incorrect. Simplify the PivotTable report or check the macro for errors, and then try the operation again.";
pub(crate) const ONE_VALUE_EACH: &str = "Multiple data fields of the same field are not supported when a PivotTable report has calculated items.";
/// Excel's words for calculated items beside ranges or periods of any field, groups made by hand, and chosen subtotals
/// (16.0.20729, every-layout.tsv).
pub(crate) const GROUPED: &str = "This PivotTable report field is grouped. You cannot add a calculated item to a grouped field. To ungroup the field, make sure it is in the row or column area, select one of the items of the grouped field, click the Ungroup button in the Group group on the Analyze tab, and then insert the calculated item. After inserted, you can group the items of the field again.";
const GROUP_ITEMS: &str = "Group item names are not supported in calculated item formulas.";
pub(crate) use calc_engine::pivot::{NO_AVERAGES, NO_CHOSEN_SUBTOTALS};

/// The words of Excel's own refusals, which a macro gets as they are.
pub(crate) fn is_told(reason: &str) -> bool {
    [NO_ROOM, ONE_VALUE_EACH, NO_AVERAGES, NO_CHOSEN_SUBTOTALS, GROUPED, GROUP_ITEMS].contains(&reason) || FormulaIssue::ITEM_WORDS.contains(&reason)
}

fn fail(why: &str) -> String {
    format!("{why} (dc-2y7n7.1)")
}

pub(crate) fn is_calculated(cache: &PivotCache, field: usize) -> bool {
    cache.fields.get(field).is_some_and(|field| field.attributes.contains_key("formula"))
}

/// What Excel refuses, and what is not modelled here.
fn told(issue: FormulaIssue) -> String {
    match issue {
        FormulaIssue::Wrong => WRONG_FORMULA.into(),
        FormulaIssue::Item(why) => why.into(),
        FormulaIssue::NotModelled(why) => fail(why),
    }
}

/// The formula as Excel and the file keep it, without its equal sign.
fn bare(cache: &PivotCache, formula: &str) -> Result<String, String> {
    let formula = formula.trim();
    let formula = formula.strip_prefix('=').unwrap_or(formula).trim();
    if formula.is_empty() { Err(WRONG_FORMULA.into()) } else { kept_formula(cache, formula, |_| false).map_err(told) }
}

/// Every calculated field must still be readable, also those that use the one that changed.
fn readable(cache: &PivotCache) -> Result<(), String> {
    (0..cache.fields.len()).filter(|&field| is_calculated(cache, field))
        .try_for_each(|field| calc_engine::pivot::read_calculated_field(cache, field).map_err(told))
}

/// Whether the field has calculated items.
pub(crate) fn has_items(cache: &PivotCache, field: usize) -> bool {
    cache.calculated_items.iter().any(|item| item.field as usize == field)
}

/// What Excel refuses in a table whose field on an axis has calculated items.
pub(crate) fn items_fit(table: &PivotTable, cache: &PivotCache) -> Result<(), String> {
    if cache.calculated_items.is_empty() {
        return Ok(());
    }
    if table.page_fields.iter().any(|page| has_items(cache, page.field as usize)) {
        return Err(NO_ROOM.into());
    }
    if table.data_fields.iter().any(|data| matches!(data.subtotal.as_str(), "average" | "stdDev" | "stdDevp" | "var" | "varp")) {
        return Err(NO_AVERAGES.into());
    }
    if calc_engine::pivot::has_chosen_subtotals(table) {
        return Err(NO_CHOSEN_SUBTOTALS.into());
    }
    let mut seen = BTreeSet::new();
    if table.data_fields.iter().all(|data| seen.insert(data.field)) { Ok(()) } else { Err(ONE_VALUE_EACH.into()) }
}

fn readable_items(state: &PivotState, cache: &PivotCache) -> Result<(), String> {
    state.tables().filter(|table| table.cache_id == cache.id).try_for_each(|table| items_fit(table, cache))?;
    cache.calculated_items.iter().try_for_each(|item| calc_engine::pivot::read_calculated_item(cache, item).map_err(|issue| fail(&issue.detail)))
}

/// A calculated field as its window sends it: another formula, a new field, or none for a field to delete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PivotCalculatedField {
    pub name: String,
    pub formula: Option<String>,
}

pub fn prepare_pivot_calculated(host: &HostState, table: &PivotTable, edit: &PivotCalculatedEdit) -> Result<Vec<CellEdit>, String> {
    changed(host, table, |state, cache| apply(state, cache, &table.part, edit))
}

/// What the window Insert Calculated Field does with its OK: `table` shows the sum of each new field at once.
pub fn prepare_pivot_calculated_fields(host: &HostState, table: &PivotTable, fields: &[PivotCalculatedField]) -> Result<Vec<CellEdit>, String> {
    changed(host, table, |state, cache| {
        for PivotCalculatedField { name, formula } in fields {
            let known = cache.fields.iter().position(|field| field.attributes.contains_key("formula") && calc_value::workbook_names_equal(&field.name, name));
            let edit = match (known, formula.clone()) {
                (Some(field), Some(formula)) => PivotCalculatedEdit::Formula { field, formula },
                (Some(field), None) => PivotCalculatedEdit::Delete { field },
                (None, Some(formula)) => PivotCalculatedEdit::Add { name: name.clone(), formula },
                (None, None) => return Err(fail("There is no calculated field of this name")),
            };
            apply(state, cache, &table.part, &edit)?;
            if matches!(edit, PivotCalculatedEdit::Add { .. }) {
                let table = changed_table(state, table)?;
                let names: Vec<_> = cache.fields.iter().map(|field| field.name.clone()).collect();
                show_sum(table, cache.fields.len() - 1, &names);
            }
        }
        Ok(())
    })
}

/// What the windows Insert Calculated Item and Calculated Item Solve Order show of a PivotTable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PivotItemFormulas {
    /// The row or column field of the label that was asked about, by its place in the source.
    pub field: Option<usize>,
    /// Its items as the table names them, a calculated one with its formula.
    pub items: Vec<(String, Option<String>)>,
    /// The calculated items of all fields in the order in which they are worked out, with their formulas.
    pub order: Vec<(String, String)>,
}

pub fn pivot_item_formulas(host: &HostState, at: CellKey) -> Result<Option<PivotItemFormulas>, String> {
    let Some(table) = crate::pivot_design::table_with(host, at) else { return Ok(None) };
    let cache = host.model().definitions().pivots().caches.caches.get(&table.cache_id).ok_or_else(|| fail("The source cache is unavailable"))?;
    let formula = |own: &PivotCalculatedItem| calc_engine::pivot::shown_item_formula(cache, own).map_err(|issue| fail(issue.text()));
    let name = |field: usize, item: u32| {
        let place = table.fields.get(field).and_then(|field| field.items.iter().position(|own| own.index == Some(item)));
        place.ok_or("The item is not in the PivotTable".to_owned()).and_then(|place| calc_engine::pivot::item_label(table, cache, field, place).map_err(|issue| fail(&issue.detail)))
    };
    let order = cache.calculated_items.iter().map(|own| Ok((name(own.field as usize, own.item)?, formula(own)?))).collect::<Result<_, String>>()?;
    let field = crate::pivot_cell(host, at).and_then(|cell| cell.label).map(|field| field as usize);
    let items = field.and_then(|field| Some((field, &table.fields.get(field)?.items))).into_iter()
        .flat_map(|(field, items)| items.iter().filter(|item| item.kind == "data").filter_map(move |item| Some((field, item.index?))))
        .map(|(field, item)| {
            let own = cache.calculated_items.iter().find(|own| own.field as usize == field && own.item == item);
            Ok((name(field, item)?, own.map(formula).transpose()?))
        }).collect::<Result<_, String>>()?;
    Ok(Some(PivotItemFormulas { field, items, order }))
}

/// What the window Insert Calculated Item does with its OK: new, changed and deleted items of `field`, in this order.
pub fn prepare_pivot_calculated_items(host: &HostState, table: &PivotTable, field: usize, items: &[PivotCalculatedField]) -> Result<Vec<CellEdit>, String> {
    changed(host, table, |state, cache| {
        for PivotCalculatedField { name, formula } in items {
            let captions = captions(state, &table.part, field);
            let known = cache.calculated_items.iter().filter(|own| own.field as usize == field).map(|own| own.item).find(|item| {
                let own = captions.get(item).cloned().or_else(|| match cache.fields.get(field)?.items.get(*item as usize)? {
                    PivotItem::Text(name) => Some(name.clone()),
                    _ => None,
                });
                own.is_some_and(|own| calc_value::workbook_names_equal(&own, name))
            });
            let edit = match (known, formula.clone()) {
                (Some(item), Some(formula)) => PivotCalculatedEdit::ItemFormula { field, item, formula },
                (Some(item), None) => PivotCalculatedEdit::DeleteItem { field, item },
                (None, Some(formula)) => PivotCalculatedEdit::AddItem { field, name: name.clone(), formula },
                (None, None) => return Err(fail("There is no calculated item of this name")),
            };
            apply(state, cache, &table.part, &edit)?;
        }
        Ok(())
    })
}

/// Calculated Item Solve Order: the calculated items in another order, by their places in the present one. An item that is left
/// out goes.
pub fn prepare_pivot_solve_order(host: &HostState, table: &PivotTable, order: &[u32]) -> Result<Vec<CellEdit>, String> {
    changed(host, table, |state, cache| {
        let held = cache.calculated_items.clone();
        let asked: BTreeSet<_> = order.iter().map(|place| *place as usize).collect();
        if asked.len() != order.len() || asked.last().is_some_and(|last| *last >= held.len()) {
            return Err(fail("The calculated items changed; open the window again"));
        }
        let gone: BTreeSet<_> = (0..held.len()).filter(|place| !asked.contains(place)).map(|place| (held[place].item, held[place].field)).collect();
        cache.calculated_items = order.iter().map(|place| *place as usize).chain((0..held.len()).filter(|place| !asked.contains(place)))
            .map(|place| held[place].clone()).collect();
        // From the last item on, since a deletion lowers the numbers after it.
        gone.into_iter().rev().try_for_each(|(item, field)| delete_item(state, cache, field as usize, item))
    })
}

/// Puts the sum of a field after the other values.
fn show_sum(table: &mut PivotTable, field: usize, names: &[String]) {
    let taken: Vec<_> = table.data_fields.iter().filter_map(|data| data.name.clone()).collect();
    table.data_fields.push(new_value_field(field as u32, "sum", free_caption(format!("Sum of {}", names[field]), names, &taken)));
    table.fields[field].attributes.insert("dataField".into(), "1".into());
    if table.data_fields.len() == 2 {
        table.column_fields.push(-2);
    }
    place_values(table);
}

fn changed(
    host: &HostState,
    table: &PivotTable,
    change: impl FnOnce(&mut PivotState, &mut PivotCache) -> Result<(), String>,
) -> Result<Vec<CellEdit>, String> {
    if host.protection_refuses(table.area.sheet(), crate::ProtectedEdit::PivotFilter)? {
        return Err("The worksheet is protected without Use PivotTable reports".into());
    }
    let pivots = host.model().definitions().pivots();
    relayout_all(host, pivots, table, None, |state, cache| {
        change(state, cache)?;
        readable(cache)?;
        readable_items(state, cache)?;
        fill_records(cache)
    })
}

/// The names of the items of a field that a table shows under names of its own.
fn captions(state: &PivotState, part: &str, field: usize) -> BTreeMap<u32, String> {
    state.tables().find(|table| table.part == part).and_then(|table| table.fields.get(field)).into_iter()
        .flat_map(|field| &field.items).filter_map(|item| Some((item.index?, item.caption.clone()?))).collect()
}

/// The formula of an item as the file keeps it, `Region[East]+Region[West]`.
fn item_formula(state: &PivotState, cache: &PivotCache, part: &str, field: usize, formula: &str) -> Result<String, String> {
    let formula = formula.trim();
    let formula = formula.strip_prefix('=').unwrap_or(formula);
    kept_item_formula(cache, field, formula, &captions(state, part, field), None).map_err(told)
}

/// `part` names the table whose names for the items a formula can use.
fn apply(state: &mut PivotState, cache: &mut PivotCache, part: &str, edit: &PivotCalculatedEdit) -> Result<(), String> {
    match edit {
        PivotCalculatedEdit::Add { name, formula } => {
            // Excel takes a name of one space too.
            if name.is_empty() || name.encode_utf16().count() > 255 {
                return Err(fail("Enter a name for the calculated field"));
            }
            // Neither a field nor a value field of a table has the name (Excel refuses `Sum of Amount` too).
            let captions = || state.tables().filter(|table| table.cache_id == cache.id).flat_map(|table| &table.data_fields).filter_map(|data| data.name.as_deref());
            if cache.fields.iter().map(|field| field.name.as_str()).chain(captions()).any(|taken| calc_value::workbook_names_equal(taken, name)) {
                return Err(NAME_TAKEN.into());
            }
            let formula = bare(cache, formula)?;
            cache.fields.push(PivotCacheField {
                name: name.clone(),
                shared_items: None,
                group: None,
                items: Vec::new(),
                unused_items: Vec::new(),
                formula_items: Vec::new(),
                attributes: [("name", name.as_str()), ("numFmtId", "0"), ("formula", formula.as_str()), ("databaseField", "0")]
                    .map(|(name, value)| (name.to_owned(), value.to_owned())).into(),
            });
            // As Excel's files have it: the field can only stand among the values.
            let attributes: BTreeMap<_, _> = ["dragToRow", "dragToCol", "dragToPage", "showAll", "defaultSubtotal"]
                .map(|name| (name.to_owned(), "0".to_owned())).into();
            for table in tables(state, cache.id) {
                table.fields.push(PivotField { attributes: attributes.clone(), ..PivotField::default() });
            }
        }
        PivotCalculatedEdit::Formula { field, formula } => {
            let formula = bare(cache, formula)?;
            let own = cache.fields.get_mut(*field).filter(|own| own.attributes.contains_key("formula")).ok_or_else(|| fail("The field is not a calculated one"))?;
            own.attributes.insert("formula".into(), formula);
        }
        PivotCalculatedEdit::Delete { field } => {
            if !is_calculated(cache, *field) {
                return Err(fail("The field is not a calculated one"));
            }
            // The other formulas keep their words with #NAME? in its place.
            for other in (0..cache.fields.len()).filter(|other| other != field && is_calculated(cache, *other)).collect::<Vec<_>>() {
                let formula = kept_formula(cache, &cache.fields[other].attributes["formula"], |gone| gone == *field).map_err(told)?;
                cache.fields[other].attributes.insert("formula".into(), formula);
            }
            drop_fields(state, cache, &BTreeSet::from([*field]));
            tables(state, cache.id).for_each(mark_axes);
        }
        PivotCalculatedEdit::AddItem { field, name, formula } => {
            let own = cache.fields.get(*field).ok_or_else(|| fail("Invalid pivot field"))?;
            if cache.fields.iter().filter_map(|field| field.group.as_ref()).any(|group| group.range.is_some()) {
                return Err(GROUPED.into());
            }
            if own.group.as_ref().is_some_and(|group| group.discrete.is_some()) {
                return Err(GROUP_ITEMS.into());
            }
            // Beside groups made by hand the item stands in one of its own.
            let groups: Vec<usize> = (0..cache.fields.len()).filter(|&at| {
                cache.fields[at].group.as_ref().is_some_and(|group| group.discrete.is_some() && group.base() == Some(*field))
            }).collect();
            if is_calculated(cache, *field) || own.items.is_empty() {
                return Err(NO_ROOM.into());
            }
            let names = calc_engine::pivot::cache_items(cache, *field).map_err(|issue| fail(&issue.detail))?.into_iter().map(|(_, name)| name);
            if names.chain(captions(state, part, *field).into_values()).any(|taken| calc_value::workbook_names_equal(&taken, name)) {
                return Err(NAME_TAKEN.into());
            }
            let formula = item_formula(state, cache, part, *field, formula)?;
            let own = &mut cache.fields[*field];
            let item = own.items.len() as u32;
            own.items.push(PivotItem::Text(name.clone()));
            own.formula_items.push(item);
            own.shared_items = Some(item + 1);
            cache.calculated_items.push(PivotCalculatedItem { formula, field: *field as u32, item });
            for at in groups {
                let place = cache.fields[at].items.len() as u32;
                cache.fields[at].items.push(PivotItem::Text(name.clone()));
                if let Some(members) = cache.fields[at].group.as_mut().and_then(|group| group.discrete.as_mut()) {
                    members.push(place);
                }
                for table in tables(state, cache.id) {
                    let Some(field) = table.fields.get_mut(at) else { continue };
                    if let Some(last) = field.items.iter().rposition(|item| item.kind == "data") {
                        field.items.insert(last + 1, PivotFieldItem {
                            index: Some(place), kind: "data".into(), hidden: false, missing: false, calculated: false, collapsed: false, caption: None,
                        });
                    }
                }
            }
            for table in tables(state, cache.id) {
                let Some(field) = table.fields.get_mut(*field) else { continue };
                if let Some(last) = field.items.iter().rposition(|item| item.kind == "data") {
                    field.items.insert(last + 1, PivotFieldItem {
                        index: Some(item), kind: "data".into(), hidden: false, missing: false, calculated: true, collapsed: false, caption: None,
                    });
                }
            }
        }
        PivotCalculatedEdit::ItemFormula { field, item, formula } => {
            let formula = item_formula(state, cache, part, *field, formula)?;
            let own = cache.calculated_items.iter_mut().find(|own| own.field as usize == *field && own.item == *item);
            own.ok_or_else(|| fail("The item is not a calculated one"))?.formula = formula;
        }
        PivotCalculatedEdit::DeleteItem { field, item } => delete_item(state, cache, *field, *item)?,
    }
    Ok(())
}

/// Takes a calculated item away. The items after it in the cache get lower numbers, and the formulas that read it keep
/// `#NAME?` in its place, as those of fields do.
fn delete_item(state: &mut PivotState, cache: &mut PivotCache, field: usize, gone: u32) -> Result<(), String> {
    let before = cache.calculated_items.len();
    cache.calculated_items.retain(|own| own.field as usize != field || own.item != gone);
    if cache.calculated_items.len() == before {
        return Err(fail("The item is not a calculated one"));
    }
    for at in 0..cache.calculated_items.len() {
        if cache.calculated_items[at].field as usize == field && !cache.calculated_items[at].formula.is_empty() {
            let formula = kept_item_formula(cache, field, &cache.calculated_items[at].formula, &BTreeMap::new(), Some(gone)).map_err(told)?;
            cache.calculated_items[at].formula = formula;
        }
    }
    let lower = |item: &mut u32| *item -= u32::from(*item > gone);
    let grouped = |own: &PivotCacheField| own.group.as_ref().and_then(|group| group.base()) == Some(field);
    if cache.fields[field].group.is_some() || cache.fields.iter().any(grouped) {
        return Err(fail("Deleting a calculated item of a grouped field is not modelled"));
    }
    let own = &mut cache.fields[field];
    own.items.remove(gone as usize);
    own.shared_items = Some(own.items.len() as u32);
    own.formula_items.retain(|item| *item != gone);
    own.formula_items.iter_mut().chain(&mut own.unused_items).for_each(lower);
    cache.calculated_items.iter_mut().filter(|own| own.field as usize == field).for_each(|own| lower(&mut own.item));
    if let Some(snapshot) = &mut cache.snapshot {
        for record in &mut std::sync::Arc::make_mut(snapshot).records {
            if let Some(PivotItem::Index(item)) = record.get_mut(field) {
                lower(item);
            }
        }
    }
    for table in tables(state, cache.id) {
        let compared = table.data_fields.iter().any(|data| {
            crate::pivot_design::has_base_item(data) && data.attributes.get("baseField").is_some_and(|base| *base == field.to_string())
        });
        let sorted = table.fields.iter().any(|own| own.sort_at.iter().any(|(on, item)| *on as usize == field && *item >= gone));
        if compared || sorted {
            return Err(fail("Deleting a calculated item where a value is compared with an item of its field, or a field is sorted by one, is not modelled"));
        }
        let Some(own) = table.fields.get_mut(field) else { continue };
        own.items.retain(|item| item.index != Some(gone));
        own.items.iter_mut().filter_map(|item| item.index.as_mut()).for_each(lower);
        own.date_texts = Default::default();
    }
    Ok(())
}
