//! Rewrite the x14 function-argument help records in a retained workbook part.
use super::{
    SaveRefusal,
    reader::Reader,
    text::{RawTag, Splice, xstring, xstring_attribute},
};
use crate::{
    load::{
        MAIN_NAMESPACE as MAIN,
        manifest::{Node, tree},
        strings::decode,
    },
    xml::XmlPart,
};
use calc_doc_model::value::ExcelText;
use std::collections::BTreeMap;

const X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const URI: &str = "{8193D73E-4604-4355-AFF4-8A2333D13BE4}";

type Edits = BTreeMap<String, Vec<ExcelText>>;

fn only_child<'a>(
    parent: &'a Node,
    select: impl Fn(&Node) -> bool,
    xml: &XmlPart,
) -> Result<Option<&'a Node>, SaveRefusal> {
    let mut children = parent.children.iter().filter(|child| select(child));
    let first = children.next();
    if children.next().is_some() {
        return Err(Reader::new(xml).invalid("Duplicate workbook argument metadata (dc-oxh8w.41)"));
    }
    Ok(first)
}

fn named(node: &Node, namespace: &str, local: &str) -> bool {
    node.element.name.is(namespace, local)
}

fn ext_list<'a>(xml: &XmlPart, workbook: &'a Node) -> Result<Option<&'a Node>, SaveRefusal> {
    only_child(workbook, |node| named(node, MAIN, "extLst"), xml)
}

fn extension<'a>(xml: &XmlPart, list: &'a Node) -> Result<Option<&'a Node>, SaveRefusal> {
    only_child(
        list,
        |node| {
            named(node, MAIN, "ext")
                && node
                    .element
                    .attribute("uri")
                    .is_some_and(|uri| uri.eq_ignore_ascii_case(URI))
        },
        xml,
    )
}

fn has_other_child(parent: &Node) -> bool {
    parent.text || parent.children.len() > 1
}

fn append(xml: &[u8], parent: &Node, body: &[u8]) -> ((usize, usize), Vec<u8>) {
    if parent.end_tag.0 != parent.end_tag.1 {
        return ((parent.end_tag.0, parent.end_tag.0), body.to_vec());
    }
    let tag = RawTag::parse(&xml[parent.start_tag.0..parent.start_tag.1]);
    let mut bytes = tag.rebuilt(&[], false);
    bytes.extend_from_slice(body);
    bytes.extend_from_slice(b"</");
    bytes.extend_from_slice(tag.qualified_name());
    bytes.push(b'>');
    (parent.whole(), bytes)
}

fn insert(splice: &mut Splice<'_>, parent: &Node, body: &[u8]) {
    let (range, body) = append(splice.source(), parent, body);
    splice.replace(range, &body);
}

fn descriptions(values: &[ExcelText], out: &mut Vec<u8>) {
    out.extend_from_slice(
        format!(
            "<x14:argumentDescriptions xmlns:x14=\"{X14}\" count=\"{}\">",
            values.len()
        )
        .as_bytes(),
    );
    for (index, value) in values.iter().enumerate() {
        out.extend_from_slice(format!("<x14:argumentDescription index=\"{index}\">").as_bytes());
        xstring(value.utf16_code_units(), out);
        out.extend_from_slice(b"</x14:argumentDescription>");
    }
    out.extend_from_slice(b"</x14:argumentDescriptions>");
}

fn record(name: &str, values: &[ExcelText], out: &mut Vec<u8>) {
    if values.is_empty() {
        return;
    }
    out.extend_from_slice(format!("<x14:definedName xmlns:x14=\"{X14}\" name=").as_bytes());
    xstring_attribute(&name.encode_utf16().collect::<Vec<_>>(), out);
    out.push(b'>');
    descriptions(values, out);
    out.extend_from_slice(b"</x14:definedName>");
}

fn wrap_open_close(namespace: &str, tag: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("<{tag} xmlns=\"{namespace}\">").into_bytes();
    out.extend_from_slice(body);
    out.extend_from_slice(format!("</{tag}>").as_bytes());
    out
}

fn contents(edits: &Edits) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, values) in edits {
        record(name, values, &mut out);
    }
    out
}

/// An empty array removes the argument help. Other x14 name metadata and unrelated
/// workbook extensions keep their original XML.
pub(super) fn rewrite(xml: &XmlPart, edits: &Edits) -> Result<Vec<u8>, SaveRefusal> {
    if edits.values().any(|args| {
        args.len() > 60
            || args
                .iter()
                .any(|value| value.utf16_code_units().len() > 255)
    }) {
        return Err(Reader::new(xml)
            .invalid("Workbook argument help exceeds the Excel file format bounds (dc-oxh8w.41)"));
    }
    let workbook = tree(xml).map_err(|error| Reader::new(xml).invalid(error.to_string()))?;
    if !named(&workbook, MAIN, "workbook") {
        return Err(Reader::new(xml).invalid("Missing workbook element"));
    }
    let list = ext_list(xml, &workbook)?;
    let ext = list.map(|list| extension(xml, list)).transpose()?.flatten();
    let names = ext
        .map(|ext| only_child(ext, |node| named(node, X14, "definedNames"), xml))
        .transpose()?
        .flatten();
    let mut splice = Splice::new(xml.bytes());
    let Some(names) = names else {
        let body = contents(edits);
        if body.is_empty() {
            return Ok(splice.finish());
        }
        let names = wrap_open_close(X14, "definedNames", &body);
        if let Some(ext) = ext {
            insert(&mut splice, ext, &names);
        } else {
            let mut extension = format!("<ext xmlns=\"{MAIN}\" uri=\"{URI}\">").into_bytes();
            extension.extend(names);
            extension.extend_from_slice(b"</ext>");
            if let Some(list) = list {
                insert(&mut splice, list, &extension);
            } else {
                insert(
                    &mut splice,
                    &workbook,
                    &wrap_open_close(MAIN, "extLst", &extension),
                );
            }
        }
        return Ok(splice.finish());
    };

    let mut remaining = edits.clone();
    let mut patches = Vec::new();
    let mut deletion_count = 0;
    for node in &names.children {
        if !named(node, X14, "definedName") || node.element.attribute("localSheetId").is_some() {
            continue;
        }
        let Some(current) = node.element.attribute("name") else {
            continue;
        };
        let current = String::from_utf16_lossy(&decode(current));
        let Some((name, _)) = edits
            .iter()
            .find(|(name, _)| calc_doc_model::value::workbook_names_equal(name, &current))
        else {
            continue;
        };
        let Some(values) = remaining.remove(name) else {
            return Err(Reader::new(xml).invalid("Duplicate x14 defined name (dc-oxh8w.41)"));
        };
        let help = only_child(node, |node| named(node, X14, "argumentDescriptions"), xml)?;
        if values.is_empty() {
            if let Some(help) = help {
                let name_only = node
                    .element
                    .attributes
                    .iter()
                    .all(|attr| attr.name.namespace.is_none() && attr.name.local == "name");
                if name_only && !has_other_child(node) {
                    patches.push((node.whole(), Vec::new()));
                    deletion_count += 1;
                } else {
                    patches.push((help.whole(), Vec::new()));
                }
            }
        } else {
            let mut body = Vec::new();
            descriptions(&values, &mut body);
            if let Some(help) = help {
                patches.push((help.whole(), body));
            } else {
                patches.push(append(xml.bytes(), node, &body));
            }
        }
    }
    let added = contents(&remaining);
    if !names.text && deletion_count == names.children.len() && added.is_empty() {
        let ext = ext.expect("names came from an ext");
        let list = list.expect("ext came from a list");
        let empty = if has_other_child(ext) {
            names
        } else if has_other_child(list) {
            ext
        } else {
            list
        };
        splice.replace(empty.whole(), b"");
    } else {
        for (range, replacement) in patches {
            splice.replace(range, &replacement);
        }
        if !added.is_empty() {
            insert(&mut splice, names, &added);
        }
    }
    Ok(splice.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn replaces_and_clears_only_the_target_argument_help() {
        let unrelated = r#"<ext uri="other"><q:keep xmlns:q="urn:other"/></ext>"#;
        let text = format!(
            r#"<workbook xmlns="{MAIN}"><sheets/><extLst>
              <ext uri="{URI}"><p:definedNames xmlns:p="{X14}">
                <p:definedName name="SampleFn">
                  <p:argumentDescriptions count="1"><p:argumentDescription index="0">old</p:argumentDescription></p:argumentDescriptions>
                </p:definedName>
                <p:definedName name="OtherFn">
                  <p:argumentDescriptions count="1"><p:argumentDescription index="0">keep</p:argumentDescription></p:argumentDescriptions>
                </p:definedName>
              </p:definedNames></ext>{unrelated}
            </extLst></workbook>"#
        );
        let xml = XmlPart::new(
            "xl/workbook.xml".into(),
            text.into_bytes(),
            Default::default(),
        );
        let replacements = BTreeMap::from([(
            "samplefn".into(),
            vec![ExcelText::from_interop_assignment("input & units")],
        )]);
        let updated = rewrite(&xml, &replacements).unwrap();
        let text = String::from_utf8(updated.clone()).unwrap();
        assert!(text.contains("input &amp; units"));
        assert!(text.contains("index=\"0\">keep"));
        assert!(text.contains(unrelated));
        assert!(!text.contains(">old<"));
        let cleared = rewrite(
            &xml.with_bytes(updated),
            &BTreeMap::from([("SampleFn".into(), vec![])]),
        )
        .unwrap();
        let text = String::from_utf8(cleared).unwrap();
        assert!(!text.contains("SampleFn"));
        assert!(text.contains("OtherFn"));
        assert!(text.contains(unrelated));
    }
}
