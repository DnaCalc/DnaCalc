//! References to deleted sheets as an .xlsx file holds them. On the sheet Excel shows `=#REF!A1`, but in a file it
//! writes `#REF!` alone (152,828 formulas in 1,071 of 12,805 workbooks from the web, none with an address after it),
//! and refuses to open one that has the address.

use super::author::Changes;
use std::borrow::Cow;

const ERROR: &[u8] = b"#REF!";
/// The elements whose text is a formula.
const FORMULAS: [&[u8]; 6] =
    [b"f", b"definedName", b"formula", b"formula1", b"formula2", b"calculatedColumnFormula"];

/// Leaves the addresses out of the parts that a save writes.
pub(super) fn write(changes: &mut Changes) {
    let added = changes.added.iter_mut().map(|(name, content)| (&*name, content));
    for (name, content) in changes.rewritten.iter_mut().chain(added) {
        if name.ends_with(".xml") {
            let written = match part(content) {
                Cow::Owned(written) => written,
                Cow::Borrowed(_) => continue,
            };
            *content = written;
        }
    }
}

fn part(xml: &[u8]) -> Cow<'_, [u8]> {
    let mut out = Vec::new();
    let (mut kept, mut at) = (0, 0);
    while let Some(found) = find(&xml[at..], ERROR) {
        let error = at + found;
        at = error + ERROR.len();
        if address(&xml[at..]) == 0 {
            continue;
        }
        // The text around it, and the element that it is the text of.
        let Some(start) = xml[..error].iter().rposition(|byte| *byte == b'>') else { continue };
        let end = find(&xml[at..], b"<").map_or(xml.len(), |end| at + end);
        let tag = xml[..start].iter().rposition(|byte| *byte == b'<').map_or(&[][..], |open| &xml[open + 1..start]);
        let name = tag.split(|byte| byte.is_ascii_whitespace()).next().unwrap_or_default();
        let name = name.rsplit(|byte| *byte == b':').next().unwrap_or_default();
        at = end;
        if FORMULAS.contains(&name) {
            out.extend_from_slice(&xml[kept..=start]);
            formula(&xml[start + 1..end], &mut out);
            kept = end;
        }
    }
    if out.is_empty() {
        return Cow::Borrowed(xml);
    }
    out.extend_from_slice(&xml[kept..]);
    Cow::Owned(out)
}

/// The text of a formula, with its characters escaped as in the file.
fn formula(mut text: &[u8], out: &mut Vec<u8>) {
    let mut quote = None;
    while let Some(&first) = text.first() {
        if quote.is_none() && text.starts_with(ERROR) {
            out.extend_from_slice(ERROR);
            text = &text[ERROR.len()..];
            text = &text[address(text)..];
            continue;
        }
        let (mark, size) = match first {
            b'"' | b'\'' => (first, 1),
            _ if text.starts_with(b"&quot;") => (b'"', 6),
            _ if text.starts_with(b"&apos;") => (b'\'', 6),
            _ => (0, 1),
        };
        match quote {
            Some(open) if open == mark => quote = None,
            None if mark != 0 => quote = Some(mark),
            _ => {}
        }
        out.extend_from_slice(&text[..size]);
        text = &text[size..];
    }
}

/// How long the cell, area or name of the deleted sheet at the start of `text` is.
fn address(text: &[u8]) -> usize {
    // Deleted cells of a deleted sheet say it twice.
    let twice = if text.starts_with(ERROR) { ERROR.len() } else { 0 };
    let word = |text: &[u8]| {
        let inside = |byte: &u8| matches!(byte, b'$' | b'_' | b'.') || byte.is_ascii_alphanumeric() || !byte.is_ascii();
        text.iter().position(|byte| !inside(byte)).unwrap_or(text.len())
    };
    let first = twice + word(&text[twice..]);
    let second = match text.get(first) {
        Some(b':') if first > 0 => word(&text[first + 1..]),
        _ => 0,
    };
    if second > 0 { first + 1 + second } else { first }
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    let mut from = 0;
    loop {
        from += bytes[from..].iter().position(|byte| *byte == what[0])?;
        if bytes[from..].starts_with(what) {
            return Some(from);
        }
        from += 1;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_deleted_sheet_is_an_error_alone_in_formulas() {
        let written = |xml: &str| String::from_utf8(super::part(xml.as_bytes()).into_owned()).unwrap();
        for (held, wanted) in [
            ("<f>#REF!A1</f>", "<f>#REF!</f>"),
            ("<f>SUM(#REF!$A$1:$B2,#REF!A:A)+#REF!Rate*#REF!#REF!</f>", "<f>SUM(#REF!,#REF!)+#REF!*#REF!</f>"),
            ("<x:f t=\"array\" ref=\"A1:A2\">#REF!1:2&amp;\"#REF!A1\"</x:f>", "<x:f t=\"array\" ref=\"A1:A2\">#REF!&amp;\"#REF!A1\"</x:f>"),
            ("<f>#REF!A1&amp;&quot;#REF!A1&quot;</f>", "<f>#REF!&amp;&quot;#REF!A1&quot;</f>"),
            ("<definedName name=\"a\">#REF!$A$1</definedName>", "<definedName name=\"a\">#REF!</definedName>"),
            ("<c:f>#REF!$B$1</c:f><v>#REF!A1</v><t>#REF!A1</t>", "<c:f>#REF!</c:f><v>#REF!A1</v><t>#REF!A1</t>"),
            ("<f>#REF!</f><f>IF(A1,#REF!,#REF!)</f>", "<f>#REF!</f><f>IF(A1,#REF!,#REF!)</f>"),
            ("<f>#REF!A1:#REF!B2</f>", "<f>#REF!:#REF!</f>"),
        ] {
            assert_eq!(written(held), wanted);
        }
    }
}
