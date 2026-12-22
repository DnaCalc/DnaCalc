//! Write a worksheet's `sheetProtection` (ECMA-376 18.3.1.85) as a macro's `Worksheet.Protect` set it (dc-9b7zd).
//! The attributes and their order are Excel's own (ww24 g/case10): the password hash first, then `sheet`, `objects`,
//! `scenarios` (each only when set), then the commands the protection allows, written `0`.
use super::{
    SaveRefusal, SheetProtectionSave,
    reader::Reader,
    text::{RawTag, Splice},
};
use crate::{
    load::MAIN_NAMESPACE,
    xml::{XmlEvent, XmlPart},
};

/// The allowed-command attributes in `FileProtection::allow` order.
const COMMANDS: [&str; 11] = [
    "formatCells", "formatColumns", "formatRows", "insertColumns", "insertRows", "insertHyperlinks", "deleteColumns",
    "deleteRows", "sort", "autoFilter", "pivotTables",
];

fn element(prefix: &str, protection: &SheetProtectionSave) -> Vec<u8> {
    let file = &protection.file;
    let mut out = format!("<{prefix}sheetProtection");
    let password = &file.password;
    if !password.legacy.is_empty() {
        out += &format!(" password=\"{}\"", password.legacy);
    }
    if !password.hash.is_empty() {
        out += &format!(
            " algorithmName=\"{}\" hashValue=\"{}\" saltValue=\"{}\" spinCount=\"{}\"",
            password.algorithm, password.hash, password.salt, password.spin_count
        );
    }
    for (name, on) in [("sheet", protection.contents), ("objects", file.objects), ("scenarios", file.scenarios)] {
        if on {
            out += &format!(" {name}=\"1\"");
        }
    }
    for (name, allowed) in COMMANDS.iter().zip(file.allow) {
        if allowed {
            out += &format!(" {name}=\"0\"");
        }
    }
    for (name, refused) in ["selectLockedCells", "selectUnlockedCells"].iter().zip(file.no_select) {
        if refused {
            out += &format!(" {name}=\"1\"");
        }
    }
    out += "/>";
    out.into_bytes()
}

/// `xml` with its `sheetProtection` replaced by `protection`, or removed when `None`.
pub(super) fn rewrite(xml: &XmlPart, protection: Option<&SheetProtectionSave>) -> Result<Vec<u8>, SaveRefusal> {
    let mut r = Reader::new(xml);
    let (_, root) = r.root("worksheet")?;
    let tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
    let prefix = String::from_utf8_lossy(tag.prefix()).into_owned();
    let after = super::page_setup::rank("worksheet", "sheetProtection");
    // The byte range of the old element, and where a new one goes when there is none.
    let (mut old, mut insert_at) = (None, None);
    let closing = loop {
        match r.expect()? {
            (XmlEvent::Start(e), span) => {
                let end = r.element_end()?;
                if e.name.is(MAIN_NAMESPACE, "sheetProtection") {
                    old = Some((span.0, end));
                } else if insert_at.is_none()
                    && e.name.namespace.as_deref() == Some(MAIN_NAMESPACE)
                    && super::page_setup::rank("worksheet", &e.name.local) > after
                {
                    insert_at = Some(span.0);
                }
            }
            (XmlEvent::Text(_), _) => {}
            (XmlEvent::End(_), (closing, _)) => break closing,
        }
    };
    let bytes = xml.bytes();
    let mut out = Vec::with_capacity(bytes.len() + 128);
    match (old, protection) {
        (Some((start, end)), replacement) => {
            out.extend_from_slice(&bytes[..start]);
            if let Some(protection) = replacement {
                out.extend(element(&prefix, protection));
            }
            out.extend_from_slice(&bytes[end..]);
        }
        (None, Some(protection)) => {
            let at = insert_at.unwrap_or(closing);
            out.extend_from_slice(&bytes[..at]);
            out.extend(element(&prefix, protection));
            out.extend_from_slice(&bytes[at..]);
        }
        (None, None) => out.extend_from_slice(bytes),
    }
    Ok(out)
}

/// The workbook part `xml` with its `workbookProtection` set to `protection`, or removed when `None`. The attributes
/// of a shared workbook's revision protection stay.
pub(super) fn rewrite_workbook(xml: &XmlPart, protection: Option<&crate::BookProtection>) -> Result<Vec<u8>, SaveRefusal> {
    let spin = protection.map_or_else(String::new, |protection| protection.password.spin_count.to_string());
    let given = |value: fn(&crate::BookProtection) -> &str| protection.map(value).filter(|value| !value.is_empty());
    let on = |flag: fn(&crate::BookProtection) -> bool| protection.is_some_and(flag).then_some("1");
    let hashed = given(|p| &p.password.hash);
    let changes = [
        ("workbookPassword", given(|p| &p.password.legacy)),
        ("workbookPasswordCharacterSet", None),
        ("workbookAlgorithmName", given(|p| &p.password.algorithm).filter(|_| hashed.is_some())),
        ("workbookHashValue", hashed),
        ("workbookSaltValue", given(|p| &p.password.salt).filter(|_| hashed.is_some())),
        ("workbookSpinCount", hashed.is_some().then_some(&*spin)),
        ("lockStructure", on(|p| p.structure)),
        ("lockWindows", on(|p| p.windows)),
    ];
    let mut r = Reader::new(xml);
    let (_, root) = r.root("workbook")?;
    let tag = RawTag::parse(&xml.bytes()[root.0..root.1]);
    let prefix = String::from_utf8_lossy(tag.prefix());
    let mut splice = Splice::new(xml.bytes());
    loop {
        match r.expect()? {
            (XmlEvent::Start(e), span) if e.name.is(MAIN_NAMESPACE, "workbookProtection") => {
                let end = r.element_end()?;
                let revisions = e.attribute("lockRevision").is_some()
                    || e.attribute("revisionsPassword").is_some()
                    || e.attribute("revisionsHashValue").is_some();
                let new = if protection.is_some() || revisions {
                    RawTag::parse(&xml.bytes()[span.0..span.1]).rebuilt(&changes, true)
                } else {
                    Vec::new()
                };
                splice.replace((span.0, end), &new);
                return Ok(splice.finish());
            }
            (XmlEvent::Start(e), span)
                if e.name.is(MAIN_NAMESPACE, "bookViews") || e.name.is(MAIN_NAMESPACE, "sheets") =>
            {
                if protection.is_some() {
                    let empty = format!("<{prefix}workbookProtection/>");
                    splice.replace((span.0, span.0), &RawTag::parse(empty.as_bytes()).rebuilt(&changes, true));
                }
                return Ok(splice.finish());
            }
            (XmlEvent::Start(_), _) => {
                r.element_end()?;
            }
            (XmlEvent::Text(_), _) => {}
            (XmlEvent::End(_), _) => return Err(super::panes::refusal("A workbook has no sheets")),
        }
    }
}
