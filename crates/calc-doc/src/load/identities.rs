//! Identities of drawing objects. Google Sheets and other writers give several objects of a drawing one `cNvPr id`, or
//! all of them 0; Excel numbers them anew. The load and the save read a drawing with the same new numbers, so that each
//! object is found again.
use crate::xml::{XmlEvent, XmlLimits, XmlPart};
use std::collections::BTreeSet;

/// An element that carries or names an identity.
struct Mark {
    /// The top-level object it belongs to, by number.
    unit: usize,
    /// Whether it is the identity of an object (`cNvPr`), not the end of a connector (`stCxn`, `endCxn`).
    own: bool,
    id: u32,
    span: (usize, usize),
}

/// `xml` with an identity of its own for each object. The first object that has one keeps it. Parts whose identities are
/// all different come back as they are, and so do parts that can't be read, which the reader reports.
pub(crate) fn distinct(xml: XmlPart) -> XmlPart {
    match numbered(&xml) {
        Some(bytes) => XmlPart::new(xml.name().to_owned(), bytes, XmlLimits::default()),
        None => xml,
    }
}

fn numbered(xml: &XmlPart) -> Option<Vec<u8>> {
    let mut reader = xml.reader();
    let (mut depth, mut unit) = (0usize, 0usize);
    let mut marks: Vec<Mark> = Vec::new();
    // The objects in a block with a fallback have one identity in both branches.
    let mut blocks = BTreeSet::new();
    while let Some(event) = reader.next_event().ok()? {
        match event {
            XmlEvent::Start(e) => {
                depth += 1;
                if depth == 2 {
                    unit += 1;
                }
                let local = e.name.local.as_str();
                if local == "AlternateContent" {
                    blocks.insert(unit);
                }
                let own = local == "cNvPr";
                if (own || matches!(local, "stCxn" | "endCxn")) && let Some(id) = e.attribute("id").and_then(|id| id.parse().ok()) {
                    marks.push(Mark { unit, own, id, span: reader.span() });
                }
            }
            XmlEvent::End(_) => depth -= 1,
            XmlEvent::Text(_) => {}
        }
    }
    let mut used: BTreeSet<u32> = marks.iter().filter(|mark| mark.own).map(|mark| mark.id).collect();
    let mut taken: BTreeSet<u32> = BTreeSet::new();
    let mut patches: Vec<((usize, usize), u32)> = Vec::new();
    let mut free = 2;
    let mut next = || {
        while !used.insert(free) {
            free += 1;
        }
        free
    };
    for marks in marks.chunk_by(|a, b| a.unit == b.unit) {
        let block = blocks.contains(&marks[0].unit);
        let mut here = BTreeSet::new();
        let mut renamed = std::collections::BTreeMap::new();
        for (n, mark) in marks.iter().enumerate().filter(|(_, mark)| mark.own) {
            // The fallback's identity is often 0 beside a good one.
            let zero = mark.id == 0 && (!block || n == 0);
            if block && let Some(&id) = renamed.get(&mark.id) {
                patches.push((mark.span, id));
            } else if zero || taken.contains(&mark.id) || (!block && here.contains(&mark.id)) {
                let id = next();
                renamed.entry(mark.id).or_insert(id);
                patches.push((mark.span, id));
            } else {
                here.insert(mark.id);
            }
        }
        for mark in marks.iter().filter(|mark| !mark.own && !here.contains(&mark.id)) {
            if let Some(&id) = renamed.get(&mark.id) {
                patches.push((mark.span, id));
            }
        }
        here.remove(&0);
        taken.extend(here);
    }
    if patches.is_empty() {
        return None;
    }
    patches.sort_unstable();
    let source = xml.bytes();
    let mut out = Vec::with_capacity(source.len() + patches.len() * 4);
    let mut at = 0;
    for ((start, end), id) in patches {
        let (from, to) = id_value(&source[start..end])?;
        out.extend_from_slice(&source[at..start + from]);
        out.extend_from_slice(id.to_string().as_bytes());
        at = start + to;
    }
    out.extend_from_slice(&source[at..]);
    Some(out)
}

/// Where the value of the attribute `id` stands in a start tag.
fn id_value(tag: &[u8]) -> Option<(usize, usize)> {
    let mut at = tag.iter().position(u8::is_ascii_whitespace)?;
    loop {
        at += tag[at..].iter().position(|b| !b.is_ascii_whitespace())?;
        let name = at..at + tag[at..].iter().position(|b| *b == b'=' || b.is_ascii_whitespace())?;
        let open = name.end + tag[name.end..].iter().position(|b| matches!(b, b'"' | b'\''))?;
        let close = open + 1 + tag[open + 1..].iter().position(|b| *b == tag[open])?;
        if &tag[name] == b"id" {
            return Some((open + 1, close));
        }
        at = close + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(body: &str) -> String {
        let text = format!("<r>{body}</r>");
        let xml = distinct(XmlPart::new("d.xml".into(), text.into_bytes(), XmlLimits::default()));
        let text = String::from_utf8(xml.bytes().to_vec()).unwrap();
        text[3..text.len() - 4].to_owned()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_p1ef1_16__objects_of_one_identity_get_their_own() {
        // As Google Sheets writes pictures; a name that holds the word id is no identity.
        assert_eq!(
            read(r#"<a><cNvPr id="0" name="x"/></a><a><cNvPr name=" id='0' " id='0'/></a><a><cNvPr id="2"/></a>"#),
            r#"<a><cNvPr id="3" name="x"/></a><a><cNvPr name=" id='0' " id='4'/></a><a><cNvPr id="2"/></a>"#
        );
        // The first of two keeps its own, and a connector goes with the object of its own group.
        assert_eq!(
            read(r#"<a><cNvPr id="5"/></a><a><cNvPr id="7"/><cNvPr id="5"/><stCxn id="5" idx="1"/></a><a><stCxn id="5"/></a>"#),
            r#"<a><cNvPr id="5"/></a><a><cNvPr id="7"/><cNvPr id="2"/><stCxn id="2" idx="1"/></a><a><stCxn id="5"/></a>"#
        );
        // Both branches of a block hold one object.
        for fine in [
            r#"<a><AlternateContent><cNvPr id="5"/><cNvPr id="0"/></AlternateContent></a><a><cNvPr id="6"/></a>"#,
            r#"<a><AlternateContent><cNvPr id="5"/><cNvPr id="5"/></AlternateContent></a>"#,
        ] {
            assert_eq!(read(fine), fine);
        }
        assert_eq!(
            read(r#"<a><cNvPr id="5"/></a><a><AlternateContent><cNvPr id="5"/><cNvPr id="5"/></AlternateContent></a>"#),
            r#"<a><cNvPr id="5"/></a><a><AlternateContent><cNvPr id="2"/><cNvPr id="2"/></AlternateContent></a>"#
        );
    }
}
