//! The slicers of tables and PivotTables (MS-XLSX 2.3.2): what a drawing's slicer frame shows, read from the sheet's
//! slicers part and the workbook's slicer caches. Those of a data model or an OLAP source are not read.

use super::drawing::{Node, part_tree};
use crate::opc::{Package, TargetMode};
use calc_doc_model::pivot::PivotState;
use calc_doc_model::value::SheetId;
use calc_doc_model::{CrossFilter, PivotSlicer, PivotSlicerItem, Slicer};

/// The `uri` of a slicer frame's data; the frame names its slicer.
pub(crate) const FRAME: &str = "http://schemas.microsoft.com/office/drawing/2010/slicer";
pub(crate) const SLICER_REL: &str = "http://schemas.microsoft.com/office/2007/relationships/slicer";
pub(crate) const CACHE_REL: &str = "http://schemas.microsoft.com/office/2007/relationships/slicerCache";

/// The parts that relationships of `kind` name, those of `source` only where it is given.
fn targets(package: &Package, source: Option<&str>, kind: &str) -> Vec<String> {
    package.relationships().iter()
        .filter(|of| source.is_none_or(|source| of.source().is_some_and(|part| part.eq_ignore_ascii_case(source))))
        .flat_map(|of| of.items())
        .filter(|item| item.kind == kind && item.mode == TargetMode::Internal)
        .filter_map(|item| item.resolved.clone())
        .collect()
}

fn flag(node: &Node, name: &str, absent: bool) -> bool {
    node.attribute(name).map_or(absent, |value| matches!(value, "1" | "true"))
}

fn descendant<'n>(node: &'n Node, local: &str) -> Option<&'n Node> {
    node.children.iter().find_map(|child| if child.local == local { Some(child) } else { descendant(child, local) })
}

fn whole(node: &Node, name: &str) -> Option<u32> {
    node.attribute(name).and_then(|value| value.parse().ok())
}

/// The caches of the workbook's slicers.
fn caches(package: &Package) -> impl Iterator<Item = Node> + '_ {
    targets(package, None, CACHE_REL).into_iter().filter_map(|part| part_tree(package, &part))
}

/// The slicer called `name` of the worksheet part `sheet_part`, when it filters a table or PivotTables.
pub(super) fn read(package: &Package, sheet_part: &str, name: &str) -> Option<Slicer> {
    let node = targets(package, Some(sheet_part), SLICER_REL).iter().filter_map(|part| part_tree(package, part))
        .flat_map(|part| part.children).find(|node| node.local == "slicer" && node.attribute("name") == Some(name))?;
    let cache = node.attribute("cache")?;
    let held = caches(package).find(|part| part.attribute("name").is_some_and(|name| name.eq_ignore_ascii_case(cache)))?;
    let (settings, (table, column), pivot) = match descendant(&held, "tableSlicerCache") {
        Some(table) => (table, (whole(table, "tableId")?, whole(table, "column")?), None),
        None => {
            let tabular = held.child("data")?.child("tabular")?;
            let items = tabular.child("items").map_or(&[][..], |items| &items.children).iter()
                .map(|item| Some(PivotSlicerItem { item: whole(item, "x")?, chosen: flag(item, "s", false), has_data: !flag(item, "nd", false) }))
                .collect::<Option<Vec<_>>>()?;
            let pivot = PivotSlicer {
                cache: whole(tabular, "pivotCacheId")?,
                field: held.attribute("sourceName")?.to_owned(),
                show_missing: flag(tabular, "showMissing", true),
                items,
            };
            (tabular, (0, 0), Some(pivot))
        }
    };
    Some(Slicer {
        name: name.to_owned(),
        cache: cache.to_owned(),
        caption: node.attribute("caption").map(str::to_owned),
        table,
        column,
        columns: whole(&node, "columnCount").unwrap_or(1).max(1),
        row_height: whole(&node, "rowHeight").unwrap_or(Slicer::ROW_HEIGHT),
        show_caption: flag(&node, "showCaption", true),
        locked: flag(&node, "lockedPosition", false),
        style: node.attribute("style").map(str::to_owned),
        descending: settings.attribute("sortOrder") == Some("descending"),
        custom_lists: flag(settings, "customListSort", true),
        cross_filter: match settings.attribute("crossFilter") {
            Some("none") => CrossFilter::None,
            Some("showItemsWithNoData") => CrossFilter::InPlace,
            _ => CrossFilter::DataFirst,
        },
        hide_without_data: descendant(&held, "slicerCacheHideItemsWithNoData").is_some(),
        pivot,
    })
}

/// Tells the PivotTables which slicers filter them. `sheets` are the worksheets with the numbers that the file has for them.
pub(super) fn connect(package: &Package, sheets: &[(u32, SheetId)], state: &mut PivotState) {
    if state.sheets.is_empty() {
        return;
    }
    for held in caches(package) {
        let (Some(name), Some(field)) = (held.attribute("name"), held.attribute("sourceName")) else { continue };
        let Some(cache) = held.child("data").and_then(|data| data.child("tabular")).and_then(|tabular| whole(tabular, "pivotCacheId")) else { continue };
        for table in held.child("pivotTables").map_or(&[][..], |tables| &tables.children) {
            let Some((_, sheet)) = sheets.iter().find(|(key, _)| Some(*key) == whole(table, "tabId")) else { continue };
            let Some(table) = state.sheets.get_mut(sheet).and_then(|sheet| sheet.tables.iter_mut().find(|own| Some(own.name.as_str()) == table.attribute("name"))) else { continue };
            let data = state.caches.caches.get(&table.cache_id).filter(|data| data.slicer_id == Some(cache));
            if let Some(at) = data.and_then(|data| data.fields.iter().position(|own| own.name == field)) {
                table.slicers.insert((at as u32, name.to_owned()));
            }
        }
    }
}

/// Whether something that is not read filters the PivotTable `name`: a timeline, or a slicer of another kind.
pub(super) fn unread_filter(package: &Package, name: &str) -> bool {
    fn names(node: &Node, name: &str) -> bool {
        node.children.iter().any(|child| child.local == "pivotTable" && child.attribute("name") == Some(name) || names(child, name))
    }
    let part = |part: &crate::opc::Part, folder: &str| part.name().to_ascii_lowercase().contains(folder);
    package.parts().iter()
        .filter(|own| part(own, "/timelinecaches/") || part(own, "/slicercaches/"))
        // What cannot be read may name it.
        .any(|own| part_tree(package, own.name()).is_none_or(|tree| {
            names(&tree, name) && tree.child("data").and_then(|data| data.child("tabular")).is_none()
        }))
}
