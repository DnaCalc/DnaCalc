//! Review parts retain their original attributes, identities and unsupported children.
//! Local author fields follow the published CT_Person contract:
//! <https://learn.microsoft.com/en-us/openspecs/office_standards/ms-xlsx/6274371e-7c5c-46e3-b661-cbeb4abfe968>
//! New record fields follow CT_ThreadedComment; no schema source code is included.
//! <https://learn.microsoft.com/en-us/openspecs/office_standards/ms-xlsx/adb84732-9fc8-48b6-bddc-6b0bcdaad940>
use super::{
    SaveRefusal,
    author::Changes,
    parts,
    reader::Reader,
    text::{RawTag, Splice, attribute_value, xstring, xstring_attribute},
};
use crate::{
    load::{MAIN_NAMESPACE, review::THREAD_NAMESPACE},
    opc::Package,
    xml::{XmlEvent, XmlLimits, XmlPart},
};
use calc_doc_model::value::CellKey;
use calc_doc_model::{NoteSpan, NoteStyle, ReviewNote, ReviewSource};
use std::collections::{BTreeMap, BTreeSet};
const COMMENTS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const THREADS: &str = "http://schemas.microsoft.com/office/2017/10/relationships/threadedComment";
const PERSONS: &str = "http://schemas.microsoft.com/office/2017/10/relationships/person";
const VML_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const REL_ATTR: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const XR: &str = "http://schemas.microsoft.com/office/spreadsheetml/2014/revision";
const VML: &str = "urn:schemas-microsoft-com:vml";
const OFFICE: &str = "urn:schemas-microsoft-com:office:office";
const EXCEL: &str = "urn:schemas-microsoft-com:office:excel";

pub(crate) fn sources(
    xml: &XmlPart,
) -> Result<BTreeMap<String, std::sync::Arc<[u8]>>, SaveRefusal> {
    let mut out = BTreeMap::new();
    for bytes in super::reader::element_sources(xml, |e| {
        e.name.is(MAIN_NAMESPACE, "comment") || e.name.is(THREAD_NAMESPACE, "threadedComment")
    })? {
        let part = XmlPart::new(
            "review-source.xml".into(),
            bytes.clone(),
            XmlLimits::default(),
        );
        let mut reader = Reader::new(&part);
        if let (XmlEvent::Start(e), _) = reader.expect()? {
            let key = if e.name.is(THREAD_NAMESPACE, "threadedComment") {
                e.attribute("id")
            } else {
                e.attribute("ref")
            };
            if let Some(key) = key {
                out.insert(key.to_owned(), bytes.into());
            }
        }
    }
    Ok(out)
}
pub(crate) fn rich_spans(xml: &XmlPart) -> Result<Vec<NoteSpan>, SaveRefusal> {
    let properties = super::reader::element_sources(xml, |e| e.name.is(MAIN_NAMESPACE, "rPr"))?;
    let mut properties = properties.into_iter();
    let mut events = crate::load::Events::new(xml);
    let invalid = |e: crate::load::LoadError| SaveRefusal::InvalidPart {
        part: xml.name().into(),
        detail: e.to_string(),
    };
    let mut parents = Vec::new();
    let mut spans = Vec::new();
    let mut offset = 0u32;
    let mut style = NoteStyle::default();
    while let Some(event) = events.next().map_err(&invalid)? {
        match event {
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "rPr") => {
                // Consume the same source record even when it belongs to an opaque subtree.
                let source = properties.next().ok_or_else(|| SaveRefusal::InvalidPart {
                    part: xml.name().into(),
                    detail: "Note run properties are missing".into(),
                })?;
                if parents == ["comment", "text", "r"] {
                    style = read_style(&source)?;
                }
                events.skip().map_err(&invalid)?;
            }
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "t") => {
                let text = events.text().map_err(&invalid)?;
                if parents == ["comment", "text"] || parents == ["comment", "text", "r"] {
                    let len = crate::load::strings::decode(&text).len() as u32;
                    if parents.len() == 3 && len > 0 && style != NoteStyle::default() {
                        spans.push(NoteSpan {
                            start: offset,
                            end: offset + len,
                            style: style.clone(),
                        });
                    }
                    offset += len;
                }
            }
            XmlEvent::Start(e) => {
                if (parents == ["comment", "text"] && !e.name.is(MAIN_NAMESPACE, "r"))
                    || parents == ["comment", "text", "r"]
                {
                    return Err(SaveRefusal::InvalidPart{part:xml.name().into(),detail:"This note has text annotations whose offsets are not modelled; its source is retained".into()});
                }
                if e.name.is(MAIN_NAMESPACE, "r") && parents == ["comment", "text"] {
                    style = NoteStyle::default();
                }
                parents.push(if e.name.namespace.as_deref() == Some(MAIN_NAMESPACE) {
                    e.name.local.to_string()
                } else {
                    String::new()
                });
            }
            XmlEvent::End(_) => {
                parents.pop();
            }
            _ => {}
        }
    }
    Ok(spans)
}
fn read_style(bytes: &[u8]) -> Result<NoteStyle, SaveRefusal> {
    let xml = XmlPart::new("note-run.xml".into(), bytes.to_vec(), XmlLimits::default());
    let mut reader = Reader::new(&xml);
    let mut style = NoteStyle {
        source: Some(bytes.to_vec().into()),
        ..Default::default()
    };
    reader.root("rPr")?;
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), _) => {
                if e.name.namespace.as_deref() == Some(MAIN_NAMESPACE) {
                    let flag = !matches!(e.attribute("val"), Some("0" | "false" | "none"));
                    match e.name.local.as_str() {
                        "b" => style.bold = flag,
                        "i" => style.italic = flag,
                        "u" => style.underline = flag,
                        "strike" => style.strike = flag,
                        "color" => style.color = e.attribute("rgb").map(str::to_owned),
                        "sz" => style.size = e.attribute("val").map(str::to_owned),
                        "rFont" => style.font = e.attribute("val").map(str::to_owned),
                        _ => {}
                    }
                }
                reader.element_end()?;
            }
            (XmlEvent::End(_), _) => break,
            _ => {}
        }
    }
    Ok(style)
}
fn style_xml(style: &NoteStyle) -> Result<Vec<u8>, SaveRefusal> {
    let empty = format!("<rPr xmlns=\"{MAIN_NAMESPACE}\"/>");
    let bytes = style.source.as_deref().unwrap_or(empty.as_bytes());
    let xml = XmlPart::new(
        "note-properties.xml".into(),
        bytes.to_vec(),
        XmlLimits::default(),
    );
    let mut reader = Reader::new(&xml);
    let (_, root) = reader.root("rPr")?;
    let tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
    let prefix = String::from_utf8_lossy(tag.prefix());
    let mut add = Vec::new();
    let mut seen = BTreeSet::new();
    let mut splice = Splice::new(xml.bytes());
    if !tag.is_empty() {
        loop {
            match reader.expect()? {
                (XmlEvent::Start(e), span) => {
                    let end = reader.element_end()?;
                    let name = e.name.local.as_str();
                    if e.name.namespace.as_deref() == Some(MAIN_NAMESPACE)
                        && ["b", "i", "u", "strike"].contains(&name)
                    {
                        seen.insert(name.to_owned());
                        let wanted = match name {
                            "b" => style.bold,
                            "i" => style.italic,
                            "u" => style.underline,
                            _ => style.strike,
                        };
                        let actual = !matches!(e.attribute("val"), Some("0" | "false" | "none"));
                        if wanted != actual {
                            let replacement = if wanted {
                                format!("<{prefix}{name}/>").into_bytes()
                            } else {
                                Vec::new()
                            };
                            splice.replace((span.0, end), &replacement);
                        }
                    } else if e.name.is(MAIN_NAMESPACE, "color") {
                        seen.insert("color".into());
                        if style.color.is_none() && e.attribute("rgb").is_some() {
                            splice.replace((span.0, end), &[]);
                        }
                        if let Some(color) = &style.color
                            && e.attribute("rgb") != Some(color.as_str())
                        {
                            splice.replace(
                                (span.0, end),
                                format!("<{prefix}color rgb=\"{}\"/>", rgba(color)).as_bytes(),
                            );
                        }
                    } else if let Some((tag, wanted)) = style_value(style, &e.name) {
                        seen.insert(tag.to_owned());
                        if e.attribute("val") != Some(wanted) {
                            splice.replace((span.0, end), value_xml(&prefix, tag, wanted).as_bytes());
                        }
                    }
                }
                (XmlEvent::End(_), span) => {
                    for (name, wanted) in [
                        ("b", style.bold),
                        ("i", style.italic),
                        ("u", style.underline),
                        ("strike", style.strike),
                    ] {
                        if wanted && !seen.contains(name) {
                            add.extend(format!("<{prefix}{name}/>").as_bytes());
                        }
                    }
                    if !seen.contains("color")
                        && let Some(color) = &style.color
                    {
                        add.extend(format!("<{prefix}color rgb=\"{}\"/>", rgba(color)).as_bytes());
                    }
                    for (tag, wanted) in [("sz", &style.size), ("rFont", &style.font)] {
                        if let Some(wanted) = wanted && !seen.contains(tag) {
                            add.extend(value_xml(&prefix, tag, wanted).as_bytes());
                        }
                    }
                    splice.replace((span.0, span.0), &add);
                    break;
                }
                _ => {}
            }
        }
        Ok(splice.finish())
    } else {
        for (name, wanted) in [
            ("b", style.bold),
            ("i", style.italic),
            ("strike", style.strike),
        ] {
            if wanted {
                add.extend(format!("<{prefix}{name}/>").as_bytes());
            }
        }
        if let Some(color) = &style.color {
            add.extend(format!("<{prefix}color rgb=\"{}\"/>", rgba(color)).as_bytes());
        }
        if style.underline {
            add.extend(format!("<{prefix}u/>").as_bytes());
        }
        for (tag, wanted) in [("sz", &style.size), ("rFont", &style.font)] {
            if let Some(wanted) = wanted {
                add.extend(value_xml(&prefix, tag, wanted).as_bytes());
            }
        }
        let mut out = tag.rebuilt(&[], false);
        out.extend(add);
        out.extend(format!("</{prefix}rPr>").as_bytes());
        Ok(out)
    }
}
/// The size or font a style states, for the run property of that name.
fn style_value<'a>(style: &'a NoteStyle, name: &crate::xml::XmlName) -> Option<(&'static str, &'a str)> {
    [("sz", &style.size), ("rFont", &style.font)].into_iter()
        .find(|(tag, _)| name.is(MAIN_NAMESPACE, tag))
        .and_then(|(tag, value)| Some((tag, value.as_deref()?)))
}
fn value_xml(prefix: &str, tag: &str, value: &str) -> String {
    let value = value.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    format!("<{prefix}{tag} val=\"{value}\"/>")
}
fn rgba(color: &str) -> String {
    let color = color.trim_start_matches('#');
    if color.len() == 8 && color.bytes().all(|b| b.is_ascii_hexdigit()) {
        color.to_uppercase()
    } else if color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("FF{}", color.to_uppercase())
    } else {
        "FF000000".into()
    }
}
fn text_xml(note: &ReviewNote) -> Result<Vec<u8>, SaveRefusal> {
    let threaded = note.source.as_ref().is_some_and(ReviewSource::threaded);
    let namespace = if threaded {
        THREAD_NAMESPACE
    } else {
        MAIN_NAMESPACE
    };
    let mut out = format!("<text xmlns=\"{namespace}\">").into_bytes();
    if threaded {
        xstring(&note.text.encode_utf16().collect::<Vec<_>>(), &mut out);
    } else if note.spans.is_empty() {
        out.extend(b"<t xml:space=\"preserve\">");
        xstring(&note.text.encode_utf16().collect::<Vec<_>>(), &mut out);
        out.extend(b"</t>");
    } else {
        for (text, style) in calc_doc_model::note_segments(note) {
            out.extend(b"<r>");
            if style != NoteStyle::default() {
                out.extend(style_xml(&style)?);
            }
            out.extend(b"<t xml:space=\"preserve\">");
            xstring(&text.encode_utf16().collect::<Vec<_>>(), &mut out);
            out.extend(b"</t></r>");
        }
    }
    out.extend(b"</text>");
    Ok(out)
}
fn plain_text(xml: &XmlPart, threaded: bool) -> Result<String, SaveRefusal> {
    let mut events = crate::load::Events::new(xml);
    while let Some(event) = events.next().map_err(|e| SaveRefusal::InvalidPart {
        part: xml.name().into(),
        detail: e.to_string(),
    })? {
        if let XmlEvent::Start(e) = event
            && e.name.is(
                if threaded {
                    THREAD_NAMESPACE
                } else {
                    MAIN_NAMESPACE
                },
                "text",
            )
        {
            return if threaded {
                events
                    .text()
                    .map(|t| String::from_utf16_lossy(&crate::load::strings::decode(&t)))
            } else {
                crate::load::strings::string_item(&mut events).map(|t| String::from_utf16_lossy(&t))
            }
            .map_err(|e| SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail: e.to_string(),
            });
        }
    }
    Ok(String::new())
}

fn render_note(
    note: &ReviewNote,
    raw: Option<&[u8]>,
    author: usize,
) -> Result<Vec<u8>, SaveRefusal> {
    let threaded = note.source.as_ref().is_some_and(ReviewSource::threaded);
    let namespace = if threaded {
        THREAD_NAMESPACE
    } else {
        MAIN_NAMESPACE
    };
    let local = if threaded {
        "threadedComment"
    } else {
        "comment"
    };
    let empty = format!("<{local} xmlns=\"{namespace}\"/>");
    let xml = XmlPart::new(
        "review-record.xml".into(),
        note.source_xml
            .as_deref()
            .or(raw)
            .unwrap_or(empty.as_bytes())
            .to_vec(),
        XmlLimits::default(),
    );
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    let (e, root) = match reader.expect()? {
        (XmlEvent::Start(e), s) => (e, s),
        _ => return Err(reader.invalid("Review record has no root")),
    };
    if !e.name.is(namespace, local) {
        return Err(reader.invalid("Review source has the wrong kind"));
    }
    let tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
    let prefix = String::from_utf8_lossy(tag.prefix());
    let reference = super::text::a1(note.at.row(), note.at.column());
    let author = author.to_string();
    let mut values = vec![
        ("ref".to_owned(), Some(reference)),
        (
            "authorId".to_owned(),
            if threaded { None } else { Some(author) },
        ),
    ];
    if let Some(ReviewSource::Thread {
        id,
        parent,
        person,
        timestamp,
        resolved,
        ..
    }) = &note.source
    {
        values.extend([
            ("id".into(), Some(id.clone())),
            ("parentId".into(), parent.clone()),
            ("personId".into(), Some(person.clone())),
            ("dT".into(), timestamp.clone()),
            ("done".into(), resolved.then(|| "1".into())),
        ]);
    }
    if let Some(ReviewSource::NewNote { id, .. }) = &note.source {
        let raw_names = tag
            .attribute_names()
            .filter(|n| *n != b"xmlns" && !n.starts_with(b"xmlns:"))
            .collect::<Vec<_>>();
        for (attribute, raw_name) in e.attributes.iter().zip(raw_names) {
            if attribute.name.is(XR, "uid") {
                values.push((String::from_utf8_lossy(raw_name).into_owned(), None));
            }
        }
        let prefix = (0u32..)
            .map(|n| format!("dnaRev{n}"))
            .find(|p| !tag.has(&format!("xmlns:{p}")))
            .expect("revision prefix");
        values.push((format!("xmlns:{prefix}"), Some(XR.into())));
        values.push((format!("{prefix}:uid"), Some(id.clone())));
        const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
        let raw_names = tag
            .attribute_names()
            .filter(|n| *n != b"xmlns" && !n.starts_with(b"xmlns:"))
            .collect::<Vec<_>>();
        if let Some((attribute, name)) = e
            .attributes
            .iter()
            .zip(raw_names)
            .find(|(a, _)| a.name.is(MC, "Ignorable"))
        {
            values.push((
                String::from_utf8_lossy(name).into_owned(),
                Some(format!("{} {prefix}", attribute.value)),
            ));
        } else {
            let mc = (0u32..)
                .map(|n| format!("dnaMc{n}"))
                .find(|p| !tag.has(&format!("xmlns:{p}")))
                .expect("compatibility prefix");
            values.push((format!("xmlns:{mc}"), Some(MC.into())));
            values.push((format!("{mc}:Ignorable"), Some(prefix.clone())));
        }
    }
    let changes = values
        .iter()
        .map(|(n, v)| (n.as_str(), v.as_deref()))
        .collect::<Vec<_>>();
    let original_text = plain_text(&xml, threaded)?;
    let original_spans = if threaded {
        Vec::new()
    } else if note.annotated {
        note.spans.clone()
    } else {
        rich_spans(&xml)?
    };
    let replace = original_text != note.text || original_spans != note.spans;
    if tag.is_empty() {
        let mut bytes = tag.rebuilt(&changes, false);
        bytes.extend(text_xml(note)?);
        bytes.extend(format!("</{prefix}{local}>").as_bytes());
        splice.replace(root, &bytes);
    } else {
        splice.replace(root, &tag.rebuilt(&changes, false));
        let mut seen = false;
        loop {
            match reader.expect()? {
                (XmlEvent::Start(e), span) => {
                    let end = reader.element_end()?;
                    if e.name.is(namespace, "text") {
                        seen = true;
                        if replace {
                            splice.replace((span.0, end), &text_xml(note)?);
                        }
                    }
                }
                (XmlEvent::End(_), span) => {
                    if !seen {
                        splice.replace((span.0, span.0), &text_xml(note)?);
                    }
                    break;
                }
                _ => {}
            }
        }
    }
    Ok(splice.finish())
}
fn identity_matches(old: &ReviewNote, new: &ReviewNote) -> bool {
    match (&old.source, &new.source) {
        (Some(ReviewSource::Thread { id: a, .. }), Some(ReviewSource::Thread { id: b, .. })) => {
            a.eq_ignore_ascii_case(b)
        }
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}
fn child_part(xml: &XmlPart, namespace: &str, local: &str) -> Result<XmlPart, SaveRefusal> {
    let bytes = super::reader::element_sources(xml, |e| e.name.is(namespace, local))?
        .into_iter()
        .next()
        .ok_or_else(|| SaveRefusal::InvalidPart {
            part: xml.name().into(),
            detail: format!("Missing {local}"),
        })?;
    Ok(XmlPart::new(
        format!("{local}.xml"),
        bytes,
        XmlLimits::default(),
    ))
}

fn author_list(xml: &XmlPart) -> Result<Vec<String>, SaveRefusal> {
    let mut events = crate::load::Events::new(xml);
    let mut out = Vec::new();
    while let Some(e) = events.next().map_err(|e| SaveRefusal::InvalidPart {
        part: xml.name().into(),
        detail: e.to_string(),
    })? {
        if let XmlEvent::Start(e) = e
            && e.name.is(MAIN_NAMESPACE, "author")
        {
            out.push(String::from_utf16_lossy(&crate::load::strings::decode(
                &events.text().map_err(|e| SaveRefusal::InvalidPart {
                    part: xml.name().into(),
                    detail: e.to_string(),
                })?,
            )));
        }
    }
    Ok(out)
}
fn reconcile(
    xml: &XmlPart,
    threaded: bool,
    old: &[(&ReviewNote, CellKey)],
    notes: &[&ReviewNote],
) -> Result<Vec<u8>, SaveRefusal> {
    let namespace = if threaded {
        THREAD_NAMESPACE
    } else {
        MAIN_NAMESPACE
    };
    let root_name = if threaded {
        "ThreadedComments"
    } else {
        "comments"
    };
    let local = if threaded {
        "threadedComment"
    } else {
        "comment"
    };
    let mut authors = if threaded {
        Vec::new()
    } else {
        author_list(xml)?
    };
    let original_authors = authors.len();
    for note in notes {
        if !authors.contains(&note.author) {
            authors.push(note.author.clone());
        }
    }
    let mut added_authors = Vec::new();
    for author in authors.iter().skip(original_authors) {
        added_authors.extend(format!("<author xmlns=\"{MAIN_NAMESPACE}\">").as_bytes());
        xstring(
            &author.encode_utf16().collect::<Vec<_>>(),
            &mut added_authors,
        );
        added_authors.extend(b"</author>");
    }
    let mut reader = Reader::new(xml);
    let mut splice = Splice::new(xml.bytes());
    let mut matched = BTreeSet::new();
    let mut authors_seen = false;
    let mut list_seen = threaded;
    let mut root_close = None;
    let mut list_close = None;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "authors") && !threaded => {
                authors_seen = true;
                let end = reader.element_end()?;
                if !added_authors.is_empty() {
                    let part = child_part(xml, MAIN_NAMESPACE, "authors")?;
                    let bytes = parts::append_root(&part, &added_authors)?;
                    splice.replace((span.0, end), &bytes);
                }
            }
            XmlEvent::Start(e) if e.name.is(MAIN_NAMESPACE, "commentList") && !threaded => {
                list_seen = true
            }
            XmlEvent::Start(e) if e.name.is(namespace, local) => {
                let end = reader.element_end()?;
                let previous=old.iter().find(|(n,at)|if threaded{matches!(&n.source,Some(ReviewSource::Thread{id,..})if e.attribute("id").is_some_and(|v|v.eq_ignore_ascii_case(id)))}else{e.attribute("ref").and_then(crate::load::address::cell)==Some((at.row(),at.column()))});
                if let Some((previous, _)) = previous {
                    if let Some((index, note)) = notes
                        .iter()
                        .enumerate()
                        .find(|(_, n)| identity_matches(previous, n))
                    {
                        if !matched.insert(index) {
                            return Err(reader.invalid("A review source identity is duplicated"));
                        }
                        if note.at != previous.at
                            || note.text != previous.text
                            || note.spans != previous.spans
                            || note.source != previous.source
                        {
                            let bytes = render_note(
                                note,
                                Some(&xml.bytes()[span.0..end]),
                                authors.iter().position(|a| a == &note.author).unwrap_or(0),
                            )?;
                            splice.replace((span.0, end), &bytes);
                        }
                    } else {
                        splice.replace((span.0, end), &[]);
                    }
                }
            }
            XmlEvent::End(e) if e.is(MAIN_NAMESPACE, "commentList") && !threaded => {
                list_close = Some(span.0)
            }
            XmlEvent::End(e) if e.is(namespace, root_name) => root_close = Some(span.0),
            _ => {}
        }
    }
    let mut appended = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        if !matched.contains(&index) {
            appended.extend(render_note(
                note,
                None,
                authors.iter().position(|a| a == &note.author).unwrap_or(0),
            )?);
        }
    }
    // The original comment list is the final child in standard comments parts. Reparse after
    // earlier replacements so insertion positions never overlap preserved source ranges.
    let mut xml = xml.with_bytes(splice.finish());
    if threaded {
        return parts::append_root_before(&xml, &appended, &["extLst"]);
    }
    if !authors_seen {
        let mut root = Reader::new(&xml);
        let (_, span) = root.root("comments")?;
        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
        let mut bytes = format!("<authors xmlns=\"{MAIN_NAMESPACE}\">").into_bytes();
        bytes.extend(added_authors);
        bytes.extend(b"</authors>");
        if tag.is_empty() {
            xml = xml.with_bytes(parts::append_root(&xml, &bytes)?);
        } else {
            let mut splice = Splice::new(xml.bytes());
            splice.replace((span.1, span.1), &bytes);
            xml = xml.with_bytes(splice.finish());
        }
    }
    if appended.is_empty() {
        return Ok(xml.bytes().to_vec());
    }
    if list_seen && list_close.is_some() {
        let mut reader = Reader::new(&xml);
        let mut splice = Splice::new(xml.bytes());
        while let Some((event, span)) = reader.next()? {
            if let XmlEvent::Start(e) = event
                && e.name.is(MAIN_NAMESPACE, "commentList")
            {
                let end = reader.element_end()?;
                let child = child_part(&xml, MAIN_NAMESPACE, "commentList")?;
                splice.replace((span.0, end), &parts::append_root(&child, &appended)?);
                break;
            }
        }
        Ok(splice.finish())
    } else {
        let mut list = format!("<commentList xmlns=\"{MAIN_NAMESPACE}\">").into_bytes();
        list.extend(appended);
        list.extend(b"</commentList>");
        if root_close.is_none() {
            return Err(SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail: "Review part has no closing root".into(),
            });
        }
        parts::append_root(&xml, &list)
    }
}
fn new_part(
    package: &Package,
    out: &Changes,
    workbook: &str,
    folder: &str,
    suffix: &str,
) -> String {
    super::author::available_part_name(
        package,
        workbook,
        &format!("{folder}/dnaReview"),
        suffix,
        &out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
    )
}
fn related(package: &Package, from: &str, suffix: &str) -> Option<String> {
    if suffix == "/vmlDrawing" {
        return crate::load::header_pictures::sheet_drawing(package, from).map(|(_, part)| part);
    }
    package
        .relationships_of(Some(from))?
        .items()
        .iter()
        .find(|r| r.kind.ends_with(suffix) && r.mode == crate::opc::TargetMode::Internal)?
        .resolved
        .clone()
}
pub(super) fn finish(
    package: &Package,
    workbook: &str,
    sheets: &[std::borrow::Cow<'_, crate::load::LoadedSheet>],
    base: &calc_doc_model::ModelRoot,
    model: &calc_doc_model::ModelRoot,
    moves: &[Option<super::structural::SheetMoves>],
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    let mut old: BTreeMap<String, Vec<(&ReviewNote, CellKey)>> = BTreeMap::new();
    let mut desired: BTreeMap<String, Vec<&ReviewNote>> = BTreeMap::new();
    let mut thread_ids = BTreeSet::new();
    for (sheet, notes) in base.definitions().all_review_notes() {
        for note in notes {
            let Some(source) = &note.source else {
                continue;
            };
            if let ReviewSource::Thread { id, .. } = source {
                thread_ids.insert(id.to_ascii_lowercase());
            }
            let at = sheets.iter().position(|s| s.id() == sheet).and_then(|i| {
                if let Some(m) = &moves[i] {
                    let a = m.area((
                        note.at.row(),
                        note.at.column(),
                        note.at.row(),
                        note.at.column(),
                    ))?;
                    CellKey::new(sheet, a.0, a.1).ok()
                } else {
                    Some(note.at)
                }
            });
            if let Some(at) = at.or_else(|| source.threaded().then_some(note.at)) {
                old.entry(source.part().into())
                    .or_default()
                    .push((note, at));
            }
        }
    }
    for (_, notes) in model.definitions().all_review_notes() {
        for note in notes {
            if let Some(source) = &note.source {
                desired.entry(source.part().into()).or_default().push(note);
            }
        }
    }
    let names: BTreeSet<_> = old.keys().chain(desired.keys()).cloned().collect();
    let mut new_people = BTreeMap::new();
    for name in names {
        let old = old.get(&name).map(Vec::as_slice).unwrap_or(&[]);
        let notes = desired.get(&name).map(Vec::as_slice).unwrap_or(&[]);
        let source = notes
            .first()
            .map(|n| *n)
            .or_else(|| old.first().map(|(n, _)| *n))
            .expect("review record");
        let threaded = source.source.as_ref().is_some_and(ReviewSource::threaded);
        if notes
            .iter()
            .any(|n| n.source.as_ref().is_some_and(ReviewSource::threaded) != threaded)
        {
            return Err(SaveRefusal::InvalidPart {
                part: name,
                detail: "A review part mixes notes and threaded comments".into(),
            });
        }
        let empty = if threaded {
            format!("<ThreadedComments xmlns=\"{THREAD_NAMESPACE}\"></ThreadedComments>")
        } else {
            format!("<comments xmlns=\"{MAIN_NAMESPACE}\"><authors/><commentList/></comments>")
        };
        let xml = parts::current_part(package, out, &name, empty.as_bytes())?;
        let bytes = reconcile(&xml, threaded, old, notes)?;
        parts::put_part(package, out, &name, bytes);
        parts::ensure_content_type(
            package,
            out,
            &name,
            if threaded {
                "application/vnd.ms-excel.threadedcomments+xml"
            } else {
                "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml"
            },
        )?;
        let sheet_ids: BTreeSet<_> = notes.iter().map(|n| n.at.sheet()).collect();
        for sheet in sheet_ids {
            let part = sheets.iter().find(|s| s.id() == sheet).ok_or_else(|| {
                SaveRefusal::InvalidPart {
                    part: name.clone(),
                    detail: "Review worksheet disappeared".into(),
                }
            })?;
            parts::ensure_relationship(
                package,
                out,
                part.part().name(),
                if threaded { THREADS } else { COMMENTS },
                &name,
            )?;
        }
        for note in notes {
            if let Some(ReviewSource::Thread { id, person, .. }) = &note.source
                && !thread_ids.contains(&id.to_ascii_lowercase())
            {
                new_people.insert(person.clone(), note.author.clone());
            }
        }
    }
    if !new_people.is_empty() {
        let name = related(package, workbook, "/person")
            .unwrap_or_else(|| new_part(package, out, workbook, "persons", "xml"));
        let empty = format!("<personList xmlns=\"{THREAD_NAMESPACE}\"/>");
        let xml = parts::current_part(package, out, &name, empty.as_bytes())?;
        let mut present = BTreeSet::new();
        let mut reader = Reader::new(&xml);
        while let Some((event, _)) = reader.next()? {
            if let XmlEvent::Start(e) = event
                && e.name.is(THREAD_NAMESPACE, "person")
                && let Some(id) = e.attribute("id")
            {
                present.insert(id.to_ascii_lowercase());
            }
        }
        let mut added = Vec::new();
        for (id, author) in new_people {
            if !present.contains(&id.to_ascii_lowercase()) {
                added.extend(
                    format!("<person xmlns=\"{THREAD_NAMESPACE}\" displayName=").as_bytes(),
                );
                super::text::xstring_attribute(
                    &author.encode_utf16().collect::<Vec<_>>(),
                    &mut added,
                );
                added.extend(b" id=");
                attribute_value(&id, &mut added);
                added.extend(b" providerId=\"None\" userId=");
                super::text::xstring_attribute(
                    &author.encode_utf16().collect::<Vec<_>>(),
                    &mut added,
                );
                added.extend(b"/>");
            }
        }
        parts::put_part(
            package,
            out,
            &name,
            parts::append_root_before(&xml, &added, &["extLst"])?,
        );
        parts::ensure_content_type(package, out, &name, "application/vnd.ms-excel.person+xml")?;
        parts::ensure_relationship(package, out, workbook, PERSONS, &name)?;
    }
    for sheet in sheets
        .iter()
        .filter(|s| model.sheet_by_id(s.id()).is_some())
    {
        let notes = model
            .definitions()
            .review_notes(sheet.id())
            .iter()
            .filter(|n| !n.source.as_ref().is_some_and(ReviewSource::threaded))
            .collect::<Vec<_>>();
        let desired_positions = notes
            .iter()
            .map(|n| (n.at.row(), n.at.column()))
            .collect::<BTreeSet<_>>();
        let index = sheets.iter().position(|s| s.id() == sheet.id()).unwrap();
        let previous_positions = base
            .definitions()
            .review_notes(sheet.id())
            .iter()
            .filter(|n| !n.source.as_ref().is_some_and(ReviewSource::threaded))
            .filter_map(|n| {
                let (r, c) = (n.at.row(), n.at.column());
                if let Some(m) = &moves[index] {
                    m.area((r, c, r, c)).map(|a| (a.0, a.1))
                } else {
                    Some((r, c))
                }
            })
            .collect::<BTreeSet<_>>();
        let mut shape_moves = BTreeMap::new();
        let mut opened = BTreeMap::new();
        for old in base
            .definitions()
            .review_notes(sheet.id())
            .iter()
            .filter(|n| !n.source.as_ref().is_some_and(ReviewSource::threaded))
        {
            if let Some(new) = notes.iter().find(|n| identity_matches(old, n)) {
                let change = NoteBox {
                    shown: (new.shown != old.shown).then_some(new.shown),
                    // The box as it should stand; an edit of rows or columns may have moved the one in the file already.
                    frame: new.frame.clone().filter(|_| new.frame != old.frame).map(|frame| (frame.anchor(new.at), frame)),
                };
                if change.shown.is_some() || change.frame.is_some() {
                    opened.insert((new.at.row(), new.at.column()), change);
                }
                let (r, c) = (old.at.row(), old.at.column());
                let origin = if let Some(m) = &moves[index] {
                    m.area((r, c, r, c)).map(|a| (a.0, a.1))
                } else {
                    Some((r, c))
                };
                let Some(origin) = origin else {
                    return Err(SaveRefusal::InvalidPart{part:sheet.part().name().into(),detail:"The original box of a moved note was deleted by an axis edit (dc-971p)".into()});
                };
                if origin != (new.at.row(), new.at.column()) {
                    shape_moves.insert(origin, (new.at.row(), new.at.column()));
                }
            }
        }
        if !shape_moves.is_empty() && moves[index].is_some() {
            return Err(SaveRefusal::InvalidPart{part:sheet.part().name().into(),detail:"Note box permutations combined with row or column edits are not modelled (dc-971p); save and reopen between them".into()});
        }
        let previous_positions = previous_positions
            .into_iter()
            .map(|at| shape_moves.get(&at).copied().unwrap_or(at))
            .collect::<BTreeSet<_>>();
        if desired_positions != previous_positions || !shape_moves.is_empty() || !opened.is_empty() {
            let removed = previous_positions
                .difference(&desired_positions)
                .copied()
                .collect();
            finish_vml(
                package,
                workbook,
                sheet.part().name(),
                &notes,
                &removed,
                &shape_moves,
                &opened,
                out,
            )?;
        }
    }
    Ok(())
}
fn finish_vml(
    package: &Package,
    workbook: &str,
    sheet: &str,
    notes: &[&ReviewNote],
    removed: &BTreeSet<(u32, u32)>,
    moves: &BTreeMap<(u32, u32), (u32, u32)>,
    opened: &BTreeMap<(u32, u32), NoteBox>,
    out: &mut Changes,
) -> Result<(), SaveRefusal> {
    // A sheet has one legacy drawing: this save may have made it already, for the sheet's first control.
    let name = match related(package, sheet, "/vmlDrawing") {
        Some(name) => name,
        None => super::controls_new::current_drawing(package, sheet, out)?
            .unwrap_or_else(|| new_part(package, out, workbook, "drawings", "vml")),
    };
    let empty=b"<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"></xml>";
    let xml = parts::current_part(package, out, &name, empty)?;
    let xml = if moves.is_empty() {
        xml
    } else {
        let moved = move_note_shapes(&xml, moves)?;
        xml.with_bytes(moved)
    };
    let xml = if opened.is_empty() {
        xml
    } else {
        let shown = change_note_shapes(&xml, opened)?;
        xml.with_bytes(shown)
    };
    let mut shape_sources =
        super::reader::element_sources(&xml, |e| e.name.is(VML, "shape"))?.into_iter();
    let mut reader = Reader::new(&xml);
    let mut splice = Splice::new(xml.bytes());
    let mut positions = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut types = BTreeSet::new();
    // The drawing's first block of 1,024 identifiers.
    let mut block = 1u32;
    while let Some((event, span)) = reader.next()? {
        if let XmlEvent::Start(e) = event {
            if let Some(id) = e.attribute("id") {
                ids.insert(id.to_owned());
                if e.name.is(VML, "shapetype") {
                    types.insert(id.to_owned());
                }
            }
            // A control has its name in `id` and its number here.
            if let Some(number) = e.attributes.iter().find(|own| own.name.is(OFFICE, "spid")) {
                ids.insert(number.value.clone());
            }
            if e.name.is(OFFICE, "idmap")
                && let Some(first) = e.attribute("data").and_then(|blocks| blocks.split(',').next()?.trim().parse().ok())
            {
                block = first;
            }
            if e.name.is(VML, "shape") {
                let end = reader.element_end()?;
                let shape = XmlPart::new(
                    "note-shape.xml".into(),
                    shape_sources
                        .next()
                        .ok_or_else(|| reader.invalid("Missing note shape source"))?,
                    XmlLimits::default(),
                );
                let mut events = crate::load::Events::new(&shape);
                let mut note = false;
                let (mut row, mut col) = (None, None);
                while let Some(event) = events.next().map_err(|e| SaveRefusal::InvalidPart {
                    part: name.clone(),
                    detail: e.to_string(),
                })? {
                    if let XmlEvent::Start(e) = event {
                        if e.name.is(EXCEL, "ClientData") {
                            note = e.attribute("ObjectType") == Some("Note");
                        }
                        if note && (e.name.is(EXCEL, "Row") || e.name.is(EXCEL, "Column")) {
                            let text = events.text().map_err(|e| SaveRefusal::InvalidPart {
                                part: name.clone(),
                                detail: e.to_string(),
                            })?;
                            let value = text
                                .trim()
                                .parse::<u32>()
                                .ok()
                                .and_then(|n| n.checked_add(1));
                            if e.name.local == "Row" {
                                row = value;
                            } else {
                                col = value;
                            }
                        }
                    }
                }
                if note && let (Some(row), Some(col)) = (row, col) {
                    if notes
                        .iter()
                        .any(|n| n.at.row() == row && n.at.column() == col)
                    {
                        positions.insert((row, col));
                    } else if removed.contains(&(row, col)) {
                        splice.replace((span.0, end), &[]);
                    }
                }
            }
        }
    }
    let mut added = Vec::new();
    let type_id = if types.contains("_x0000_t202") {
        "_x0000_t202".to_owned()
    } else {
        let id = if !ids.contains("_x0000_t202") {
            "_x0000_t202".to_owned()
        } else {
            (1u32..)
                .map(|n| format!("_dna_note_type{n}"))
                .find(|id| !ids.contains(id))
                .expect("shape type")
        };
        added.extend(format!("<v:shapetype xmlns:v=\"{VML}\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"{id}\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>").as_bytes());
        id
    };
    for note in notes {
        if positions.insert((note.at.row(), note.at.column())) {
            let id = (block * 1024 + 1..)
                .map(|n| format!("_x0000_s{n}"))
                .find(|id| !ids.contains(id))
                .expect("shape identity");
            ids.insert(id.clone());
            let row = note.at.row() - 1;
            let col = note.at.column() - 1;
            let frame = note.frame.clone().unwrap_or_else(|| calc_doc_model::NoteFrame::unstated(note.at));
            let anchor = frame.anchor(note.at).map(|number| number.to_string()).join(", ");
            let fill = match frame.fill.as_deref() {
                Some("none") => "filled=\"f\"".to_owned(),
                fill => format!("fillcolor=\"#{}\"", fill.unwrap_or("ffffe1")),
            };
            added.extend(format!("<v:shape xmlns:v=\"{VML}\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"{EXCEL}\" id=\"{id}\" type=\"#{type_id}\" style=\"position:absolute;width:144pt;height:72pt;visibility:{}\" {fill} o:insetmode=\"auto\"><v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto{}\"><div style=\"text-align:left\"/></v:textbox><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor>{}<x:AutoFill>False</x:AutoFill><x:Row>{row}</x:Row><x:Column>{col}</x:Column>{}</x:ClientData></v:shape>",if note.shown{"visible"}else{"hidden"},if frame.auto_size{FITS_TEXT}else{""},if frame.locked{""}else{"<x:Locked>False</x:Locked>"},if note.shown{"<x:Visible/>"}else{""}).as_bytes());
        }
    }
    let current = xml.with_bytes(splice.finish());
    parts::put_part(package, out, &name, parts::append_root(&current, &added)?);
    parts::ensure_content_type(
        package,
        out,
        &name,
        "application/vnd.openxmlformats-officedocument.vmlDrawing",
    )?;
    let id = parts::ensure_relationship(package, out, sheet, VML_REL, &name)?;
    let xml = parts::current_part(
        package,
        out,
        sheet,
        super::sheets::read_sheet(package, sheet)?.bytes(),
    )?;
    let mut reader = Reader::new(&xml);
    let mut present = false;
    while let Some((event, _)) = reader.next()? {
        if let XmlEvent::Start(e) = event
            && e.name.is(MAIN_NAMESPACE, "legacyDrawing")
        {
            present = true;
        }
    }
    if !present {
        let body = format!(
            "<legacyDrawing xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL_ATTR}\" r:id=\"{id}\"/>"
        );
        parts::put_part(
            package,
            out,
            sheet,
            parts::worksheet_child(
                &xml,
                "legacyDrawing",
                body.as_bytes(),
                &[
                    "legacyDrawingHF",
                    "picture",
                    "oleObjects",
                    "controls",
                    "webPublishItems",
                    "tableParts",
                    "extLst",
                ],
            )?,
        );
    }
    Ok(())
}
/// The style of a text box whose shape fits its text.
const FITS_TEXT: &str = ";mso-fit-shape-to-text:t";
/// What a note's box in the file is changed to.
struct NoteBox {
    shown: Option<bool>,
    /// The numbers of its `x:Anchor`, and its fill and whether it fits its text.
    frame: Option<([u32; 8], calc_doc_model::NoteFrame)>,
}
/// Open or close the boxes of the notes at those cells, and give them their place and fill. The rest of each box stays.
fn change_note_shapes(
    xml: &XmlPart,
    changes: &BTreeMap<(u32, u32), NoteBox>,
) -> Result<Vec<u8>, SaveRefusal> {
    let source = xml.bytes();
    let mut reader = Reader::new(xml);
    let mut replacements: Vec<((usize, usize), Vec<u8>)> = Vec::new();
    // The start tag of the shape being read with its style, and that of its text box.
    let (mut shape, mut text_box) = (None, None);
    while let Some((event, span)) = reader.next()? {
        let XmlEvent::Start(e) = event else { continue };
        if e.name.is(VML, "shape") {
            shape = Some((span, e.attribute("style").unwrap_or_default().to_owned()));
            text_box = None;
            continue;
        }
        if e.name.is(VML, "textbox") {
            text_box = Some((span, e.attribute("style").unwrap_or_default().to_owned()));
            continue;
        }
        if !e.name.is(EXCEL, "ClientData") || e.attribute("ObjectType") != Some("Note") {
            continue;
        }
        let (mut row, mut column, mut anchor, mut lock, mut marks) = (None, None, None, None, Vec::new());
        let end = loop {
            match reader.expect()? {
                (XmlEvent::Start(e), at) if e.name.is(EXCEL, "Visible") => marks.push((at.0, reader.element_end()?)),
                (XmlEvent::Start(e), at) if e.name.is(EXCEL, "Anchor") => {
                    anchor = Some((at.0, reader.element_end()?));
                }
                (XmlEvent::Start(e), at) if e.name.is(EXCEL, "Locked") => lock = Some((at.0, reader.element_end()?)),
                (XmlEvent::Start(e), _) if e.name.is(EXCEL, "Row") || e.name.is(EXCEL, "Column") => {
                    let to = if e.name.local == "Row" { &mut row } else { &mut column };
                    loop {
                        match reader.expect()?.0 {
                            XmlEvent::Text(text) => *to = text.trim().parse::<u32>().ok().and_then(|n| n.checked_add(1)),
                            XmlEvent::Start(_) => return Err(reader.invalid("A note shape coordinate has nested content")),
                            XmlEvent::End(_) => break,
                        }
                    }
                }
                (XmlEvent::Start(_), _) => {
                    reader.element_end()?;
                }
                (XmlEvent::End(_), at) => break at.0,
                _ => {}
            }
        };
        let (Some(row), Some(column)) = (row, column) else { continue };
        let (Some(change), Some((tag_span, style))) = (changes.get(&(row, column)), shape.take()) else { continue };
        let tag = RawTag::parse(&source[tag_span.0..tag_span.1]);
        let mut attributes: Vec<(&str, Option<String>)> = Vec::new();
        if let Some(shown) = change.shown {
            let style: Vec<_> = without(&style, "visibility")
                .chain([if shown { "visibility:visible" } else { "visibility:hidden" }])
                .collect();
            attributes.push(("style", Some(style.join(";"))));
            replacements.extend(marks.into_iter().map(|mark| (mark, Vec::new())));
            if shown {
                replacements.push(((end, end), format!("<Visible xmlns=\"{EXCEL}\"/>").into_bytes()));
            }
        }
        if let Some((numbers, frame)) = &change.frame {
            match frame.fill.as_deref() {
                Some("none") => attributes.push(("filled", Some("f".into()))),
                Some(fill) => attributes.extend([("filled", None), ("fillcolor", Some(format!("#{}", fill.to_ascii_lowercase())))]),
                None => {}
            }
            let numbers = numbers.map(|number| number.to_string()).join(", ");
            let anchored = format!("<Anchor xmlns=\"{EXCEL}\">{numbers}</Anchor>").into_bytes();
            let stands = |span: &(usize, usize)| {
                let held = std::str::from_utf8(&source[span.0..span.1]).unwrap_or_default();
                let held = held.split_once('>').and_then(|(_, rest)| rest.split_once('<')).map_or("", |(text, _)| text);
                held.split(',').map(str::trim).eq(numbers.split(", "))
            };
            match anchor {
                Some(span) if stands(&span) => {}
                Some(span) => replacements.push((span, anchored)),
                None => replacements.push(((end, end), anchored)),
            }
            let open = if frame.locked { Vec::new() } else { format!("<Locked xmlns=\"{EXCEL}\">False</Locked>").into_bytes() };
            replacements.push((lock.unwrap_or((end, end)), open));
            if let Some((span, style)) = &text_box {
                let tag = RawTag::parse(&source[span.0..span.1]);
                let mut style: Vec<_> = without(style, "mso-fit-shape-to-text").collect();
                if frame.auto_size {
                    style.push(FITS_TEXT.trim_start_matches(';'));
                }
                replacements.push((*span, tag.rebuilt(&[("style", Some(&style.join(";")))], tag.is_empty())));
            }
        }
        let attributes: Vec<_> = attributes.iter().map(|(name, value)| (*name, value.as_deref())).collect();
        replacements.push((tag_span, tag.rebuilt(&attributes, tag.is_empty())));
    }
    replacements.sort_by_key(|(range, _)| *range);
    let mut splice = Splice::new(source);
    for (range, bytes) in replacements {
        splice.replace(range, &bytes);
    }
    Ok(splice.finish())
}
/// The parts of a VML style but the one called `name`.
fn without<'a>(style: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    style.split(';').filter(move |part| !part.trim().is_empty() && part.split(':').next().map(str::trim) != Some(name))
}
/// Coordinates and source text spans of an unambiguous legacy note shape. Keeping the source
/// spans lets row permutations preserve the original box, identity and all other shape fields.
struct NoteShape {
    at: (u32, u32),
    row: (usize, usize),
    column: (usize, usize),
    anchor: (usize, usize),
    corners: [u32; 8],
}
fn note_definition_end(reader: &mut Reader<'_>) -> Result<(), SaveRefusal> {
    let mut depth = 1usize;
    while depth > 0 {
        match reader.expect()?.0 {
            XmlEvent::Start(e) => {
                if e.name.is(VML, "shape")
                    || e.name.is(VML, "group")
                    || e.name.is(EXCEL, "ClientData")
                    || e.name.is(EXCEL, "Row")
                    || e.name.is(EXCEL, "Column")
                    || e.name.is(EXCEL, "Anchor")
                {
                    return Err(
                        reader.invalid("A note drawing definition contains a positional object")
                    );
                }
                depth += 1;
            }
            XmlEvent::End(_) => depth -= 1,
            XmlEvent::Text(_) => {}
        }
    }
    Ok(())
}
/// The boxes of the notes, and how many other objects the drawing holds: the controls of a sheet stand in the same one.
fn note_shapes(xml: &XmlPart) -> Result<(Vec<NoteShape>, usize), SaveRefusal> {
    let mut reader = Reader::new(xml);
    let (XmlEvent::Start(root), _) = reader.expect()? else {
        return Err(reader.invalid("Missing note drawing root"));
    };
    if root.name.local != "xml" || root.name.namespace.is_some() {
        return Err(reader.invalid("Unsupported note drawing root"));
    }
    let mut shapes = Vec::new();
    let mut others = 0;
    let mut ids = BTreeSet::new();
    let mut positions = BTreeSet::new();
    while let Some((event, _)) = reader.next()? {
        match event {
            XmlEvent::Start(e) if e.name.is(VML, "shapetype") => {
                if !e
                    .attribute("id")
                    .is_some_and(|id| !id.is_empty() && ids.insert(id.to_ascii_lowercase()))
                {
                    return Err(reader.invalid("Note drawing identities are missing or repeated"));
                }
                note_definition_end(&mut reader)?;
            }
            XmlEvent::Start(e)
                if e.name
                    .is("urn:schemas-microsoft-com:office:office", "shapelayout") =>
            {
                note_definition_end(&mut reader)?;
            }
            XmlEvent::Start(e) if e.name.is(VML, "shape") => {
                let id = e.attribute("id").unwrap_or_default().to_ascii_lowercase();
                let mut depth = 1usize;
                let (mut note, mut client, mut active_client, mut row, mut column, mut anchor) =
                    (false, false, false, None, None, None);
                while depth > 0 {
                    let (event, _) = reader.expect()?;
                    match event {
                        XmlEvent::Start(e)
                            if e.name.is(VML, "shape") || e.name.is(VML, "group") =>
                        {
                            return Err(
                                reader.invalid("Nested positional note shapes are unavailable")
                            );
                        }
                        XmlEvent::Start(e) if e.name.is(EXCEL, "ClientData") => {
                            if depth != 1 || client {
                                return Err(reader.invalid("The drawing contains ambiguous client data"));
                            }
                            client = true;
                            note = e.attribute("ObjectType") == Some("Note");
                            active_client = true;
                            depth += 1;
                        }
                        XmlEvent::Start(e)
                            if (note || !client)
                                && (e.name.is(EXCEL, "Row")
                                    || e.name.is(EXCEL, "Column")
                                    || e.name.is(EXCEL, "Anchor")) =>
                        {
                            if depth != 2 || !active_client {
                                return Err(reader
                                    .invalid("Note shape coordinates have an unsupported scope"));
                            }
                            let (XmlEvent::Text(text), text_span) = reader.expect()? else {
                                return Err(
                                    reader.invalid("A note shape coordinate is not plain text")
                                );
                            };
                            let (XmlEvent::End(end), _) = reader.expect()? else {
                                return Err(
                                    reader.invalid("A note shape coordinate has nested content")
                                );
                            };
                            if end != e.name {
                                return Err(reader.invalid("A note shape coordinate is not closed"));
                            }
                            match e.name.local.as_str() {
                                "Row" => {
                                    let value = text
                                        .trim()
                                        .parse::<u32>()
                                        .ok()
                                        .filter(|n| *n < calc_doc_model::value::MAX_ROWS)
                                        .ok_or_else(|| reader.invalid("Invalid note row"))?;
                                    if row.replace((value + 1, text_span)).is_some() {
                                        return Err(reader.invalid("Repeated note row"));
                                    }
                                }
                                "Column" => {
                                    let value = text
                                        .trim()
                                        .parse::<u32>()
                                        .ok()
                                        .filter(|n| *n < calc_doc_model::value::MAX_COLUMNS)
                                        .ok_or_else(|| reader.invalid("Invalid note column"))?;
                                    if column.replace((value + 1, text_span)).is_some() {
                                        return Err(reader.invalid("Repeated note column"));
                                    }
                                }
                                _ => {
                                    let values = text
                                        .split(',')
                                        .map(|n| n.trim().parse::<u32>())
                                        .collect::<Result<Vec<_>, _>>()
                                        .map_err(|_| reader.invalid("Invalid note anchor"))?;
                                    let corners: [u32; 8] = values.try_into().map_err(|_| {
                                        reader.invalid("A note anchor needs eight coordinates")
                                    })?;
                                    if [0, 4]
                                        .into_iter()
                                        .any(|i| corners[i] >= calc_doc_model::value::MAX_COLUMNS)
                                        || [2, 6]
                                            .into_iter()
                                            .any(|i| corners[i] >= calc_doc_model::value::MAX_ROWS)
                                        || corners[0] > corners[4]
                                        || corners[2] > corners[6]
                                    {
                                        return Err(
                                            reader.invalid("The note box is outside the grid")
                                        );
                                    }
                                    if anchor.replace((corners, text_span)).is_some() {
                                        return Err(reader.invalid("Repeated note anchor"));
                                    }
                                }
                            };
                        }
                        XmlEvent::Start(_) => depth += 1,
                        XmlEvent::End(e) => {
                            if depth == 2 && e.is(EXCEL, "ClientData") {
                                active_client = false;
                            }
                            depth -= 1;
                        }
                        XmlEvent::Text(_) => {}
                    }
                }
                if !note {
                    others += 1;
                    continue;
                }
                if id.is_empty() || !ids.insert(id) {
                    return Err(reader.invalid("Note shape identities are missing or repeated"));
                }
                let (Some((r, rs)), Some((c, cs)), Some((corners, span))) = (row, column, anchor)
                else {
                    return Err(
                        reader.invalid("A note shape has no complete cell and box coordinates")
                    );
                };
                if !positions.insert((r, c)) {
                    return Err(reader.invalid("Repeated note drawing positions"));
                }
                shapes.push(NoteShape {
                    at: (r, c),
                    row: rs,
                    column: cs,
                    anchor: span,
                    corners,
                });
            }
            XmlEvent::Start(_) => {
                reader.element_end()?;
                others += 1;
            }
            XmlEvent::End(_) => {
                reader.end()?;
                return Ok((shapes, others));
            }
            XmlEvent::Text(text) if !text.trim().is_empty() => {
                return Err(reader.invalid("Unexpected text in the note drawing"));
            }
            _ => {}
        }
    }
    Err(reader.invalid("The note drawing is not closed"))
}
fn move_note_shapes(
    xml: &XmlPart,
    moves: &BTreeMap<(u32, u32), (u32, u32)>,
) -> Result<Vec<u8>, SaveRefusal> {
    let (shapes, _) = note_shapes(xml)?;
    let mut found = BTreeSet::new();
    let mut destinations = BTreeSet::new();
    for shape in &shapes {
        if !destinations.insert(moves.get(&shape.at).copied().unwrap_or(shape.at)) {
            return Err(SaveRefusal::InvalidPart {
                part: xml.name().into(),
                detail: "Moving note boxes would duplicate a drawing position (dc-971p)".into(),
            });
        }
    }
    let mut replacements = Vec::new();
    for shape in shapes {
        let Some(&(row, column)) = moves.get(&shape.at) else {
            continue;
        };
        found.insert(shape.at);
        let delta_row = i64::from(row) - i64::from(shape.at.0);
        let delta_col = i64::from(column) - i64::from(shape.at.1);
        let mut corners = shape.corners;
        for index in [0, 2, 4, 6] {
            let value = i64::from(corners[index])
                + if index == 0 || index == 4 {
                    delta_col
                } else {
                    delta_row
                };
            let limit = if index == 0 || index == 4 {
                calc_doc_model::value::MAX_COLUMNS
            } else {
                calc_doc_model::value::MAX_ROWS
            };
            // A box that began above its cell stays on the worksheet when the note goes to the first row.
            let value = value.max(0);
            if value >= i64::from(limit) {
                return Err(SaveRefusal::InvalidPart {
                    part: xml.name().into(),
                    detail:
                        "Moving the original note box outside the grid is unavailable (dc-971p)"
                            .into(),
                });
            }
            corners[index] = value as u32;
        }
        if row != shape.at.0 {
            replacements.push((shape.row, (row - 1).to_string().into_bytes()));
        }
        if column != shape.at.1 {
            replacements.push((shape.column, (column - 1).to_string().into_bytes()));
        }
        if corners != shape.corners {
            replacements.push((
                shape.anchor,
                corners
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
                    .into_bytes(),
            ));
        }
    }
    if moves.keys().any(|at| !found.contains(at)) {
        return Err(SaveRefusal::InvalidPart{part:xml.name().into(),detail:"An original note box is unavailable; sorting cannot replace it with a default (dc-971p)".into()});
    }
    // VML ClientData fields may appear in any source order. Splice consumes source bytes
    // monotonically, so order all replacements by byte position after validating every shape.
    replacements.sort_by_key(|(range, _)| range.0);
    let mut splice = Splice::new(xml.bytes());
    for (range, bytes) in replacements {
        splice.replace(range, &bytes);
    }
    Ok(splice.finish())
}
/// Whether every note has its box and the boxes can move from `before` to `after`. Gives how many other objects the
/// drawing holds.
pub(crate) fn check_note_shapes(
    xml: &XmlPart,
    before: &[ReviewNote],
    after: &[ReviewNote],
) -> Result<usize, SaveRefusal> {
    let (shapes, others) = note_shapes(xml)?;
    let originals = before
        .iter()
        .filter(|n| !n.source.as_ref().is_some_and(ReviewSource::threaded))
        .collect::<Vec<_>>();
    let positions = originals
        .iter()
        .map(|n| (n.at.row(), n.at.column()))
        .collect::<BTreeSet<_>>();
    if positions.len() != originals.len() || positions != shapes.iter().map(|s| s.at).collect() {
        return Err(SaveRefusal::InvalidPart {
            part: xml.name().into(),
            detail: "Original notes and their boxes do not have one complete identity (dc-971p)"
                .into(),
        });
    }
    let mut moves = BTreeMap::new();
    for old in originals {
        if let Some(new) = after.iter().find(|n| identity_matches(old, n))
            && old.at != new.at
        {
            moves.insert(
                (old.at.row(), old.at.column()),
                (new.at.row(), new.at.column()),
            );
        }
    }
    move_note_shapes(xml, &moves)?;
    Ok(others)
}

const HYPERLINK_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";

/// Validate link edits through the same worksheet and relationship writers used by Save.
pub(crate) fn check_links(
    package: &crate::opc::Package,
    original: &XmlPart,
    before: &[calc_doc_model::ReviewLink],
    links: &[calc_doc_model::ReviewLink],
) -> Result<(), SaveRefusal> {
    rewrite_links(package, &mut Changes::default(), original, original, before, links).map(|_| ())
}

/// Retain loaded hyperlink tags and write new placements or destinations.
pub(super) fn rewrite_links(
    package: &crate::opc::Package,
    out: &mut Changes,
    original: &XmlPart,
    current: &XmlPart,
    before: &[calc_doc_model::ReviewLink],
    links: &[calc_doc_model::ReviewLink],
) -> Result<Vec<u8>, SaveRefusal> {
    use crate::load::manifest::tree;
    let invalid = || SaveRefusal::InvalidPart {
        part: original.name().into(),
        detail: "The hyperlink fields cannot be written (dc-s2xup)".into(),
    };
    let root = tree(original).map_err(|_| invalid())?;
    let containers = root
        .children
        .iter()
        .filter(|n| n.element.name.is(MAIN_NAMESPACE, "hyperlinks"))
        .collect::<Vec<_>>();
    if containers.len() > 1 || links.len() > 10000 {
        return Err(invalid());
    }
    let nodes = containers
        .first()
        .map(|n| n.children.as_slice())
        .unwrap_or(&[]);
    if containers
        .first()
        .is_some_and(|n| !n.element.attributes.is_empty() || n.text)
        || nodes.len() != before.len()
    {
        return Err(invalid());
    }
    for (index, node) in nodes.iter().enumerate() {
        if !node.element.name.is(MAIN_NAMESPACE, "hyperlink")
            || !node.children.is_empty()
            || node.text
            || node.element.attributes.iter().any(|a| {
                !(a.name.is(REL_ATTR, "id")
                    || a.name.is("http://schemas.microsoft.com/office/spreadsheetml/2014/revision", "uid")
                    || a.name.namespace.is_none()
                        && matches!(
                            a.name.local.as_str(),
                            "ref" | "location" | "display" | "tooltip"
                        ))
            })
            || before[index].source != Some(index as u32)
            || node
                .element
                .attributes
                .iter()
                .any(|a| a.name.is(REL_ATTR, "id"))
                && before[index].target.is_none()
            || before[index].target.is_none() && before[index].location.is_none()
        {
            return Err(invalid());
        }
    }
    let fragments =
        super::reader::element_sources(original, |e| e.name.is(MAIN_NAMESPACE, "hyperlink"))?;
    if fragments.len() != nodes.len() {
        return Err(invalid());
    }
    let mut body = Vec::new();
    for link in links {
        let label = |at: CellKey| {
            format!(
                "{}{}",
                crate::load::address::column_letters(at.column()),
                at.row()
            )
        };
        let area = if link.area.first() == link.area.last() {
            label(link.area.first())
        } else {
            format!("{}:{}", label(link.area.first()), label(link.area.last()))
        };
        let Some(index) = link.source.map(|source| source as usize) else {
            let location = link.location.as_deref().filter(|value| !value.trim().is_empty());
            let address = link.target.as_deref();
            if address.is_none() && location.is_none() {
                return Err(invalid());
            }
            body.extend_from_slice(b"<hyperlink");
            if let Some(address) = address {
                if address.trim().is_empty() || address.chars().any(char::is_control) {
                    return Err(invalid());
                }
                let id = parts::ensure_external_relationship(
                    package, out, original.name(), HYPERLINK_REL, address,
                )?;
                body.extend_from_slice(b" xmlns:r=");
                attribute_value(REL_ATTR, &mut body);
                body.extend_from_slice(b" r:id=");
                attribute_value(&id, &mut body);
            }
            for (name, value) in [
                ("ref", Some(area.as_str())),
                ("location", location),
                ("display", link.display.as_deref()),
                ("tooltip", link.tooltip.as_deref()),
            ] {
                if let Some(value) = value {
                    body.push(b' ');
                    body.extend_from_slice(name.as_bytes());
                    body.push(b'=');
                    xstring_attribute(&value.encode_utf16().collect::<Vec<_>>(), &mut body);
                }
            }
            body.extend_from_slice(b"/>");
            continue;
        };
        let source = before.get(index).ok_or_else(invalid)?;
        let mut expected = source.clone();
        expected.area = link.area;
        if &expected != link || source.area.sheet() != link.area.sheet() {
            return Err(invalid());
        }
        let bytes = &fragments[index];
        let x = XmlPart::new("hyperlink-source".into(), bytes.clone(), Default::default());
        let node = tree(&x).map_err(|_| invalid())?;
        let tag = RawTag::parse(&x.bytes()[node.start_tag.0..node.start_tag.1]);
        body.extend(tag.rebuilt(&[("ref", Some(&area))], tag.is_empty()));
        body.extend_from_slice(&x.bytes()[node.start_tag.1..node.end_tag.1]);
    }
    let mut replacement = Vec::new();
    if !body.is_empty() {
        replacement
            .extend_from_slice(format!("<hyperlinks xmlns=\"{MAIN_NAMESPACE}\">").as_bytes());
        replacement.extend(body);
        replacement.extend_from_slice(b"</hyperlinks>");
    }
    let root = tree(current).map_err(|_| invalid())?;
    let existing = root
        .children
        .iter()
        .filter(|n| n.element.name.is(MAIN_NAMESPACE, "hyperlinks"))
        .collect::<Vec<_>>();
    if existing.len() > 1 {
        return Err(invalid());
    }
    let mut out = Splice::new(current.bytes());
    if let Some(node) = existing.first() {
        out.replace(node.whole(), &replacement);
    } else if !replacement.is_empty() {
        let position = root
            .children
            .iter()
            .find(|n| {
                n.element.name.namespace.as_deref() == Some(MAIN_NAMESPACE)
                    && matches!(
                        n.element.name.local.as_str(),
                        "printOptions"
                            | "pageMargins"
                            | "pageSetup"
                            | "headerFooter"
                            | "rowBreaks"
                            | "colBreaks"
                            | "customProperties"
                            | "cellWatches"
                            | "ignoredErrors"
                            | "smartTags"
                            | "drawing"
                            | "legacyDrawing"
                            | "legacyDrawingHF"
                            | "picture"
                            | "oleObjects"
                            | "controls"
                            | "webPublishItems"
                            | "tableParts"
                            | "extLst"
                    )
            })
            .map(|n| n.start_tag.0)
            .unwrap_or(root.end_tag.0);
        out.replace((position, position), &replacement);
    }
    Ok(out.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_sei2d__opening_a_note_changes_its_box_alone() {
        let part = |first: (&str, &str), second: (&str, &str)| {
            let shape = |id: u32, (state, mark): (&str, &str)| {
                format!(
                    "<v:shape id=\"s{id}\" style='position:absolute;width:108pt;{state}' o:insetmode=\"auto\"><v:fill/><x:ClientData ObjectType=\"Note\"><x:Anchor>1, 2, 3, 4</x:Anchor><x:Row>{id}</x:Row><x:Column>0</x:Column>{mark}</x:ClientData></v:shape>"
                )
            };
            let text = format!(
                "<xml xmlns:v=\"{VML}\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"{EXCEL}\">{}{}</xml>",
                shape(1, first),
                shape(2, second)
            );
            XmlPart::from_bytes("xl/drawings/vmlDrawing1.vml", text.into_bytes())
        };
        let (closed, open) = (("visibility:hidden", ""), ("visibility:visible", "<x:Visible/>"));
        let text = |bytes: Vec<u8>| {
            let text = String::from_utf8(bytes).unwrap();
            text.replace(&format!("<Visible xmlns=\"{EXCEL}\"/>"), "<x:Visible/>").replace('"', "'")
        };
        let expected = |part: XmlPart| text(part.bytes().to_vec());
        let opened = change_note_shapes(&part(closed, closed), &BTreeMap::from([((2, 1), NoteBox { shown: Some(true), frame: None })])).unwrap();
        assert_eq!(text(opened), expected(part(open, closed)));
        let shut = change_note_shapes(&part(open, open), &BTreeMap::from([((3, 1), NoteBox { shown: Some(false), frame: None })])).unwrap();
        assert_eq!(text(shut), expected(part(open, closed)));
    }

    /// The place, fill and fit of a box that came with the file; the note beside it stays as it was.
    #[test]
    fn a_note_box_is_placed_and_filled() {
        let shape = |anchor: &str, fill: &str, fits: &str| {
            format!(
                "<v:shape id='s1' {fill} style='visibility:hidden'><v:fill/><v:textbox style='mso-direction-alt:auto{fits}'><div/></v:textbox><x:ClientData ObjectType='Note'>{anchor}<x:Row>1</x:Row><x:Column>0</x:Column></x:ClientData></v:shape>"
            )
        };
        let old = shape("<x:Anchor>1, 2, 3, 4, 5, 6, 7, 8</x:Anchor>", "filled='f'", "");
        let xml = format!(
            "<xml xmlns:v='{VML}' xmlns:o='urn:schemas-microsoft-com:office:office' xmlns:x='{EXCEL}'>{old}{}</xml>",
            old.replace("<x:Row>1<", "<x:Row>2<")
        );
        let part = XmlPart::from_bytes("xl/drawings/vmlDrawing1.vml", xml.clone().into_bytes());
        let numbers = [2, 0, 1, 0, 4, 0, 5, 0];
        let at = calc_doc_model::value::CellKey::new(calc_doc_model::value::SheetId::from_parts(0, 0), 2, 1).unwrap();
        let mut frame = calc_doc_model::NoteFrame::of_anchor(at, numbers, Some("FF8000".into()));
        frame.auto_size = true;
        frame.locked = false;
        let changes = BTreeMap::from([((2, 1), NoteBox { shown: None, frame: Some((numbers, frame)) })]);
        let text = String::from_utf8(change_note_shapes(&part, &changes).unwrap()).unwrap().replace('"', "'");
        assert!(text.contains(&format!("<Anchor xmlns='{EXCEL}'>2, 0, 1, 0, 4, 0, 5, 0</Anchor>")), "{text}");
        assert!(text.contains("fillcolor='#ff8000'") && text.contains("mso-fit-shape-to-text:t"), "{text}");
        assert_eq!(text.matches(&format!("<Locked xmlns='{EXCEL}'>False</Locked>")).count(), 1, "{text}");
        assert_eq!(text.matches("filled='f'").count(), 1, "{text}");
        assert_eq!(text.matches("1, 2, 3, 4, 5, 6, 7, 8").count(), 1, "{text}");
    }
}
