//! A changed workbook written back into the parts of the Excel binary workbook it was opened from (dc-snz.14).
//!
//! A save plans the parts of the workbook as SpreadsheetML ([`crate::save`]). Here each planned part is compared with
//! the SpreadsheetML the binary part was converted to when the workbook was opened: what is the same keeps its
//! records byte for byte (with everything in them that the conversion does not carry), and what differs is written as
//! new records. The part written is then converted again and compared with the planned one, so that a difference the
//! writer does not know refuses the save and never reaches the file.

mod filter;
mod formulas;
mod package;
mod sections;
mod sheet;
mod styles;
mod table;

pub(crate) use sheet::Source;

use super::{Kind, RELATIONSHIPS_NAMESPACE, parts};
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
    let shared = parts::Shared::new(original, &workbook, &book, &read).map_err(|error| error.to_string())?;
    let names = package::Names::new(original, plan)?;
    let mut out = Parts::default();
    let mut uncalculated = false;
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
            Kind::Styles => styles::rewrite(&held, old, new).map_err(within)?,
            Kind::SharedStrings => strings(&held, old, new).map_err(within)?,
            Kind::Workbook => workbook_part(&held, old, new).map_err(within)?,
            Kind::Worksheet => {
                let tab = book.sheets.iter().position(|sheet| {
                    sheet.part.as_deref().is_some_and(|own| own.eq_ignore_ascii_case(&place.name))
                });
                let mut written = Err("no such sheet".to_owned());
                source(name, &mut |source| {
                    written = sheet::rewrite(&held, old, new, &shared, tab.map(|tab| tab as u32), source);
                });
                let (written, asks) = written.map_err(within)?;
                uncalculated |= asks;
                written
            }
            Kind::Table => table::rewrite(&held, old, new, &shared).map_err(within)?,
            other => return Err(within(format!("a changed part of the kind {other:?}"))),
        };
        if place.new {
            out.added.push((place.name.clone(), written));
        } else if written != held {
            out.rewritten.insert(place.name.clone(), written);
        }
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
            _ => None,
        }
    }
}

/// The shared strings with those that were added: a save only adds plain ones.
fn strings(part: &[u8], old: &[u8], new: &[u8]) -> Written<Vec<u8>> {
    const BRT_SST_ITEM: u16 = 19;
    const BRT_BEGIN_SST: u16 = 159;
    const BRT_END_SST: u16 = 160;
    let (old, new) = (Node::document(old)?, Node::document(new)?);
    if new.children.len() < old.children.len() || new.children[..old.children.len()] != old.children {
        return Err("a shared string that changed".to_owned());
    }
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
        } else {
            out.extend_from_slice(&part[span.start..span.end]);
        }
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

/// The workbook part, in which only the calculation asked for at opening may have changed.
fn workbook_part(part: &[u8], old: &[u8], new: &[u8]) -> Written<Vec<u8>> {
    let (mut old, mut new) = (Node::document(old)?, Node::document(new)?);
    let full = |node: &mut Node| {
        let property = node.children.iter_mut().find(|child| child.name == "calcPr");
        property.is_some_and(|property| property.attributes.remove("fullCalcOnLoad").is_some_and(|on| on != "0"))
    };
    let (before, after) = (full(&mut old), full(&mut new));
    if let Some(difference) = new.difference(&old) {
        return Err(difference);
    }
    if after && !before { super::write::full_calc_on_load(part) } else { Ok(part.to_vec()) }
}
