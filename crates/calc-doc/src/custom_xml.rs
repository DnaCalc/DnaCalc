//! Custom XML items: reading the item parts of a package whose document element is in a given
//! namespace, and the identity a save gives an item it adds.
//!
//! A custom XML item is a part reached by a relationship of type `customXml` (the DNA view
//! manifest is one, `load::manifest`). An application keeps a few settings Excel's format has no
//! place for in one item of its own namespace: Excel keeps such an item and its item properties
//! when it saves the workbook. The codec treats the item as opaque bytes: it finds an item by
//! the namespace of its document element, and a save writes one the same way (a new item with
//! its item properties, its relationship from the workbook part and its content types, or the
//! content of the item the package already holds for that namespace).
//! [`crate::DocumentSnapshot::with_custom_xml`] is the write side, and
//! [`crate::LoadedWorkbook::custom_xml`] the read side.

use crate::opc::{Package, TargetMode};
use crate::xml::XmlEvent;
use crate::zip::crc32::Crc32;

/// A custom XML item an application keeps: the namespace of its document element and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomXmlItem {
    /// Namespace URI of the custom XML document.
    pub namespace: String,
    /// The part's content: a complete XML document whose document element is in `namespace`.
    pub content: Vec<u8>,
}

/// A custom XML item of the workbook as `Workbook.CustomXMLParts` lists it (dc-3zb90).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomXmlPart {
    /// The datastore item ID, a GUID in braces.
    pub id: String,
    /// The part's content: a complete XML document.
    pub content: Vec<u8>,
    /// The namespace URIs of the schemas the item names.
    pub schemas: Vec<String>,
}

/// An item of the package with the names of its parts.
pub(crate) struct HeldPart {
    pub(crate) item: String,
    pub(crate) props: Option<String>,
    pub(crate) part: CustomXmlPart,
}

/// The items of every namespace but our own, in the order the relationships list them. Our own hold views and
/// settings, which their owners read and write.
pub(crate) fn held_parts(package: &Package) -> Result<Vec<HeldPart>, crate::PartReadError> {
    let mut found = Vec::new();
    for item in parts_matching_any(package, |namespace| !namespace.is_some_and(|uri| uri.starts_with("urn:dnacalc:"))) {
        let props = package.relationships_of(Some(&item)).into_iter().flat_map(|links| links.items())
            .filter(|link| link.kind.ends_with("/customXmlProps") && link.mode == TargetMode::Internal)
            .find_map(|link| link.resolved.clone().filter(|name| package.part(name).is_some()));
        let (mut id, mut schemas) = (None, Vec::new());
        if let Some(xml) = props.as_deref().and_then(|name| package.read_xml(name).ok()) {
            let mut reader = xml.reader();
            while let Ok(Some(event)) = reader.next_event() {
                let XmlEvent::Start(element) = event else { continue };
                // The attributes are written with the prefix of the element.
                let attribute = |local: &str| element.attributes.iter().find(|held| held.name.local == local).map(|held| held.value.clone());
                match element.name.local.as_str() {
                    "datastoreItem" => id = attribute("itemID"),
                    "schemaRef" => schemas.extend(attribute("uri")),
                    _ => {}
                }
            }
        }
        let content = package.read_part(&item)?;
        // An item without properties has no ID in the file; it gets the same one each time the file is opened.
        let id = id.unwrap_or_else(|| item_id(&item));
        found.push(HeldPart { item, props, part: CustomXmlPart { id, content, schemas } });
    }
    Ok(found)
}

/// The document of an item in UTF-8, which our reader takes. Excel writes some in UTF-16, the queries among them.
pub fn as_utf8(content: &[u8]) -> Vec<u8> {
    let unit: fn([u8; 2]) -> u16 = match content {
        [0xff, 0xfe, ..] => u16::from_le_bytes,
        [0xfe, 0xff, ..] => u16::from_be_bytes,
        _ => return content.to_vec(),
    };
    let units: Vec<u16> = content[2..].chunks_exact(2).map(|pair| unit([pair[0], pair[1]])).collect();
    let text = String::from_utf16_lossy(&units);
    // Without its declaration, which names the other encoding.
    text.split_once("?>").filter(|_| text.starts_with("<?xml")).map_or(text.as_str(), |(_, rest)| rest).as_bytes().to_vec()
}

/// The names of the custom XML item parts the package's relationships reach whose document
/// element is in `namespace`, each once, in the order the relationships parts list them.
pub(crate) fn parts_in(package: &Package, namespace: &str) -> Vec<String> {
    parts_matching(package, |candidate| candidate == namespace)
}

pub(crate) fn parts_matching(package: &Package, namespace: impl Fn(&str) -> bool) -> Vec<String> {
    parts_matching_any(package, |candidate| candidate.is_some_and(&namespace))
}

/// [`parts_matching`] that also asks about an item whose document element has no namespace.
fn parts_matching_any(package: &Package, namespace: impl Fn(Option<&str>) -> bool) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for relationships in package.relationships() {
        for item in relationships.items() {
            // The strict form of the format has another address with the same end.
            if !item.kind.ends_with("/customXml") || item.mode != TargetMode::Internal {
                continue;
            }
            let Some(part) = item.resolved.as_deref().and_then(|name| package.part(name)) else {
                continue;
            };
            if found
                .iter()
                .any(|name| name.eq_ignore_ascii_case(part.name()))
            {
                continue;
            }
            let Ok(content) = package.read_part(part.name()) else {
                continue;
            };
            let xml = crate::xml::XmlPart::from_bytes(part.name(), as_utf8(&content));
            if let Ok(Some(XmlEvent::Start(element))) = xml.reader().next_event()
                && namespace(element.name.namespace.as_deref())
            {
                found.push(part.name().to_owned());
            }
        }
    }
    found
}

/// The datastore item ID a new item of `namespace` gets: a GUID derived from the namespace, so
/// the same application's items carry the same ID in every package.
pub(crate) fn item_id(namespace: &str) -> String {
    let mut words = [0u32; 3];
    for (index, word) in words.iter_mut().enumerate() {
        let mut crc = Crc32::new();
        crc.update(&[index as u8 + 1]);
        crc.update(namespace.as_bytes());
        *word = crc.finish();
    }
    format!(
        "{{{:08X}-{:04X}-4{:03X}-8{:03X}-{:04X}{:08X}}}",
        words[0],
        words[1] >> 16,
        words[1] & 0xFFF,
        (words[2] >> 20) & 0xFFF,
        words[2] & 0xFFFF,
        words[0] ^ words[2]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_item_id_is_a_guid_of_the_namespace() {
        let id = item_id("urn:example:one");
        assert_eq!(id.len(), 38, "{id}");
        assert!(id.starts_with('{') && id.ends_with('}'));
        assert_eq!(id, item_id("urn:example:one"));
        assert_ne!(id, item_id("urn:example:two"));
    }
}
