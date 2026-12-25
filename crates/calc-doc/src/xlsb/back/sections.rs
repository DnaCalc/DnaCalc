//! The sections of a worksheet beside its cells.

use super::super::formula::Origin;
use super::super::sheet::{ICON_SETS, OPERATORS, PANES, TIME_PERIODS, VALIDATION_TYPES};
use super::super::styles::color as color_attributes;
use super::super::write::Span;
use super::filter;
use super::formulas::{Formulas, Place, Tokens};
use super::sheet::{Block, parsed, put_formula};
use super::styles::color;
use super::{Body, Node, Written};
use crate::xlsb::Cursor;
use std::ops::Range;

/// The records a section has in the part.
pub(super) struct Held<'a> {
    pub(super) part: &'a [u8],
    pub(super) spans: &'a [Span],
    pub(super) blocks: &'a [&'a Block],
    /// The width of a column that names none.
    pub(super) default_width: f64,
}

impl Held<'_> {
    /// The body of the first record of `kind`.
    fn body(&self, kind: u16) -> Option<&[u8]> {
        let mut spans = self.blocks.iter().flat_map(|block| &self.spans[block.records.clone()]);
        spans.find(|span| span.kind == kind).map(|span| &self.part[span.body..span.end])
    }

    /// The items of the section's one block, each with what leads into it: the records of `item`, up to its `end`.
    fn items(&self, item: u16, end: u16) -> Vec<Item> {
        let Some(block) = self.blocks.first() else { return Vec::new() };
        let mut out = Vec::new();
        let inner = block.records.start + 1..block.records.end - 1;
        let mut from = self.spans[block.records.start].end;
        let mut first = None;
        for at in inner {
            let span = &self.spans[at];
            if span.kind == item {
                first = Some(at);
            }
            if span.kind == end
                && let Some(start) = first.take()
            {
                out.push(Item { lead: from, start: self.spans[start].start, end: span.end, records: start..at + 1 });
                from = span.end;
            }
        }
        out
    }

    /// Each of the section's blocks as an item.
    fn whole(&self) -> Vec<Item> {
        let item = |block: &&Block| Item {
            lead: block.start,
            start: self.spans[block.records.start].start,
            end: block.end,
            records: block.records.clone(),
        };
        self.blocks.iter().map(item).collect()
    }
}

struct Item {
    lead: usize,
    start: usize,
    end: usize,
    records: Range<usize>,
}

/// An area of cells, its rows and columns from 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Area {
    pub(crate) rows: (u32, u32),
    pub(crate) columns: (u32, u32),
}

const LAST: (u32, u32) = (1_048_575, 16_383);

/// A cell's address.
pub(super) fn corner_of(text: &str) -> Written<(u32, u32)> {
    let corner = super::super::encode::corner(text);
    match corner.map(|corner| (corner.row, corner.column)) {
        Some((Some((row, _)), Some((column, _)))) => Ok((row, column)),
        _ => Err(format!("the address {text}")),
    }
}

/// An area as SpreadsheetML names it; a whole row or column names no other coordinate.
pub(super) fn area(text: &str) -> Written<Area> {
    let wrong = || format!("the area {text}");
    let (first, last) = text.split_once(':').unwrap_or((text, text));
    let of = |text: &str| super::super::encode::corner(text).ok_or_else(wrong);
    let (first, last) = (of(first)?, of(last)?);
    let row = |corner: &super::super::encode::Corner, whole| corner.row.map_or(whole, |row| row.0);
    let column = |corner: &super::super::encode::Corner, whole| corner.column.map_or(whole, |column| column.0);
    let area = Area { rows: (row(&first, 0), row(&last, LAST.0)), columns: (column(&first, 0), column(&last, LAST.1)) };
    if area.rows.0 <= area.rows.1 && area.columns.0 <= area.columns.1 { Ok(area) } else { Err(wrong()) }
}

impl Area {
    /// An RfX.
    pub(super) fn put(&self, body: &mut Body) {
        body.u32(self.rows.0).u32(self.rows.1).u32(self.columns.0).u32(self.columns.1);
    }

    pub(super) fn text(&self) -> String {
        format!("{}:{} {}:{}", self.rows.0, self.rows.1, self.columns.0, self.columns.1)
    }

    /// Its address, `A1:B2`.
    pub(super) fn address(&self) -> String {
        let corner = |row, column| crate::save::text::a1(row + 1, column + 1);
        format!("{}:{}", corner(self.rows.0, self.columns.0), corner(self.rows.1, self.columns.1))
    }

    pub(super) fn first(&self) -> Origin {
        Origin { row: self.rows.0, column: self.columns.0 }
    }
}

fn areas(node: &Node, name: &str) -> Written<Vec<Area>> {
    node.get(name).ok_or_else(|| format!("{} without {name}", node.name))?.split_ascii_whitespace().map(area).collect()
}

fn put_areas(body: &mut Body, areas: &[Area]) {
    body.u32(areas.len() as u32);
    areas.iter().for_each(|area| area.put(body));
}

/// The attributes that say what is so without them.
pub(super) fn defaults(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "sheetPr" => &[
            ("filterMode", "0"), ("published", "1"), ("syncHorizontal", "0"), ("syncVertical", "0"),
            ("transitionEvaluation", "0"), ("transitionEntry", "0"), ("enableFormatConditionsCalculation", "1"),
        ],
        "outlinePr" => &[("applyStyles", "0"), ("summaryBelow", "1"), ("summaryRight", "1"), ("showOutlineSymbols", "1")],
        "pageSetUpPr" => &[("autoPageBreaks", "1"), ("fitToPage", "0")],
        "sheetView" => &[
            ("windowProtection", "0"), ("showFormulas", "0"), ("showGridLines", "1"), ("showRowColHeaders", "1"),
            ("showZeros", "1"), ("rightToLeft", "0"), ("tabSelected", "0"), ("showRuler", "1"),
            ("showOutlineSymbols", "1"), ("defaultGridColor", "1"), ("showWhiteSpace", "1"), ("view", "normal"),
            ("topLeftCell", "A1"), ("colorId", "64"), ("zoomScale", "100"), ("zoomScaleNormal", "0"),
            ("zoomScaleSheetLayoutView", "0"), ("zoomScalePageLayoutView", "0"),
        ],
        "pane" => &[("xSplit", "0"), ("ySplit", "0"), ("activePane", "topLeft"), ("state", "split")],
        "selection" => &[("pane", "topLeft"), ("activeCell", "A1"), ("activeCellId", "0"), ("sqref", "0:0 0:0")],
        "sheetFormatPr" => &[
            ("baseColWidth", "8"), ("customHeight", "0"), ("zeroHeight", "0"), ("thickTop", "0"), ("thickBottom", "0"),
            ("outlineLevelRow", "0"), ("outlineLevelCol", "0"),
        ],
        "col" => &[
            ("style", "0"), ("hidden", "0"), ("bestFit", "0"), ("customWidth", "0"), ("phonetic", "0"),
            ("outlineLevel", "0"), ("collapsed", "0"),
        ],
        "row" => &[
            ("s", "0"), ("customFormat", "0"), ("hidden", "0"), ("customHeight", "0"), ("outlineLevel", "0"),
            ("collapsed", "0"), ("thickTop", "0"), ("thickBot", "0"), ("ph", "0"),
        ],
        "c" => &[("s", "0"), ("t", "n"), ("ph", "0")],
        "f" => &[("t", "normal"), ("aca", "0"), ("dt2D", "0"), ("dtr", "0"), ("del1", "0"), ("del2", "0")],
        "conditionalFormatting" => &[("pivot", "0")],
        "cfRule" => &[
            ("stopIfTrue", "0"), ("aboveAverage", "1"), ("percent", "0"), ("bottom", "0"), ("equalAverage", "0"),
            ("stdDev", "0"),
        ],
        "cfvo" => &[("gte", "1")],
        "dataBar" => &[("minLength", "10"), ("maxLength", "90"), ("showValue", "1")],
        "iconSet" => &[("iconSet", "3TrafficLights1"), ("showValue", "1"), ("reverse", "0"), ("percent", "1")],
        "dataValidation" => &[
            ("type", "none"), ("errorStyle", "stop"), ("imeMode", "noControl"), ("operator", "between"),
            ("allowBlank", "0"), ("showDropDown", "0"), ("showInputMessage", "0"), ("showErrorMessage", "0"),
        ],
        "hyperlink" => &[("location", ""), ("tooltip", ""), ("display", "")],
        "printOptions" => &[
            ("horizontalCentered", "0"), ("verticalCentered", "0"), ("headings", "0"), ("gridLines", "0"),
            ("gridLinesSet", "1"),
        ],
        "pageSetup" => &[
            ("paperSize", "1"), ("scale", "100"), ("firstPageNumber", "1"), ("fitToWidth", "1"), ("fitToHeight", "1"),
            ("pageOrder", "downThenOver"), ("orientation", "default"), ("usePrinterDefaults", "1"),
            ("blackAndWhite", "0"), ("draft", "0"), ("cellComments", "none"), ("useFirstPageNumber", "0"),
            ("errors", "displayed"), ("horizontalDpi", "600"), ("verticalDpi", "600"), ("copies", "1"),
        ],
        "headerFooter" => {
            &[("differentOddEven", "0"), ("differentFirst", "0"), ("scaleWithDoc", "1"), ("alignWithMargins", "1")]
        }
        "brk" => &[("min", "0"), ("max", "0"), ("man", "0"), ("pt", "0")],
        _ => &[],
    }
}

/// Writes the elements `new` of the section `name`, which were `old`.
pub(super) fn write(
    out: &mut Vec<u8>,
    name: &str,
    old: &[Node],
    new: &[Node],
    held: &Held<'_>,
    formulas: &Formulas<'_>,
) -> Written<()> {
    let children = |nodes: &[Node]| -> Vec<Node> { nodes.iter().flat_map(|node| node.children.clone()).collect() };
    let (before, after) = (children(old), children(new));
    let count = after.len() as u32;
    let first = new.first();
    match name {
        "sheetPr" => properties(out, first, held),
        "dimension" => {
            let mut body = Body::default();
            area(first.and_then(|node| node.get("ref")).ok_or("a dimension")?)?.put(&mut body);
            out.extend(body.record(148));
            Ok(())
        }
        "sheetViews" => {
            let Some(_) = first else { return Err("a sheet without a view".to_owned()) };
            out.extend(Body::default().record(133));
            items(out, held.part, &before, &after, &held.items(137, 138), |node, was, item| view(node, was, item, held))?;
            out.extend(Body::default().record(134));
            Ok(())
        }
        "sheetFormatPr" => match first {
            Some(node) => format(out, node),
            None => Ok(()),
        },
        "cols" => {
            if !after.is_empty() {
                out.extend(Body::default().record(390));
                items(out, held.part, &before, &after, &held.items(60, 60), |node, _, _| column(node, held.default_width))?;
                out.extend(Body::default().record(391));
            }
            Ok(())
        }
        "autoFilter" => {
            let Some(node) = first else { return Ok(()) };
            let block = held.blocks.first();
            let records = block.map_or(0..0, |block| block.records.clone());
            if let Some(block) = block {
                out.extend_from_slice(&held.part[block.start..held.spans[records.start].start]);
            }
            filter::write(out, node, old.first(), &filter::Held { part: held.part, spans: held.spans, records }, &Some)?;
            if let Some(block) = block {
                out.extend_from_slice(&held.part[held.spans[block.records.end - 1].end..block.end]);
            }
            Ok(())
        }
        "mergeCells" => {
            if !after.is_empty() {
                out.extend(Body::default().u32(count).record(177));
                items(out, held.part, &before, &after, &held.items(176, 176), |node, _, _| {
                    let mut body = Body::default();
                    area(node.get("ref").unwrap_or_default())?.put(&mut body);
                    Ok(body.record(176))
                })?;
                out.extend(Body::default().record(178));
            }
            Ok(())
        }
        "conditionalFormatting" => {
            items(out, held.part, old, new, &held.whole(), |node, was, item| condition(node, was, item, held, formulas))
        }
        "dataValidations" => {
            if let Some(node) = first.filter(|_| !after.is_empty()) {
                let mut body = Body::default();
                match held.body(573).filter(|body| body.len() == 18) {
                    Some(held) => body.0.extend_from_slice(&held[..14]),
                    None => _ = body.u16(u16::from(node.flag("disablePrompts", false))).u32(0).u32(0).u32(0),
                }
                out.extend(body.u32(count).record(573));
                items(out, held.part, &before, &after, &held.items(64, 64), |node, was, item| {
                    validation(node, was, item, held, formulas)
                })?;
                out.extend(Body::default().record(574));
            }
            Ok(())
        }
        "hyperlinks" => items(out, held.part, &before, &after, &held.whole(), |node, _, _| {
            node.only(&["ref", "r:id", "location", "tooltip", "display", "xr:uid"], &[])?;
            let mut body = Body::default();
            area(node.get("ref").unwrap_or_default())?.put(&mut body);
            body.nullable(node.get("r:id"));
            for name in ["location", "tooltip", "display"] {
                body.wide(node.get(name).unwrap_or_default());
            }
            Ok(body.record(494))
        }),
        "printOptions" => {
            let names = ["horizontalCentered", "verticalCentered", "headings", "gridLines"];
            let empty = Node::default();
            let node = first.unwrap_or(&empty);
            node.only(&["horizontalCentered", "verticalCentered", "headings", "gridLines", "gridLinesSet"], &[])?;
            let mut flags = u16::from(node.flag("gridLinesSet", true)) << 4;
            for (bit, name) in names.iter().enumerate() {
                flags |= u16::from(node.flag(name, false)) << bit;
            }
            out.extend(Body::default().u16(flags).record(477));
            Ok(())
        }
        "pageMargins" => {
            if let Some(node) = first {
                let mut body = Body::default();
                for name in ["left", "right", "top", "bottom", "header", "footer"] {
                    body.f64(node.number(name)?.ok_or_else(|| format!("no {name} margin"))?);
                }
                out.extend(body.record(476));
            }
            Ok(())
        }
        "pageSetup" => match first {
            Some(node) => page_setup(out, node),
            None => Ok(()),
        },
        "headerFooter" => {
            if let Some(node) = first {
                let texts = ["oddHeader", "oddFooter", "evenHeader", "evenFooter", "firstHeader", "firstFooter"];
                node.only(&["differentOddEven", "differentFirst", "scaleWithDoc", "alignWithMargins"], &texts)?;
                let mut body = Body::default();
                body.u16(
                    u16::from(node.flag("differentOddEven", false))
                        | u16::from(node.flag("differentFirst", false)) << 1
                        | u16::from(node.flag("scaleWithDoc", true)) << 2
                        | u16::from(node.flag("alignWithMargins", true)) << 3,
                );
                for name in texts {
                    body.nullable(node.child(name).map(|text| text.text.as_str()));
                }
                out.extend(body.record(479));
                out.extend(Body::default().record(480));
            }
            Ok(())
        }
        "rowBreaks" | "colBreaks" => {
            let begin = if name == "rowBreaks" { 392 } else { 394 };
            if !after.is_empty() {
                let manual = after.iter().filter(|node| node.flag("man", false)).count() as u32;
                out.extend(Body::default().u32(count).u32(manual).record(begin));
                items(out, held.part, &before, &after, &held.items(396, 396), |node, _, _| {
                    let mut body = Body::default();
                    for name in ["id", "min", "max"] {
                        body.u32(node.number(name)?.unwrap_or(0));
                    }
                    body.u32(u32::from(node.flag("man", false))).u32(u32::from(node.flag("pt", false)));
                    Ok(body.record(396))
                })?;
                out.extend(Body::default().record(begin + 1));
            }
            Ok(())
        }
        "drawing" | "legacyDrawing" | "legacyDrawingHF" => {
            let kind = match name {
                "drawing" => 550,
                "legacyDrawing" => 551,
                _ => 552,
            };
            if let Some(node) = first {
                out.extend(Body::default().wide(node.get("r:id").ok_or("a drawing without its part")?).record(kind));
            }
            Ok(())
        }
        "tableParts" => {
            if !after.is_empty() {
                out.extend(Body::default().u32(count).record(660));
                for node in &after {
                    out.extend(Body::default().wide(node.get("r:id").ok_or("a table without its part")?).record(661));
                }
                out.extend(Body::default().record(662));
            }
            Ok(())
        }
        other => Err(format!("the element {other}")),
    }
}

/// Writes a list: an item that was there keeps its records, another is written with `write`, which gets the item that
/// was at its place.
fn items(
    out: &mut Vec<u8>,
    part: &[u8],
    before: &[Node],
    after: &[Node],
    held: &[Item],
    write: impl Fn(&Node, Option<&Node>, Option<&Item>) -> Written<Vec<u8>>,
) -> Written<()> {
    if before.len() != held.len() {
        return Err(format!("{} items for {} records", before.len(), held.len()));
    }
    let mut next = 0;
    for (index, node) in after.iter().enumerate() {
        let same = (next..before.len()).chain(0..next).find(|at| before[*at] == *node);
        if let Some(at) = same {
            out.extend_from_slice(&part[held[at].lead..held[at].end]);
            next = at + 1;
            continue;
        }
        // The item that this one was: the one it shares its identity with, or the one in its place.
        let uid = node.get("xr:uid");
        let was = before.iter().position(|old| uid.is_some() && old.get("xr:uid") == uid);
        let was = was.or_else(|| (before.len() == after.len()).then_some(index));
        if let Some(at) = was.filter(|at| before[*at].get("xr:uid") == uid) {
            out.extend_from_slice(&part[held[at].lead..held[at].start]);
        }
        out.extend(write(node, was.map(|at| &before[at]), was.map(|at| &held[at]))?);
    }
    Ok(())
}

/// A BrtWsProp (2.4.875): what the element does not say stays.
fn properties(out: &mut Vec<u8>, node: Option<&Node>, held: &Held<'_>) -> Written<()> {
    let empty = Node::default();
    let node = node.unwrap_or(&empty);
    let known = [
        "syncHorizontal", "syncVertical", "transitionEvaluation", "transitionEntry", "published", "codeName", "filterMode",
        "enableFormatConditionsCalculation",
    ];
    node.only(&known, &["tabColor", "outlinePr", "pageSetUpPr"])?;
    let outline = node.child("outlinePr").unwrap_or(&empty);
    let page = node.child("pageSetUpPr").unwrap_or(&empty);
    let old = held.body(147).filter(|body| body.len() >= 19);
    let mut flags = old.map_or(0x0204C9, |body| u32::from_le_bytes([body[0], body[1], body[2], 0]));
    for (bit, on) in [
        (0, page.flag("autoPageBreaks", true)),
        (3, node.flag("published", true)),
        (5, outline.flag("applyStyles", false)),
        (6, outline.flag("summaryBelow", true)),
        (7, outline.flag("summaryRight", true)),
        (8, page.flag("fitToPage", false)),
        (10, outline.flag("showOutlineSymbols", true)),
        (12, node.flag("syncHorizontal", false)),
        (13, node.flag("syncVertical", false)),
        (14, node.flag("transitionEvaluation", false)),
        (15, node.flag("transitionEntry", false)),
        (16, node.flag("filterMode", false)),
        (17, node.flag("enableFormatConditionsCalculation", true)),
    ] {
        flags = flags & !(1 << bit) | u32::from(on) << bit;
    }
    let mut body = Body::default();
    body.0.extend_from_slice(&flags.to_le_bytes()[..3]);
    // The color the tab had, where it is the same.
    let tab = node.child("tabColor");
    let kept = old.map(|body| &body[3..11]).filter(|held| {
        let mut said = color_attributes(&mut Cursor::new(held)).unwrap_or_default();
        said.retain(|(name, _)| *name != "auto");
        let wanted: Vec<_> = tab.iter().flat_map(|tab| &tab.attributes).map(|(name, value)| (name.as_str(), value)).collect();
        said.sort();
        said.iter().map(|(name, value)| (*name, value)).collect::<Vec<_>>() == wanted
    });
    match (kept, tab) {
        (Some(kept), _) => body.0.extend_from_slice(kept),
        (None, Some(_)) => body.0.extend(color(tab)?),
        // No color of its own: the index 64, as Excel writes it.
        (None, None) => body.0.extend([0, 64, 0, 0, 0, 0, 0, 0]),
    }
    body.0.extend_from_slice(old.map_or(&[0xFF; 8], |body| &body[11..19]));
    body.wide(node.get("codeName").unwrap_or_default());
    out.extend(body.record(147));
    Ok(())
}

fn format(out: &mut Vec<u8>, node: &Node) -> Written<()> {
    let known = [
        "baseColWidth", "defaultColWidth", "defaultRowHeight", "customHeight", "zeroHeight", "thickTop", "thickBottom",
        "outlineLevelRow", "outlineLevelCol",
    ];
    node.only(&known, &[])?;
    let width = node.number::<f64>("defaultColWidth")?.map_or(u32::MAX, |width| (width * 256.0).round() as u32);
    let mut body = Body::default();
    body.u32(width).u16(node.number("baseColWidth")?.unwrap_or(8));
    body.u16((node.number::<f64>("defaultRowHeight")?.unwrap_or(15.0) * 20.0).round() as u16);
    let mut flags = 0u16;
    for (bit, name) in ["customHeight", "zeroHeight", "thickTop", "thickBottom"].iter().enumerate() {
        flags |= u16::from(node.flag(name, false)) << bit;
    }
    body.u16(flags);
    body.u8(node.number("outlineLevelRow")?.unwrap_or(0)).u8(node.number("outlineLevelCol")?.unwrap_or(0));
    out.extend(body.record(485));
    Ok(())
}

fn column(node: &Node, default_width: f64) -> Written<Vec<u8>> {
    let known =
        ["min", "max", "width", "style", "hidden", "bestFit", "customWidth", "phonetic", "outlineLevel", "collapsed"];
    node.only(&known, &[])?;
    let number = |name: &str| node.number::<u32>(name)?.filter(|at| (1..=16_384).contains(at)).ok_or("a column".to_owned());
    let mut body = Body::default();
    body.u32(number("min")? - 1).u32(number("max")? - 1);
    body.u32((node.number::<f64>("width")?.unwrap_or(default_width) * 256.0).round() as u32);
    body.u32(node.number("style")?.unwrap_or(0));
    let mut flags = (node.number::<u16>("outlineLevel")?.unwrap_or(0) & 7) << 8;
    for (name, bit) in [("hidden", 0), ("customWidth", 1), ("bestFit", 2), ("phonetic", 3), ("collapsed", 12)] {
        flags |= u16::from(node.flag(name, false)) << bit;
    }
    Ok(body.u16(flags).record(60))
}

fn view(node: &Node, was: Option<&Node>, item: Option<&Item>, held: &Held<'_>) -> Written<Vec<u8>> {
    let known = [
        "windowProtection", "showFormulas", "showGridLines", "showRowColHeaders", "showZeros", "rightToLeft",
        "tabSelected", "showRuler", "showOutlineSymbols", "defaultGridColor", "showWhiteSpace", "view", "topLeftCell",
        "colorId", "zoomScale", "zoomScaleNormal", "zoomScaleSheetLayoutView", "zoomScalePageLayoutView",
        "workbookViewId",
    ];
    node.only(&known, &["pane", "selection"])?;
    let mut flags = 0u16;
    for (bit, (name, absent)) in [
        ("windowProtection", false), ("showFormulas", false), ("showGridLines", true), ("showRowColHeaders", true),
        ("showZeros", true), ("rightToLeft", false), ("tabSelected", false), ("showRuler", true),
        ("showOutlineSymbols", true), ("defaultGridColor", true),
    ]
    .into_iter()
    .enumerate()
    {
        flags |= u16::from(node.flag(name, absent)) << bit;
    }
    flags |= u16::from(!node.flag("showWhiteSpace", true)) << 10;
    let mut body = Body::default();
    body.u16(flags);
    body.u32(node.one_of("view", &["normal", "pageBreakPreview", "pageLayout"])?.unwrap_or(0) as u32);
    let (top, left) = node.get("topLeftCell").map_or(Ok((0, 0)), corner_of)?;
    body.u32(top).u32(left).u8(node.number("colorId")?.unwrap_or(64)).u8(0).u16(0);
    body.u16(node.number("zoomScale")?.unwrap_or(100));
    for name in ["zoomScaleNormal", "zoomScaleSheetLayoutView", "zoomScalePageLayoutView"] {
        body.u16(node.number(name)?.unwrap_or(0));
    }
    body.u32(node.number("workbookViewId")?.unwrap_or(0));
    let mut out = body.record(137);
    if let (Some(was), Some(item)) = (was, item)
        && was.children == node.children
    {
        // The panes and selections as they are, up to the view's end.
        let last = &held.spans[item.records.end - 1];
        out.extend_from_slice(&held.part[held.spans[item.records.start].end..last.end]);
        return Ok(out);
    }
    let pane_of = |node: &Node, name: &str| Ok::<_, String>(node.one_of(name, &PANES)?.unwrap_or(3) as u32);
    if let Some(pane) = node.child("pane") {
        let (top, left) = pane.get("topLeftCell").map_or(Ok((0, 0)), corner_of)?;
        let mut body = Body::default();
        body.f64(pane.number("xSplit")?.unwrap_or(0.0)).f64(pane.number("ySplit")?.unwrap_or(0.0));
        body.u32(top).u32(left).u32(pane_of(pane, "activePane")?);
        body.u8([0, 1, 2][pane.one_of("state", &["split", "frozenSplit", "frozen"])?.unwrap_or(0)]);
        out.extend(body.record(151));
    }
    let empty = Node::default();
    let mut selections: Vec<&Node> = node.children.iter().filter(|child| child.name == "selection").collect();
    if selections.is_empty() {
        selections.push(&empty);
    }
    for node in selections {
        let (row, column) = node.get("activeCell").map_or(Ok((0, 0)), corner_of)?;
        let cells = if node.get("sqref").is_some() { areas(node, "sqref")? } else { vec![area("A1")?] };
        let mut body = Body::default();
        body.u32(pane_of(node, "pane")?).u32(row).u32(column).u32(node.number("activeCellId")?.unwrap_or(0));
        put_areas(&mut body, &cells);
        out.extend(body.record(152));
    }
    out.extend(Body::default().record(138));
    Ok(out)
}

fn page_setup(out: &mut Vec<u8>, node: &Node) -> Written<()> {
    let known = [
        "paperSize", "scale", "firstPageNumber", "fitToWidth", "fitToHeight", "pageOrder", "orientation",
        "usePrinterDefaults", "blackAndWhite", "draft", "cellComments", "useFirstPageNumber", "errors", "horizontalDpi",
        "verticalDpi", "copies", "r:id",
    ];
    node.only(&known, &[])?;
    let mut body = Body::default();
    for (name, absent) in [("paperSize", 1), ("scale", 100), ("horizontalDpi", 600), ("verticalDpi", 600), ("copies", 1)] {
        body.u32(node.number(name)?.unwrap_or(absent));
    }
    body.u32(node.number::<i32>("firstPageNumber")?.unwrap_or(1) as u32);
    for name in ["fitToWidth", "fitToHeight"] {
        body.u32(node.number(name)?.unwrap_or(1));
    }
    let orientation = node.one_of("orientation", &["default", "portrait", "landscape"])?.unwrap_or(0);
    let comments = node.one_of("cellComments", &["none", "asDisplayed", "atEnd"])?.unwrap_or(0);
    let mut flags = (node.one_of("errors", &["displayed", "blank", "dash", "NA"])?.unwrap_or(0) as u16) << 9;
    for (on, bit) in [
        (node.get("pageOrder") == Some("overThenDown"), 0),
        (orientation == 2, 1),
        (node.flag("blackAndWhite", false), 3),
        (node.flag("draft", false), 4),
        (comments != 0, 5),
        (orientation == 0, 6),
        (node.flag("useFirstPageNumber", false), 7),
        (comments == 2, 8),
    ] {
        flags |= u16::from(on) << bit;
    }
    out.extend(body.u16(flags).nullable(node.get("r:id")).record(478));
    Ok(())
}

/// The place of an item's first cell, from which its rules count.
fn origin_of(areas: &[Area]) -> Origin {
    areas.first().map(Area::first).unwrap_or_default()
}

/// The formulas that a record holds from `at` on, `count` of them.
fn formulas_at(body: &[u8], mut at: usize, count: usize) -> Option<Vec<Tokens>> {
    let mut out = Vec::new();
    for _ in 0..count {
        let tokens = parsed(body.get(at..)?).ok()?;
        at += 8 + tokens.0.len() + tokens.1.len();
        out.push(tokens);
    }
    Some(out)
}

fn condition(
    node: &Node,
    was: Option<&Node>,
    item: Option<&Item>,
    held: &Held<'_>,
    formulas: &Formulas<'_>,
) -> Written<Vec<u8>> {
    node.only(&["sqref", "pivot"], &["cfRule"])?;
    let cells = areas(node, "sqref")?;
    let origin = origin_of(&cells);
    let mut body = Body::default();
    body.u32(node.children.len() as u32).u32(u32::from(node.flag("pivot", false)));
    put_areas(&mut body, &cells);
    let mut out = body.record(461);
    // The rules the format had, each from its begin record to its end record.
    let from = was.map(|was| areas(was, "sqref").map(|cells| origin_of(&cells))).transpose()?;
    let mut rules = Vec::new();
    let mut first = None;
    for at in item.iter().flat_map(|item| item.records.clone()) {
        match held.spans[at].kind {
            463 => first = Some(at),
            464 => rules.extend(first.take().map(|first| first..at + 1)),
            _ => {}
        }
    }
    let known = was.filter(|was| was.children.len() == rules.len()).map_or(&[][..], |was| &was.children);
    for (index, rule) in node.children.iter().enumerate() {
        let found = known.iter().position(|old| old == rule);
        let near = found.or((known.len() == node.children.len()).then_some(index));
        let records = near.map(|at| rules[at].clone());
        let stays = found.is_some() && (rule.child("formula").is_none() || from == Some(origin));
        if let Some(records) = records.as_ref().filter(|_| stays) {
            out.extend_from_slice(&held.part[held.spans[records.start].start..held.spans[records.end - 1].end]);
            continue;
        }
        let spans = records.map_or(&[][..], |records| &held.spans[records]);
        out.extend(condition_rule(rule, origin, spans, from, held.part, formulas)?);
    }
    out.extend(Body::default().record(462));
    Ok(out)
}

/// A rule of a conditional format; `held` are the records of the rule in its place, whose cells began at `from`.
fn condition_rule(
    node: &Node,
    origin: Origin,
    held: &[Span],
    from: Option<Origin>,
    part: &[u8],
    formulas: &Formulas<'_>,
) -> Written<Vec<u8>> {
    let known = [
        "type", "dxfId", "priority", "stopIfTrue", "aboveAverage", "percent", "bottom", "operator", "text", "timePeriod",
        "rank", "stdDev", "equalAverage",
    ];
    node.only(&known, &["formula", "colorScale", "dataBar", "iconSet"])?;
    let kind = node.get("type").unwrap_or_default();
    let (above, equal) = (node.flag("aboveAverage", true), node.flag("equalAverage", false));
    // CFType, CFTemp and the parameter of the rule.
    let (kind, template, parameter): (u32, u32, u32) = match kind {
        "cellIs" => (1, 0, node.one_of("operator", &OPERATORS)?.ok_or("a comparison without its operator")? as u32 + 1),
        "expression" => (2, 1, 0),
        "colorScale" => (3, 2, 0),
        "dataBar" => (4, 3, 0),
        "top10" => (5, 5, node.number("rank")?.unwrap_or(10)),
        "iconSet" => (6, 4, 0),
        "uniqueValues" => (2, 7, 0),
        "containsText" => (2, 8, 0),
        "notContainsText" => (2, 8, 1),
        "beginsWith" => (2, 8, 2),
        "endsWith" => (2, 8, 3),
        "containsBlanks" => (2, 9, 0),
        "notContainsBlanks" => (2, 10, 0),
        "containsErrors" => (2, 11, 0),
        "notContainsErrors" => (2, 12, 0),
        "timePeriod" => {
            let period = node.one_of("timePeriod", &TIME_PERIODS)?.ok_or("a rule for dates without its period")? as u32;
            // CFDateOper counts the periods in another order than CFTemp.
            let oper = [0, 6, 1, 2, 5, 8, 3, 7, 4, 9][period as usize];
            (2, 15 + period, oper)
        }
        "aboveAverage" => {
            let template = match (above, equal) {
                (true, false) => 25,
                (false, false) => 26,
                (true, true) => 29,
                (false, true) => 30,
            };
            (2, template, node.number("stdDev")?.unwrap_or(0))
        }
        "duplicateValues" => (2, 27, 0),
        other => return Err(format!("the condition {other}")),
    };
    let visual = matches!(kind, 3 | 4 | 6);
    let begin = held.iter().find(|span| span.kind == 463).map(|span| &part[span.body..span.end]);
    // The parameter and the flags of a rule of the same kind stay where the element says nothing of them.
    let same = begin.filter(|body| body.len() >= 46 && body[..8] == [kind.to_le_bytes(), template.to_le_bytes()].concat());
    let mut body = Body::default();
    body.u32(kind).u32(template);
    body.u32(if visual { u32::MAX } else { node.number("dxfId")?.unwrap_or(u32::MAX) });
    body.u32(node.number::<i32>("priority")?.unwrap_or(1) as u32).u32(parameter).u32(0).u32(0);
    let average = matches!(template, 25 | 29);
    let flags = u16::from(node.flag("stopIfTrue", false)) << 1
        | u16::from(average) << 2
        | u16::from(node.flag("bottom", false)) << 3
        | u16::from(node.flag("percent", false)) << 4;
    body.u16(flags);
    let texts: Vec<&Node> = node.children.iter().filter(|child| child.name == "formula").collect();
    let held_formulas = same.and_then(|body| {
        let count = (0..3).filter(|at| body[30 + 4 * at..34 + 4 * at] != [0; 4]).count();
        let text = u32::from_le_bytes(body[42..46].try_into().ok()?);
        let at = 46 + if text == u32::MAX { 0 } else { 2 * text as usize };
        formulas_at(body, at, count)
    });
    let mut tokens = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let was = held_formulas.as_ref().and_then(|held| held.get(index)).zip(from);
        tokens.push(formulas.tokens(&text.text, origin, was, Place::Rule)?);
    }
    if tokens.len() > 3 {
        return Err("a rule of more than three formulas".to_owned());
    }
    for index in 0..3 {
        body.u32(tokens.get(index).map_or(0, |tokens| tokens.0.len() as u32));
    }
    body.nullable(node.get("text").filter(|_| template == 8));
    tokens.iter().for_each(|tokens| put_formula(&mut body, tokens));
    let mut out = body.record(463);
    let scale = |name: &str| node.child(name).ok_or_else(|| format!("no {name}"));
    let values = |node: &Node, out: &mut Vec<u8>| -> Written<()> {
        let mut seen = 0;
        let held: Vec<&Span> = held.iter().filter(|span| span.kind == 471).collect();
        for child in &node.children {
            if child.name == "cfvo" {
                let was = held.get(seen).map(|span| &part[span.body..span.end]);
                out.extend(threshold(child, node.name == "iconSet", origin, was, from, formulas)?);
                seen += 1;
            } else {
                let mut body = Body::default();
                body.0.extend(color(Some(child))?);
                out.extend(body.record(564));
            }
        }
        Ok(())
    };
    match kind {
        3 => {
            let node = scale("colorScale")?;
            node.only(&[], &["cfvo", "color"])?;
            out.extend(Body::default().record(469));
            values(node, &mut out)?;
            out.extend(Body::default().record(470));
        }
        4 => {
            let node = scale("dataBar")?;
            node.only(&["minLength", "maxLength", "showValue"], &["cfvo", "color"])?;
            let mut body = Body::default();
            body.u8(node.number("minLength")?.unwrap_or(10)).u8(node.number("maxLength")?.unwrap_or(90));
            out.extend(body.u8(u8::from(node.flag("showValue", true))).record(467));
            values(node, &mut out)?;
            out.extend(Body::default().record(468));
        }
        6 => {
            let node = scale("iconSet")?;
            node.only(&["iconSet", "showValue", "reverse", "percent"], &["cfvo"])?;
            let set = node.one_of("iconSet", &ICON_SETS)?.unwrap_or(3) as u32;
            let flags = u16::from(!node.flag("showValue", true)) << 1 | u16::from(node.flag("reverse", false)) << 2;
            out.extend(Body::default().u32(set).u16(flags).record(465));
            values(node, &mut out)?;
            out.extend(Body::default().record(466));
        }
        _ => {}
    }
    out.extend(Body::default().record(464));
    Ok(out)
}

/// A BrtCFVO (2.4.334).
fn threshold(
    node: &Node,
    icons: bool,
    origin: Origin,
    held: Option<&[u8]>,
    from: Option<Origin>,
    formulas: &Formulas<'_>,
) -> Written<Vec<u8>> {
    node.only(&["type", "val", "gte"], &[])?;
    let kind = node.one_of("type", &["", "num", "min", "max", "percent", "percentile", "", "formula"])?.ok_or("a threshold")?;
    let value = node.get("val").unwrap_or_default();
    let number = value.trim().parse::<f64>().ok().filter(|_| kind != 7);
    let mut body = Body::default();
    body.u32(kind as u32).f64(number.unwrap_or(0.0));
    body.u32(u32::from(icons)).u32(u32::from(node.flag("gte", true)));
    if number.is_some() || matches!(kind, 2 | 3) {
        return Ok(body.u32(0).record(471));
    }
    let was = held.and_then(|body| formulas_at(body, 24, 1));
    let was = was.as_ref().and_then(|tokens| tokens.first()).zip(from);
    let tokens = formulas.tokens(value, origin, was, Place::Rule)?;
    body.u32(tokens.0.len() as u32);
    put_formula(&mut body, &tokens);
    Ok(body.record(471))
}

/// A BrtDVal (2.4.356).
fn validation(
    node: &Node,
    was: Option<&Node>,
    item: Option<&Item>,
    held: &Held<'_>,
    formulas: &Formulas<'_>,
) -> Written<Vec<u8>> {
    let known = [
        "type", "errorStyle", "imeMode", "operator", "allowBlank", "showDropDown", "showInputMessage", "showErrorMessage",
        "errorTitle", "error", "promptTitle", "prompt", "sqref", "xr:uid",
    ];
    node.only(&known, &["formula1", "formula2"])?;
    let kind = node.one_of("type", &VALIDATION_TYPES)?.unwrap_or(0) as u32;
    let modes = super::super::sheet::INPUT_MODES;
    let mut flags = kind
        | (node.one_of("errorStyle", &["stop", "warning", "information"])?.unwrap_or(0) as u32) << 4
        | (node.one_of("imeMode", &modes)?.unwrap_or(0) as u32) << 10
        | (node.one_of("operator", &OPERATORS)?.unwrap_or(0) as u32) << 20;
    for (name, bit) in [("allowBlank", 8), ("showDropDown", 9), ("showInputMessage", 18), ("showErrorMessage", 19)] {
        flags |= u32::from(node.flag(name, false)) << bit;
    }
    let cells = areas(node, "sqref")?;
    let mut body = Body::default();
    body.u32(flags);
    put_areas(&mut body, &cells);
    for name in ["errorTitle", "error", "promptTitle", "prompt"] {
        body.nullable(node.get(name));
    }
    let origin = origin_of(&cells);
    let from = was.map(|was| areas(was, "sqref").map(|cells| origin_of(&cells))).transpose()?;
    let span = item.map(|item| &held.spans[item.records.start]);
    let tokens = span.and_then(|span| {
        let body = &held.part[span.body..span.end];
        let areas = u32::from_le_bytes(body.get(4..8)?.try_into().ok()?) as usize;
        let mut at = 8 + 16 * areas;
        for _ in 0..4 {
            let length = u32::from_le_bytes(body.get(at..at + 4)?.try_into().ok()?);
            at += 4 + if length == u32::MAX { 0 } else { 2 * length as usize };
        }
        formulas_at(body, at, 2)
    });
    for (index, name) in ["formula1", "formula2"].iter().enumerate() {
        let tokens = match node.child(name).filter(|child| !child.text.is_empty()) {
            Some(child) => {
                let was = tokens.as_ref().and_then(|held| held.get(index)).filter(|held| !held.0.is_empty()).zip(from);
                let place = if kind == 3 { Place::List } else { Place::Rule };
                formulas.tokens(&child.text, origin, was, place)?
            }
            None => Tokens::default(),
        };
        put_formula(&mut body, &tokens);
    }
    Ok(body.record(64))
}
