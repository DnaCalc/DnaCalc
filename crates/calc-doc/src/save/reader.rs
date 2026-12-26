//! A pull over one part's XML events with the bytes each was read from, turning a failure into a
//! [`SaveRefusal`] that names the part.

use super::SaveRefusal;
use crate::load::MAIN_NAMESPACE;
use crate::xml::{XmlElement, XmlEvent, XmlPart, XmlReader};

pub(super) struct Reader<'a> {
    reader: XmlReader<'a>,
    part: &'a str,
}

/// One event and the byte range of the part it was read from.
pub(super) type Spanned = (XmlEvent, (usize, usize));

impl<'a> Reader<'a> {
    pub(super) fn new(xml: &'a XmlPart) -> Self {
        Reader {
            reader: xml.reader(),
            part: xml.name(),
        }
    }

    /// A refusal of the part: it is not shaped as this writer rewrites it.
    pub(super) fn invalid(&self, detail: impl Into<String>) -> SaveRefusal {
        SaveRefusal::InvalidPart {
            part: self.part.to_owned(),
            detail: detail.into(),
        }
    }

    pub(super) fn next(&mut self) -> Result<Option<Spanned>, SaveRefusal> {
        match self.reader.next_event() {
            Ok(Some(event)) => Ok(Some((event, self.reader.span()))),
            Ok(None) => Ok(None),
            Err(error) => Err(self.invalid(error.to_string())),
        }
    }

    /// The next event, refused when the part ends first.
    pub(super) fn expect(&mut self) -> Result<Spanned, SaveRefusal> {
        self.next()?
            .ok_or_else(|| self.invalid("the part ends inside an element"))
    }

    /// Reads the document element, which must be `local` in the SpreadsheetML namespace.
    pub(super) fn root(
        &mut self,
        local: &str,
    ) -> Result<(XmlElement, (usize, usize)), SaveRefusal> {
        match self.next()? {
            Some((XmlEvent::Start(root), span)) if root.name.is(MAIN_NAMESPACE, local) => {
                Ok((root, span))
            }
            _ => Err(self.invalid(format!(
                "the document element is not a SpreadsheetML {local}"
            ))),
        }
    }

    /// [`Self::root`] of a part whose document element is one of `locals`.
    pub(super) fn root_of(&mut self, locals: &[&str]) -> Result<(XmlElement, (usize, usize)), SaveRefusal> {
        match self.next()? {
            Some((XmlEvent::Start(root), span)) if locals.iter().any(|local| root.name.is(MAIN_NAMESPACE, local)) => Ok((root, span)),
            _ => Err(self.invalid(format!("the document element is not a SpreadsheetML {}", locals.join(" or ")))),
        }
    }

    /// Reads to the end of the element whose start tag was just read; returns the offset just
    /// past it.
    pub(super) fn element_end(&mut self) -> Result<usize, SaveRefusal> {
        self.reader
            .skip_element()
            .map_err(|error| self.invalid(error.to_string()))
    }

    /// Checks that nothing follows the document element.
    pub(super) fn end(&mut self) -> Result<(), SaveRefusal> {
        match self.next()? {
            None => Ok(()),
            Some(_) => Err(self.invalid("content after the document element")),
        }
    }
}

/// Standalone source fragments retain the namespace declarations inherited from ancestors.
pub(crate) fn element_sources(
    xml: &XmlPart,
    mut matches: impl FnMut(&XmlElement) -> bool,
) -> Result<Vec<Vec<u8>>, SaveRefusal> {
    scoped_sources(xml, |element, _| matches(element), false)
}

pub(super) fn element_source_at(xml: &XmlPart, offset: usize) -> Result<Vec<u8>, SaveRefusal> {
    scoped_sources(xml, |_, span| span.0 == offset, true)?
        .pop()
        .ok_or_else(|| Reader::new(xml).invalid("Missing chart plot while retaining namespace declarations"))
}

#[cfg(test)]
thread_local! {
    static SOURCE_OPENINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn source_opening(bytes: &[u8], parent: Option<&[u8]>) -> Vec<u8> {
    use super::text::RawTag;

    #[cfg(test)]
    SOURCE_OPENINGS.with(|count| count.set(count.get() + 1));
    let tag = RawTag::parse(bytes);
    parent.map_or_else(
        || tag.rebuilt(&[], tag.is_empty()),
        |parent| tag.with_inherited_namespaces(&RawTag::parse(parent)),
    )
}

fn scoped_sources(
    xml: &XmlPart,
    mut matches: impl FnMut(&XmlElement, (usize, usize)) -> bool,
    first: bool,
) -> Result<Vec<Vec<u8>>, SaveRefusal> {
    struct Ancestor {
        span: (usize, usize),
        opening: Option<Vec<u8>>,
    }

    let mut reader = Reader::new(xml);
    let mut parents: Vec<Ancestor> = Vec::new();
    let mut out = Vec::new();
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) => {
                if matches(&e, span) {
                    // Retain namespace context only for ancestors of a fragment we save.
                    let mut inherited = None;
                    for parent in &mut parents {
                        let raw = &xml.bytes()[parent.span.0..parent.span.1];
                        let opening = parent
                            .opening
                            .get_or_insert_with(|| source_opening(raw, inherited));
                        inherited = Some(opening.as_slice());
                    }
                    let end = reader.element_end()?;
                    let mut bytes = source_opening(&xml.bytes()[span.0..span.1], inherited);
                    bytes.extend_from_slice(&xml.bytes()[span.1..end]);
                    out.push(bytes);
                    if first {
                        break;
                    }
                } else {
                    parents.push(Ancestor {
                        span,
                        opening: None,
                    });
                }
            }
            XmlEvent::End(_) => {
                parents.pop();
            }
            _ => {}
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::XmlLimits;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn retaining_validation_sources_only_rebuilds_matching_tags_and_their_ancestors() {
        let rows = "<row><c><v>1</v></c></row>".repeat(512);
        let xml = format!(
            r#"<worksheet xmlns="{MAIN_NAMESPACE}" xmlns:meta="urn:original"><sheetData>{rows}</sheetData><dataValidations xmlns:meta="urn:local"><dataValidation sqref="A1" meta:keep="yes"/><dataValidation sqref="B1"/></dataValidations></worksheet>"#
        );
        let xml = XmlPart::new("sheet.xml".into(), xml.into_bytes(), XmlLimits::default());
        SOURCE_OPENINGS.with(|count| count.set(0));
        let sources = element_sources(&xml, |element| {
            element.name.is(MAIN_NAMESPACE, "dataValidation")
        })
        .unwrap();
        assert_eq!(sources.len(), 2);
        let first = XmlPart::new(
            "first.xml".into(),
            sources[0].clone(),
            XmlLimits::default(),
        );
        let XmlEvent::Start(element) = first.reader().next_event().unwrap().unwrap() else {
            panic!("expected a retained validation");
        };
        assert!(element.name.is(MAIN_NAMESPACE, "dataValidation"));
        assert!(
            element
                .attributes
                .iter()
                .any(|a| a.name.is("urn:local", "keep"))
        );
        assert_eq!(SOURCE_OPENINGS.with(std::cell::Cell::get), 4);
    }
}

pub(crate) fn without_revision_ids(xml: &XmlPart) -> Result<Vec<u8>, SaveRefusal> {
    use super::text::{RawTag, Splice};
    let mut reader = Reader::new(xml);
    let mut splice = Splice::new(xml.bytes());
    while let Some((event, span)) = reader.next()? {
        if let XmlEvent::Start(e) = event {
            let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
            let raw = tag
                .attribute_names()
                .filter(|n| *n != b"xmlns" && !n.starts_with(b"xmlns:"))
                .collect::<Vec<_>>();
            let changes = e
                .attributes
                .iter()
                .zip(raw)
                .filter(|(a, _)| {
                    a.name.is(
                        "http://schemas.microsoft.com/office/spreadsheetml/2014/revision",
                        "uid",
                    )
                })
                .map(|(_, n)| (String::from_utf8_lossy(n).into_owned(), None))
                .collect::<Vec<(String, Option<String>)>>();
            if !changes.is_empty() {
                let changes = changes
                    .iter()
                    .map(|(n, v)| (n.as_str(), v.as_deref()))
                    .collect::<Vec<_>>();
                splice.replace(span, &tag.rebuilt(&changes, tag.is_empty()));
            }
        }
    }
    Ok(splice.finish())
}
