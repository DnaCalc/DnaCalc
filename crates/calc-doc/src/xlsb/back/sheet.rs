//! A worksheet part: the inverse of [`crate::xlsb::sheet`]. Its sections keep their records where their SpreadsheetML
//! is the same; the cells are compared row by row and cell by cell.

use super::super::formula::Origin;
use super::super::parts::Shared;
use super::super::sheet as reader;
use super::super::write::{CellValue, Span, column_spans, error_code, is_cell, row_header, spans};
use super::formulas::{Formulas, Place, Tokens};
use super::sections::{self, Area, area, corner_of};
use super::{Body, Node, Written, tidy_look};
use crate::xml::{XmlEvent, XmlPart};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// What the cells of a save need beside the sheet's own part. Rows and columns count from 0.
pub(crate) struct Source<'a> {
    /// The cell of the opened file that a cell of the saved one was, `None` for a new one.
    pub(crate) back: &'a dyn Fn((u32, u32)) -> Option<(u32, u32)>,
    /// Whether any cell moved.
    pub(crate) moved: bool,
    /// The formula of a cell as a file stores it.
    pub(crate) formula: &'a dyn Fn((u32, u32)) -> Option<String>,
}

/// The kinds of section in the order the part holds them, each with its Begin record and its End record (the same for
/// a section of one record) and its element.
const SECTIONS: [(u16, u16, &str); 40] = [
    (147, 147, "sheetPr"),
    (148, 148, "dimension"),
    (133, 134, "sheetViews"),
    (485, 485, "sheetFormatPr"),
    (390, 391, "cols"),
    (145, 146, "sheetData"),
    (663, 663, "sheetCalcPr"),
    (678, 678, "sheetProtection"),
    (535, 535, "sheetProtection"),
    (680, 680, "protectedRanges"),
    (536, 536, "protectedRanges"),
    (500, 501, "scenarios"),
    (161, 162, "autoFilter"),
    (530, 531, "sortState"),
    (495, 496, "dataConsolidate"),
    (422, 425, "customSheetViews"),
    (177, 178, "mergeCells"),
    (537, 537, "phoneticPr"),
    (461, 462, "conditionalFormatting"),
    (573, 574, "dataValidations"),
    (494, 494, "hyperlinks"),
    (477, 477, "printOptions"),
    (476, 476, "pageMargins"),
    (478, 478, "pageSetup"),
    (479, 480, "headerFooter"),
    (392, 393, "rowBreaks"),
    (394, 395, "colBreaks"),
    (625, 625, "customProperties"),
    (605, 606, "cellWatches"),
    (648, 650, "ignoredErrors"),
    (594, 595, "smartTags"),
    (550, 550, "drawing"),
    (551, 551, "legacyDrawing"),
    (552, 552, "legacyDrawingHF"),
    (562, 562, "picture"),
    (638, 640, "oleObjects"),
    (643, 645, "controls"),
    (554, 555, "webPublishItems"),
    (660, 662, "tableParts"),
    (35, 36, "extLst"),
];
const BRT_AC_BEGIN: u16 = 37;
const BRT_AC_END: u16 = 38;

fn place_of(name: &str) -> Written<usize> {
    SECTIONS.iter().position(|section| section.2 == name).ok_or_else(|| format!("the element {name}"))
}

/// The records of one section (or of one of its items), with the alternate-content blocks that lead into them.
#[derive(Clone)]
pub(super) struct Block {
    place: usize,
    /// The records after the lead, by their place in the part.
    pub(super) records: Range<usize>,
    /// Where its bytes start, with the lead.
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The records of the part after BrtBeginSheet and before BrtEndSheet as blocks. A record of no known section stays
/// with the one before it.
fn blocks(spans: &[Span]) -> Written<(usize, Vec<Block>, usize)> {
    const BRT_BEGIN_SHEET: u16 = 129;
    const BRT_END_SHEET: u16 = 130;
    let first = spans.first().filter(|span| span.kind == BRT_BEGIN_SHEET).ok_or("no BrtBeginSheet")?;
    let last = spans.iter().rposition(|span| span.kind == BRT_END_SHEET).ok_or("no BrtEndSheet")?;
    let mut out: Vec<Block> = Vec::new();
    let mut lead = None;
    let mut at = 1;
    while at < last {
        let kind = spans[at].kind;
        let until = |end: u16| -> Written<usize> {
            let mut depth = 0;
            for (index, span) in spans.iter().enumerate().take(last).skip(at) {
                if span.kind == kind && kind != end {
                    depth += 1;
                } else if span.kind == end {
                    depth -= i32::from(kind != end);
                    if depth <= 0 {
                        return Ok(index);
                    }
                }
            }
            Err(format!("the record {kind} without its end"))
        };
        if kind == BRT_AC_BEGIN {
            lead.get_or_insert(spans[at].start);
            at = until(BRT_AC_END)? + 1;
            continue;
        }
        let known = SECTIONS.iter().position(|section| section.0 == kind);
        let close = known.map_or(Ok(at), |place| until(SECTIONS[place].1))?;
        let start = lead.take().unwrap_or(spans[at].start);
        match (known, out.last_mut()) {
            (Some(place), _) => out.push(Block { place, records: at..close + 1, start, end: spans[close].end }),
            (None, Some(before)) => before.end = spans[close].end,
            (None, None) => return Err(format!("the record {kind} first in the part")),
        }
        at = close + 1;
    }
    // Alternate content that leads into nothing stays at the end.
    if let (Some(_), Some(block)) = (lead, out.last_mut()) {
        block.end = spans[last].start;
    }
    Ok((first.end, out, spans[last].start))
}

/// Where the elements of a worksheet are in its bytes.
struct Outline<'a> {
    bytes: &'a [u8],
    /// The root's start tag.
    root: Range<usize>,
    /// The elements in the root, in order, `sheetData` without its rows.
    elements: Vec<(String, Range<usize>)>,
    /// The rows, by their number from 0.
    rows: BTreeMap<u32, Range<usize>>,
}

impl<'a> Outline<'a> {
    fn read(bytes: &'a [u8]) -> Written<Self> {
        let part = XmlPart::from_bytes("sheet", bytes.to_vec());
        let mut reader = part.reader();
        let mut out = Outline { bytes, root: 0..0, elements: Vec::new(), rows: BTreeMap::new() };
        let mut data = false;
        while let Some(event) = reader.next_event().map_err(|error| error.to_string())? {
            let (start, end) = reader.span();
            match event {
                XmlEvent::Start(_) if out.root.end == 0 => out.root = start..end,
                XmlEvent::Start(element) if !data && element.name.local == "sheetData" => {
                    data = true;
                    out.elements.push(("sheetData".to_owned(), start..end));
                }
                XmlEvent::Start(element) => {
                    let end = reader.skip_element().map_err(|error| error.to_string())?;
                    if data {
                        let row: u32 = element
                            .attribute("r")
                            .and_then(|row| row.trim().parse().ok())
                            .filter(|row| (1..=1_048_576).contains(row))
                            .ok_or("a row without its number")?;
                        out.rows.insert(row - 1, start..end);
                    } else {
                        out.elements.push((element.name.local.to_string(), start..end));
                    }
                }
                XmlEvent::End(name) if name.local == "sheetData" => data = false,
                _ => {}
            }
        }
        Ok(out)
    }

    /// The element at `range`, read with the root's namespaces.
    fn node(&self, range: &Range<usize>) -> Written<Node> {
        let tag = &self.bytes[self.root.clone()];
        let name = tag[1..].iter().position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>')).unwrap_or(0);
        let mut document = tag.to_vec();
        document.extend_from_slice(&self.bytes[range.clone()]);
        document.extend_from_slice(b"</");
        document.extend_from_slice(&tag[1..name + 1]);
        document.push(b'>');
        Node::document(&document)?.children.pop().ok_or_else(|| "an element".to_owned())
    }

    fn nodes(&self, name: &str) -> Written<Vec<Node>> {
        self.elements.iter().filter(|element| element.0 == name).map(|(_, range)| self.node(range)).collect()
    }

    fn raw(&self, name: &str) -> Vec<&[u8]> {
        self.elements.iter().filter(|element| element.0 == name).map(|(_, range)| &self.bytes[range.clone()]).collect()
    }
}

/// Whether an extension is DNA Calc's own note of which rows were hidden by hand in an outline. Excel has no record
/// for one, so an .xlsb file goes without it: the rows stay hidden.
fn of_ours(extension: &Node) -> bool {
    extension.name == "ext" && extension.get("uri") == Some(crate::load::outline::NAMESPACE)
}

fn of_excel(lists: Vec<Node>) -> Vec<Node> {
    lists.into_iter().flat_map(|list| list.children).filter(|extension| !of_ours(extension)).collect()
}

/// The part, and whether it holds a formula without a result: Excel has to calculate it when it opens the workbook.
pub(super) fn rewrite(
    part: &[u8],
    old: &[u8],
    new: &[u8],
    shared: &Shared,
    tab: Option<u32>,
    moves: Option<super::Moves<'_>>,
    source: &Source<'_>,
    fonts: &[Node],
) -> Written<(Vec<u8>, bool)> {
    let spans = spans(part)?;
    let (head, held, tail) = blocks(&spans)?;
    let (old, new) = (Outline::read(old)?, Outline::read(new)?);
    let formulas = Formulas { shared, sheet: tab };
    let mut out = Vec::with_capacity(part.len() + 1024);
    out.extend_from_slice(&part[..head]);
    let format = new.nodes("sheetFormatPr")?;
    let height = format.first().map_or(Ok(None), |node| node.number::<f64>("defaultRowHeight"))?;
    // Without one, the width that a new sheet's columns have.
    let default_width = format.first().map_or(Ok(None), |node| node.number("defaultColWidth"))?.unwrap_or(9.140625);
    let default_height = height.map_or(300, |points| (points * 20.0).round() as u16);
    let mut names: BTreeSet<usize> = held.iter().map(|block| block.place).collect();
    for (name, _) in &new.elements {
        names.insert(place_of(name)?);
    }
    // Records first in the part that no section holds do not exist (`blocks` refuses them).
    let mut done = BTreeSet::new();
    let mut uncalculated = false;
    for place in names {
        let name = SECTIONS[place].2;
        // The records of protection come in pairs of two kinds, which are one element.
        if !done.insert(name) {
            continue;
        }
        let own: Vec<&Block> = held.iter().filter(|block| SECTIONS[block.place].2 == name).collect();
        if name == "sheetData" {
            let block = own.first().ok_or("no BrtBeginSheetData")?;
            uncalculated = cells(&mut out, part, &spans, block, &old, &new, &formulas, source, fonts, default_height)?;
            continue;
        }
        let unchanged = old.raw(name) == new.raw(name)
            || name == "extLst" && of_excel(old.nodes(name)?) == of_excel(new.nodes(name)?);
        // The conversion carries only some of the extension's records: they move below.
        if unchanged || name == "extLst" && moves.is_some() {
            own.iter().for_each(|block| out.extend_from_slice(&part[block.start..block.end]));
            continue;
        }
        let context = sections::Held { part, spans: &spans, blocks: &own, default_width };
        sections::write(&mut out, name, &old.nodes(name)?, &new.nodes(name)?, &context, &formulas)?;
    }
    out.extend_from_slice(&part[tail..]);
    if let Some(moves) = moves {
        out = super::moved_records(out, moves, tab, shared)?;
    }
    verify(&out, &new, shared, tab)?;
    Ok((out, uncalculated))
}

/// Converts the written part again and compares it with the planned one.
fn verify(part: &[u8], planned: &Outline<'_>, shared: &Shared, tab: Option<u32>) -> Written<()> {
    let again = reader::convert("sheet", part, tab.map(|tab| tab as usize), shared, false).map_err(|error| error.to_string())?;
    let again = Outline::read(&again)?;
    let sections = |outline: &Outline<'_>| -> Written<Vec<Node>> {
        let mut nodes = Vec::new();
        for (name, range) in &outline.elements {
            if name != "sheetData" {
                nodes.push(tidy(outline.node(range)?));
            }
        }
        nodes.retain(|node| {
            let list = matches!(node.name.as_str(), "mergeCells" | "hyperlinks" | "cols" | "dataValidations" | "rowBreaks" | "colBreaks");
            !(node.children.is_empty() && (list || node.attributes.is_empty()))
        });
        Ok(nodes)
    };
    let (mut written, wanted) = (sections(&again)?, sections(planned)?);
    // A column that names no width is written with the sheet's.
    for (written, wanted) in written.iter_mut().zip(&wanted).filter(|(_, wanted)| wanted.name == "cols") {
        for (written, wanted) in written.children.iter_mut().zip(&wanted.children) {
            if wanted.get("width").is_none() {
                written.attributes.remove("width");
            }
        }
    }
    if let Some((written, wanted)) = written.iter().zip(&wanted).find(|(written, wanted)| written != wanted) {
        return Err(written.difference(wanted).unwrap_or_default());
    }
    if written.len() != wanted.len() {
        return Err(format!("{} sections for {}", written.len(), wanted.len()));
    }
    if !again.rows.keys().eq(planned.rows.keys()) {
        return Err("other rows".to_owned());
    }
    let arrays = arrays(planned)?;
    for (row, range) in &planned.rows {
        let other = &again.rows[row];
        if again.bytes[other.clone()] == planned.bytes[range.clone()] {
            continue;
        }
        let (mut written, mut wanted) = (tidy(again.node(other)?), tidy(planned.node(range)?));
        // A formula shared among cells says the same as the cells' own.
        let arrays = in_row(&arrays, *row);
        for (written, wanted) in written.children.iter_mut().zip(&mut wanted.children) {
            let filled = || cell_at(wanted).is_ok_and(|at| filled_from(&arrays, at.1).is_some());
            // A binary cell has no formula without a value: one that is not calculated yet holds 0.
            if wanted.child("v").is_none() && (wanted.child("f").is_some() || filled()) {
                written.children.retain(|child| child.name != "v" || child.text != "0e0");
            }
            let shared = |cell: &Node| cell.child("f").is_some_and(|f| f.get("t") == Some("shared"));
            if shared(written) != shared(wanted) {
                written.children.retain(|child| child.name != "f");
                wanted.children.retain(|child| child.name != "f");
            } else if shared(written) {
                for cell in [written, wanted] {
                    cell.children.iter_mut().filter(|child| child.name == "f").for_each(|f| _ = f.attributes.remove("si"));
                }
            }
        }
        if let Some(difference) = written.difference(&wanted) {
            return Err(difference);
        }
    }
    Ok(())
}

/// A part as the conversion says it: without what stands for a default, and with numbers as the records keep them.
fn tidy(mut node: Node) -> Node {
    if node.name == "extLst" {
        node.children.retain(|child| !of_ours(child));
    }
    if node.name == "autoFilter" {
        return super::filter::tidy(node);
    }
    tidy_look(&mut node);
    let mut steps = |name: &str, scale: f64| {
        if let Some(value) = node.attributes.get_mut(name)
            && let Ok(number) = value.trim().parse::<f64>()
        {
            *value = format!("{}", (number * scale).round());
        }
    };
    match node.name.as_str() {
        "row" => {
            steps("ht", 20.0);
            node.attributes.remove("spans");
        }
        "col" => steps("width", 256.0),
        "sheetFormatPr" => {
            steps("defaultRowHeight", 20.0);
            steps("defaultColWidth", 256.0);
        }
        "f" => {
            node.attributes.remove("ca");
        }
        // Text that an array gives is one record, which the conversion reads as text of the cell's own.
        "c" if node.get("t") == Some("inlineStr") => {
            if let [text] = node.children.as_mut_slice()
                && text.name == "is"
                && let [plain] = text.children.as_mut_slice()
                && plain.name == "t"
            {
                *text = Node { name: "v".to_owned(), attributes: Default::default(), children: Vec::new(), text: std::mem::take(&mut plain.text) };
                node.attributes.insert("t".to_owned(), "str".to_owned());
            }
        }
        "v" => {
            if let Ok(number) = node.text.trim().parse::<f64>() {
                node.text = format!("{number:e}");
            }
        }
        "mergeCells" | "dataValidations" | "tableParts" | "rowBreaks" | "colBreaks" | "cols" => {
            node.attributes.remove("count");
            node.attributes.remove("manualBreakCount");
        }
        _ => {}
    }
    if node.name != "f" {
        for name in ["ref", "sqref"] {
            if let Some(value) = node.attributes.get_mut(name)
                && let Ok(areas) = value.split_ascii_whitespace().map(area).collect::<Written<Vec<_>>>()
            {
                *value = areas.iter().map(Area::text).collect::<Vec<_>>().join(" ");
            }
        }
    }
    let defaults: &[(&str, &str)] = sections::defaults(&node.name);
    node.attributes.retain(|name, value| !defaults.contains(&(name.as_str(), value.as_str())));
    node.children = node.children.into_iter().map(tidy).collect();
    node.children.retain(|child| {
        !(child.children.is_empty()
            && child.text.is_empty()
            && child.attributes.is_empty()
            && matches!(child.name.as_str(), "selection" | "outlinePr" | "pageSetUpPr"))
    });
    node
}

/// The records of a cell: with what leads into it (metadata, alternate content) and what follows it (the shared
/// formula, array or data table that it starts).
struct CellRecords {
    column: u32,
    start: usize,
    cell: usize,
    end: usize,
    /// The spans from the first of the lead to the last after the cell.
    spans: Range<usize>,
}

struct RowRecords {
    start: usize,
    header: usize,
    cells: Vec<CellRecords>,
}

impl RowRecords {
    fn cell(&self, column: u32) -> Option<&CellRecords> {
        self.cells.binary_search_by_key(&column, |cell| cell.column).ok().map(|at| &self.cells[at])
    }
}

fn u32_at(bytes: &[u8], at: usize) -> Written<u32> {
    bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().expect("four bytes"))).ok_or_else(|| "a short record".to_owned())
}

/// The rows of the part, by their number from 0.
fn row_records(part: &[u8], spans: &[Span], records: Range<usize>) -> Written<BTreeMap<u32, RowRecords>> {
    let mut rows: BTreeMap<u32, RowRecords> = BTreeMap::new();
    let mut current: Option<u32> = None;
    let mut lead: Option<usize> = None;
    let mut depth = 0;
    for at in records.start + 1..records.end - 1 {
        let span = &spans[at];
        let start = |lead: Option<usize>| lead.unwrap_or(at);
        match span.kind {
            BRT_AC_BEGIN => {
                depth += 1;
                lead.get_or_insert(at);
            }
            BRT_AC_END => depth -= 1,
            _ if depth > 0 => {}
            49 | 50 => _ = lead.get_or_insert(at),
            0 => {
                let row = u32_at(&part[span.body..span.end], 0)?;
                rows.insert(row, RowRecords { start: spans[start(lead.take())].start, header: at, cells: Vec::new() });
                current = Some(row);
            }
            kind => {
                let row = current.and_then(|row| rows.get_mut(&row)).ok_or("a cell before its row")?;
                if is_cell(kind) {
                    let column = u32_at(&part[span.body..span.end], 0)?;
                    let first = start(lead.take());
                    row.cells.push(CellRecords { column, start: spans[first].start, cell: at, end: span.end, spans: first..at + 1 });
                } else {
                    let cell = row.cells.last_mut().ok_or("a record before the cells of its row")?;
                    lead = None;
                    (cell.end, cell.spans.end) = (span.end, at + 1);
                }
            }
        }
    }
    Ok(rows)
}

/// The rows of a sheet as elements, each read when it is asked for.
struct Rows<'o, 'a> {
    outline: &'o Outline<'a>,
    read: BTreeMap<u32, Node>,
}

impl Rows<'_, '_> {
    fn row(&mut self, row: u32) -> Written<Option<&Node>> {
        let Some(range) = self.outline.rows.get(&row) else { return Ok(None) };
        if !self.read.contains_key(&row) {
            if self.read.len() > 64 {
                self.read.clear();
            }
            self.read.insert(row, self.outline.node(range)?);
        }
        Ok(self.read.get(&row))
    }
}

fn cell_at(node: &Node) -> Written<(u32, u32)> {
    corner_of(node.get("r").ok_or("a cell without its address")?)
}

/// Whether two cells say the same, wherever they are.
fn same_cell(own: &Node, its: &Node, but: &str) -> bool {
    let attributes = |node: &Node| -> Vec<(String, String)> {
        node.attributes.iter().filter(|(name, _)| *name != "r" && *name != but).map(|(a, b)| (a.clone(), b.clone())).collect()
    };
    own.children == its.children && own.text == its.text && attributes(own) == attributes(its)
}

/// The array formulas of a sheet that fill several cells: the areas, each with its first cell.
fn arrays(outline: &Outline<'_>) -> Written<Vec<Area>> {
    let mut areas = Vec::new();
    for range in outline.rows.values().filter(|range| contains(&outline.bytes[(*range).clone()], b"\"array\"")) {
        for f in outline.node(range)?.children.iter().filter_map(|cell| cell.child("f")) {
            if f.get("t") == Some("array") {
                let filled = area(f.get("ref").unwrap_or_default())?;
                if filled.rows.0 != filled.rows.1 || filled.columns.0 != filled.columns.1 {
                    areas.push(filled);
                }
            }
        }
    }
    Ok(areas)
}

fn in_row(arrays: &[Area], row: u32) -> Vec<Area> {
    arrays.iter().filter(|area| (area.rows.0..=area.rows.1).contains(&row)).copied().collect()
}

/// The first cell of the array formula that fills `column` of the row that `arrays` are of.
fn filled_from(arrays: &[Area], column: u32) -> Option<(u32, u32)> {
    let area = arrays.iter().find(|area| (area.columns.0..=area.columns.1).contains(&column))?;
    Some((area.rows.0, area.columns.0))
}

#[expect(clippy::too_many_arguments, reason = "one call")]
fn cells(
    out: &mut Vec<u8>,
    part: &[u8],
    spans: &[Span],
    block: &Block,
    old: &Outline<'_>,
    new: &Outline<'_>,
    formulas: &Formulas<'_>,
    source: &Source<'_>,
    fonts: &[Node],
    default_height: u16,
) -> Written<bool> {
    let records = row_records(part, spans, block.records.clone())?;
    let (arrays_before, arrays) = (arrays(old)?, arrays(new)?);
    // A row that is the same in both, in the same place.
    let same = |row: &u32| {
        !source.moved
            && (arrays_before == arrays || in_row(&arrays_before, *row) == in_row(&arrays, *row))
            && records.contains_key(row)
            && old.rows.get(row).is_some_and(|range| old.bytes[range.clone()] == new.bytes[new.rows[row].clone()])
    };
    let end_of = |row: &u32| -> usize {
        records.range(row + 1..).next().map_or(spans[block.records.end - 1].start, |(_, next)| next.start)
    };
    let mut before = Rows { outline: old, read: BTreeMap::new() };
    let mut writer = Cells { part, spans, records: &records, formulas, source, fonts, arrays: &arrays, kept: BTreeMap::new(), uncalculated: false.into() };
    writer.groups(new, &mut before, &same)?;
    // The begin record, with what leads into it.
    out.extend_from_slice(&part[block.start..spans[block.records.start].end]);
    let mut copied: Option<(usize, usize)> = None;
    for (row, range) in &new.rows {
        if same(row) && !writer.broken(&new.bytes[range.clone()]) {
            let (start, end) = (records[row].start, end_of(row));
            copied = match copied {
                Some((from, to)) if to == start => Some((from, end)),
                Some((from, to)) => {
                    out.extend_from_slice(&part[from..to]);
                    Some((start, end))
                }
                None => Some((start, end)),
            };
            continue;
        }
        if let Some((from, to)) = copied.take() {
            out.extend_from_slice(&part[from..to]);
        }
        writer.row(out, *row, &new.node(range)?, &mut before, default_height)?;
    }
    if let Some((from, to)) = copied {
        out.extend_from_slice(&part[from..to]);
    }
    out.extend_from_slice(&part[spans[block.records.end - 1].start..block.end]);
    Ok(writer.uncalculated.get())
}

struct Cells<'a> {
    part: &'a [u8],
    spans: &'a [Span],
    records: &'a BTreeMap<u32, RowRecords>,
    formulas: &'a Formulas<'a>,
    source: &'a Source<'a>,
    /// The fonts of the styles, which the stretches of a text name.
    fonts: &'a [Node],
    arrays: &'a [Area],
    /// The shared formulas that stay shared, by their index in the new part: where they start now.
    kept: BTreeMap<String, (u32, u32)>,
    /// Whether a formula was written that has no result yet.
    uncalculated: std::cell::Cell<bool>,
}

const RICH_TEXT: u16 = 62;
const SHARED: u16 = 427;
const ARRAY: u16 = 426;
const TABLE: u16 = 428;

impl Cells<'_> {
    fn bytes(&self, span: &Span) -> &[u8] {
        &self.part[span.body..span.end]
    }

    /// The records of the cell of the opened file that the cell `at` was.
    fn held(&self, at: (u32, u32)) -> Option<((u32, u32), &CellRecords)> {
        let from = (self.source.back)(at)?;
        Some((from, self.records.get(&from.0)?.cell(from.1)?))
    }

    /// Finds the shared formulas whose first cell still starts them. The cells of another are written with their own.
    fn groups(&mut self, new: &Outline<'_>, before: &mut Rows<'_, '_>, same: &dyn Fn(&u32) -> bool) -> Written<()> {
        for (row, range) in &new.rows {
            let bytes = &new.bytes[range.clone()];
            if !contains(bytes, b"\"shared\"") {
                continue;
            }
            let own;
            let node = if same(row) {
                before.row(*row)?.ok_or("a row")?
            } else {
                own = new.node(range)?;
                &own
            };
            for cell in &node.children {
                let Some(f) = cell.child("f").filter(|f| f.get("t") == Some("shared") && f.get("ref").is_some()) else {
                    continue;
                };
                let at = cell_at(cell)?;
                let index = f.get("si").ok_or("a shared formula without its index")?.to_owned();
                if self.shared_start(at, f)?.is_some() {
                    self.kept.insert(index, at);
                }
            }
        }
        Ok(())
    }

    /// The BrtShrFmla of the shared formula that `f` starts at `at`, from the one that started there.
    fn shared_start(&self, at: (u32, u32), f: &Node) -> Written<Option<Vec<u8>>> {
        let Some((from, held)) = self.held(at) else { return Ok(None) };
        let Some(record) = self.after(held, SHARED) else { return Ok(None) };
        let tokens = parsed(&self.bytes(record)[16..])?;
        let origin = |(row, column)| Origin { row, column };
        let tokens = self.formulas.tokens(&f.text, origin(at), Some((&tokens, origin(from))), Place::Shared);
        let Ok(tokens) = tokens else { return Ok(None) };
        let mut body = Body::default();
        area(f.get("ref").unwrap_or_default())?.put(&mut body);
        put_formula(&mut body, &tokens);
        Ok(Some(body.record(SHARED)))
    }

    /// Whether a row names a shared formula that is not shared any more.
    fn broken(&self, row: &[u8]) -> bool {
        let mut rest = row;
        while let Some(at) = rest.windows(5).position(|window| window == b" si=\"") {
            rest = &rest[at + 5..];
            let end = rest.iter().position(|byte| *byte == b'"').unwrap_or(rest.len());
            if std::str::from_utf8(&rest[..end]).is_ok_and(|index| !self.kept.contains_key(index)) {
                return true;
            }
        }
        false
    }

    /// The record of `kind` that follows a cell.
    fn after(&self, held: &CellRecords, kind: u16) -> Option<&Span> {
        self.spans[held.cell + 1..held.spans.end].iter().find(|span| span.kind == kind)
    }

    fn row(&self, out: &mut Vec<u8>, row: u32, node: &Node, before: &mut Rows<'_, '_>, default_height: u16) -> Written<()> {
        let from = (self.source.back)((row, 0)).map(|from| from.0);
        let held = from.and_then(|from| self.records.get(&from));
        if let Some(held) = held {
            out.extend_from_slice(&self.part[held.start..self.spans[held.header].start]);
        }
        let mut columns = BTreeSet::new();
        let mut cells = Vec::new();
        let arrays = in_row(self.arrays, row);
        for cell in &node.children {
            let at = cell_at(cell)?;
            if at.0 != row || columns.last().is_some_and(|last| *last >= at.1) {
                return Err(format!("the cell {} out of its place", cell.get("r").unwrap_or_default()));
            }
            columns.insert(at.1);
            self.cell(&mut cells, at, cell, before, filled_from(&arrays, at.1))?;
        }
        let ranges = column_spans(&columns);
        if ranges.len() > 16 {
            return Err(format!("the row {} in more than 16 blocks of columns", row + 1));
        }
        let mut body = Body::default();
        let known = [
            "r", "spans", "s", "customFormat", "ht", "hidden", "customHeight", "outlineLevel", "collapsed", "thickTop",
            "thickBot", "ph",
        ];
        node.only(&known, &["c"])?;
        body.u32(row).u32(node.number("s")?.unwrap_or(0));
        body.u16(node.number::<f64>("ht")?.map_or(default_height, |points| (points * 20.0).round() as u16));
        body.u8(u8::from(node.flag("thickTop", false)) | u8::from(node.flag("thickBot", false)) << 1);
        let mut flags = node.number::<u16>("outlineLevel")?.unwrap_or(0) & 7;
        for (name, bit) in [("collapsed", 3), ("hidden", 4), ("customHeight", 5), ("customFormat", 6), ("ph", 8)] {
            flags |= u16::from(node.flag(name, false)) << bit;
        }
        // The row's phonetic flag, which the conversion does not carry.
        if let Some(held) = held {
            flags |= u16::from(*self.bytes(&self.spans[held.header]).get(12).unwrap_or(&0) & 1) << 8;
        }
        body.u16(flags);
        out.extend(row_header(&body.0, &ranges));
        out.extend(cells);
        Ok(())
    }

    /// `array` is the first cell of the array formula that fills this one: a record of a cell in it is a formula's, which
    /// names that first cell, where SpreadsheetML has the value alone (MS-XLSB 2.4.6).
    fn cell(
        &self,
        out: &mut Vec<u8>,
        at: (u32, u32),
        node: &Node,
        before: &mut Rows<'_, '_>,
        array: Option<(u32, u32)>,
    ) -> Written<()> {
        node.only(&["r", "s", "t", "cm", "vm", "ph"], &["f", "v", "is"])?;
        let f = node.child("f");
        let shared = f.filter(|f| f.get("t") == Some("shared")).and_then(|f| f.get("si"));
        let regular = shared.is_none_or(|index| self.kept.contains_key(index));
        let held = self.held(at);
        let was = match held {
            Some((from, _)) => {
                let row = before.row(from.0)?;
                let mut found = None;
                for cell in row.iter().flat_map(|row| &row.children) {
                    if cell_at(cell)? == from {
                        found = Some(cell.clone());
                        break;
                    }
                }
                found
            }
            None => None,
        };
        let style = node.number::<u32>("s")?.unwrap_or(0);
        let member = array.filter(|_| f.is_none());
        let filled = held.and_then(|(_, held)| self.filled(held));
        let regular = regular && (f.is_some() || member == filled);
        if let (Some((from, held)), Some(was)) = (held, &was)
            && regular
            && same_cell(node, was, "s")
            && (from == at || f.is_none() && !self.names_itself(held))
        {
            // The same but for its look and its place.
            let cell = &self.spans[held.cell];
            out.extend_from_slice(&self.part[held.start..cell.body]);
            let packed = u32_at(self.bytes(cell), 4)? & 0xFF00_0000 | style;
            out.extend(at.1.to_le_bytes());
            out.extend(packed.to_le_bytes());
            out.extend_from_slice(&self.part[cell.body + 8..held.end]);
            return Ok(());
        }
        for (name, kind) in [("cm", 49), ("vm", 50)] {
            if let Some(index) = node.number::<u32>(name)? {
                out.extend(Body::default().u32(index).record(kind));
            }
        }
        let mut body = Body::default();
        body.u32(at.1).u32(style | u32::from(node.flag("ph", false)) << 24);
        let kind = node.get("t").unwrap_or("n");
        let value = node.child("v").map(|value| value.text.as_str());
        let formula = self.formula(at, f, held)?;
        // A cell in the area of an array or a data table holds its value alone; its record names the first cell.
        let formula = match (formula, held, member) {
            (None, held, Some(first)) => {
                self.uncalculated.set(self.uncalculated.get() || value.is_none());
                let flags = held.and_then(|(_, held)| self.own_formula(held)).filter(|_| filled.is_some()).map_or(0, |own| own.1);
                Some((names(1, first), flags, Vec::new()))
            }
            (None, Some((from, held)), None) if filled.is_none() && self.names_itself(held) => Some(self.member(at, from, held)?),
            (formula, ..) => formula,
        };
        if let Some((tokens, flags, after)) = formula {
            self.uncalculated.set(self.uncalculated.get() || f.is_some() && value.is_none());
            let result = match kind {
                "n" => CellValue::Number(value.map_or(Ok(0.0), number)?),
                "b" => CellValue::Logical(value == Some("1")),
                "e" => CellValue::Error(value.and_then(error_code).ok_or("an error value")?),
                "str" => CellValue::Text(super::units(value.unwrap_or_default())),
                other => return Err(format!("a formula's value of the type {other}")),
            };
            body.0.extend(result.bytes());
            body.u16(flags);
            put_formula(&mut body, &tokens);
            out.extend(body.record(result.formula_kind()));
            out.extend(after);
            return Ok(());
        }
        let constant = match (kind, value) {
            (_, None) if node.child("is").is_none() => {
                out.extend(body.record(1));
                return Ok(());
            }
            ("n", Some(value)) => CellValue::Number(number(value)?),
            ("b", Some(value)) => CellValue::Logical(value.trim() == "1"),
            ("e", Some(value)) => CellValue::Error(error_code(value).ok_or("an error value")?),
            ("s", Some(value)) => {
                body.u32(value.trim().parse().map_err(|_| "the number of a shared string")?);
                out.extend(body.record(7));
                return Ok(());
            }
            ("str", Some(value)) => CellValue::Text(super::units(value)),
            ("inlineStr", _) => {
                let text = node.child("is").ok_or("a text without its letters")?;
                if let Some(plain) = text.child("t") {
                    CellValue::Text(super::units(&plain.text))
                } else {
                    self.rich(&mut body, text)?;
                    out.extend(body.record(RICH_TEXT));
                    return Ok(());
                }
            }
            (other, _) => return Err(format!("a value of the type {other}")),
        };
        body.0.extend(constant.bytes());
        out.extend(body.record(constant.constant_kind()));
        Ok(())
    }

    /// A text (RichStr, 2.5.122) whose stretches have fonts of their own.
    fn rich(&self, body: &mut Body, text: &Node) -> Written<()> {
        text.only(&[], &["r"])?;
        let (mut units, mut runs) = (Vec::new(), Vec::new());
        for run in &text.children {
            run.only(&[], &["rPr", "t"])?;
            match run.child("rPr") {
                Some(look) => {
                    let font = super::styles::text_font(self.fonts, look).ok_or("the font of a part of a text")?;
                    runs.push((u16::try_from(units.len()).map_err(|_| "a long text")?, font));
                }
                // Only the first stretch may follow the cell.
                None if units.is_empty() => {}
                None => return Err("a part of a text without a font of its own".to_owned()),
            }
            units.extend(super::units(run.child("t").map_or("", |text| &text.text)));
        }
        body.u8(1).units(&units).u32(runs.len() as u32);
        for (start, font) in runs {
            body.u16(start).u16(font);
        }
        Ok(())
    }

    /// The first cell of the array formula that fills a cell of the opened file, other than that first cell itself.
    fn filled(&self, held: &CellRecords) -> Option<(u32, u32)> {
        let (tokens, _) = self.own_formula(held)?;
        if tokens.0.first() != Some(&1) || tokens.0.len() != 5 {
            return None;
        }
        let first = (u32_at(&tokens.0, 1).ok()?, u32_at(&tokens.1, 0).ok()?);
        let start = self.records.get(&first.0)?.cell(first.1)?;
        (start.cell != held.cell && self.after(start, ARRAY).is_some()).then_some(first)
    }

    /// Whether a cell's record names the first cell of a shared formula, an array or a data table.
    fn names_itself(&self, held: &CellRecords) -> bool {
        self.own_formula(held).is_some_and(|(tokens, _)| matches!(tokens.0.first(), Some(1 | 2)) && tokens.0.len() == 5)
    }

    /// The tokens of the formula of a cell's record, and its flags.
    fn own_formula(&self, held: &CellRecords) -> Option<(Tokens, u16)> {
        let span = &self.spans[held.cell];
        let body = self.bytes(span);
        let value = super::super::write::cached_length(span.kind, body)?;
        let flags = u16::from_le_bytes(body.get(8 + value..10 + value)?.try_into().ok()?);
        Some((parsed(&body[10 + value..]).ok()?, flags))
    }

    /// The formula of the cell `at`: its tokens, its flags and the records that follow the cell.
    #[expect(clippy::type_complexity, reason = "one use")]
    fn formula(
        &self,
        at: (u32, u32),
        f: Option<&Node>,
        held: Option<((u32, u32), &CellRecords)>,
    ) -> Written<Option<(Tokens, u16, Vec<u8>)>> {
        let Some(f) = f else { return Ok(None) };
        let origin = |(row, column)| Origin { row, column };
        let flags = |volatile: bool| u16::from(volatile || f.flag("ca", false)) << 1;
        let own = held.and_then(|(from, held)| Some((from, self.own_formula(held)?.0)));
        match f.get("t") {
            Some("shared") => {
                let index = f.get("si").ok_or("a shared formula without its index")?;
                if let Some(first) = self.kept.get(index) {
                    let after = if *first == at { self.shared_start(at, f)?.ok_or("a shared formula")? } else { Vec::new() };
                    return Ok(Some((names(1, *first), flags(false), after)));
                }
            }
            Some("array") => {
                let span = held.and_then(|(from, held)| Some((from, self.after(held, ARRAY)?)));
                let was = span.map(|(from, span)| Ok::<_, String>((from, parsed(&self.bytes(span)[17..])?))).transpose()?;
                let was = was.as_ref().map(|(from, tokens)| (tokens, origin(*from)));
                let tokens = self.formulas.tokens(&f.text, origin(at), was, Place::Array)?;
                let mut body = Body::default();
                area(f.get("ref").unwrap_or_default())?.put(&mut body);
                let other = span.map_or(0, |(_, span)| self.bytes(span)[16] & !1);
                body.u8(other | u8::from(f.flag("aca", false)));
                put_formula(&mut body, &tokens);
                return Ok(Some((names(1, at), flags(false), body.record(ARRAY))));
            }
            Some("dataTable") => {
                let mut body = Body::default();
                area(f.get("ref").unwrap_or_default())?.put(&mut body);
                let input = |name: &str| f.get(name).map_or(Ok((0, 0)), corner_of);
                for (row, column) in [input("r1")?, input("r2")?] {
                    body.u32(row).u32(column);
                }
                let mut bits = 0;
                for (bit, name) in ["dtr", "dt2D", "del1", "del2"].into_iter().enumerate() {
                    bits |= u8::from(f.flag(name, false)) << bit;
                }
                let after = body.u8(bits).record(TABLE);
                return Ok(Some((names(2, at), flags(false), after)));
            }
            Some("normal") | None => {}
            Some(other) => return Err(format!("a formula of the type {other}")),
        }
        let text = match f.get("t") {
            Some("shared") if f.text.is_empty() => (self.source.formula)(at).ok_or("the formula of a cell that shared one")?,
            _ => f.text.clone(),
        };
        // The cells of a shared formula had its tokens.
        let own = own.and_then(|(from, tokens)| match tokens.0.first() {
            Some(1) => Some((from, self.shared(&tokens, origin(from))?)),
            Some(2) => None,
            _ => Some((from, tokens)),
        });
        let was = own.as_ref().map(|(from, tokens)| (tokens, origin(*from)));
        let tokens = self.formulas.tokens(&text, origin(at), was, Place::Cell)?;
        let volatile = tokens.0.starts_with(&[0x19, 0x01]);
        Ok(Some((tokens, flags(volatile), Vec::new())))
    }

    /// The tokens of the shared formula that `tokens` name, as the cell `origin` would have them.
    fn shared(&self, tokens: &Tokens, origin: Origin) -> Option<Tokens> {
        let first = (u32_at(&tokens.0, 1).ok()?, u32_at(&tokens.1, 0).ok()?);
        let held = self.records.get(&first.0)?.cell(first.1)?;
        let record = self.after(held, SHARED)?;
        self.formulas.of_cell(&parsed(self.bytes(record).get(16..)?).ok()?, origin)
    }

    /// The formula record of a cell in an array or a data table that starts elsewhere.
    fn member(&self, at: (u32, u32), from: (u32, u32), held: &CellRecords) -> Written<(Tokens, u16, Vec<u8>)> {
        let (tokens, flags) = self.own_formula(held).ok_or("a cell of an array")?;
        if at == from {
            return Ok((tokens, flags, Vec::new()));
        }
        // The first cell moved as this one did.
        let wrong = || "a cell of an array in another place".to_owned();
        let first = (u32_at(&tokens.0, 1)?, u32_at(&tokens.1, 0)?);
        let to = |first: u32, from: u32, at: u32| (first + at).checked_sub(from);
        let now = to(first.0, from.0, at.0).zip(to(first.1, from.1, at.1)).ok_or_else(wrong)?;
        if (self.source.back)(now) != Some(first) {
            return Err(wrong());
        }
        Ok((names(tokens.0[0], now), flags, Vec::new()))
    }
}

fn contains(bytes: &[u8], what: &[u8]) -> bool {
    bytes.windows(what.len()).any(|window| window == what)
}

/// The tokens that name the cell where a formula starts (PtgExp 1, PtgTbl 2).
fn names(token: u8, (row, column): (u32, u32)) -> Tokens {
    let mut tokens = vec![token];
    tokens.extend(row.to_le_bytes());
    (tokens, column.to_le_bytes().to_vec())
}

fn number(text: &str) -> Written<f64> {
    text.trim().parse().ok().filter(|number: &f64| number.is_finite()).ok_or_else(|| format!("the number {text}"))
}

/// The tokens and extra data at the start of `body`, each after its length.
pub(super) fn parsed(body: &[u8]) -> Written<Tokens> {
    let size = u32_at(body, 0)? as usize;
    let extra = u32_at(body, 4 + size)? as usize;
    let end = 8 + size + extra;
    let short = || "a short formula".to_owned();
    Ok((body.get(4..4 + size).ok_or_else(short)?.to_vec(), body.get(8 + size..end).ok_or_else(short)?.to_vec()))
}

pub(super) fn put_formula(body: &mut Body, (tokens, extra): &Tokens) {
    body.u32(tokens.len() as u32);
    body.0.extend_from_slice(tokens);
    body.u32(extra.len() as u32);
    body.0.extend_from_slice(extra);
}
