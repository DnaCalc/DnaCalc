//! The metadata part: the inverse of [`crate::xlsb::parts::metadata`] for what a save adds, the records of dynamic
//! arrays and of rich values. What the part holds keeps its records.

use super::super::write::spans;
use super::{Body, Node, Written};

const BEGIN_TYPES: u16 = 334;
const TYPE: u16 = 335;
const END_TYPES: u16 = 336;
const BEGIN_CELLS: u16 = 337;
const END_CELLS: u16 = 338;
const BEGIN_FUTURE: u16 = 339;
const END_FUTURE: u16 = 340;
const BLOCK: u16 = 51;
/// What a metadata part begins with and ends with.
const BEGIN: u16 = 332;
const END: u16 = 333;

const ARRAYS: &str = "XLDAPR";
const RICH_VALUES: &str = "XLRICHVALUE";
/// The types of metadata as Excel writes them: what happens to it when its cell changes, and version 120000.
const TYPES: [(&str, [u8; 8]); 2] = [
    (ARRAYS, [0xB0, 0xC0, 0x6A, 0xD8, 0xC0, 0xD4, 0x01, 0x00]),
    (RICH_VALUES, [0xB0, 0xC0, 0x6A, 0x98, 0xC0, 0xD4, 0x01, 0x00]),
];

/// The records of a dynamic array that isn't collapsed, or of a rich value (an error such as #SPILL!), as Excel writes
/// them.
fn stored(name: &str, block: &Node) -> Written<Vec<u8>> {
    let value = block.child("extLst").and_then(|list| list.child("ext")).and_then(|item| item.children.first());
    let index;
    let (extension, begin, end, body): ([u8; 4], u16, u16, &[u8]) = match name {
        ARRAYS => ([2, 0, 2, 0], 4096, 4097, &[1, 0]),
        _ => {
            let number = value.ok_or("a rich value without its number")?.number::<u32>("i")?.unwrap_or(0);
            // The head of a record from after 2007 (FRTBlank), then the number. Excel refuses a file without the head.
            index = (u64::from(number) << 32).to_le_bytes();
            ([1, 0, 2, 0], 5002, 5003, &index)
        }
    };
    let records: [(u16, &[u8]); 6] = [(52, &[]), (35, &extension), (begin, &[]), (end, body), (36, &[]), (53, &[])];
    Ok(records.iter().flat_map(|(kind, body)| super::super::protection::record(*kind, body)).collect())
}

pub(super) fn empty() -> (Vec<u8>, Vec<u8>) {
    let kinds: [(u16, &[u8]); 4] = [(BEGIN, &[]), (BEGIN_TYPES, &[0; 4]), (END_TYPES, &[]), (END, &[])];
    let part = kinds.iter().flat_map(|(kind, body)| super::super::protection::record(*kind, body)).collect();
    (part, format!("<metadata xmlns=\"{}\"><metadataTypes count=\"0\"/></metadata>", crate::xlsb::MAIN_NAMESPACE).into_bytes())
}

/// What `new` lists after the items of `old`, both one list of the part.
fn added<'n>(old: Option<&Node>, new: Option<&'n Node>) -> Written<&'n [Node]> {
    let old = old.map_or(&[][..], |list| &list.children);
    let new = new.map_or(&[][..], |list| &list.children);
    new.strip_prefix(old).ok_or_else(|| "metadata that changed".to_owned())
}

/// The list of the blocks `name` of `node`, of a kind of metadata where there are several.
fn list<'n>(node: &'n Node, name: &str, kind: Option<&str>) -> Option<&'n Node> {
    node.children.iter().find(|list| list.name == name && list.get("name") == kind)
}

/// The blocks that name what a cell or a value has.
fn blocks(added: &[Node]) -> Written<Vec<u8>> {
    let mut out = Vec::new();
    for block in added {
        let mut body = Body::default();
        body.u32(block.children.len() as u32);
        for record in &block.children {
            record.only(&["t", "v"], &[])?;
            body.u32(record.number("t")?.unwrap_or(0)).u32(record.number("v")?.unwrap_or(0));
        }
        out.extend(body.record(BLOCK));
    }
    Ok(out)
}

pub(super) fn rewrite(part: &[u8], old: &[u8], new: &[u8]) -> Written<Vec<u8>> {
    let (old, new) = (Node::document(old)?, Node::document(new)?);
    let types = added(old.child("metadataTypes"), new.child("metadataTypes"))?;
    let of_kind = |name: &str| {
        let kind = TYPES.iter().find(|(kind, _)| *kind == name);
        kind.ok_or_else(|| format!("the metadata {name}"))
    };
    // What is new in each list, with the records that are its own.
    let mut stores: Vec<(&str, bool, Vec<u8>, u32)> = Vec::new();
    for store in new.children.iter().filter(|list| list.name == "futureMetadata") {
        let name = store.get("name").unwrap_or_default();
        let held = list(&old, "futureMetadata", Some(name));
        let added = added(held, Some(store))?;
        if added.is_empty() {
            continue;
        }
        of_kind(name)?;
        let records = added.iter().map(|block| stored(name, block)).collect::<Written<Vec<_>>>()?.concat();
        stores.push((name, held.is_some(), records, added.len() as u32));
    }
    let ends = [("cellMetadata", 1), ("valueMetadata", 0)].map(|(name, cells)| {
        let held = old.child(name);
        added(held, new.child(name)).map(|added| (cells, held.is_some(), added))
    });
    let mut ends = ends.into_iter().collect::<Written<Vec<_>>>()?;
    ends.retain(|(.., added)| !added.is_empty());

    let spans = spans(part)?;
    let word = |at: usize| part.get(at..at + 4).map(|word| u32::from_le_bytes(word.try_into().expect("four bytes")));
    let record = super::super::protection::record;
    // A record with a new count at its start.
    let counted = |kind: u16, body: &[u8], more: usize| -> Written<Vec<u8>> {
        let mut body = body.to_vec();
        let count = body.get_mut(..4).ok_or("a short list of metadata")?;
        let held = u32::from_le_bytes((&*count).try_into().expect("four bytes"));
        count.copy_from_slice(&(held + more as u32).to_le_bytes());
        Ok(record(kind, &body))
    };
    // New lists follow the lists of their kind: the stores, then what cells have, then what values have.
    let last = |kinds: &[u16]| spans.iter().rposition(|span| kinds.contains(&span.kind));
    let after_stores = last(&[END_TYPES, END_FUTURE]).ok_or("no list of metadata types")?;
    let after_all = last(&[END_TYPES, END_FUTURE, END_CELLS]).ok_or("no list of metadata types")?;
    let mut out = Vec::with_capacity(part.len() + 256);
    let mut open: Vec<u8> = Vec::new();
    for (at, span) in spans.iter().enumerate() {
        let body = &part[span.body..span.end];
        match span.kind {
            BEGIN_TYPES => out.extend(counted(BEGIN_TYPES, body, types.len())?),
            END_TYPES => {
                for kind in types {
                    let (name, flags) = of_kind(kind.get("name").unwrap_or_default())?;
                    out.extend(Body(flags.to_vec()).wide(name).record(TYPE));
                }
                out.extend_from_slice(&part[span.start..span.end]);
            }
            BEGIN_FUTURE => {
                let name: Vec<u8> = body.get(8..).unwrap_or_default().to_vec();
                let store = stores.iter().find(|(kind, held, ..)| {
                    *held && kind.encode_utf16().flat_map(u16::to_le_bytes).eq(name.iter().copied())
                });
                open = store.map(|(_, _, records, _)| records.clone()).unwrap_or_default();
                out.extend(counted(BEGIN_FUTURE, body, store.map_or(0, |(.., count)| *count as usize))?);
            }
            BEGIN_CELLS => {
                let cells = u32::from(word(span.body + 4).is_some_and(|cells| cells != 0));
                let list = ends.iter().find(|(kind, held, _)| *held && *kind == cells);
                open = list.map(|(.., added)| blocks(added)).transpose()?.unwrap_or_default();
                out.extend(counted(BEGIN_CELLS, body, list.map_or(0, |(.., added)| added.len()))?);
            }
            END_FUTURE | END_CELLS => {
                out.append(&mut open);
                out.extend_from_slice(&part[span.start..span.end]);
            }
            _ => out.extend_from_slice(&part[span.start..span.end]),
        }
        if at == after_stores {
            for (name, _, records, count) in stores.iter().filter(|(_, held, ..)| !held) {
                out.extend(Body::default().u32(*count).wide(name).record(BEGIN_FUTURE));
                out.extend_from_slice(records);
                out.extend(record(END_FUTURE, &[]));
            }
        }
        for (cells, _, added) in ends.iter().filter(|(cells, held, _)| !held && at == if *cells == 1 { after_stores } else { after_all }) {
            out.extend(Body::default().u32(added.len() as u32).u32(*cells).record(BEGIN_CELLS));
            out.extend(blocks(added)?);
            out.extend(record(END_CELLS, &[]));
        }
    }
    Ok(out)
}
