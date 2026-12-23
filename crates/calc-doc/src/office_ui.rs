//! A person's ribbon settings file as Excel writes it: `Excel.officeUI` and an exported `.exportedUI`.
//!
//! Both are one `customUI` document of [MS-CUSTOMUI2]. This keeps the file's bytes and reads the elements
//! out of them, so that writing gives back every byte that was not edited: unknown elements and
//! attributes, other namespaces, comments and white space stay where they were. An edit rewrites the
//! start tag it touches and nothing else.
//!
//! It is data only. A callback name in such a file is an attribute like any other and nothing here
//! runs it. The add-in grammar with callbacks is [`crate::RibbonDocument`].

use std::ops::Range;

use crate::ribbon::RibbonKind;
use crate::{XmlEvent, XmlPart, XmlReader};

/// The namespace of Office 2010 and later.
pub const CUSTOM_UI_2009: &str = "http://schemas.microsoft.com/office/2009/07/customui";
/// The namespace of Office 2007.
pub const CUSTOM_UI_2006: &str = "http://schemas.microsoft.com/office/2006/01/customui";

/// The largest file read. Excel's own files are a few kilobytes.
pub const MAX_BYTES: usize = 4 << 20;
/// The most elements read.
pub const MAX_ELEMENTS: usize = 20_000;

/// The elements of the ribbon part of the grammar that can be added to a file ([MS-CUSTOMUI2] section 2.2).
/// [`RibbonKind`] knows fewer: the add-in reader has no use for the others.
const ELEMENTS: [&str; 24] = [
    "ribbon", "qat", "sharedControls", "documentControls", "tabs", "tab", "contextualTabs", "tabSet", "group", "box",
    "buttonGroup", "control", "button", "toggleButton", "checkBox", "editBox", "comboBox", "dropDown", "gallery",
    "menu", "dynamicMenu", "splitButton", "labelControl", "separator",
];

/// What a control is named by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiId {
    /// One of Office's own (`idMso`, or `idQ` in an Office namespace under any prefix).
    BuiltIn(String),
    /// The document's own (`id`).
    Custom(String),
    /// One in another namespace (`idQ`): shared between documents that name that namespace.
    Qualified {
        /// The namespace URI its prefix is bound to.
        namespace: String,
        /// The name after the prefix.
        name: String,
    },
}

/// Where a control is put: before or after another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiPlace {
    /// `insertBeforeMso` or `insertBeforeQ`.
    Before(UiId),
    /// `insertAfterMso` or `insertAfterQ`.
    After(UiId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Attribute {
    /// The name as written, with its prefix.
    name: String,
    value: String,
    /// `name="value"` in the file, while it is unchanged.
    source: Option<Range<usize>>,
    /// A namespace declaration (`xmlns`, `xmlns:p`).
    declares: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    /// Bytes of the file between elements: text, white space, comments, processing instructions.
    Raw(Range<usize>),
    Element(UiElement),
}

/// One element of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiElement {
    /// The name as written, with its prefix.
    name: String,
    /// The namespace the name is in.
    pub namespace: Option<String>,
    /// The name without its prefix.
    pub local: String,
    /// What it is in the ribbon grammar, when it is in the document's own namespace and known.
    pub kind: Option<RibbonKind>,
    attributes: Vec<Attribute>,
    /// The names resolved from `id`, `idQ`, `idMso` and the four `insert…` attributes.
    id: Option<UiId>,
    place: Option<UiPlace>,
    content: Vec<Piece>,
    /// The start tag in the file, while it is unchanged.
    start: Option<Range<usize>>,
    /// The end tag in the file. An element written `<a/>` has none.
    end: Option<Range<usize>>,
}

impl UiElement {
    /// The value of an attribute by its name as written. A namespace declaration is not one.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|attribute| !attribute.declares && attribute.name == name).map(|attribute| attribute.value.as_str())
    }

    /// The names and values of its attributes in the file's order, without namespace declarations.
    pub fn attributes(&self) -> impl Iterator<Item = (&str, &str)> {
        self.attributes.iter().filter(|attribute| !attribute.declares).map(|attribute| (attribute.name.as_str(), attribute.value.as_str()))
    }

    /// What it is named by.
    pub fn id(&self) -> Option<&UiId> {
        self.id.as_ref()
    }

    /// Where it asks to be put.
    pub fn place(&self) -> Option<&UiPlace> {
        self.place.as_ref()
    }

    /// `visible`, when the file states it as a boolean.
    pub fn visible(&self) -> Option<bool> {
        boolean(self.attribute("visible")?)
    }

    /// Its child elements in the file's order.
    pub fn children(&self) -> impl Iterator<Item = &UiElement> {
        self.content.iter().filter_map(|piece| match piece {
            Piece::Element(element) => Some(element),
            Piece::Raw(_) => None,
        })
    }

    /// Its children of one kind.
    pub fn children_of(&self, kind: RibbonKind) -> impl Iterator<Item = &UiElement> {
        self.children().filter(move |child| child.kind == Some(kind))
    }

    /// Its first child of one kind.
    pub fn child(&self, kind: RibbonKind) -> Option<&UiElement> {
        self.children_of(kind).next()
    }

    fn child_mut(&mut self, at: usize) -> Option<&mut UiElement> {
        self.content.iter_mut().filter_map(|piece| match piece {
            Piece::Element(element) => Some(element),
            Piece::Raw(_) => None,
        }).nth(at)
    }

    /// The prefix its own name is written with, with the colon.
    fn prefix(&self) -> &str {
        self.name.rfind(':').map_or("", |colon| &self.name[..=colon])
    }
}

/// An XML Schema boolean.
fn boolean(text: &str) -> Option<bool> {
    match text {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// A ribbon settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfficeUi {
    source: Vec<u8>,
    root: UiElement,
    /// Where the document element starts and ends in the file.
    span: Range<usize>,
    /// Where an export's command element stands, before the document element.
    command: Option<Range<usize>>,
}

/// The element Excel 16.0.20625 puts before the document element of an exported file, after `<` and the
/// document element's prefix. What `dt` says is not documented; it is written as Excel wrote it.
const EXPORT_COMMAND: &str = "cmd app=\"Excel\" dt=\"1\" />";

/// The command element of an exported file: an empty element named `cmd`, with any prefix, as the first
/// element of the file. Excel writes it before the document element and does not declare its prefix there, so
/// the file is not one XML document. Only that one shape is taken; anything else is left for the reader to
/// refuse.
fn export_command(bytes: &[u8]) -> Option<Range<usize>> {
    let mut at = 0;
    loop {
        at += bytes[at..].iter().position(|byte| *byte == b'<')?;
        match bytes.get(at + 1)? {
            b'?' => at += bytes[at..].windows(2).position(|pair| pair == b"?>")? + 2,
            b'!' if bytes[at..].starts_with(b"<!--") => at += bytes[at..].windows(3).position(|end| end == b"-->")? + 3,
            _ => break,
        }
    }
    let end = at + bytes[at..].iter().position(|byte| *byte == b'>')? + 1;
    let tag = &bytes[at + 1..end];
    let name = &tag[..tag.iter().position(|byte| byte.is_ascii_whitespace() || *byte == b'/' || *byte == b'>')?];
    let local = name.rsplit(|byte| *byte == b':').next()?;
    (local == b"cmd" && tag.ends_with(b"/>") && !tag.contains(&b'<')).then_some(at..end)
}

/// The namespace declarations in scope, innermost last: prefix (empty for the default) and URI.
type Scope = Vec<(String, String)>;

fn bound<'a>(scope: &'a Scope, prefix: &str) -> Option<&'a str> {
    scope.iter().rev().find(|(held, _)| held == prefix).map(|(_, uri)| uri.as_str()).filter(|uri| !uri.is_empty())
}

/// The name a QName-valued attribute means.
fn qualified(scope: &Scope, value: &str, attribute: &str) -> Result<UiId, String> {
    let (prefix, name) = value.split_once(':').unwrap_or(("", value));
    if name.is_empty() || name.contains(':') {
        return Err(format!("{attribute}=\"{value}\" is not a qualified name"));
    }
    let namespace = bound(scope, prefix)
        .ok_or_else(|| if prefix.is_empty() { format!("{attribute}=\"{value}\" has no prefix and no default namespace is declared") } else { format!("{attribute}=\"{value}\": the prefix {prefix} is not declared") })?;
    Ok(if matches!(namespace, CUSTOM_UI_2009 | CUSTOM_UI_2006) {
        UiId::BuiltIn(name.to_owned())
    } else {
        UiId::Qualified { namespace: namespace.to_owned(), name: name.to_owned() }
    })
}

/// Reads `id`, `idQ`, `idMso` and the `insert…` attributes of an element. More than one of a family is
/// refused: which one Excel would follow is not known.
fn names(attributes: &[Attribute], scope: &Scope, element: &str) -> Result<(Option<UiId>, Option<UiPlace>), String> {
    let value = |name: &str| attributes.iter().find(|attribute| !attribute.declares && attribute.name == name).map(|attribute| attribute.value.as_str());
    let ids = [value("id"), value("idQ"), value("idMso")];
    if ids.iter().flatten().count() > 1 {
        return Err(format!("{element} has more than one of id, idQ and idMso"));
    }
    let id = match ids {
        [Some(id), _, _] => Some(UiId::Custom(id.to_owned())),
        [_, Some(id), _] => Some(qualified(scope, id, "idQ")?),
        [_, _, Some(id)] => Some(UiId::BuiltIn(id.to_owned())),
        _ => None,
    };
    let places = [value("insertBeforeMso"), value("insertAfterMso"), value("insertBeforeQ"), value("insertAfterQ")];
    if places.iter().flatten().count() > 1 {
        return Err(format!("{element} has more than one of insertBeforeMso, insertAfterMso, insertBeforeQ and insertAfterQ"));
    }
    let place = match places {
        [Some(id), _, _, _] => Some(UiPlace::Before(UiId::BuiltIn(id.to_owned()))),
        [_, Some(id), _, _] => Some(UiPlace::After(UiId::BuiltIn(id.to_owned()))),
        [_, _, Some(id), _] => Some(UiPlace::Before(qualified(scope, id, "insertBeforeQ")?)),
        [_, _, _, Some(id)] => Some(UiPlace::After(qualified(scope, id, "insertAfterQ")?)),
        _ => None,
    };
    Ok((id, place))
}

/// The attributes of a start tag as written: each name with the range of `name="value"`. The bounded
/// reader has accepted the tag before this looks at it.
fn written(tag: &[u8], from: usize) -> Result<(String, Vec<(String, Range<usize>)>), String> {
    let text = std::str::from_utf8(tag).map_err(|_| "a tag that is not UTF-8".to_owned())?;
    let body = text.strip_prefix('<').ok_or("a start tag that does not begin with <")?;
    let body = body.strip_suffix("/>").or_else(|| body.strip_suffix('>')).ok_or("a start tag that does not end with >")?;
    let name_end = body.find(|c: char| c.is_ascii_whitespace()).unwrap_or(body.len());
    let name = body[..name_end].to_owned();
    let mut attributes = Vec::new();
    let mut at = name_end;
    let bytes = body.as_bytes();
    loop {
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at >= bytes.len() {
            break;
        }
        let start = at;
        while at < bytes.len() && bytes[at] != b'=' && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let name = body[start..at].to_owned();
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if bytes.get(at) != Some(&b'=') {
            return Err(format!("the attribute {name} has no value"));
        }
        at += 1;
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        let quote = *bytes.get(at).filter(|quote| matches!(quote, b'"' | b'\'')).ok_or_else(|| format!("the attribute {name} is not quoted"))?;
        let close = bytes[at + 1..].iter().position(|byte| *byte == quote).ok_or_else(|| format!("the attribute {name} is not closed"))?;
        at += close + 2;
        // One byte for the `<` that was taken off.
        attributes.push((name, from + 1 + start..from + 1 + at));
    }
    Ok((name, attributes))
}

/// The text of a namespace declaration's value. The five named references and character references.
fn unescaped(raw: &str) -> Result<String, String> {
    if !raw.contains('&') {
        return Ok(raw.to_owned());
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let end = rest[at..].find(';').ok_or("a reference without ;")? + at;
        let name = &rest[at + 1..end];
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = match name.strip_prefix("#x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok(),
                    None => name.strip_prefix('#').and_then(|decimal| decimal.parse().ok()),
                };
                code.and_then(char::from_u32).ok_or_else(|| format!("the reference &{name}; is not known"))?
            }
        });
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn escaped(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push_str(&format!("&#{};", c as u32)),
            c => out.push(c),
        }
    }
    out
}

struct Reading<'a> {
    source: &'a [u8],
    reader: XmlReader<'a>,
    scope: Scope,
    elements: usize,
    /// The namespace of the document element: the ribbon grammar this file is in.
    grammar: String,
}

impl Reading<'_> {
    fn next(&mut self) -> Result<Option<XmlEvent>, String> {
        self.reader.next_event().map_err(|why| why.to_string())
    }

    /// The element whose start tag `element` was just read, to the end of its end tag.
    fn element(&mut self, element: crate::XmlElement) -> Result<(UiElement, usize), String> {
        self.elements += 1;
        if self.elements > MAX_ELEMENTS {
            return Err(format!("more than {MAX_ELEMENTS} elements"));
        }
        let (from, to) = self.reader.span();
        let (name, ranges) = written(&self.source[from..to], from)?;
        let empty = self.source[from..to].ends_with(b"/>");
        let mut decoded = element.attributes.into_iter();
        let mut attributes = Vec::with_capacity(ranges.len());
        let held = self.scope.len();
        for (attribute, range) in ranges {
            let declares = attribute == "xmlns" || attribute.starts_with("xmlns:");
            let value = if declares {
                let raw = std::str::from_utf8(&self.source[range.clone()]).map_err(|_| "a tag that is not UTF-8".to_owned())?;
                let open = raw.find(['"', '\'']).ok_or("an attribute that is not quoted")?;
                let value = unescaped(&raw[open + 1..raw.len() - 1])?;
                self.scope.push((attribute.strip_prefix("xmlns:").unwrap_or("").to_owned(), value.clone()));
                value
            } else {
                decoded.next().ok_or_else(|| format!("{name}: the attribute {attribute} was not read"))?.value
            };
            attributes.push(Attribute { name: attribute, value, source: Some(range), declares });
        }
        if decoded.next().is_some() {
            return Err(format!("{name}: an attribute was read that is not written"));
        }
        let namespace = element.name.namespace.as_deref().map(str::to_owned);
        let local = element.name.local.to_string();
        let kind = (namespace.as_deref() == Some(self.grammar.as_str())).then(|| RibbonKind::parse(&local)).flatten();
        let (id, place) = names(&attributes, &self.scope, &name)?;
        let mut content = Vec::new();
        let mut reached = to;
        let end = loop {
            match self.next()? {
                Some(XmlEvent::Start(child)) => {
                    let (start, _) = self.reader.span();
                    if start > reached {
                        content.push(Piece::Raw(reached..start));
                    }
                    let (child, after) = self.element(child)?;
                    content.push(Piece::Element(child));
                    reached = after;
                }
                Some(XmlEvent::Text(_)) => {}
                Some(XmlEvent::End(_)) => {
                    if empty {
                        break None;
                    }
                    let (start, after) = self.reader.span();
                    if start > reached {
                        content.push(Piece::Raw(reached..start));
                    }
                    break Some(start..after);
                }
                None => return Err(format!("the file ends inside {name}")),
            }
        };
        self.scope.truncate(held);
        let after = end.as_ref().map_or(to, |end| end.end);
        Ok((UiElement { name, namespace, local, kind, attributes, id, place, content, start: Some(from..to), end }, after))
    }
}

impl OfficeUi {
    /// Reads a settings file. Refused before anything is kept: a file that is too large or not
    /// well-formed, one with a document type declaration, one whose document element is not `customUI`
    /// in an Office ribbon namespace, an element named in two ways, and a qualified name whose prefix
    /// is not declared.
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err(format!("the file is larger than {MAX_BYTES} bytes"));
        }
        // An export's command element is kept where it stands and read as white space.
        let command = export_command(bytes);
        let mut read = bytes.to_vec();
        if let Some(command) = &command {
            read[command.clone()].fill(b' ');
        }
        let part = XmlPart::from_bytes("customUI", read);
        let mut reading = Reading { source: bytes, reader: part.reader(), scope: Vec::new(), elements: 0, grammar: String::new() };
        // The reader works on the part's copy; the ranges are the same in both.
        let Some(XmlEvent::Start(root)) = reading.next()? else {
            return Err("the file has no document element".to_owned());
        };
        match root.name.namespace.as_deref() {
            Some(namespace @ (CUSTOM_UI_2009 | CUSTOM_UI_2006)) if root.name.local == "customUI" => reading.grammar = namespace.to_owned(),
            _ => return Err("the document element is not customUI in an Office ribbon namespace".to_owned()),
        }
        let from = reading.reader.span().0;
        let (root, after) = reading.element(root)?;
        // What follows the document element is checked, and kept as it is.
        if reading.next()?.is_some() {
            return Err("there is something after the document element".to_owned());
        }
        Ok(Self { source: bytes.to_vec(), root, span: from..after, command })
    }

    /// The `customUI` element.
    pub fn root(&self) -> &UiElement {
        &self.root
    }

    /// The Office namespace the file is written in.
    pub fn grammar(&self) -> &str {
        self.root.namespace.as_deref().unwrap_or(CUSTOM_UI_2009)
    }

    /// The element at a path of child positions from the document element.
    pub fn at(&self, path: &[usize]) -> Option<&UiElement> {
        path.iter().try_fold(&self.root, |element, at| element.children().nth(*at))
    }

    /// The tabs under `ribbon/tabs`, in the file's order.
    pub fn tabs(&self) -> Vec<&UiElement> {
        self.root.child(RibbonKind::Ribbon).and_then(|ribbon| ribbon.child(RibbonKind::Tabs))
            .map(|tabs| tabs.children_of(RibbonKind::Tab).collect()).unwrap_or_default()
    }

    /// The Quick Access Toolbar element, when the file has one. An element without children is kept
    /// apart from no element: what Excel means by each is not measured yet.
    pub fn qat(&self) -> Option<&UiElement> {
        self.root.child(RibbonKind::Ribbon)?.child(RibbonKind::QuickAccessToolbar)
    }

    fn scope_at(&self, path: &[usize]) -> Option<Scope> {
        let mut scope = Scope::new();
        let mut element = &self.root;
        let mut rest = path;
        loop {
            scope.extend(element.attributes.iter().filter(|attribute| attribute.declares)
                .map(|attribute| (attribute.name.strip_prefix("xmlns:").unwrap_or("").to_owned(), attribute.value.clone())));
            let Some((at, further)) = rest.split_first() else { return Some(scope) };
            element = element.children().nth(*at)?;
            rest = further;
        }
    }

    fn at_mut(&mut self, path: &[usize]) -> Result<&mut UiElement, String> {
        path.iter().try_fold(&mut self.root, |element, at| element.child_mut(*at)).ok_or_else(|| format!("there is no element at {path:?}"))
    }

    /// A name in `namespace` as an attribute at `path` writes it: with a prefix declared there.
    pub fn qualified_name(&self, path: &[usize], namespace: &str, name: &str) -> Option<String> {
        let scope = self.scope_at(path)?;
        scope.iter().rev().find(|(prefix, uri)| uri == namespace && bound(&scope, prefix) == Some(namespace))
            .map(|(prefix, _)| if prefix.is_empty() { name.to_owned() } else { format!("{prefix}:{name}") })
    }

    /// Sets an attribute of the element at `path`, by its name as written; `None` takes it away. Only
    /// that element's start tag is written anew. Refused, with nothing changed, when the element would
    /// then be named in two ways or by a prefix that is not declared. A namespace declaration cannot
    /// be set.
    pub fn set_attribute(&mut self, path: &[usize], name: &str, value: Option<&str>) -> Result<(), String> {
        if name == "xmlns" || name.starts_with("xmlns:") || name.is_empty() || name.contains(|c: char| c.is_ascii_whitespace() || matches!(c, '=' | '"' | '\'' | '<' | '>' | '/')) {
            return Err(format!("{name} cannot be set"));
        }
        let scope = self.scope_at(path).ok_or_else(|| format!("there is no element at {path:?}"))?;
        let element = self.at_mut(path)?;
        let mut attributes = element.attributes.clone();
        let held = attributes.iter().position(|attribute| !attribute.declares && attribute.name == name);
        match (held, value) {
            (Some(at), Some(value)) if attributes[at].value == value => return Ok(()),
            (Some(at), Some(value)) => attributes[at] = Attribute { name: name.to_owned(), value: value.to_owned(), source: None, declares: false },
            (Some(at), None) => drop(attributes.remove(at)),
            (None, Some(value)) => attributes.push(Attribute { name: name.to_owned(), value: value.to_owned(), source: None, declares: false }),
            (None, None) => return Ok(()),
        }
        let (id, place) = names(&attributes, &scope, &element.name)?;
        (element.attributes, element.id, element.place, element.start) = (attributes, id, place, None);
        Ok(())
    }

    /// Adds an element of the file's own grammar as child `index` of the element at `parent` (past the
    /// last child: at the end), with these attributes, and gives its path. The name is written with
    /// the parent's prefix.
    pub fn insert(&mut self, parent: &[usize], index: usize, local: &str, attributes: &[(&str, &str)]) -> Result<Vec<usize>, String> {
        if !ELEMENTS.contains(&local) {
            return Err(format!("{local} is not an element of the ribbon grammar"));
        }
        let kind = RibbonKind::parse(local);
        let scope = self.scope_at(parent).ok_or_else(|| format!("there is no element at {parent:?}"))?;
        let grammar = self.grammar().to_owned();
        let element = self.at_mut(parent)?;
        if element.namespace.as_deref() != Some(grammar.as_str()) {
            return Err(format!("{} is not an element of the ribbon grammar", element.name));
        }
        let name = format!("{}{local}", element.prefix());
        let mut written = Vec::new();
        for (attribute, value) in attributes {
            if written.iter().any(|held: &Attribute| held.name == *attribute) || attribute.starts_with("xmlns") {
                return Err(format!("{attribute} cannot be given"));
            }
            written.push(Attribute { name: (*attribute).to_owned(), value: (*value).to_owned(), source: None, declares: false });
        }
        let (id, place) = names(&written, &scope, &name)?;
        let child = UiElement { name, namespace: Some(grammar), local: local.to_owned(), kind, attributes: written, id, place, content: Vec::new(), start: None, end: None };
        let count = element.children().count();
        let index = index.min(count);
        // Before the child that is at `index` now; at the end, before the white space that closes the parent.
        let position = element.content.iter().enumerate().filter(|(_, piece)| matches!(piece, Piece::Element(_))).nth(index).map(|(at, _)| at)
            .unwrap_or_else(|| if matches!(element.content.last(), Some(Piece::Raw(_))) { element.content.len() - 1 } else { element.content.len() });
        if element.end.is_none() && element.content.is_empty() {
            // It was written `<a/>`: it is written `<a>…</a>` now.
            element.start = None;
        }
        element.content.insert(position, Piece::Element(child));
        let mut path = parent.to_vec();
        path.push(index);
        Ok(path)
    }

    /// Takes the element at `path` out, with everything in it. The text around it stays.
    pub fn remove(&mut self, path: &[usize]) -> Result<(), String> {
        let (at, parent) = path.split_last().ok_or("the document element cannot be removed")?;
        let element = self.at_mut(parent)?;
        let position = element.content.iter().enumerate().filter(|(_, piece)| matches!(piece, Piece::Element(_))).nth(*at).map(|(position, _)| position)
            .ok_or_else(|| format!("there is no element at {path:?}"))?;
        element.content.remove(position);
        Ok(())
    }

    /// The file. Unedited, it is the bytes that were read.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.to_bytes_as(self.command.is_some())
    }

    /// The command element of an exported file as it is written there, if the file has one.
    pub fn export_command(&self) -> Option<&str> {
        self.command.as_ref().and_then(|command| std::str::from_utf8(&self.source[command.clone()]).ok())
    }

    /// The file as an export (`exported`), which has Excel's command element before the document element, or
    /// as the settings file Excel keeps, which has none. A command element the file came with is kept as it
    /// was; one that is added is Excel's, with the document element's prefix.
    pub fn to_bytes_as(&self, exported: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.source.len() + 64);
        match (&self.command, exported) {
            (Some(command), false) => {
                out.extend_from_slice(&self.source[..command.start]);
                out.extend_from_slice(&self.source[command.end..self.span.start]);
            }
            (None, true) => {
                out.extend_from_slice(&self.source[..self.span.start]);
                out.push(b'<');
                if let Some((prefix, _)) = self.root.name.split_once(':') {
                    out.extend_from_slice(prefix.as_bytes());
                    out.push(b':');
                }
                out.extend_from_slice(EXPORT_COMMAND.as_bytes());
            }
            _ => out.extend_from_slice(&self.source[..self.span.start]),
        }
        self.write(&self.root, &mut out);
        out.extend_from_slice(&self.source[self.span.end..]);
        out
    }

    fn write(&self, element: &UiElement, out: &mut Vec<u8>) {
        let closed = element.content.is_empty() && element.end.is_none();
        match &element.start {
            Some(range) => out.extend_from_slice(&self.source[range.clone()]),
            None => {
                out.push(b'<');
                out.extend_from_slice(element.name.as_bytes());
                for attribute in &element.attributes {
                    out.push(b' ');
                    match &attribute.source {
                        Some(range) => out.extend_from_slice(&self.source[range.clone()]),
                        None => out.extend_from_slice(format!("{}=\"{}\"", attribute.name, escaped(&attribute.value)).as_bytes()),
                    }
                }
                out.extend_from_slice(if closed { b"/>" } else { b">" });
            }
        }
        for piece in &element.content {
            match piece {
                Piece::Raw(range) => out.extend_from_slice(&self.source[range.clone()]),
                Piece::Element(child) => self.write(child, out),
            }
        }
        match &element.end {
            Some(range) => out.extend_from_slice(&self.source[range.clone()]),
            None if !closed => out.extend_from_slice(format!("</{}>", element.name).as_bytes()),
            None => {}
        }
    }
}

#[cfg(test)]
#[allow(non_snake_case)]
mod tests {
    use super::*;

    /// The sample of the plan (UI_PLAN.md, U2.06): Draw is hidden and nothing else is said.
    const HIDES_DRAW: &str = r#"<mso:customUI xmlns:mso="http://schemas.microsoft.com/office/2009/07/customui"><mso:ribbon><mso:qat/><mso:tabs><mso:tab idQ="mso:TabDrawInk" visible="false"/></mso:tabs></mso:ribbon></mso:customUI>"#;

    /// Written by hand from the grammar of [MS-CUSTOMUI2] in the shape of an export: a hidden tab, a custom
    /// tab with a custom group of built-in controls, a renamed control, a changed Quick Access Toolbar, and
    /// things a reader does not know. It is not a file Excel wrote.
    const WHOLE: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<!-- kept -->\r\n<mso:customUI xmlns:x1=\"http://schemas.microsoft.com/office/2009/07/customui/macro\" xmlns:mso=\"http://schemas.microsoft.com/office/2009/07/customui\" xmlns:own=\"urn:example:own\">\r\n  <mso:ribbon>\r\n    <mso:qat>\r\n      <mso:sharedControls>\r\n        <mso:control idQ=\"mso:FileSave\" visible=\"true\"/>\r\n        <mso:control idQ=\"mso:Undo\" visible='false'/>\r\n        <mso:separator idQ=\"own:sep1\" visible=\"true\"/>\r\n        <mso:button idQ=\"x1:Book1_Tidy_0\" visible=\"true\" label=\"Tidy &amp; sort\" imageMso=\"ListMacros\" onAction=\"Tidy\"/>\r\n      </mso:sharedControls>\r\n    </mso:qat>\r\n    <mso:tabs>\r\n      <mso:tab idQ=\"mso:TabDrawInk\" visible=\"false\"/>\r\n      <!-- between tabs -->\r\n      <mso:tab id=\"mso_c1.A1B2\" label=\"Mine\" insertBeforeQ=\"mso:TabInsert\">\r\n        <mso:group id=\"mso_c2.A1B3\" label=\"Often\" autoScaleLayout=\"true\">\r\n          <mso:control idQ=\"mso:PasteValues\" visible=\"true\"/>\r\n          <mso:gallery idQ=\"mso:CellFillColorPicker\" showInRibbon=\"false\" visible=\"true\"/>\r\n          <own:note own:kept=\"yes\">text <![CDATA[<kept>]]></own:note>\r\n        </mso:group>\r\n      </mso:tab>\r\n      <mso:tab idQ=\"mso:TabHome\">\r\n        <mso:group idQ=\"mso:GroupFont\" label=\"Letters\" future=\"1\"/>\r\n      </mso:tab>\r\n    </mso:tabs>\r\n  </mso:ribbon>\r\n</mso:customUI>\r\n<!-- after -->\r\n";

    fn built_in(name: &str) -> UiId {
        UiId::BuiltIn(name.to_owned())
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__the_sample_hides_draw_alone_whatever_the_prefix() {
        let other_prefix = HIDES_DRAW.replace("mso:", "q7:").replace("xmlns:mso", "xmlns:q7");
        // The elements in the default namespace, and the tab named through a second prefix for the same URI.
        let default = r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" xmlns:o="http://schemas.microsoft.com/office/2009/07/customui"><ribbon><qat/><tabs><tab idQ="o:TabDrawInk" visible="false"/></tabs></ribbon></customUI>"#;
        let unprefixed = default.replace("o:TabDrawInk", "TabDrawInk");
        for source in [HIDES_DRAW, other_prefix.as_str(), default, unprefixed.as_str()] {
            let file = OfficeUi::parse(source.as_bytes()).unwrap();
            let tabs = file.tabs();
            assert_eq!(tabs.len(), 1, "{source}");
            assert_eq!((tabs[0].id(), tabs[0].visible(), tabs[0].place()), (Some(&built_in("TabDrawInk")), Some(false), None), "{source}");
            // The toolbar element is there and empty, which is not the same as no element.
            assert_eq!(file.qat().map(|qat| qat.children().count()), Some(0));
            assert_eq!(file.grammar(), CUSTOM_UI_2009);
            assert_eq!(file.to_bytes(), source.as_bytes());
        }
        // The same name under a prefix for another namespace is not Office's Draw.
        let foreign = HIDES_DRAW.replace(r#"idQ="mso:TabDrawInk""#, r#"xmlns:z="urn:example:z" idQ="z:TabDrawInk""#);
        let file = OfficeUi::parse(foreign.as_bytes()).unwrap();
        assert_eq!(file.tabs()[0].id(), Some(&UiId::Qualified { namespace: "urn:example:z".into(), name: "TabDrawInk".into() }));
        // No toolbar element at all.
        let none = HIDES_DRAW.replace("<mso:qat/>", "");
        assert_eq!(OfficeUi::parse(none.as_bytes()).unwrap().qat(), None);
        // Office 2007's namespace is read too.
        let old = HIDES_DRAW.replace("2009/07", "2006/01");
        let file = OfficeUi::parse(old.as_bytes()).unwrap();
        assert_eq!((file.grammar(), file.tabs()[0].id()), (CUSTOM_UI_2006, Some(&built_in("TabDrawInk"))));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__a_whole_file_is_read_and_written_back_byte_for_byte() {
        let file = OfficeUi::parse(WHOLE.as_bytes()).unwrap();
        assert_eq!(file.to_bytes(), WHOLE.as_bytes());

        let shared = file.qat().unwrap().child(RibbonKind::SharedControls).unwrap();
        let toolbar: Vec<_> = shared.children().map(|control| (control.local.as_str(), control.id().cloned().unwrap(), control.visible())).collect();
        assert_eq!(toolbar, [
            ("control", built_in("FileSave"), Some(true)),
            ("control", built_in("Undo"), Some(false)),
            ("separator", UiId::Qualified { namespace: "urn:example:own".into(), name: "sep1".into() }, Some(true)),
            ("button", UiId::Qualified { namespace: "http://schemas.microsoft.com/office/2009/07/customui/macro".into(), name: "Book1_Tidy_0".into() }, Some(true)),
        ]);
        // A callback name is text. Nothing reads it as more.
        let macro_button = shared.children().nth(3).unwrap();
        assert_eq!((macro_button.attribute("label"), macro_button.attribute("onAction")), (Some("Tidy & sort"), Some("Tidy")));

        let tabs = file.tabs();
        assert_eq!(tabs.iter().map(|tab| tab.id().cloned().unwrap()).collect::<Vec<_>>(), [built_in("TabDrawInk"), UiId::Custom("mso_c1.A1B2".into()), built_in("TabHome")]);
        assert_eq!((tabs[1].attribute("label"), tabs[1].place()), (Some("Mine"), Some(&UiPlace::Before(built_in("TabInsert")))));
        let group = tabs[1].child(RibbonKind::Group).unwrap();
        assert_eq!(group.children().map(|child| (child.local.as_str(), child.id().cloned())).collect::<Vec<_>>(), [
            ("control", Some(built_in("PasteValues"))),
            ("gallery", Some(built_in("CellFillColorPicker"))),
            // Another namespace's element: kept, and named by nothing.
            ("note", None),
        ]);
        assert_eq!((group.kind, tabs[1].kind), (Some(RibbonKind::Group), Some(RibbonKind::Tab)));
        let note = group.children().nth(2).unwrap();
        assert_eq!((note.namespace.as_deref(), note.local.as_str(), note.attribute("own:kept")), (Some("urn:example:own"), "note", Some("yes")));
        // A renamed built-in group, with an attribute this reader has no meaning for.
        let font = tabs[2].child(RibbonKind::Group).unwrap();
        assert_eq!((font.id(), font.attribute("label"), font.attribute("future")), (Some(&built_in("GroupFont")), Some("Letters"), Some("1")));
        assert_eq!(file.at(&[0, 1, 2, 0]).unwrap().id(), Some(&built_in("GroupFont")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__an_edit_rewrites_its_own_start_tag_and_nothing_else() {
        let mut file = OfficeUi::parse(WHOLE.as_bytes()).unwrap();
        // Show Draw again; the same value again changes nothing.
        file.set_attribute(&[0, 1, 0], "visible", Some("false")).unwrap();
        assert_eq!(file.to_bytes(), WHOLE.as_bytes());
        file.set_attribute(&[0, 1, 0], "visible", Some("true")).unwrap();
        let shown = WHOLE.replace("<mso:tab idQ=\"mso:TabDrawInk\" visible=\"false\"/>", "<mso:tab idQ=\"mso:TabDrawInk\" visible=\"true\"/>");
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), shown);
        // Rename a group: the single-quoted attribute elsewhere, the comment, the CDATA and the unknown
        // attribute are where they were.
        file.set_attribute(&[0, 1, 2, 0], "label", Some("A & \"B\"")).unwrap();
        let renamed = shown.replace("label=\"Letters\"", "label=\"A &amp; &quot;B&quot;\"");
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), renamed);
        let again = OfficeUi::parse(&file.to_bytes()).unwrap();
        assert_eq!(again.at(&[0, 1, 2, 0]).unwrap().attribute("label"), Some("A & \"B\""));
        assert_eq!(again.to_bytes(), file.to_bytes());
        // Take an attribute away.
        file.set_attribute(&[0, 1, 2, 0], "label", None).unwrap();
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), shown.replace(" label=\"Letters\"", ""));

        // A change that would name an element twice, or by an undeclared prefix, is refused and changes nothing.
        let before = file.clone();
        assert_eq!(file.set_attribute(&[0, 1, 0], "idMso", Some("TabDrawInk")).unwrap_err(), "mso:tab has more than one of id, idQ and idMso");
        assert_eq!(file.set_attribute(&[0, 1, 0], "idQ", Some("nope:TabDrawInk")).unwrap_err(), "idQ=\"nope:TabDrawInk\": the prefix nope is not declared");
        assert_eq!(file.set_attribute(&[0, 1, 0], "xmlns:nope", Some("urn:x")).unwrap_err(), "xmlns:nope cannot be set");
        assert_eq!(file.set_attribute(&[0, 9], "visible", Some("true")).unwrap_err(), "there is no element at [0, 9]");
        assert_eq!(file, before);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__controls_are_added_to_and_taken_from_the_toolbar() {
        let mut file = OfficeUi::parse(HIDES_DRAW.as_bytes()).unwrap();
        // Into the empty toolbar element: it opens.
        let shared = file.insert(&[0, 0], 0, "sharedControls", &[]).unwrap();
        assert_eq!(shared, [0, 0, 0]);
        let save = file.qualified_name(&shared, CUSTOM_UI_2009, "FileSave").unwrap();
        assert_eq!(save, "mso:FileSave");
        file.insert(&shared, 0, "control", &[("idQ", save.as_str()), ("visible", "true")]).unwrap();
        file.insert(&shared, 9, "control", &[("idQ", "mso:Redo"), ("visible", "true")]).unwrap();
        file.insert(&shared, 1, "control", &[("idQ", "mso:Undo"), ("visible", "true")]).unwrap();
        let expected = HIDES_DRAW.replace("<mso:qat/>", "<mso:qat><mso:sharedControls><mso:control idQ=\"mso:FileSave\" visible=\"true\"/><mso:control idQ=\"mso:Undo\" visible=\"true\"/><mso:control idQ=\"mso:Redo\" visible=\"true\"/></mso:sharedControls></mso:qat>");
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), expected);
        let again = OfficeUi::parse(&file.to_bytes()).unwrap();
        let ids: Vec<_> = again.qat().unwrap().child(RibbonKind::SharedControls).unwrap().children().map(|control| control.id().cloned().unwrap()).collect();
        assert_eq!(ids, [built_in("FileSave"), built_in("Undo"), built_in("Redo")]);

        file.remove(&[0, 0, 0, 1]).unwrap();
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), expected.replace("<mso:control idQ=\"mso:Undo\" visible=\"true\"/>", ""));
        // Everything out again: the toolbar element is empty and still there, and the file is the first one.
        file.remove(&[0, 0, 0]).unwrap();
        assert_eq!(String::from_utf8(file.to_bytes()).unwrap(), HIDES_DRAW);
        assert_eq!(file.qat().map(|qat| qat.children().count()), Some(0));

        // In an indented file a new control goes before the white space that closes its parent.
        let mut file = OfficeUi::parse(WHOLE.as_bytes()).unwrap();
        file.insert(&[0, 0, 0], 99, "control", &[("idQ", "mso:Redo")]).unwrap();
        assert!(String::from_utf8(file.to_bytes()).unwrap().contains("onAction=\"Tidy\"/><mso:control idQ=\"mso:Redo\"/>\r\n      </mso:sharedControls>"));

        let before = file.clone();
        assert_eq!(file.insert(&[0, 0, 0], 0, "table", &[]).unwrap_err(), "table is not an element of the ribbon grammar");
        assert_eq!(file.insert(&[0, 0, 0], 0, "control", &[("id", "a"), ("idMso", "Bold")]).unwrap_err(), "mso:control has more than one of id, idQ and idMso");
        assert_eq!(file.insert(&[0, 1, 1, 0, 2], 0, "control", &[("idMso", "Bold")]).unwrap_err(), "own:note is not an element of the ribbon grammar");
        assert_eq!(file.remove(&[]).unwrap_err(), "the document element cannot be removed");
        assert_eq!(file, before);
    }

    const EXCEL_CHANGED: &[u8] = include_bytes!("../tests/fixtures/office_ui/excel-changed.officeUI");
    const EXCEL_EXPORTED: &[u8] = include_bytes!("../tests/fixtures/office_ui/excel-exported.exportedUI");
    const EDITED_AS_TEXT: &[u8] = include_bytes!("../tests/fixtures/office_ui/edited-as-text.exportedUI");
    const EXCEL_AFTER_IMPORT: &[u8] = include_bytes!("../tests/fixtures/office_ui/excel-after-import.officeUI");

    /// The files Excel 16.0.20625 wrote (tests/fixtures/office_ui/README.md).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__the_files_excel_wrote_are_read_and_come_back_byte_for_byte() {
        for (file, command) in [(EXCEL_CHANGED, false), (EXCEL_EXPORTED, true), (EDITED_AS_TEXT, true), (EXCEL_AFTER_IMPORT, false)] {
            let read = OfficeUi::parse(file).unwrap();
            assert_eq!(read.to_bytes(), file);
            assert_eq!(read.export_command(), command.then_some("<mso:cmd app=\"Excel\" dt=\"1\" />"));
            assert_eq!(read.grammar(), CUSTOM_UI_2009);
        }
        let read = OfficeUi::parse(EXCEL_CHANGED).unwrap();
        // The toolbar lists every command of its own menu; five are shown.
        let shared = read.qat().and_then(|qat| qat.child(RibbonKind::SharedControls)).unwrap();
        let shown: Vec<_> = shared.children().filter(|control| control.visible() == Some(true)).filter_map(|control| control.id().cloned()).collect();
        assert_eq!(shared.children().count(), 15);
        assert_eq!(shown, ["AutoSaveSwitch", "FileSave", "Undo", "Redo", "BordersGallery", "CalculateNow"].map(built_in));
        // An own tab before Insert with an own group, a renamed built-in tab, and Draw hidden with a group in it.
        let tabs = read.tabs();
        assert_eq!(tabs.len(), 3);
        assert_eq!((tabs[0].id(), tabs[0].place(), tabs[0].attribute("label")),
            (Some(&UiId::Custom("mso_c1.1BEB695D".into())), Some(&UiPlace::Before(built_in("TabInsert"))), Some("Own tab")));
        let group = tabs[0].children().next().unwrap();
        assert_eq!((group.id(), group.attribute("label"), group.attribute("autoScale")), (Some(&UiId::Custom("mso_c2.1BEB695D".into())), Some("Own group"), Some("true")));
        let controls: Vec<_> = group.children().map(|control| (control.id().cloned(), control.attribute("label"))).collect();
        assert_eq!(controls, [(Some(built_in("CalculateNow")), Some("Recalculate")), (Some(built_in("AlignCenter")), None), (Some(built_in("ConditionalFormattingMenu")), None)]);
        assert_eq!((tabs[1].id(), tabs[1].attribute("label"), tabs[1].visible()), (Some(&built_in("TabInsert")), Some("Put in"), None));
        assert_eq!((tabs[2].id(), tabs[2].visible()), (Some(&built_in("TabDrawInk")), Some(false)));
        let inside = tabs[2].children().next().unwrap();
        assert_eq!((inside.id(), inside.visible()), (Some(&built_in("GroupInkClose")), Some(false)));
    }

    /// Excel's export is its settings file after one command element, and what it stored after an import is
    /// the imported file without that element. Our writer does both, and makes the edit that was made as text.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__our_writer_gives_the_files_excel_gave() {
        let settings = OfficeUi::parse(EXCEL_CHANGED).unwrap();
        assert_eq!(settings.to_bytes_as(true), EXCEL_EXPORTED);
        assert_eq!(settings.to_bytes_as(false), EXCEL_CHANGED);
        let mut export = OfficeUi::parse(EXCEL_EXPORTED).unwrap();
        assert_eq!(export.to_bytes_as(false), EXCEL_CHANGED);
        // The two labels changed as text in the file Excel then imported: the tab's and the first control's.
        // customUI > ribbon (0) > tabs (1) > the own tab (0) > its group (0) > its first control (0).
        export.set_attribute(&[0, 1, 0], "label", Some("Our tab")).unwrap();
        export.set_attribute(&[0, 1, 0, 0, 0], "label", Some("Work it out")).unwrap();
        assert_eq!(export.to_bytes(), EDITED_AS_TEXT);
        assert_eq!(export.to_bytes_as(false), EXCEL_AFTER_IMPORT);
        // A command element is taken only as the first element and only when it is empty.
        let text = String::from_utf8(EXCEL_EXPORTED.to_vec()).unwrap();
        assert!(OfficeUi::parse(text.replace("<mso:cmd app=\"Excel\" dt=\"1\" />", "<mso:cmd app=\"Excel\"></mso:cmd>").as_bytes()).is_err());
        assert!(OfficeUi::parse(format!("{text}<mso:cmd app=\"Excel\" dt=\"1\" />").as_bytes()).is_err());
        assert!(OfficeUi::parse(text.replacen("<mso:cmd", "<mso:other", 1).as_bytes()).is_err());
        // After a declaration and a comment it is still the first element.
        let led = format!("<?xml version=\"1.0\"?><!-- < kept > -->{text}");
        assert_eq!(OfficeUi::parse(led.as_bytes()).unwrap().to_bytes(), led.as_bytes());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8fl4w__what_cannot_be_read_safely_is_refused() {
        let refused = |source: &str| OfficeUi::parse(source.as_bytes()).unwrap_err();
        assert_eq!(refused(&HIDES_DRAW.replace("mso:customUI", "mso:customUi")), "the document element is not customUI in an Office ribbon namespace");
        assert_eq!(refused(&HIDES_DRAW.replace("2009/07/customui", "2009/07/other")), "the document element is not customUI in an Office ribbon namespace");
        assert_eq!(refused(&HIDES_DRAW.replace("idQ=\"mso:TabDrawInk\"", "idQ=\"mso:TabDrawInk\" idMso=\"TabDrawInk\"")), "mso:tab has more than one of id, idQ and idMso");
        assert_eq!(refused(&HIDES_DRAW.replace("visible=\"false\"", "insertBeforeMso=\"TabHome\" insertAfterMso=\"TabHome\"")),
            "mso:tab has more than one of insertBeforeMso, insertAfterMso, insertBeforeQ and insertAfterQ");
        assert_eq!(refused(&HIDES_DRAW.replace("idQ=\"mso:TabDrawInk\"", "idQ=\"other:TabDrawInk\"")), "idQ=\"other:TabDrawInk\": the prefix other is not declared");
        assert_eq!(refused(&HIDES_DRAW.replace("idQ=\"mso:TabDrawInk\"", "idQ=\"TabDrawInk\"")), "idQ=\"TabDrawInk\" has no prefix and no default namespace is declared");
        assert_eq!(refused(&HIDES_DRAW.replace("idQ=\"mso:TabDrawInk\"", "idQ=\"mso:\"")), "idQ=\"mso:\" is not a qualified name");
        // Not well-formed, a document type, a second document element.
        assert!(!refused(&HIDES_DRAW.replace("</mso:tabs>", "")).is_empty());
        assert!(!refused(&format!("<!DOCTYPE a [<!ENTITY e \"x\">]>{HIDES_DRAW}")).is_empty());
        assert!(!refused(&format!("{HIDES_DRAW}{HIDES_DRAW}")).is_empty());
        assert!(!refused("").is_empty());
        // Over budget.
        let many = HIDES_DRAW.replace("<mso:tabs>", &format!("<mso:tabs>{}", "<mso:tab idMso=\"TabHome\"/>".repeat(MAX_ELEMENTS)));
        assert_eq!(refused(&many), format!("more than {MAX_ELEMENTS} elements"));
        let large = format!("{HIDES_DRAW}<!--{}-->", " ".repeat(MAX_BYTES));
        assert_eq!(refused(&large), format!("the file is larger than {MAX_BYTES} bytes"));
    }
}
