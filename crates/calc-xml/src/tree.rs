//! An XML document as a tree that can be changed, for the parts a macro edits node by node
//! (`CustomXMLPart`, dc-3zb90). A node keeps its number for as long as the tree lives, also after it is taken out, so
//! a program that holds one never finds another in its place.

use crate::{XmlError, XmlEvent, XmlLimits, XmlPart};
use quick_xml::escape::{resolve_predefined_entity, unescape_with};
use quick_xml::events::Event;
use std::fmt::Write;

/// The kinds of node, with the numbers of `MsoCustomXMLNodeType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are XML's")]
pub enum XmlNodeKind {
    Element = 1,
    Attribute = 2,
    Text = 3,
    CData = 4,
    ProcessingInstruction = 7,
    Comment = 8,
    Document = 9,
}

/// One node.
#[derive(Clone, Debug)]
pub struct XmlNode {
    /// What it is.
    pub kind: XmlNodeKind,
    /// The prefix it is written with, or nothing.
    pub prefix: String,
    /// The name without prefix of an element or attribute, or the target of a processing instruction.
    pub name: String,
    /// The namespace URI, or nothing.
    pub namespace: String,
    /// The value of an attribute, text, comment or processing instruction.
    pub value: String,
    /// The node it is in; `None` for the document and for a node taken out.
    pub parent: Option<u32>,
    /// Its children, without attributes.
    pub children: Vec<u32>,
    /// Its attributes, without namespace declarations.
    pub attributes: Vec<u32>,
    /// The namespaces it declares: prefix (nothing for the default one) and URI.
    declared: Vec<(String, String)>,
}

/// A document.
#[derive(Clone, Debug)]
pub struct XmlTree {
    nodes: Vec<XmlNode>,
}

/// The number of the document node.
pub const DOCUMENT: u32 = 0;
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

impl XmlNode {
    /// A node that is in no tree yet.
    pub fn new(kind: XmlNodeKind, name: &str, namespace: &str, value: &str) -> Self {
        XmlNode {
            kind, prefix: String::new(), name: name.into(), namespace: namespace.into(), value: value.into(),
            parent: None, children: Vec::new(), attributes: Vec::new(), declared: Vec::new(),
        }
    }
}

impl Default for XmlTree {
    fn default() -> Self {
        XmlTree { nodes: vec![XmlNode::new(XmlNodeKind::Document, "", "", "")] }
    }
}

fn malformed(detail: impl ToString) -> XmlError {
    XmlError::Malformed { position: 0, detail: detail.to_string() }
}

fn text(bytes: &[u8]) -> Result<String, XmlError> {
    String::from_utf8(bytes.to_vec()).map_err(malformed)
}

fn plain(bytes: &[u8]) -> Result<String, XmlError> {
    let text = text(bytes)?;
    unescape_with(&text, resolve_predefined_entity).map(|text| text.into_owned()).map_err(malformed)
}

fn split(name: &str) -> (&str, &str) {
    name.split_once(':').unwrap_or(("", name))
}

/// Whether `name` can name an element or attribute.
pub fn is_xml_name(name: &str) -> bool {
    let first = |c: char| c.is_alphabetic() || c == '_';
    name.starts_with(first) && name.chars().all(|c| first(c) || c.is_numeric() || matches!(c, '-' | '.' | '\u{b7}'))
}

impl XmlTree {
    /// Reads a document. Text that is only white space is kept, as Excel keeps it in a custom XML part (dc-3zb90).
    pub fn parse(bytes: &[u8]) -> Result<XmlTree, XmlError> {
        let mut tree = XmlTree::default();
        tree.load(bytes)?;
        Ok(tree)
    }

    /// Puts the document `bytes` in place of the present one. The nodes there were are taken out.
    pub fn load(&mut self, bytes: &[u8]) -> Result<(), XmlError> {
        let read = self.read(bytes, DOCUMENT)?;
        for child in std::mem::replace(&mut self.nodes[0].children, read) {
            self.nodes[child as usize].parent = None;
        }
        Ok(())
    }

    /// Reads the one element that `xml` is, with what it contains, as a node of no parent.
    pub fn fragment(&mut self, xml: &str) -> Result<u32, XmlError> {
        let read = self.read(xml.as_bytes(), DOCUMENT)?;
        for node in &read {
            self.nodes[*node as usize].parent = None;
        }
        read.into_iter().find(|node| self.node(*node).kind == XmlNodeKind::Element).ok_or_else(|| malformed("there is no element"))
    }

    fn read(&mut self, bytes: &[u8], under: u32) -> Result<Vec<u32>, XmlError> {
        // The bounded reader refuses a document type, an undeclared prefix, too many levels and what is not XML.
        let part = XmlPart::from_bytes("item", bytes.to_vec());
        let mut check = part.reader();
        let mut elements = 0usize;
        while let Some(event) = check.next_event()? {
            elements += usize::from(matches!(event, XmlEvent::Start(_)));
        }
        if elements == 0 {
            return Err(malformed("there is no element"));
        }
        let before = self.nodes.len();
        let read = self.read_checked(part.bytes(), under);
        if read.is_err() {
            self.nodes.truncate(before);
        }
        read
    }

    fn read_checked(&mut self, bytes: &[u8], under: u32) -> Result<Vec<u32>, XmlError> {
        let mut reader = quick_xml::Reader::from_reader(bytes);
        let mut open: Vec<u32> = Vec::new();
        let mut top = Vec::new();
        loop {
            let event = reader.read_event().map_err(malformed)?;
            let empty = matches!(event, Event::Empty(_));
            let mut node = match event {
                Event::Eof => return Ok(top),
                Event::End(_) => {
                    open.pop();
                    continue;
                }
                Event::Start(start) | Event::Empty(start) => {
                    let full = text(start.name().as_ref())?;
                    let (prefix, name) = split(&full);
                    let mut node = XmlNode::new(XmlNodeKind::Element, name, "", "");
                    node.prefix = prefix.into();
                    let mut attributes = Vec::new();
                    for attribute in start.attributes() {
                        let attribute = attribute.map_err(malformed)?;
                        let (name, value) = (text(attribute.key.as_ref())?, plain(&attribute.value)?);
                        match split(&name) {
                            ("", "xmlns") => node.declared.push((String::new(), value)),
                            ("xmlns", prefix) => node.declared.push((prefix.into(), value)),
                            (prefix, local) => attributes.push((prefix.to_owned(), local.to_owned(), value)),
                        }
                    }
                    let parent = open.last().copied().unwrap_or(under);
                    let id = self.push(node, parent);
                    let namespace = self.namespace_of(id, prefix).unwrap_or_default();
                    self.nodes[id as usize].namespace = namespace;
                    for (prefix, local, value) in attributes {
                        let namespace = if prefix.is_empty() { String::new() } else { self.namespace_of(id, &prefix).unwrap_or_default() };
                        let mut attribute = XmlNode::new(XmlNodeKind::Attribute, &local, &namespace, &value);
                        attribute.prefix = prefix;
                        let attribute = self.push(attribute, id);
                        self.nodes[id as usize].attributes.push(attribute);
                    }
                    self.place(id, &open, &mut top);
                    if !empty {
                        open.push(id);
                    }
                    continue;
                }
                Event::Text(held) => {
                    let value = plain(&held)?.replace("\r\n", "\n");
                    if open.is_empty() || value.is_empty() {
                        continue;
                    }
                    XmlNode::new(XmlNodeKind::Text, "", "", &value)
                }
                Event::CData(held) => XmlNode::new(XmlNodeKind::CData, "", "", &text(&held)?),
                Event::Comment(held) => XmlNode::new(XmlNodeKind::Comment, "", "", &text(&held)?),
                Event::PI(held) => {
                    let held = text(&held)?;
                    let (target, value) = held.split_once([' ', '\t', '\n', '\r']).unwrap_or((&held, ""));
                    XmlNode::new(XmlNodeKind::ProcessingInstruction, target, "", value.trim_start())
                }
                Event::Decl(_) | Event::DocType(_) => continue,
            };
            node.parent = Some(open.last().copied().unwrap_or(under));
            let id = self.add(node);
            self.place(id, &open, &mut top);
        }
    }

    fn place(&mut self, id: u32, open: &[u32], top: &mut Vec<u32>) {
        match open.last() {
            Some(parent) => self.nodes[*parent as usize].children.push(id),
            None => top.push(id),
        }
    }

    fn push(&mut self, mut node: XmlNode, parent: u32) -> u32 {
        node.parent = Some(parent);
        self.add(node)
    }

    /// Adds a node that is in no place yet.
    pub fn add(&mut self, node: XmlNode) -> u32 {
        self.nodes.push(node);
        self.nodes.len() as u32 - 1
    }

    /// The node with that number.
    pub fn node(&self, id: u32) -> &XmlNode {
        &self.nodes[id as usize]
    }

    /// Whether there is a node of that number, in a place or in none.
    pub fn has(&self, id: u32) -> bool {
        (id as usize) < self.nodes.len()
    }

    /// Whether the node is in the document.
    pub fn is_in(&self, id: u32) -> bool {
        id == DOCUMENT || self.has(id) && self.node(id).parent.is_some_and(|parent| self.is_in(parent))
    }

    /// How many levels of elements the node is, itself included.
    fn levels(&self, id: u32) -> usize {
        let node = self.node(id);
        if node.kind != XmlNodeKind::Element {
            return 0;
        }
        1 + node.children.iter().map(|child| self.levels(*child)).max().unwrap_or(0)
    }

    /// Makes a CDATA section the text it holds.
    pub fn make_text(&mut self, id: u32) {
        if self.node(id).kind == XmlNodeKind::CData {
            self.nodes[id as usize].kind = XmlNodeKind::Text;
        }
    }

    /// Declares `prefix` at the element, in place of what it stood for there.
    fn declare(&mut self, element: u32, prefix: String, uri: String) {
        let declared = &mut self.nodes[element as usize].declared;
        match declared.iter_mut().find(|(held, _)| *held == prefix) {
            Some((_, held)) => *held = uri,
            None => declared.push((prefix, uri)),
        }
    }

    /// The document element.
    pub fn root(&self) -> Option<u32> {
        self.node(DOCUMENT).children.iter().copied().find(|id| self.node(*id).kind == XmlNodeKind::Element)
    }

    /// The URI that `prefix` stands for at the element `at`.
    pub fn namespace_of(&self, at: u32, prefix: &str) -> Option<String> {
        if prefix == "xml" {
            return Some(XML_NAMESPACE.into());
        }
        let mut next = Some(at);
        while let Some(node) = next.map(|id| self.node(id)) {
            if let Some((_, uri)) = node.declared.iter().find(|(held, _)| held == prefix) {
                return Some(uri.clone());
            }
            next = node.parent;
        }
        None
    }

    /// The text of the node: that of an element is all the text inside it.
    pub fn text(&self, id: u32) -> String {
        let node = self.node(id);
        match node.kind {
            XmlNodeKind::Element | XmlNodeKind::Document => node.children.iter()
                .filter(|child| !matches!(self.node(**child).kind, XmlNodeKind::Comment | XmlNodeKind::ProcessingInstruction))
                .map(|child| self.text(*child)).collect(),
            _ => node.value.clone(),
        }
    }

    /// Sets the value of a node, or puts the text in place of what an element contains.
    pub fn set_text(&mut self, id: u32, value: &str) {
        if self.node(id).kind != XmlNodeKind::Element {
            self.nodes[id as usize].value = value.into();
            return;
        }
        for child in std::mem::take(&mut self.nodes[id as usize].children) {
            self.nodes[child as usize].parent = None;
        }
        if !value.is_empty() {
            let held = self.push(XmlNode::new(XmlNodeKind::Text, "", "", value), id);
            self.nodes[id as usize].children.push(held);
        }
    }

    /// Takes the node out of its place.
    pub fn take_out(&mut self, id: u32) {
        if let Some(parent) = self.nodes[id as usize].parent.take() {
            let parent = &mut self.nodes[parent as usize];
            parent.children.retain(|child| *child != id);
            parent.attributes.retain(|attribute| *attribute != id);
        }
    }

    /// Puts a node of no parent into `parent`, before one of its children or after the last. The document keeps one
    /// element, an element no two attributes of one name, a node is not put inside itself, and elements do not nest
    /// deeper than a document that is read may: otherwise nothing changes and the answer is `false`.
    pub fn insert(&mut self, parent: u32, id: u32, before: Option<u32>) -> bool {
        if !self.has(parent) || !self.has(id) {
            return false;
        }
        let mut depth = self.levels(id);
        let mut above = Some(parent);
        while let Some(at) = above {
            depth += usize::from(at != DOCUMENT);
            if at == id || depth > XmlLimits::default().max_depth as usize {
                return false;
            }
            above = self.node(at).parent;
        }
        let (node, into) = (self.node(id), self.node(parent));
        if node.parent.is_some() || !matches!(into.kind, XmlNodeKind::Element | XmlNodeKind::Document) {
            return false;
        }
        match node.kind {
            XmlNodeKind::Document => return false,
            XmlNodeKind::Attribute => {
                let same = |at: &&u32| self.node(**at).name == node.name && self.node(**at).namespace == node.namespace;
                if into.kind != XmlNodeKind::Element || into.attributes.iter().find(same).is_some() {
                    return false;
                }
                self.nodes[id as usize].parent = Some(parent);
                self.nodes[parent as usize].attributes.push(id);
            }
            kind => {
                let taken = kind == XmlNodeKind::Element && self.root().is_some();
                if parent == DOCUMENT && (taken || matches!(kind, XmlNodeKind::Text | XmlNodeKind::CData)) {
                    return false;
                }
                let at = match before {
                    None => into.children.len(),
                    Some(next) => match into.children.iter().position(|child| *child == next) {
                        Some(at) => at,
                        None => return false,
                    },
                };
                self.nodes[id as usize].parent = Some(parent);
                self.nodes[parent as usize].children.insert(at, id);
            }
        }
        self.bind(id);
        true
    }

    /// Gives a new element or attribute a prefix that stands for its namespace, declaring the namespace where none does.
    fn bind(&mut self, id: u32) {
        let node = self.node(id);
        let (kind, namespace, prefix) = (node.kind, node.namespace.clone(), node.prefix.clone());
        let attribute = kind == XmlNodeKind::Attribute;
        let element = if attribute { node.parent.unwrap_or(DOCUMENT) } else { id };
        if !matches!(kind, XmlNodeKind::Element | XmlNodeKind::Attribute)
            || (attribute && namespace.is_empty())
            || (!(attribute && prefix.is_empty()) && self.namespace_of(element, &prefix).unwrap_or_default() == namespace)
        {
            return;
        }
        if namespace.is_empty() {
            self.nodes[id as usize].prefix.clear();
            self.declare(id, String::new(), String::new());
            return;
        }
        let mut next = Some(element);
        while let Some(at) = next {
            for (held, uri) in self.node(at).declared.clone() {
                if uri == namespace && !(attribute && held.is_empty()) && self.namespace_of(element, &held).as_ref() == Some(&uri) {
                    self.nodes[id as usize].prefix = held;
                    return;
                }
            }
            next = self.node(at).parent;
        }
        let prefix = if attribute {
            (0..).map(|n| format!("ns{n}")).find(|name| self.namespace_of(element, name).is_none()).unwrap_or_default()
        } else {
            String::new()
        };
        self.nodes[id as usize].prefix.clone_from(&prefix);
        self.declare(element, prefix, namespace);
    }

    /// The node and what is in it as XML.
    pub fn xml(&self, id: u32) -> String {
        let mut out = String::new();
        self.write(id, &mut out);
        out
    }

    fn write(&self, id: u32, out: &mut String) {
        let node = self.node(id);
        let name = |node: &XmlNode| if node.prefix.is_empty() { node.name.clone() } else { format!("{}:{}", node.prefix, node.name) };
        let quoted = |value: &str| escaped(value).replace('"', "&quot;").replace('\t', "&#9;").replace('\n', "&#10;");
        let _ = match node.kind {
            XmlNodeKind::Document => {
                node.children.iter().for_each(|child| self.write(*child, out));
                Ok(())
            }
            XmlNodeKind::Element => {
                let name = name(node);
                let _ = write!(out, "<{name}");
                for (prefix, uri) in &node.declared {
                    let _ = if prefix.is_empty() { write!(out, " xmlns=\"{}\"", quoted(uri)) } else { write!(out, " xmlns:{prefix}=\"{}\"", quoted(uri)) };
                }
                for attribute in &node.attributes {
                    out.push(' ');
                    self.write(*attribute, out);
                }
                if node.children.is_empty() {
                    write!(out, "/>")
                } else {
                    out.push('>');
                    node.children.iter().for_each(|child| self.write(*child, out));
                    write!(out, "</{name}>")
                }
            }
            XmlNodeKind::Attribute => write!(out, "{}=\"{}\"", name(node), quoted(&node.value)),
            XmlNodeKind::Text => write!(out, "{}", escaped(&node.value)),
            XmlNodeKind::CData => write!(out, "<![CDATA[{}]]>", node.value.replace("]]>", "]]]]><![CDATA[>")),
            XmlNodeKind::Comment => write!(out, "<!--{}-->", node.value),
            XmlNodeKind::ProcessingInstruction => write!(out, "<?{} {}?>", node.name, node.value),
        };
    }
}

fn escaped(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\r', "&#13;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_document_is_read_and_written_as_it_was() {
        for xml in [
            "<a/>",
            "<a xmlns=\"urn:a\" xmlns:b=\"urn:b\" b:c=\"1 &amp; &quot;2&quot;\"><b:d>x &lt; y</b:d><!--note--><?go now?><![CDATA[<raw>]]></a>",
            "<p:a xmlns:p=\"urn:a\" xml:space=\"preserve\"> <b> </b></p:a>",
        ] {
            let tree = XmlTree::parse(xml.as_bytes()).unwrap();
            assert_eq!(tree.xml(DOCUMENT), xml);
        }
        let tree = XmlTree::parse(b"<?xml version=\"1.0\"?>\r\n<a>\r\n <b>t</b>\r\n</a>").unwrap();
        assert_eq!(tree.xml(DOCUMENT), "<a>\n <b>t</b>\n</a>");
        assert_eq!(tree.text(tree.root().unwrap()), "\n t\n");
        for bad in ["", "text", "<a>", "<a></b>", "<p:a/>", "<!DOCTYPE a><a/>", "<a>&other;</a>"] {
            assert!(XmlTree::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn new_nodes_get_the_prefix_of_their_namespace() {
        let mut tree = XmlTree::parse(b"<p:a xmlns:p=\"urn:a\"><b/></p:a>").unwrap();
        let root = tree.root().unwrap();
        let first = tree.node(root).children[0];
        let add = |tree: &mut XmlTree, kind, name, uri, value, before| {
            let id = tree.add(XmlNode::new(kind, name, uri, value));
            assert!(tree.insert(root, id, before), "{name}");
            id
        };
        add(&mut tree, XmlNodeKind::Element, "c", "urn:a", "", Some(first));
        add(&mut tree, XmlNodeKind::Element, "d", "urn:d", "", None);
        add(&mut tree, XmlNodeKind::Attribute, "e", "", "1", None);
        add(&mut tree, XmlNodeKind::Attribute, "f", "urn:f", "2", None);
        assert_eq!(
            tree.xml(DOCUMENT),
            "<p:a xmlns:p=\"urn:a\" xmlns:ns0=\"urn:f\" e=\"1\" ns0:f=\"2\"><p:c/><b/><d xmlns=\"urn:d\"/></p:a>"
        );
        // A node is not put inside itself, and elements nest only so deep.
        let outer = tree.fragment("<o><i/></o>").unwrap();
        let inner = tree.node(outer).children[0];
        assert!(!tree.insert(inner, outer, None) && !tree.insert(outer, outer, None) && !tree.insert(root, 9_999, None));
        let mut deepest = outer;
        let placed = (0..400).take_while(|_| {
            let next = tree.add(XmlNode::new(XmlNodeKind::Element, "n", "", ""));
            tree.insert(deepest, next, None).then(|| deepest = next).is_some()
        });
        assert_eq!(placed.count(), 255);
        let again = tree.add(XmlNode::new(XmlNodeKind::Attribute, "e", "", "3"));
        assert!(!tree.insert(root, again, None));
        let second = tree.fragment("<x/>").unwrap();
        assert!(!tree.insert(DOCUMENT, second, None));
        tree.take_out(first);
        assert!(!tree.is_in(first) && tree.is_in(root));
        tree.load(b"<z/>").unwrap();
        assert!(!tree.is_in(root));
        assert_eq!(tree.xml(DOCUMENT), "<z/>");
    }
}
