//! The slicers of tables (MS-XLSX 2.3.2): what a drawing's slicer frame shows, read from the sheet's slicers part and
//! the workbook's slicer caches. The slicers of PivotTables are not read yet.

use super::drawing::{Node, part_tree};
use crate::opc::{Package, TargetMode};
use calc_doc_model::{CrossFilter, Slicer};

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

/// The slicer called `name` of the worksheet part `sheet_part`, when it filters a table.
pub(super) fn read(package: &Package, sheet_part: &str, name: &str) -> Option<Slicer> {
    let node = targets(package, Some(sheet_part), SLICER_REL).iter().filter_map(|part| part_tree(package, part))
        .flat_map(|part| part.children).find(|node| node.local == "slicer" && node.attribute("name") == Some(name))?;
    let cache = node.attribute("cache")?;
    let held = targets(package, None, CACHE_REL).iter().filter_map(|part| part_tree(package, part))
        .find(|part| part.attribute("name").is_some_and(|name| name.eq_ignore_ascii_case(cache)))?;
    let table = descendant(&held, "tableSlicerCache")?;
    let whole = |node: &Node, name: &str| node.attribute(name).and_then(|value| value.parse::<u32>().ok());
    Some(Slicer {
        name: name.to_owned(),
        cache: cache.to_owned(),
        caption: node.attribute("caption").map(str::to_owned),
        table: whole(table, "tableId")?,
        column: whole(table, "column")?,
        columns: whole(&node, "columnCount").unwrap_or(1).max(1),
        row_height: whole(&node, "rowHeight").unwrap_or(Slicer::ROW_HEIGHT),
        show_caption: flag(&node, "showCaption", true),
        locked: flag(&node, "lockedPosition", false),
        style: node.attribute("style").map(str::to_owned),
        descending: table.attribute("sortOrder") == Some("descending"),
        custom_lists: flag(table, "customListSort", true),
        cross_filter: match table.attribute("crossFilter") {
            Some("none") => CrossFilter::None,
            Some("showItemsWithNoData") => CrossFilter::InPlace,
            _ => CrossFilter::DataFirst,
        },
        hide_without_data: descendant(&held, "slicerCacheHideItemsWithNoData").is_some(),
    })
}
