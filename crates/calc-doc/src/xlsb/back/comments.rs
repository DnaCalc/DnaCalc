//! A comments part: the inverse of [`crate::xlsb::parts::comments`]. A comment that stays keeps its records, with the
//! cell it is on now.

use super::super::write::{Span, spans};
use super::sections::area;
use super::{Body, Node, Written};

const BEGIN_AUTHORS: u16 = 630;
const END_AUTHORS: u16 = 631;
const AUTHOR: u16 = 632;
const BEGIN_LIST: u16 = 633;
const END_LIST: u16 = 634;
const BEGIN_COMMENT: u16 = 635;
const END_COMMENT: u16 = 636;
const TEXT: u16 = 637;

fn authors(node: &Node) -> Vec<&str> {
    node.child("authors").map_or_else(Vec::new, |list| list.children.iter().map(|author| author.text.as_str()).collect())
}

pub(super) fn rewrite(part: &[u8], old: &[u8], new: &[u8]) -> Written<Vec<u8>> {
    let (old, new) = (Node::document(old)?, Node::document(new)?);
    new.only(&[], &["authors", "commentList"])?;
    let spans = spans(part)?;
    let find = |kind: u16| spans.iter().position(|span| span.kind == kind).ok_or_else(|| format!("no record {kind}"));
    let (begin_authors, end_authors) = (find(BEGIN_AUTHORS)?, find(END_AUTHORS)?);
    let (begin, end) = (find(BEGIN_LIST)?, find(END_LIST)?);
    if !(begin_authors < end_authors && end_authors < begin && begin < end) {
        return Err("the records of comments out of order".to_owned());
    }
    let mut out = part[..spans[begin_authors].end].to_vec();
    if authors(&old) == authors(&new) {
        out.extend_from_slice(&part[spans[begin_authors].end..spans[end_authors].start]);
    } else {
        for author in authors(&new) {
            out.extend(Body::default().wide(author).record(AUTHOR));
        }
    }
    out.extend_from_slice(&part[spans[end_authors].start..spans[begin].end]);

    // Each comment's records, with what leads into it.
    let mut held: Vec<Option<(&Node, &[Span])>> = Vec::new();
    let mut from = begin + 1;
    let before = old.child("commentList").map_or(&[][..], |list| &list.children);
    for (at, _) in spans.iter().enumerate().take(end).skip(from).filter(|(_, span)| span.kind == END_COMMENT) {
        held.push(Some((before.get(held.len()).ok_or("a comment that the conversion doesn't list")?, &spans[from..=at])));
        from = at + 1;
    }
    let same = |one: &Node, other: &Node, place: bool| {
        let author = |list: &Node, comment: &Node| -> Option<String> {
            let at = comment.number::<usize>("authorId").ok()??;
            authors(list).get(at).map(|name| (*name).to_owned())
        };
        one.children == other.children
            && one.get("xr:uid") == other.get("xr:uid")
            && author(&old, one) == author(&new, other)
            && (!place || one.get("ref") == other.get("ref"))
    };
    let after = new.child("commentList").map_or(&[][..], |list| &list.children);
    let mut places = vec![None; after.len()];
    // The comments that stay on their cells first: two may say the same.
    for exact in [true, false] {
        for (place, node) in places.iter_mut().zip(after).filter(|(place, _)| place.is_none()) {
            let found = held.iter().position(|item| item.is_some_and(|(before, _)| same(before, node, exact)));
            *place = found.and_then(|found| held[found].take()).map(|(_, records)| records);
        }
    }
    for (node, records) in after.iter().zip(places) {
        node.only(&["ref", "authorId", "shapeId", "xr:uid"], &["text"])?;
        let author = node.number::<u32>("authorId")?.unwrap_or(0);
        let on = area(node.get("ref").unwrap_or_default())?;
        let Some(records) = records else {
            out.extend(added(node, author, on)?);
            continue;
        };
        for span in records {
            if span.kind != BEGIN_COMMENT {
                out.extend_from_slice(&part[span.start..span.end]);
                continue;
            }
            let mut body = Body::default();
            body.u32(author);
            on.put(&mut body);
            body.0.extend_from_slice(part[span.body..span.end].get(20..).ok_or("a short BrtBeginComment")?);
            out.extend(body.record(BEGIN_COMMENT));
        }
    }
    out.extend_from_slice(&part[spans[end].start..]);
    Ok(out)
}

/// A new comment, whose text has one look.
fn added(node: &Node, author: u32, on: super::sections::Area) -> Written<Vec<u8>> {
    let text = node.child("text").ok_or("a comment without text")?;
    text.only(&[], &["t"]).map_err(|_| "a new comment with looks of its own".to_owned())?;
    if node.get("xr:uid").is_some() {
        return Err("a new comment with an id".to_owned());
    }
    let mut body = Body::default();
    body.u32(author);
    on.put(&mut body);
    body.0.extend([0; 16]);
    let mut out = body.record(BEGIN_COMMENT);
    out.extend(Body::default().u8(0).wide(text.child("t").map_or("", |text| &text.text)).record(TEXT));
    out.extend(Body::default().record(END_COMMENT));
    Ok(out)
}
