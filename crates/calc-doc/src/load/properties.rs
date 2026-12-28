//! The workbook's document properties: what its core, extended and custom property parts state
//! (ECMA-376 Part 2 clause 11, Part 1 clauses 22.2 and 22.3).

use super::LoadedWorkbook;
use super::strings::decode;
use crate::error::PartReadError;
use crate::opc::Package;
use crate::xml::{XmlElement, XmlError, XmlEvent};
use std::fmt;
use std::sync::Arc;

/// The type of a custom property, from the element that holds its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyKind {
    /// Text, and every type not listed here.
    Text,
    /// A whole or a floating-point number.
    Number,
    /// A date and time, as the file writes it.
    Date,
    /// `true` or `false`.
    YesNo,
}

/// A property someone added to the workbook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomProperty {
    /// The name it was given.
    pub name: String,
    /// The type of its value.
    pub kind: PropertyKind,
    /// The value as the file writes it.
    pub value: String,
}

/// What the file states of the workbook as a document. A property it leaves out or leaves empty is
/// `None`. Dates are the file's own text, in the form of XML Schema's `dateTime`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct DocumentProperties {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub author: Option<String>,
    pub manager: Option<String>,
    pub company: Option<String>,
    pub category: Option<String>,
    /// Excel calls them Tags.
    pub keywords: Option<String>,
    /// Excel calls it Comments.
    pub description: Option<String>,
    pub status: Option<String>,
    pub last_modified_by: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub last_printed: Option<String>,
    pub revision: Option<String>,
    pub content_type: Option<String>,
    pub language: Option<String>,
    pub version: Option<String>,
    /// The program that wrote the file.
    pub application: Option<String>,
    pub template: Option<String>,
    /// Excel calls it Format.
    pub presentation_format: Option<String>,
    pub hyperlink_base: Option<String>,
    /// In the file's order.
    pub custom: Vec<CustomProperty>,
}

/// Why the properties could not be read. The workbook itself is not affected.
#[derive(Debug)]
pub enum PropertiesError {
    /// The part's bytes.
    Part(PartReadError),
    /// The part's XML.
    Xml(XmlError),
}

impl fmt::Display for PropertiesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Part(error) => error.fmt(f),
            Self::Xml(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PropertiesError {}

/// The child elements of a part's document element, each with the text inside it. `within` is the
/// element directly inside the child, where there is one.
struct Child {
    element: XmlElement,
    within: Option<String>,
    text: String,
    /// The text inside the inner element alone, as the file has it.
    inner: String,
}

/// Whether the file says that Excel 2007 wrote it: `Application` is Microsoft Excel and `AppVersion` is at most 12 (12.0000
/// and 3.1 were tried, docs/research/charts-2026-12-23). XlsxWriter's files say so too.
pub(super) fn of_excel_2007(package: &Package) -> bool {
    let part = package.relationships_of(None).and_then(|relationships| {
        relationships.items().iter()
            .find(|item| matches!(item.kind.rsplit('/').next(), Some("extended-properties" | "extendedProperties")))
            .and_then(|item| item.resolved.clone())
    });
    let Some(children) = part.filter(|name| package.part(name).is_some()).and_then(|part| children(package, &part).ok()) else {
        return false;
    };
    let stated = |name: &str| children.iter().find(|child| child.element.name.local.as_str() == name).map(|child| child.text.trim());
    stated("Application") == Some("Microsoft Excel")
        && stated("AppVersion").and_then(|version| version.parse::<f64>().ok()).is_some_and(|version| version < 13.)
}

impl LoadedWorkbook {
    /// The document properties the opened file states.
    pub fn document_properties(&self) -> Result<DocumentProperties, PropertiesError> {
        document_properties(&self.package)
    }

    /// The opened file's document properties for a reader that outlives the borrow; nothing is read until it asks.
    pub fn document_properties_later(&self) -> PropertiesOfFile {
        PropertiesOfFile(self.package.clone())
    }
}

/// See [`LoadedWorkbook::document_properties_later`].
#[derive(Clone, Debug)]
pub struct PropertiesOfFile(Arc<Package>);

impl PropertiesOfFile {
    /// The document properties the opened file states.
    pub fn read(&self) -> Result<DocumentProperties, PropertiesError> {
        document_properties(&self.0)
    }
}

/// Each part is found by its relationship from the package, whose type differs between the transitional and the
/// strict form of the format.
pub(crate) fn document_properties(package: &Package) -> Result<DocumentProperties, PropertiesError> {
    let mut found = DocumentProperties::default();
    let Some(relationships) = package.relationships_of(None) else { return Ok(found) };
    let mut read = [false; 3];
    for relationship in relationships.items() {
        let kind = match relationship.kind.rsplit('/').next() {
            Some("core-properties" | "coreProperties") => 0,
            Some("extended-properties" | "extendedProperties") => 1,
            Some("custom-properties" | "customProperties") => 2,
            _ => continue,
        };
        // A file has one part of each kind; the first one counts.
        if std::mem::replace(&mut read[kind], true) {
            continue;
        }
        let Some(part) = relationship.resolved.as_deref().filter(|name| package.part(name).is_some()) else {
            continue;
        };
        for child in children(package, part)? {
            match kind {
                0 | 1 => found.state(child),
                _ => found.add(child),
            }
        }
    }
    Ok(found)
}

impl LoadedWorkbook {
    /// Whether the opened file has custom views.
    pub fn has_custom_views(&self) -> bool {
        children(&self.package, &self.workbook_part)
            .is_ok_and(|parts| parts.iter().any(|child| child.element.name.local.as_str() == "customWorkbookViews"))
    }

    /// The addresses of the files and pages that the opened file's hyperlinks lead to, as it has them.
    pub fn hyperlink_targets(&self) -> Vec<String> {
        self.package.relationships().iter().flat_map(|links| links.items())
            .filter(|link| link.mode == crate::opc::TargetMode::External && link.kind.ends_with("/hyperlink"))
            .map(|link| link.target.clone())
            .collect()
    }

    /// Whether the opened file has query tables on the sheet, outside its tables.
    pub fn has_query_tables(&self, sheet: calc_doc_model::value::SheetId) -> bool {
        self.sheet(sheet).and_then(|sheet| self.package.relationships_of(Some(sheet.part().name())))
            .is_some_and(|relationships| relationships.items().iter().any(|item| item.kind.ends_with("/queryTable")))
    }
}

fn children(package: &Package, part: &str) -> Result<Vec<Child>, PropertiesError> {
    let xml = package.read_xml(part).map_err(PropertiesError::Part)?;
    let mut reader = xml.reader();
    let mut children: Vec<Child> = Vec::new();
    let mut depth = 0;
    while let Some(event) = reader.next_event().map_err(PropertiesError::Xml)? {
        match event {
            XmlEvent::Start(element) => {
                depth += 1;
                match (depth, children.last_mut()) {
                    (2, _) => children.push(Child { element, within: None, text: String::new(), inner: String::new() }),
                    (3, Some(child)) if child.within.is_none() => {
                        child.within = Some(element.name.local.as_str().to_owned());
                    }
                    _ => {}
                }
            }
            XmlEvent::End(_) => depth -= 1,
            XmlEvent::Text(text) => {
                if depth >= 2 && let Some(child) = children.last_mut() {
                    child.text.push_str(&text);
                    if depth >= 3 {
                        child.inner.push_str(&text);
                    }
                }
            }
        }
    }
    for child in &mut children {
        for text in [&mut child.text, &mut child.inner] {
            *text = String::from_utf16_lossy(&decode(text)).replace("\r\n", "\n");
        }
    }
    Ok(children)
}

impl DocumentProperties {
    fn state(&mut self, child: Child) {
        let place = match child.element.name.local.as_str() {
            "title" => &mut self.title,
            "subject" => &mut self.subject,
            "creator" => &mut self.author,
            "Manager" => &mut self.manager,
            "Company" => &mut self.company,
            "category" => &mut self.category,
            "keywords" => &mut self.keywords,
            "description" => &mut self.description,
            "contentStatus" => &mut self.status,
            "lastModifiedBy" => &mut self.last_modified_by,
            "created" => &mut self.created,
            "modified" => &mut self.modified,
            "lastPrinted" => &mut self.last_printed,
            "revision" => &mut self.revision,
            "contentType" => &mut self.content_type,
            "language" => &mut self.language,
            "version" => &mut self.version,
            "Application" => &mut self.application,
            "Template" => &mut self.template,
            "PresentationFormat" => &mut self.presentation_format,
            "HyperlinkBase" => &mut self.hyperlink_base,
            _ => return,
        };
        let text = child.text.trim();
        if !text.is_empty() {
            *place = Some(text.to_owned());
        }
    }

    fn add(&mut self, child: Child) {
        self.custom.extend(custom(child));
    }
}

/// The custom properties of a part in their order, `None` for an element that is not a named property.
pub(crate) fn custom_properties(package: &Package, part: &str) -> Result<Vec<Option<CustomProperty>>, PropertiesError> {
    Ok(children(package, part)?.into_iter().map(custom).collect())
}

fn custom(child: Child) -> Option<CustomProperty> {
    let name = child.element.attribute("name")?.to_owned();
    let kind = match child.within.as_deref() {
        Some("i1" | "i2" | "i4" | "i8" | "int" | "ui1" | "ui2" | "ui4" | "ui8" | "uint" | "r4" | "r8" | "decimal") => {
            PropertyKind::Number
        }
        Some("filetime" | "date") => PropertyKind::Date,
        Some("bool") => PropertyKind::YesNo,
        _ => PropertyKind::Text,
    };
    // The spaces around a text are part of it.
    let value = if kind == PropertyKind::Text { child.inner } else { child.inner.trim().to_owned() };
    Some(CustomProperty { name, kind, value })
}
