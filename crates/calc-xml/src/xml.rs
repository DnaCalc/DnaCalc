//! Lazy XML readers over a part's decompressed bytes: a pull reader that yields one event at a
//! time, so a part is tokenized only as far as its consumer reads it.
//!
//! A document type declaration is refused wherever it appears, so no entity a document declares,
//! internal or external, is ever expanded and nothing outside the part is ever fetched. Only the
//! five predefined entities and character references are replaced; any other entity reference is
//! refused. Namespaces are resolved; nesting depth and the attributes of one element are bounded.

use quick_xml::NsReader;
use quick_xml::escape::EscapeError;
use quick_xml::events::Event;
use quick_xml::name::{QName, ResolveResult};
use std::borrow::Cow;
use std::fmt;
use std::ops::Deref;

/// Bounds on one XML part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XmlLimits {
    /// The deepest element nesting accepted; the document element is at depth 1.
    pub max_depth: u32,
    /// The most attributes one element may carry, namespace declarations included.
    pub max_attributes: u32,
}

impl Default for XmlLimits {
    fn default() -> Self {
        XmlLimits {
            max_depth: 256,
            max_attributes: 128,
        }
    }
}

/// Why an XML part was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XmlError {
    /// The part holds a document type declaration (`<!DOCTYPE`), which could declare entities.
    DocumentTypeDeclaration,
    /// The part refers to an entity that is neither predefined nor a character reference.
    UndefinedEntity {
        /// Entity name used in the XML input.
        name: String,
    },
    /// Elements nest deeper than [`XmlLimits::max_depth`].
    DepthLimit {
        /// Maximum permitted XML nesting depth.
        limit: u32,
    },
    /// An element carries more attributes than [`XmlLimits::max_attributes`].
    AttributeLimit {
        /// Maximum permitted number of attributes.
        limit: u32,
    },
    /// A name uses a namespace prefix that no enclosing element declares.
    UnboundPrefix {
        /// Prefix used without an in-scope namespace binding.
        prefix: String,
    },
    /// The part is not encoded as UTF-8.
    UnsupportedEncoding {
        /// Encoding named by the XML declaration.
        encoding: String,
    },
    /// The part is not well-formed XML.
    Malformed {
        /// Byte position of the XML error.
        position: u64,
        /// Parser diagnostic.
        detail: String,
    },
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DocumentTypeDeclaration => {
                f.write_str("a document type declaration, which is refused")
            }
            Self::UndefinedEntity { name } => write!(f, "the undefined entity &{name};"),
            Self::DepthLimit { limit } => write!(f, "elements nest deeper than {limit}"),
            Self::AttributeLimit { limit } => {
                write!(f, "an element carries more than {limit} attributes")
            }
            Self::UnboundPrefix { prefix } => {
                write!(f, "the namespace prefix {prefix:?} is not declared")
            }
            Self::UnsupportedEncoding { encoding } => {
                write!(f, "the encoding {encoding:?}, where UTF-8 is required")
            }
            Self::Malformed { position, detail } => {
                write!(f, "malformed XML at byte {position}: {detail}")
            }
        }
    }
}

impl std::error::Error for XmlError {}

/// A namespace URI or a local name as the reader gives it. One of the names the workbook parts
/// use most (the SpreadsheetML and relationship namespaces, `c`, `v`, `f`, `row` and the like)
/// is shared from a fixed table, so reading it allocates nothing (dc-dxm: the allocator was a
/// third of a native open); any other name is owned. It compares and prints as its text.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct XmlStr(Cow<'static, str>);

impl XmlStr {
    /// Borrow the decoded text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The namespace URI `bytes` spells: from the table when it is one of the common ones, else
    /// checked as UTF-8 and owned.
    fn namespace(bytes: &[u8], position: u64) -> Result<XmlStr, XmlError> {
        if let Some(name) = COMMON_NAMESPACES
            .iter()
            .find(|name| name.as_bytes() == bytes)
        {
            return Ok(XmlStr(Cow::Borrowed(name)));
        }
        utf8(bytes, position).map(|text| XmlStr(Cow::Owned(text)))
    }

    /// The local name `bytes` spells: shared when it is one of the common ones, else checked as
    /// UTF-8 and owned.
    fn local(bytes: &[u8], position: u64) -> Result<XmlStr, XmlError> {
        match common_local(bytes) {
            Some(name) => Ok(XmlStr(Cow::Borrowed(name))),
            None => utf8(bytes, position).map(|text| XmlStr(Cow::Owned(text))),
        }
    }
}

impl Deref for XmlStr {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for XmlStr {
    fn eq(&self, other: &str) -> bool {
        *self.0 == *other
    }
}

impl PartialEq<&str> for XmlStr {
    fn eq(&self, other: &&str) -> bool {
        *self.0 == **other
    }
}

impl fmt::Debug for XmlStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.0, f)
    }
}

impl fmt::Display for XmlStr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&*self.0, f)
    }
}

impl From<XmlStr> for String {
    fn from(name: XmlStr) -> String {
        name.0.into_owned()
    }
}

impl From<&str> for XmlStr {
    fn from(name: &str) -> XmlStr {
        XmlStr(Cow::Owned(name.to_owned()))
    }
}

/// The namespaces the workbook parts use most, shared rather than allocated per name.
const COMMON_NAMESPACES: &[&str] = &[
    "http://schemas.openxmlformats.org/spreadsheetml/2006/main",
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "http://schemas.openxmlformats.org/package/2006/relationships",
    "http://schemas.openxmlformats.org/package/2006/content-types",
    "http://schemas.openxmlformats.org/markup-compatibility/2006",
    "http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac",
    "http://schemas.microsoft.com/office/spreadsheetml/2014/revision",
];

/// The local name `bytes` spells when it is one the workbook parts use most, shared rather than
/// allocated per name.
fn common_local(bytes: &[u8]) -> Option<&'static str> {
    Some(match bytes {
        b"c" => "c",
        b"v" => "v",
        b"f" => "f",
        b"r" => "r",
        b"s" => "s",
        b"t" => "t",
        b"row" => "row",
        b"si" => "si",
        b"ref" => "ref",
        b"spans" => "spans",
        b"ht" => "ht",
        b"customHeight" => "customHeight",
        b"dyDescent" => "dyDescent",
        b"is" => "is",
        b"cm" => "cm",
        b"vm" => "vm",
        b"ca" => "ca",
        b"aca" => "aca",
        b"hidden" => "hidden",
        b"customFormat" => "customFormat",
        b"sst" => "sst",
        b"count" => "count",
        b"uniqueCount" => "uniqueCount",
        b"rPr" => "rPr",
        b"xf" => "xf",
        b"numFmtId" => "numFmtId",
        b"fontId" => "fontId",
        b"fillId" => "fillId",
        b"borderId" => "borderId",
        b"xfId" => "xfId",
        b"applyNumberFormat" => "applyNumberFormat",
        b"applyFont" => "applyFont",
        b"applyFill" => "applyFill",
        b"applyBorder" => "applyBorder",
        b"applyAlignment" => "applyAlignment",
        b"applyProtection" => "applyProtection",
        b"alignment" => "alignment",
        b"col" => "col",
        b"min" => "min",
        b"max" => "max",
        b"width" => "width",
        b"style" => "style",
        b"id" => "id",
        _ => return None,
    })
}

/// An element or attribute name: its namespace URI, if it has one, and its local name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlName {
    /// Namespace URI, if the name is qualified.
    pub namespace: Option<XmlStr>,
    /// Local name without the namespace prefix.
    pub local: XmlStr,
}

impl XmlName {
    /// Whether the name is `local` in the namespace `namespace`.
    pub fn is(&self, namespace: &str, local: &str) -> bool {
        self.namespace.as_deref() == Some(namespace) && self.local == local
    }
}

/// One attribute, its value with entity and character references replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlAttribute {
    /// Resolved attribute name.
    pub name: XmlName,
    /// Decoded attribute value.
    pub value: String,
}

/// A start tag. An empty element (`<a/>`) is a start tag followed by its end tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlElement {
    /// Resolved element name.
    pub name: XmlName,
    /// The element's attributes in document order, without its namespace declarations.
    pub attributes: Vec<XmlAttribute>,
}

impl XmlElement {
    /// The value of the attribute without a namespace named `local`.
    pub fn attribute(&self, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name.namespace.is_none() && attribute.name.local == local)
            .map(|attribute| attribute.value.as_str())
    }
}

/// One event of a part, in document order. Comments and processing instructions are skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XmlEvent {
    /// Opening element event with its attributes.
    Start(XmlElement),
    /// Closing element event with its resolved name.
    End(XmlName),
    /// Character data inside the document element, CDATA sections included.
    Text(String),
}

/// A part's decompressed bytes, ready to be read as XML.
pub struct XmlPart {
    name: String,
    bytes: Vec<u8>,
    limits: XmlLimits,
}

impl XmlPart {
    /// A document of `bytes` the application read itself (a custom XML item's content), read
    /// under the default limits like any part.
    pub fn from_bytes(name: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self::new(name.into(), bytes, XmlLimits::default())
    }

    pub fn new(name: String, bytes: Vec<u8>, limits: XmlLimits) -> Self {
        XmlPart {
            name,
            bytes,
            limits,
        }
    }

    /// Return the package part name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Borrow the original XML payload bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The part of this name and limits with other bytes: what a save makes of it.
    pub fn with_bytes(&self, bytes: Vec<u8>) -> XmlPart {
        XmlPart::new(self.name.clone(), bytes, self.limits)
    }

    /// A reader from the start of the part.
    pub fn reader(&self) -> XmlReader<'_> {
        XmlReader::new(&self.bytes, self.limits)
    }
}

/// The UTF-8 encoding of U+FEFF, which a part may start with as a byte order mark.
const UTF8_BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// A pull reader over one part.
pub struct XmlReader<'a> {
    inner: NsReader<&'a [u8]>,
    /// The offset in the part of the first byte the inner reader reads: 3 past a UTF-8 byte order
    /// mark, which the reader drops itself, else 0. Every position the inner reader gives is
    /// relative to that byte.
    origin: usize,
    limits: XmlLimits,
    depth: u32,
    started: bool,
    root_closed: bool,
    failure: Option<XmlError>,
    done: bool,
    /// The byte range of the source that the last event returned was read from. An empty
    /// element's start tag spans the whole element, and its end tag spans nothing.
    span: (usize, usize),
    /// The namespace an element name without a prefix resolves to, once resolved (dc-dxm): it
    /// stands until a start tag that may declare a namespace, or the end of an element whose
    /// start tag might have, changes the bindings in scope.
    default_namespace: Option<Option<XmlStr>>,
    /// The depths of the open elements whose start tags may have declared a namespace.
    declaring: Vec<u32>,
    /// The names of the open elements of a legacy drawing with line breaks written as in HTML, whose end tags are
    /// checked here; `None` for any other part, whose end tags the inner reader checks.
    html_breaks: Option<Vec<Vec<u8>>>,
    /// The end of such a line break, which the next event gives.
    break_end: Option<XmlName>,
}

/// Whether `text` is a legacy drawing in which a line of a text box ends with `<br>`, without an end tag: Excel writes
/// it so in the text of buttons, labels and notes, and no other part may.
fn has_html_breaks(text: &[u8]) -> bool {
    text.trim_ascii_start().starts_with(b"<xml ") && text.windows(4).any(|tag| tag == b"<br>")
}

fn utf8(bytes: &[u8], position: u64) -> Result<String, XmlError> {
    checked_utf8(bytes, position).map(str::to_owned)
}

/// `bytes` as text, or the refusal [`utf8`] gives, without copying them: what a skipped element's
/// names and text are checked with, so skipping refuses what reading refuses.
fn checked_utf8(bytes: &[u8], position: u64) -> Result<&str, XmlError> {
    std::str::from_utf8(bytes).map_err(|_| XmlError::Malformed {
        position,
        detail: "a name or text that is not UTF-8".to_owned(),
    })
}

fn namespace(resolved: ResolveResult<'_>, position: u64) -> Result<Option<XmlStr>, XmlError> {
    match resolved {
        ResolveResult::Unbound => Ok(None),
        ResolveResult::Bound(namespace) => {
            XmlStr::namespace(namespace.as_ref(), position).map(Some)
        }
        ResolveResult::Unknown(prefix) => Err(XmlError::UnboundPrefix {
            prefix: String::from_utf8_lossy(&prefix).into_owned(),
        }),
    }
}

impl<'a> XmlReader<'a> {
    pub fn new(bytes: &'a [u8], limits: XmlLimits) -> Self {
        // quick-xml drops a leading UTF-8 byte order mark without counting it in its positions,
        // so the mark is dropped here and its length added to every position instead.
        let origin = if bytes.starts_with(&UTF8_BOM) {
            UTF8_BOM.len()
        } else {
            0
        };
        let rest = &bytes[origin..];
        let mut inner = NsReader::from_reader(rest);
        let config = inner.config_mut();
        config.expand_empty_elements = true;
        let html_breaks = has_html_breaks(rest).then(Vec::new);
        config.check_end_names = html_breaks.is_none();
        config.check_comments = true;
        let failure = if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
            Some(XmlError::UnsupportedEncoding {
                encoding: "UTF-16".to_owned(),
            })
        } else if rest.starts_with(&UTF8_BOM) {
            // A second U+FEFF before the document is a character outside the document element,
            // which the inner reader would drop as a byte order mark without counting it.
            Some(XmlError::Malformed {
                position: origin as u64,
                detail: "a second byte order mark".to_owned(),
            })
        } else {
            None
        };
        XmlReader {
            inner,
            origin,
            limits,
            depth: 0,
            started: false,
            root_closed: false,
            failure,
            done: false,
            span: (0, 0),
            default_namespace: None,
            declaring: Vec::new(),
            html_breaks,
            break_end: None,
        }
    }

    /// Notes the start tag `name`, whose range is `self.span`, and says whether it is a line break without an end tag.
    fn starts_html_break(&mut self, name: &[u8]) -> bool {
        let Some(open) = &mut self.html_breaks else { return false };
        if name == b"br" && self.span.1 - self.span.0 == b"<br>".len() && !self.inner.get_ref().starts_with(b"</br>") {
            return true;
        }
        open.push(name.to_vec());
        false
    }

    /// Checks the end tag `name` where the inner reader doesn't.
    fn ends_open_element(&mut self, name: &[u8]) -> Result<(), XmlError> {
        let matches = self.html_breaks.as_mut().is_none_or(|open| open.pop().is_some_and(|open| open == name));
        if matches { Ok(()) } else { Err(self.malformed("an end tag of another element")) }
    }

    /// The byte range of the part that the last event returned was read from: a start tag's
    /// `<` to its `>`, an end tag's `</` to its `>`, a text's first byte to the next markup. The
    /// start tag of an empty element (`<a/>`) spans the whole element and its end tag spans no
    /// byte. Comments and processing instructions the reader skipped before an event lie before
    /// its range.
    pub fn span(&self) -> (usize, usize) {
        self.span
    }

    fn error(&self, error: quick_xml::Error) -> XmlError {
        match error {
            quick_xml::Error::Syntax(quick_xml::errors::SyntaxError::UnclosedDoctype) => {
                XmlError::DocumentTypeDeclaration
            }
            quick_xml::Error::Escape(EscapeError::UnrecognizedEntity(_, name)) => {
                XmlError::UndefinedEntity { name }
            }
            other => XmlError::Malformed {
                position: self.inner.error_position() + self.origin as u64,
                detail: other.to_string(),
            },
        }
    }

    /// The offset in the part of the inner reader's position.
    fn position(&self) -> u64 {
        self.inner.buffer_position() + self.origin as u64
    }

    fn malformed(&self, detail: &str) -> XmlError {
        XmlError::Malformed {
            position: self.position(),
            detail: detail.to_owned(),
        }
    }

    fn element_name(&mut self, name: QName<'_>) -> Result<XmlName, XmlError> {
        let position = self.position();
        let (local, prefix) = name.decompose();
        let namespace = match (prefix, &self.default_namespace) {
            // Kept from the last name without a prefix: no resolution.
            (None, Some(held)) => held.clone(),
            (None, None) => {
                let resolved = namespace(self.inner.resolve_element(name).0, position)?;
                self.default_namespace = Some(resolved.clone());
                resolved
            }
            (Some(_), _) => namespace(self.inner.resolve_element(name).0, position)?,
        };
        Ok(XmlName {
            namespace,
            local: XmlStr::local(local.as_ref(), position)?,
        })
    }

    /// The next event, `None` after the document element has closed and the input has ended, or
    /// the reason the part is refused. After an error every further call returns it again.
    pub fn next_event(&mut self) -> Result<Option<XmlEvent>, XmlError> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        let result = self.advance();
        if let Err(error) = &result {
            self.failure = Some(error.clone());
        }
        result
    }

    /// Advances past the end of the element whose `XmlEvent::Start` was just returned, validating
    /// UTF-8, namespaces, entity references, nesting depth and attribute limits without allocating
    /// attribute vectors or text strings for skipped descendants. Returns the byte offset just
    /// past the closing tag.
    pub fn skip_element(&mut self) -> Result<usize, XmlError> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        let result = self.advance_skip();
        if let Err(error) = &result {
            self.failure = Some(error.clone());
        }
        result
    }

    fn advance_skip(&mut self) -> Result<usize, XmlError> {
        let mut skip_depth = 1u32;
        loop {
            if self.done {
                return Err(self.malformed("the part ends inside an element"));
            }
            let start_pos = self.position() as usize;
            let event = match self.inner.read_event() {
                Ok(event) => event,
                Err(error) => return Err(self.error(error)),
            };
            self.span = (start_pos, self.position() as usize);
            self.started = true;
            match event {
                Event::Decl(_) => {
                    return Err(self.malformed("an XML declaration after the document start"));
                }
                Event::DocType(_) => return Err(XmlError::DocumentTypeDeclaration),
                Event::Start(start) => {
                    if self.root_closed {
                        return Err(self.malformed("a second document element"));
                    }
                    if self.starts_html_break(start.name().as_ref()) {
                        continue;
                    }
                    self.depth += 1;
                    skip_depth += 1;
                    if self.depth > self.limits.max_depth {
                        return Err(XmlError::DepthLimit {
                            limit: self.limits.max_depth,
                        });
                    }
                    let raw = start.attributes_raw();
                    let declares = raw
                        .iter()
                        .enumerate()
                        .any(|(at, byte)| *byte == b'x' && raw[at..].starts_with(b"xmlns"));
                    if declares {
                        self.default_namespace = None;
                        self.declaring.push(self.depth);
                    }
                    let _ = self.element_name(start.name())?;
                    let mut count = 0u32;
                    for attribute in start.attributes() {
                        let attribute = attribute.map_err(|error| self.error(error.into()))?;
                        count += 1;
                        if count > self.limits.max_attributes {
                            return Err(XmlError::AttributeLimit {
                                limit: self.limits.max_attributes,
                            });
                        }
                        if attribute.key.as_namespace_binding().is_some() {
                            continue;
                        }
                        let position = self.position();
                        let (resolved, local) = self.inner.resolve_attribute(attribute.key);
                        let _ = namespace(resolved, position)?;
                        checked_utf8(local.as_ref(), position)?;
                        let _ = attribute
                            .unescape_value()
                            .map_err(|error| self.error(error))?;
                    }
                }
                Event::End(end) => {
                    self.ends_open_element(end.name().as_ref())?;
                    let _ = self.element_name(end.name())?;
                    if self.declaring.last() == Some(&self.depth) {
                        self.declaring.pop();
                        self.default_namespace = None;
                    }
                    self.depth -= 1;
                    if self.depth == 0 {
                        self.root_closed = true;
                    }
                    skip_depth -= 1;
                    if skip_depth == 0 {
                        return Ok(self.span.1);
                    }
                }
                Event::Text(text) => {
                    if text.contains(&b'\r') {
                        let raw = std::str::from_utf8(&text)
                            .map_err(|_| self.malformed("text that is not UTF-8"))?;
                        if raw.contains('&') {
                            let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
                            quick_xml::escape::unescape(&normalized)
                                .map_err(|error| self.error(quick_xml::Error::from(error)))?;
                        }
                    } else {
                        let _ = text.unescape().map_err(|error| self.error(error))?;
                    }
                }
                Event::CData(data) => {
                    if self.depth == 0 {
                        return Err(self.malformed("a CDATA section outside the document element"));
                    }
                    checked_utf8(&data, self.position())?;
                }
                Event::Empty(_) => {
                    return Err(self.malformed("an empty element the reader did not expand"));
                }
                Event::Comment(_) | Event::PI(_) => {}
                Event::Eof => {
                    return Err(self.malformed(if self.depth == 0 {
                        "the part has no document element"
                    } else {
                        "the part ends inside an element"
                    }));
                }
            }
        }
    }

    fn advance(&mut self) -> Result<Option<XmlEvent>, XmlError> {
        if let Some(name) = self.break_end.take() {
            self.span.0 = self.span.1;
            return Ok(Some(XmlEvent::End(name)));
        }
        loop {
            if self.done {
                return Ok(None);
            }
            let start = self.position() as usize;
            let event = match self.inner.read_event() {
                Ok(event) => event,
                Err(error) => return Err(self.error(error)),
            };
            self.span = (start, self.position() as usize);
            let first = !self.started;
            self.started = true;
            match event {
                Event::Decl(declaration) => {
                    if !first {
                        return Err(self.malformed("an XML declaration after the document start"));
                    }
                    if let Some(encoding) = declaration.encoding() {
                        let encoding = encoding.map_err(|error| self.error(error.into()))?;
                        if !encoding.eq_ignore_ascii_case(b"utf-8") {
                            return Err(XmlError::UnsupportedEncoding {
                                encoding: String::from_utf8_lossy(&encoding).into_owned(),
                            });
                        }
                    }
                }
                Event::DocType(_) => return Err(XmlError::DocumentTypeDeclaration),
                Event::Start(start) => {
                    if self.root_closed {
                        return Err(self.malformed("a second document element"));
                    }
                    if self.starts_html_break(start.name().as_ref()) {
                        let name = self.element_name(start.name())?;
                        self.break_end = Some(name.clone());
                        return Ok(Some(XmlEvent::Start(XmlElement { name, attributes: Vec::new() })));
                    }
                    self.depth += 1;
                    if self.depth > self.limits.max_depth {
                        return Err(XmlError::DepthLimit {
                            limit: self.limits.max_depth,
                        });
                    }
                    // A start tag that may declare a namespace (any `xmlns` in its attributes)
                    // ends what the reader knows of the default namespace.
                    let raw = start.attributes_raw();
                    let declares = raw
                        .iter()
                        .enumerate()
                        .any(|(at, byte)| *byte == b'x' && raw[at..].starts_with(b"xmlns"));
                    if declares {
                        self.default_namespace = None;
                        self.declaring.push(self.depth);
                    }
                    let name = self.element_name(start.name())?;
                    let mut attributes = Vec::new();
                    let mut count = 0u32;
                    for attribute in start.attributes() {
                        let attribute = attribute.map_err(|error| self.error(error.into()))?;
                        count += 1;
                        if count > self.limits.max_attributes {
                            return Err(XmlError::AttributeLimit {
                                limit: self.limits.max_attributes,
                            });
                        }
                        if attribute.key.as_namespace_binding().is_some() {
                            continue;
                        }
                        let position = self.position();
                        let (resolved, local) = self.inner.resolve_attribute(attribute.key);
                        let name = XmlName {
                            namespace: namespace(resolved, position)?,
                            local: XmlStr::local(local.as_ref(), position)?,
                        };
                        let value = attribute
                            .unescape_value()
                            .map_err(|error| self.error(error))?
                            .into_owned();
                        attributes.push(XmlAttribute { name, value });
                    }
                    return Ok(Some(XmlEvent::Start(XmlElement { name, attributes })));
                }
                Event::End(end) => {
                    self.ends_open_element(end.name().as_ref())?;
                    let name = self.element_name(end.name())?;
                    if self.declaring.last() == Some(&self.depth) {
                        self.declaring.pop();
                        self.default_namespace = None;
                    }
                    self.depth -= 1;
                    if self.depth == 0 {
                        self.root_closed = true;
                    }
                    return Ok(Some(XmlEvent::End(name)));
                }
                Event::Text(text) => {
                    // End-of-line handling (XML 1.0, 2.11): a carriage return and line feed, and
                    // a carriage return alone, read as a line feed before references are
                    // replaced, so `&#13;` still gives a carriage return (Excel 16.0.20430 reads
                    // the raw CR LF of its own shared strings as one line feed: measured
                    // 2026-10-27, bead dc-5sr).
                    let text = if text.contains(&b'\r') {
                        let raw = std::str::from_utf8(&text)
                            .map_err(|_| self.malformed("text that is not UTF-8"))?;
                        let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
                        quick_xml::escape::unescape(&normalized)
                            .map_err(|error| self.error(quick_xml::Error::from(error)))?
                            .into_owned()
                            .into()
                    } else {
                        text.unescape().map_err(|error| self.error(error))?
                    };
                    if self.depth > 0 {
                        return Ok(Some(XmlEvent::Text(text.into_owned())));
                    }
                    if !text.trim().is_empty() {
                        return Err(self.malformed("text outside the document element"));
                    }
                }
                Event::CData(data) => {
                    if self.depth == 0 {
                        return Err(self.malformed("a CDATA section outside the document element"));
                    }
                    let position = self.position();
                    let text = utf8(&data, position)?;
                    // Line ends are read here as in other text; references are not.
                    let text = if text.contains('\r') { text.replace("\r\n", "\n").replace('\r', "\n") } else { text };
                    return Ok(Some(XmlEvent::Text(text)));
                }
                Event::Empty(_) => {
                    return Err(self.malformed("an empty element the reader did not expand"));
                }
                Event::Comment(_) | Event::PI(_) => {}
                Event::Eof => {
                    if !self.root_closed {
                        return Err(self.malformed(if self.depth == 0 {
                            "the part has no document element"
                        } else {
                            "the part ends inside an element"
                        }));
                    }
                    self.done = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each event's kind and the bytes of `text` its span gives.
    fn spanned(text: &[u8]) -> Vec<(String, String)> {
        let mut reader = XmlReader::new(text, XmlLimits::default());
        let mut seen = Vec::new();
        while let Some(event) = reader.next_event().expect("well formed") {
            let (start, end) = reader.span();
            let kind = match event {
                XmlEvent::Start(element) => format!("start {}", element.name.local),
                XmlEvent::End(name) => format!("end {}", name.local),
                XmlEvent::Text(text) => format!("text {text:?}"),
            };
            seen.push((
                kind,
                String::from_utf8_lossy(&text[start..end]).into_owned(),
            ));
        }
        seen
    }

    /// Each event's span is the bytes it was read from, so a writer can copy a part's source
    /// bytes around the elements it replaces; a part that starts with a UTF-8 byte order mark
    /// gives the same bytes, its spans counted from the part's first byte.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn spans() {
        let text = br#"<?xml version="1.0"?>
<a xmlns="urn:x"><!-- c --><b k="1"/> t<c>u</c></a>"#;
        let expected = [
            ("start a", r#"<a xmlns="urn:x">"#),
            ("start b", r#"<b k="1"/>"#),
            ("end b", ""),
            ("text \" t\"", " t"),
            ("start c", "<c>"),
            ("text \"u\"", "u"),
            ("end c", "</c>"),
            ("end a", "</a>"),
        ];
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(kind, bytes)| ((*kind).to_owned(), (*bytes).to_owned()))
            .collect();
        assert_eq!(spanned(text), expected);
        let marked = [&UTF8_BOM[..], &text[..]].concat();
        assert_eq!(spanned(&marked), expected, "after a byte order mark");
        let mut reader = XmlReader::new(&marked, XmlLimits::default());
        reader.next_event().expect("the document element");
        assert_eq!(
            reader.span(),
            (25, 42),
            "counted from the part's first byte"
        );
    }

    /// dc-dxm: the default namespace an element name resolves to follows the declarations in
    /// scope, through a nested redeclaration, an undeclaration and the ends that close them,
    /// whatever the reader keeps of it between names.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dc_dxm__default_namespaces_follow_their_scope() {
        let text = br#"<a xmlns="urn:one"><b/><c xmlns="urn:two"><d/></c><e/><f xmlns=""><g/></f><x:h xmlns:x="urn:three"><i/></x:h><j/></a>"#;
        let mut reader = XmlReader::new(text, XmlLimits::default());
        let mut seen = Vec::new();
        while let Some(event) = reader.next_event().expect("well formed") {
            let name = match event {
                XmlEvent::Start(element) => element.name,
                XmlEvent::End(name) => name,
                XmlEvent::Text(_) => continue,
            };
            seen.push(format!(
                "{}{}",
                name.namespace
                    .as_deref()
                    .map(|n| format!("{{{n}}}"))
                    .unwrap_or_default(),
                name.local
            ));
        }
        let expected = [
            "{urn:one}a",
            "{urn:one}b",
            "{urn:one}b",
            "{urn:two}c",
            "{urn:two}d",
            "{urn:two}d",
            "{urn:two}c",
            "{urn:one}e",
            "{urn:one}e",
            "f",
            "g",
            "g",
            "f",
            "{urn:three}h",
            "{urn:one}i",
            "{urn:one}i",
            "{urn:three}h",
            "{urn:one}j",
            "{urn:one}j",
            "{urn:one}a",
        ];
        assert_eq!(seen, expected);
    }

    /// A second byte order mark is refused, not dropped.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn second_byte_order_mark() {
        let text = [&UTF8_BOM[..], &UTF8_BOM[..], b"<a/>"].concat();
        let mut reader = XmlReader::new(&text, XmlLimits::default());
        assert_eq!(
            reader.next_event(),
            Err(XmlError::Malformed {
                position: 3,
                detail: "a second byte order mark".to_owned()
            })
        );
    }

    /// The end of the document element read event by event, or the refusal: what skipping it
    /// must give.
    fn read_through(text: &[u8], limits: XmlLimits) -> Result<usize, XmlError> {
        let mut reader = XmlReader::new(text, limits);
        let mut depth = 0u32;
        loop {
            match reader.next_event()? {
                Some(XmlEvent::Start(_)) => depth += 1,
                Some(XmlEvent::End(_)) => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(reader.span().1);
                    }
                }
                Some(XmlEvent::Text(_)) => {}
                None => unreachable!("the reader refuses a part that ends inside an element"),
            }
        }
    }

    /// Excel ends a line in the text of a button or a note with `<br>` alone. The break is an element without content,
    /// and the rest of the legacy drawing reads as it stands.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_legacy_drawing_breaks_lines_as_html_does() {
        let text = b"<xml xmlns:v=\"urn:v\"><v:t><font>a<br>b</font></v:t><v:s/></xml>";
        let mut reader = XmlReader::new(text, XmlLimits::default());
        let mut read = Vec::new();
        while let Some(event) = reader.next_event().unwrap() {
            let (from, to) = reader.span();
            let source = String::from_utf8_lossy(&text[from..to]).into_owned();
            read.push(match event {
                XmlEvent::Start(element) => format!("+{} {source}", element.name.local.as_str()),
                XmlEvent::End(name) => format!("-{} {source}", name.local.as_str()),
                XmlEvent::Text(text) => text,
            });
        }
        assert_eq!(
            read[1..].join("|"),
            "+t <v:t>|+font <font>|a|+br <br>|-br |b|-font </font>|-t </v:t>|+s <v:s/>|-s |-xml </xml>"
        );
    }

    /// The end of the document element skipped after its start tag, or the refusal.
    fn skip_through(text: &[u8], limits: XmlLimits) -> Result<usize, XmlError> {
        let mut reader = XmlReader::new(text, limits);
        match reader.next_event()? {
            Some(XmlEvent::Start(_)) => reader.skip_element(),
            other => panic!("{other:?} is not a start tag"),
        }
    }

    /// Skipping an element refuses what reading it refuses, with the same reason and position,
    /// and ends where reading it ends (dc-pun36: a writer and a loader that skip an element must
    /// not accept a part the reader refuses).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_pun36_skipping_an_element_refuses_what_reading_it_refuses() {
        let deep = format!("<r>{}{}</r>", "<d>".repeat(9), "</d>".repeat(9));
        let wide = format!(
            "<r><e {}/></r>",
            (0..9).map(|i| format!("a{i}=\"1\"")).collect::<Vec<_>>().join(" ")
        );
        let cases: Vec<Vec<u8>> = vec![
            br#"<r xmlns="urn:x"><a k="1">t<b/>u</a><![CDATA[c]]><!-- c --><?p i?></r>"#.to_vec(),
            b"<r><a>\r\nx &amp; y\r</a></r>".to_vec(),
            b"<r><a k=\"&bogus;\"/></r>".to_vec(),
            b"<r><a>&bogus;</a></r>".to_vec(),
            b"<r><a>\r&bogus;</a></r>".to_vec(),
            b"<r><a>\r\xFF</a></r>".to_vec(),
            b"<r><a>\xFF</a></r>".to_vec(),
            b"<r><![CDATA[\xFF]]></r>".to_vec(),
            b"<r><a \xFF=\"1\"/></r>".to_vec(),
            b"<r><a \xFF:k=\"1\"/></r>".to_vec(),
            b"<r><p:a/></r>".to_vec(),
            b"<r><a p:k=\"1\"/></r>".to_vec(),
            br#"<r><p:a xmlns:p="urn:p"><b/></p:a><b/></r>"#.to_vec(),
            br#"<r xmlns="urn:x"><a xmlns="urn:y"><b/></a><b/></r>"#.to_vec(),
            b"<r><a></b></r>".to_vec(),
            b"<r><a>".to_vec(),
            // Line breaks of a legacy drawing, without an end tag, and the same in any other part.
            b"<xml xmlns:v=\"urn:v\"><v:t><font>a<br>\r\n </font><b>c<br/>d<br></br></b></v:t></xml>".to_vec(),
            b"<xml xmlns:v=\"urn:v\"><v:t>a<br></v:u></xml>".to_vec(),
            b"<xml xmlns:v=\"urn:v\"><v:t>a<br>".to_vec(),
            b"<r><a>b<br></a></r>".to_vec(),
            b"<r><a/>".to_vec(),
            b"<r><!DOCTYPE x></r>".to_vec(),
            b"<r><?xml version=\"1.0\"?></r>".to_vec(),
            b"<r><!-- a -- b --></r>".to_vec(),
            b"<r><a k=\"1\" k=\"2\"/></r>".to_vec(),
            b"<r><a k=1/></r>".to_vec(),
            deep.into_bytes(),
            wide.into_bytes(),
        ];
        let limits = XmlLimits {
            max_depth: 8,
            max_attributes: 8,
        };
        for text in &cases {
            let read = read_through(text, limits);
            let skipped = skip_through(text, limits);
            assert_eq!(
                skipped,
                read,
                "skipping and reading {:?} disagree",
                String::from_utf8_lossy(text)
            );
        }
        // Both outcomes are exercised.
        assert!(cases.iter().any(|t| read_through(t, limits).is_ok()));
        assert!(cases.iter().any(|t| read_through(t, limits).is_err()));
    }
}
