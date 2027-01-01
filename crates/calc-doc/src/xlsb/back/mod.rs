//! A changed workbook written back into the parts of the Excel binary workbook it was opened from (dc-snz.14).
//!
//! A save plans the parts of the workbook as SpreadsheetML ([`crate::save`]). Here each planned part is compared with
//! the SpreadsheetML the binary part was converted to when the workbook was opened: what is the same keeps its
//! records byte for byte (with everything in them that the conversion does not carry), and what differs is written as
//! new records. The part written is then converted again and compared with the planned one, so that a difference the
//! writer does not know refuses the save and never reaches the file.

mod comments;
mod filter;
mod formulas;
mod metadata;
mod moved;
mod package;
mod sections;
mod sheet;
mod styles;
mod table;
mod workbook;

pub(crate) use moved::Moves;
pub(crate) use sections::Area;
pub(crate) use sheet::Source;

use super::{Kind, RELATIONSHIPS_NAMESPACE, kind_of, parts};
use crate::opc::Package;
use crate::xml::{XmlElement, XmlEvent, XmlPart, XmlReader};
use std::collections::BTreeMap;

/// What the writer gives, or why it does not write a part.
type Written<T> = Result<T, String>;

/// An element: its name, its attributes by name, its elements and its text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Node {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<Node>,
    text: String,
}

/// The elements that hold a formula.
const FORMULAS: [&str; 7] =
    ["f", "formula", "formula1", "formula2", "calculatedColumnFormula", "totalsRowFormula", "definedName"];

const REVISION: &str = "http://schemas.microsoft.com/office/spreadsheetml/2014/revision";

impl Node {
    fn start(element: XmlElement) -> Node {
        let mut attributes = BTreeMap::new();
        for attribute in element.attributes {
            let local = attribute.name.local.as_str();
            let name = match attribute.name.namespace.as_deref() {
                None => local.to_owned(),
                Some(RELATIONSHIPS_NAMESPACE) => format!("r:{local}"),
                Some(REVISION) => format!("xr:{local}"),
                // White space is kept in any case; the other namespaces are not in what the conversion writes.
                Some(_) => continue,
            };
            attributes.insert(name, attribute.value);
        }
        Node { name: element.name.local.to_string(), attributes, children: Vec::new(), text: String::new() }
    }

    /// The rest of the element `element`, whose start tag `reader` gave last.
    fn read(reader: &mut XmlReader<'_>, element: XmlElement) -> Written<Node> {
        let mut open = vec![Node::start(element)];
        loop {
            match reader.next_event().map_err(|error| error.to_string())? {
                Some(XmlEvent::Start(child)) => open.push(Node::start(child)),
                Some(XmlEvent::Text(text)) => open.last_mut().expect("an open element").text.push_str(&text),
                Some(XmlEvent::End(_)) => {
                    let mut done = open.pop().expect("an open element");
                    if !done.children.is_empty() {
                        done.text.clear();
                    } else if FORMULAS.contains(&done.name.as_str()) {
                        done.text = formulas::written_in(&done.text);
                    }
                    match open.last_mut() {
                        Some(parent) => parent.children.push(done),
                        None => return Ok(done),
                    }
                }
                None => return Err("the part ends inside an element".to_owned()),
            }
        }
    }

    fn document(bytes: &[u8]) -> Written<Node> {
        let part = XmlPart::from_bytes("part", bytes.to_vec());
        let mut reader = part.reader();
        match reader.next_event().map_err(|error| error.to_string())? {
            Some(XmlEvent::Start(root)) => Node::read(&mut reader, root),
            _ => Err("the part has no root element".to_owned()),
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.attributes.get(name).map(String::as_str)
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    /// An `xsd:boolean` attribute; `absent` when it is not there.
    fn flag(&self, name: &str, absent: bool) -> bool {
        self.get(name).map_or(absent, |value| matches!(value, "1" | "true" | "on"))
    }

    fn number<T: std::str::FromStr>(&self, name: &str) -> Written<Option<T>> {
        self.get(name)
            .map(|value| value.trim().parse().map_err(|_| format!("{name}=\"{value}\" of {}", self.name)))
            .transpose()
    }

    /// The attribute `name` as one of `names`, by its place there.
    fn one_of(&self, name: &str, names: &[&str]) -> Written<Option<usize>> {
        self.get(name)
            .map(|value| {
                names.iter().position(|held| *held == value).ok_or_else(|| format!("{name}=\"{value}\" of {}", self.name))
            })
            .transpose()
    }

    /// Refuses an attribute or an element that the writer of this element does not read.
    fn only(&self, attributes: &[&str], children: &[&str]) -> Written<()> {
        if let Some(name) = self.attributes.keys().find(|name| !attributes.contains(&name.as_str())) {
            return Err(format!("the attribute {name} of {}", self.name));
        }
        match self.children.iter().find(|child| !children.contains(&child.name.as_str())) {
            Some(child) => Err(format!("{} in {}", child.name, self.name)),
            None => Ok(()),
        }
    }

    /// Where this element and `other` differ first.
    fn difference(&self, other: &Node) -> Option<String> {
        if self == other {
            return None;
        }
        if self.name != other.name || self.children.is_empty() && other.children.is_empty() {
            return Some(format!("{self:?} for {other:?}"));
        }
        if self.attributes != other.attributes {
            return Some(format!("{} with {:?} for {:?}", self.name, self.attributes, other.attributes));
        }
        for (own, its) in self.children.iter().zip(&other.children) {
            if let Some(found) = own.difference(its) {
                return Some(format!("{}/{found}", self.name));
            }
        }
        let count = self.children.len().min(other.children.len());
        let extra = self.children.get(count).or(other.children.get(count));
        Some(format!("{} elements for {} in {}: {extra:?}", self.children.len(), other.children.len(), self.name))
    }
}

/// The bytes of a record's body.
#[derive(Default)]
struct Body(Vec<u8>);

impl Body {
    fn u8(&mut self, value: u8) -> &mut Self {
        self.0.push(value);
        self
    }

    fn u16(&mut self, value: u16) -> &mut Self {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    fn u32(&mut self, value: u32) -> &mut Self {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    fn f64(&mut self, value: f64) -> &mut Self {
        self.0.extend_from_slice(&value.to_le_bytes());
        self
    }

    /// An XLWideString: its length and its UTF-16 code units.
    fn wide(&mut self, text: &str) -> &mut Self {
        self.units(&units(text))
    }

    fn units(&mut self, units: &[u16]) -> &mut Self {
        self.u32(units.len() as u32);
        for unit in units {
            self.u16(*unit);
        }
        self
    }

    /// The string, or the count that says there is none.
    fn nullable(&mut self, text: Option<&str>) -> &mut Self {
        match text {
            Some(text) => self.wide(text),
            None => self.u32(u32::MAX),
        }
    }

    /// The record of this body.
    fn record(&self, kind: u16) -> Vec<u8> {
        super::protection::record(kind, &self.0)
    }
}

/// The code units an ST_Xstring text stands for.
fn units(text: &str) -> Vec<u16> {
    crate::load::strings::decode(text)
}

/// Numbers, colors and switches of a look as the records keep them.
fn tidy_look(node: &mut Node) {
    let switch = matches!(
        node.name.as_str(),
        "b" | "i" | "strike" | "condense" | "extend" | "outline" | "shadow"
    );
    if switch && node.flag("val", true) {
        node.attributes.remove("val");
    }
    if let Some(rgb) = node.attributes.get_mut("rgb") {
        *rgb = if rgb.len() == 6 { format!("FF{rgb}") } else { rgb.clone() }.to_ascii_uppercase();
    }
    let steps = |node: &mut Node, name: &str, scale: f64| {
        if let Some(value) = node.attributes.get_mut(name)
            && let Ok(number) = value.trim().parse::<f64>()
        {
            *value = ((number * scale).round() as i64).to_string();
        }
    };
    steps(node, "tint", 32767.0);
    if node.get("tint") == Some("0") {
        node.attributes.remove("tint");
    }
    if node.name == "sz" {
        steps(node, "val", 20.0);
    }
    if node.name == "u" && node.get("val") == Some("single") {
        node.attributes.remove("val");
    }
}

/// The parts of the workbook that a save plans, as SpreadsheetML.
pub(crate) struct Plan<'a> {
    pub(crate) rewritten: &'a BTreeMap<String, Vec<u8>>,
    pub(crate) added: &'a [(String, Vec<u8>)],
    pub(crate) removed: &'a [String],
    pub(crate) content_types: Option<&'a [u8]>,
    /// Where cells are now, when any moved.
    pub(crate) moves: Option<Moves<'a>>,
}

/// The parts of the binary package that differ from the original's.
#[derive(Default)]
pub(crate) struct Parts {
    pub(crate) rewritten: BTreeMap<String, Vec<u8>>,
    pub(crate) added: Vec<(String, Vec<u8>)>,
    pub(crate) removed: Vec<String>,
    pub(crate) content_types: Option<Vec<u8>>,
}

/// The parts of a binary save. `source` gives what the cells of a worksheet part (by its converted name) need.
pub(crate) fn rewrite(
    original: &Package,
    converted: &Package,
    plan: &Plan<'_>,
    source: &dyn Fn(&str, &mut dyn FnMut(&Source<'_>)),
) -> Written<Parts> {
    let read = |name: &str| {
        original.read_part(name).map_err(|error| crate::OpenError::Part { part: name.to_owned(), error })
    };
    let workbook = super::binary_workbook(original).ok_or("the workbook part")?;
    let book = super::workbook::read(original, &workbook, &read).map_err(|error| error.to_string())?;
    let names = package::Names::new(original, plan)?;
    let converted_workbook = names.converted(&workbook).ok_or("the workbook part")?.to_owned();
    let held_workbook = read(&workbook).map_err(|error| error.to_string())?;
    let (old_workbook, new_workbook) = planned(converted, plan, &converted_workbook)?;
    let vba = crate::vba::has_project(original, &workbook);
    let mut lists = workbook::Workbook::new(&held_workbook, &book, &old_workbook, &new_workbook, vba)?;
    let mut shared = share(original, converted, plan, &names, &workbook, &mut lists)?;
    let mut out = Parts::default();
    let mut uncalculated = false;
    // Texts in cells name fonts of the styles: those that the styles lack come first.
    let texts = TextFonts::new(original, converted, plan, &names, &mut out)?;
    if let Some(fonts) = texts.read {
        shared.fonts = fonts;
    }
    let every = plan.rewritten.iter().chain(plan.added.iter().map(|(name, new)| (name, new)));
    for (name, new) in every {
        let within = |detail: String| format!("{name}: {detail}");
        if name.ends_with(".rels") {
            names.relationships(&mut out, original, converted, name, new).map_err(within)?;
            continue;
        }
        let place = names.of(name).ok_or_else(|| format!("the part {name}"))?;
        // A new part is written as a change to one that holds nothing.
        let empty;
        let (held, old) = if place.new {
            let (held, old) = place.kind.empty().ok_or_else(|| within(format!("a new part of the kind {:?}", place.kind)))?;
            empty = old;
            (held, empty.as_slice())
        } else {
            empty = converted.read_part(name).map_err(|error| error.to_string())?;
            (read(&place.name).map_err(|error| error.to_string())?, empty.as_slice())
        };
        let written = match place.kind {
            Kind::Kept => new.clone(),
            Kind::Styles if out.rewritten.contains_key(&place.name) => continue,
            Kind::Styles => styles::rewrite(&held, old, Node::document(new)?).map_err(within)?,
            Kind::SharedStrings => strings(&held, old, new).map_err(within)?,
            // Written last: the formulas of the other parts may add to its lists.
            Kind::Workbook => continue,
            Kind::Comments => comments::rewrite(&held, old, new).map_err(within)?,
            Kind::Metadata => metadata::rewrite(&held, old, new).map_err(within)?,
            Kind::Worksheet => {
                let tab = names.tab(name, original, plan, &lists);
                let mut written = Err("no such sheet".to_owned());
                source(name, &mut |source| {
                    written = sheet::rewrite(&held, old, new, &shared, tab, plan.moves, source, &texts.nodes);
                });
                let (written, asks) = written.map_err(within)?;
                uncalculated |= asks;
                written
            }
            Kind::Table => {
                let written = table::rewrite(&held, old, new, &shared).map_err(within)?;
                match plan.moves.zip(names.table_sheet(name, original, plan)) {
                    Some((moves, sheet)) => {
                        let tab = names.tab(sheet, original, plan, &lists);
                        moved_records(written, moves, tab, &shared).map_err(within)?
                    }
                    None => written,
                }
            }
            other => return Err(within(format!("a changed part of the kind {other:?}"))),
        };
        if place.new {
            out.added.push((place.name.clone(), written));
        } else if written != held {
            out.rewritten.insert(place.name.clone(), written);
        }
    }
    // A sheet whose own cells stay may hold sparklines and the like of others that moved.
    if let Some(moves) = plan.moves {
        for part in original.parts().iter().filter(|part| part.content_type().is_some_and(|of| kind_of(of) == Kind::Worksheet)) {
            let name = names.converted(part.name()).ok_or_else(|| format!("the part {}", part.name()))?;
            if plan.rewritten.contains_key(name) || plan.removed.iter().any(|removed| removed == name) {
                continue;
            }
            let held = read(part.name()).map_err(|error| error.to_string())?;
            let tab = names.tab(name, original, plan, &lists);
            let written = moved_records(held.clone(), moves, tab, &shared).map_err(|detail| format!("{name}: {detail}"))?;
            if written != held {
                out.rewritten.insert(part.name().to_owned(), written);
            }
        }
    }
    let formulas = formulas::Formulas { shared: &shared, sheet: None };
    let written = lists.write(Some(&formulas)).map_err(|detail| format!("{converted_workbook}: {detail}"))?;
    if written != held_workbook {
        let read = |name: &str| if name == workbook { Ok(written.clone()) } else { read(name) };
        let again = super::workbook::read(original, &workbook, &read).map_err(|error| error.to_string())?;
        let again = super::workbook::write(&again, &shared).map_err(|error| error.to_string())?;
        lists.verify(&again).map_err(|detail| format!("{converted_workbook}: {detail}"))?;
        out.rewritten.insert(workbook.clone(), written);
    }
    if uncalculated {
        let held = match out.rewritten.remove(&workbook) {
            Some(held) => held,
            None => read(&workbook).map_err(|error| error.to_string())?,
        };
        out.rewritten.insert(workbook, super::write::full_calc_on_load(&held)?);
    }
    names.finish(&mut out, original, plan)?;
    Ok(out)
}

/// The fonts that the texts of changed cells name.
#[derive(Default)]
struct TextFonts {
    /// The fonts of the styles that are saved, when a changed sheet has such texts.
    nodes: Vec<Node>,
    read: Option<Vec<super::styles::Font>>,
}

impl TextFonts {
    fn new(original: &Package, converted: &Package, plan: &Plan<'_>, names: &package::Names, out: &mut Parts) -> Written<Self> {
        let every = || plan.rewritten.iter().chain(plan.added.iter().map(|(name, new)| (name, new)));
        let sheets = every().filter(|(name, _)| names.of(name).is_some_and(|place| place.kind == Kind::Worksheet)).map(|(_, new)| &**new);
        let mut sheets = sheets.filter(|sheet| sheet.windows(4).any(|part| part == b"rPr>")).peekable();
        if sheets.peek().is_none() {
            return Ok(Self::default());
        }
        let styles = original.parts().iter().find(|part| part.content_type().is_some_and(|of| kind_of(of) == Kind::Styles)).ok_or("the styles part")?;
        let name = names.converted(styles.name()).ok_or("the styles part")?;
        let old = converted.read_part(name).map_err(|error| error.to_string())?;
        let new = plan.rewritten.get(name).unwrap_or(&old);
        let added = styles::fonts_of_texts(new, sheets)?;
        let planned = styles::with_fonts(new, &added)?;
        let nodes = styles::font_nodes(&planned);
        let held = original.read_part(styles.name()).map_err(|error| error.to_string())?;
        let written = styles::rewrite(&held, &old, planned).map_err(|detail| format!("{name}: {detail}"))?;
        let read = Some(super::styles::fonts(&written).map_err(|error| error.0)?);
        if written != held {
            out.rewritten.insert(styles.name().to_owned(), written);
        }
        Ok(Self { nodes, read })
    }
}

impl Kind {
    /// A part of the kind that holds nothing, and what it converts to.
    fn empty(self) -> Option<(Vec<u8>, Vec<u8>)> {
        const MAIN: &str = super::MAIN_NAMESPACE;
        let records = |kinds: &[(u16, usize)]| -> Vec<u8> {
            kinds.iter().flat_map(|(kind, size)| super::protection::record(*kind, &vec![0; *size])).collect()
        };
        match self {
            Kind::Kept => Some((Vec::new(), Vec::new())),
            Kind::SharedStrings => {
                Some((records(&[(159, 8), (160, 0)]), format!("<sst xmlns=\"{MAIN}\"/>").into_bytes()))
            }
            // The sheet, and in it no rows.
            Kind::Worksheet => Some((
                records(&[(129, 0), (145, 0), (146, 0), (130, 0)]),
                format!("<worksheet xmlns=\"{MAIN}\"><sheetData/></worksheet>").into_bytes(),
            )),
            // The table without columns, its style and its filter.
            Kind::Table => Some((
                records(&[(343, 0), (345, 4), (346, 0), (344, 0)]),
                format!("<table xmlns=\"{MAIN}\"><tableColumns/></table>").into_bytes(),
            )),
            // No authors and no comments.
            Kind::Comments => Some((
                records(&[(628, 0), (630, 0), (631, 0), (633, 0), (634, 0), (629, 0)]),
                format!("<comments xmlns=\"{MAIN}\"><authors/><commentList/></comments>").into_bytes(),
            )),
            Kind::Metadata => Some(metadata::empty()),
            _ => None,
        }
    }
}

/// The shared strings with those that were added, which are plain ones, and without the text of those that no cell shows.
fn strings(part: &[u8], old: &[u8], new: &[u8]) -> Written<Vec<u8>> {
    const BRT_SST_ITEM: u16 = 19;
    const BRT_BEGIN_SST: u16 = 159;
    const BRT_END_SST: u16 = 160;
    let (old, new) = (Node::document(old)?, Node::document(new)?);
    if new.children.len() < old.children.len() {
        return Err("a shared string that changed".to_owned());
    }
    let mut blank = Vec::with_capacity(old.children.len());
    for (was, is) in old.children.iter().zip(&new.children) {
        if was != is && !(is.only(&[], &["t"]).is_ok() && is.child("t").is_some_and(|text| text.text.is_empty())) {
            return Err("a shared string that changed".to_owned());
        }
        blank.push(was != is);
    }
    let mut items = 0;
    let spans = super::write::spans(part)?;
    let mut out = Vec::with_capacity(part.len() + 1024);
    // A new item goes after the last one, before what may follow the items.
    let last = spans.iter().rposition(|span| matches!(span.kind, BRT_SST_ITEM | BRT_BEGIN_SST)).ok_or("no BrtBeginSst")?;
    if !spans.iter().any(|span| span.kind == BRT_END_SST) {
        return Err("no BrtEndSst".to_owned());
    }
    for (index, span) in spans.iter().enumerate() {
        if span.kind == BRT_BEGIN_SST {
            let mut body = Body::default();
            body.u32(new.number("count")?.unwrap_or(0)).u32(new.children.len() as u32);
            out.extend(body.record(BRT_BEGIN_SST));
        } else if span.kind == BRT_SST_ITEM && blank.get(items) == Some(&true) {
            let mut body = Body::default();
            body.u8(0).wide("");
            out.extend(body.record(BRT_SST_ITEM));
        } else {
            out.extend_from_slice(&part[span.start..span.end]);
        }
        items += usize::from(span.kind == BRT_SST_ITEM);
        if index == last {
            for item in &new.children[old.children.len()..] {
                item.only(&[], &["t"])?;
                let mut body = Body::default();
                body.u8(0).wide(item.child("t").map_or("", |text| &text.text));
                out.extend(body.record(BRT_SST_ITEM));
            }
        }
    }
    Ok(out)
}

/// A part as the opened file was converted to it and as the save plans it.
fn planned(converted: &Package, plan: &Plan<'_>, name: &str) -> Written<(Vec<u8>, Vec<u8>)> {
    let old = converted.read_part(name).map_err(|error| error.to_string())?;
    let new = plan.rewritten.get(name).cloned().unwrap_or_else(|| old.clone());
    Ok((old, new))
}

/// What the parts of the saved workbook share: its sheets, names, tables and links, with those that a formula of the
/// save is the first to name.
fn share(
    original: &Package,
    converted: &Package,
    plan: &Plan<'_>,
    names: &package::Names,
    workbook: &str,
    lists: &mut workbook::Workbook<'_>,
) -> Written<parts::Shared> {
    let part = lists.write(None)?;
    let read = |name: &str| {
        if name == workbook {
            return Ok(part.clone());
        }
        original.read_part(name).map_err(|error| crate::OpenError::Part { part: name.to_owned(), error })
    };
    let book = super::workbook::read(original, workbook, &read).map_err(|error| error.to_string())?;
    let mut shared = parts::Shared::new(original, workbook, &book, &read).map_err(|error| error.to_string())?;
    let mut tables_change = false;
    for name in plan.removed {
        if names.of(name).is_some_and(|place| place.kind == Kind::Table) {
            let table = Node::document(&converted.read_part(name).map_err(|error| error.to_string())?)?;
            shared.tables.remove(&table.number("id")?.ok_or("a table without its id")?);
        }
    }
    let every = || plan.rewritten.iter().chain(plan.added.iter().map(|(name, new)| (name, new)));
    for (name, new) in every() {
        if names.of(name).is_some_and(|place| place.kind == Kind::Table) {
            let (id, mut table) = table::named(&Node::document(new)?)?;
            table.tab = names.table_sheet(name, original, plan).and_then(|sheet| names.tab(sheet, original, plan, lists));
            let before = shared.tables.insert(id, table);
            tables_change |= before.is_some_and(|before| {
                let after = &shared.tables[&id];
                before.name != after.name || before.columns != after.columns
            });
        }
    }

    let mut formulas = lists.formulas();
    for (name, new) in every() {
        let Some(place) = names.of(name).filter(|place| matches!(place.kind, Kind::Worksheet | Kind::Table)) else { continue };
        let old = if place.new { Vec::new() } else { converted.read_part(name).map_err(|error| error.to_string())? };
        let held = formula_texts(&old)?;
        let tab = (place.kind == Kind::Worksheet).then(|| names.tab(name, original, plan, lists)).flatten();
        formulas.extend(formula_texts(new)?.into_iter().filter(|text| !held.contains(text)).map(|text| (tab, text)));
    }
    for (sheet, text) in formulas {
        // Each turn adds what the formula lacks first.
        for _ in 0..256 {
            let Some(missing) = super::encode::missing(&text, &shared.context(sheet), super::encode::Form::Cell) else { break };
            lists.add(&missing, &mut shared)?;
        }
    }

    // What the save leaves as it is must say the same with these lists.
    if tables_change || lists.moves() {
        for part in original.parts() {
            let kind = part.content_type().map_or(Kind::Kept, kind_of);
            if !matches!(kind, Kind::Worksheet | Kind::Table) {
                continue;
            }
            let name = names.converted(part.name()).ok_or_else(|| format!("the part {}", part.name()))?;
            if plan.removed.iter().any(|removed| removed == name) || plan.rewritten.contains_key(name) {
                continue;
            }
            let held = read(part.name()).map_err(|error| error.to_string())?;
            let tab = names.tab(name, original, plan, lists);
            let again = match kind {
                Kind::Table => parts::table(part.name(), &held, &shared),
                _ => super::sheet::convert(part.name(), &held, tab.map(|tab| tab as usize), &shared, false),
            };
            if again.ok() != converted.read_part(name).ok() {
                return Err(format!("{name}: formulas that name what changed"));
            }
        }
    }
    Ok(shared)
}

/// The records of a sheet's part (or a table's) that the conversion doesn't carry, on the cells they are on now.
fn moved_records(part: Vec<u8>, moves: Moves<'_>, tab: Option<u32>, shared: &parts::Shared) -> Written<Vec<u8>> {
    let sheet = tab.and_then(|tab| shared.sheet_names.get(tab as usize)).ok_or("a part of no sheet")?;
    moved::Records { moves, sheet, tab, shared }.rewrite(part)
}

/// The formulas of a worksheet or a table.
fn formula_texts(part: &[u8]) -> Written<std::collections::BTreeSet<String>> {
    let mut out = std::collections::BTreeSet::new();
    if part.is_empty() {
        return Ok(out);
    }
    let part = XmlPart::from_bytes("part", part.to_vec());
    let mut reader = part.reader();
    let mut open = None;
    while let Some(event) = reader.next_event().map_err(|error| error.to_string())? {
        match event {
            XmlEvent::Start(element) => open = FORMULAS.contains(&&*element.name.local).then(String::new),
            XmlEvent::Text(text) => open.iter_mut().for_each(|held: &mut String| held.push_str(&text)),
            XmlEvent::End(_) => out.extend(open.take().filter(|text| !text.is_empty()).map(|text| formulas::written_in(&text))),
        }
    }
    Ok(out)
}
