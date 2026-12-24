//! A styles part that offers its fonts, fills and formats as alternatives (`mc:AlternateContent`,
//! ISO/IEC 29500-3, 10), as Hancom Office writes one: a `Choice` with its own extension of a format
//! and a `Fallback` with the plain one. A cell names its format by its position in the list, so
//! each alternative must become the one element it stands for before the list is counted.

use crate::OpenError;
use crate::load::MAIN_NAMESPACE;
use crate::opc::{Package, TargetMode};
use crate::save::text::RawTag;
use crate::xml::{XmlElement, XmlError, XmlEvent, XmlPart};

const COMPATIBILITY: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const STYLES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const LISTS: [&str; 8] = [
    "numFmts", "fonts", "fills", "borders", "cellStyleXfs", "cellXfs", "cellStyles", "dxfs",
];

/// The bytes of `package` with every alternative in its style lists replaced by its fallback; `None`
/// when it has none.
pub(crate) fn resolve(package: &Package) -> Result<Option<Vec<u8>>, OpenError> {
    let styles = package
        .relationships()
        .iter()
        .flat_map(|relationships| relationships.items())
        .filter(|item| item.kind == STYLES && item.mode == TargetMode::Internal)
        .find_map(|item| package.part(item.resolved.as_deref()?));
    let Some(styles) = styles.map(crate::Part::name) else {
        return Ok(None);
    };
    // A part that can't be read is the loader's to refuse.
    let Ok(xml) = package.read_xml(styles) else {
        return Ok(None);
    };
    let Ok(Some(content)) = with_fallbacks(&xml) else {
        return Ok(None);
    };
    package.with_part(styles, content)
}

/// `xml` with its alternatives resolved. `None` when it has none in a style list, or when one offers
/// a choice this reader can't judge: a Microsoft extension, or no fallback.
fn with_fallbacks(xml: &XmlPart) -> Result<Option<Vec<u8>>, XmlError> {
    let bytes = xml.bytes();
    let marker = b"AlternateContent";
    if !bytes.windows(marker.len()).any(|window| window == marker) {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    let mut reader = xml.reader();
    let mut in_list = false;
    let mut depth = 0u32;
    while let Some(event) = reader.next_event()? {
        let span = reader.span();
        match event {
            XmlEvent::Start(element) => {
                depth += 1;
                if depth == 2 {
                    in_list = LISTS.iter().any(|list| element.name.is(MAIN_NAMESPACE, list));
                }
                if depth != 3 || !in_list || !element.name.is(COMPATIBILITY, "AlternateContent") {
                    continue;
                }
                let mut declared = vec![span];
                let mut content = None;
                let end = loop {
                    let Some(event) = reader.next_event()? else {
                        return Ok(None);
                    };
                    let child_span = reader.span();
                    match event {
                        XmlEvent::Start(child) if child.name.is(COMPATIBILITY, "Choice") => {
                            if understood(&child, &[&bytes[span.0..span.1], &bytes[child_span.0..child_span.1]]) {
                                return Ok(None);
                            }
                            reader.skip_element()?;
                        }
                        XmlEvent::Start(child) if child.name.is(COMPATIBILITY, "Fallback") => {
                            declared.push(child_span);
                            let end = reader.skip_element()?;
                            let inner = &bytes[child_span.1..end];
                            // Without its end tag; an empty Fallback has none.
                            let inner = inner.iter().rposition(|byte| *byte == b'<').map_or(&[][..], |tag| &inner[..tag]);
                            content = Some(inner);
                        }
                        XmlEvent::Start(_) => return Ok(None),
                        XmlEvent::Text(_) => {}
                        XmlEvent::End(_) => break reader.span().1.max(span.1),
                    }
                };
                depth -= 1;
                let Some(content) = content else {
                    return Ok(None);
                };
                // The element must not lose a namespace that only the removed tags declare.
                let lost = declared.iter().any(|span| {
                    RawTag::parse(&bytes[span.0..span.1]).attributes().any(|(name, _)| {
                        name.strip_prefix(b"xmlns:").is_some_and(|prefix| {
                            let used = [prefix, b":"].concat();
                            content.windows(used.len()).any(|window| window == used)
                        })
                    })
                });
                if lost {
                    return Ok(None);
                }
                out.extend_from_slice(&bytes[at..span.0]);
                out.extend_from_slice(content);
                at = end;
            }
            XmlEvent::End(_) => depth -= 1,
            XmlEvent::Text(_) => {}
        }
    }
    if at == 0 {
        return Ok(None);
    }
    out.extend_from_slice(&bytes[at..]);
    Ok(Some(out))
}

/// Whether a reader of Excel's own extensions could take `choice`: a namespace it requires is one
/// of Microsoft's, or is not declared in `tags`, its own tag and its parent's.
fn understood(choice: &XmlElement, tags: &[&[u8]]) -> bool {
    choice.attribute("Requires").unwrap_or_default().split_whitespace().any(|prefix| {
        let name = format!("xmlns:{prefix}");
        !tags.iter().any(|tag| {
            RawTag::parse(tag)
                .attributes()
                .any(|(attribute, value)| attribute == name.as_bytes() && !value.starts_with(b"http://schemas.microsoft.com/"))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(list: &str) -> Option<String> {
        let part = format!(r#"<s:styleSheet xmlns:s="{MAIN_NAMESPACE}"><s:cellXfs count="3">{list}</s:cellXfs></s:styleSheet>"#);
        let xml = XmlPart::from_bytes("styles.xml", part.into_bytes());
        with_fallbacks(&xml).unwrap().map(|bytes| {
            let text = String::from_utf8(bytes).unwrap();
            let start = text.find("count=\"3\">").unwrap() + 10;
            text[start..text.find("</s:cellXfs>").unwrap()].to_owned()
        })
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_alternative_format_becomes_its_fallback() {
        let alternative = |requires: &str, fallback: &str| {
            format!(
                r#"<mc:AlternateContent xmlns:mc="{COMPATIBILITY}"><mc:Choice xmlns:own="{requires}" Requires="own"><s:xf own:a="1"><own:b/></s:xf></mc:Choice>{fallback}</mc:AlternateContent>"#
            )
        };
        let own = "http://example.com/own";
        let list = format!(
            r#"<s:xf fontId="0"/>{}{}"#,
            alternative(own, r#"<mc:Fallback><s:xf fontId="1"><s:alignment/></s:xf></mc:Fallback>"#),
            alternative(own, r#"<mc:Fallback><s:xf fontId="2"/></mc:Fallback>"#),
        );
        assert_eq!(
            resolved(&list).as_deref(),
            Some(r#"<s:xf fontId="0"/><s:xf fontId="1"><s:alignment/></s:xf><s:xf fontId="2"/>"#)
        );
        assert_eq!(resolved(r#"<s:xf fontId="0"/>"#), None);
        assert_eq!(resolved(&alternative(own, "")), None, "nothing to fall back to");
        let microsoft = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
        assert_eq!(resolved(&alternative(microsoft, "<mc:Fallback><s:xf/></mc:Fallback>")), None);
    }
}
