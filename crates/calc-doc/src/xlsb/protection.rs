//! Protection in binary parts (dc-snz.14): the records that hold it, read as the attributes an XML part has and written
//! from what a session set. A password's hash passes unchanged in both directions.
//!
//! A hash in the modern form lies in an "Iso" record of its own, right before the plain record, whose 16-bit verifier is
//! then 0 (MS-XLSB 2.4.312, 2.4.345, 2.4.679, 2.4.765, 2.4.793).
use super::records::{Cursor, Malformed, Read, text};
use super::write::{header, spans};
use crate::{BookProtection, DisplayObjects, EditRange, PasswordHash, save::SheetProtectionSave};

pub(super) const BOOK: u16 = 534;
pub(super) const SHEET: u16 = 535;
pub(super) const RANGE: u16 = 536;
pub(super) const BOOK_ISO: u16 = 677;
pub(super) const SHEET_ISO: u16 = 678;
pub(super) const RANGE_ISO: u16 = 680;
const RANGE14: u16 = 1103;
const RANGE_ISO14: u16 = 1104;
const WORKBOOK_PROPERTIES: u16 = 153;
const BEGIN_BOOK_VIEWS: u16 = 135;
const BEGIN_SHEETS: u16 = 143;
const END_SHEET_DATA: u16 = 146;
const SHEET_CALCULATION: u16 = 663;

/// Excel's limit for a range's areas in the ordinary record; more need a future record.
const MANY_AREAS: usize = 8192;

/// The options of BrtSheetProtection after fLocked, in their order; each says what stays allowed. With the attribute's
/// value when it is absent.
const OPTIONS: [(&str, bool); 15] = [
    ("objects", false),
    ("scenarios", false),
    ("formatCells", true),
    ("formatColumns", true),
    ("formatRows", true),
    ("insertColumns", true),
    ("insertRows", true),
    ("insertHyperlinks", true),
    ("deleteColumns", true),
    ("deleteRows", true),
    ("selectLockedCells", false),
    ("sort", true),
    ("autoFilter", true),
    ("pivotTables", true),
    ("selectUnlockedCells", false),
];

type Attributes = Vec<(&'static str, String)>;

/// A 16-bit verifier as an attribute holds it; none for 0.
pub(super) fn legacy(verifier: u16) -> String {
    if verifier == 0 { String::new() } else { format!("{verifier:04X}") }
}

/// An IsoPasswordData (2.5.80) with its spin count.
pub(super) fn password(c: &mut Cursor<'_>, spin_count: u32) -> Read<PasswordHash> {
    let mut bytes = || {
        let size = c.u32("IsoPasswordData")? as usize;
        c.bytes(size, "IsoPasswordData").map(crate::password::encode)
    };
    let (hash, salt) = (bytes()?, bytes()?);
    let algorithm = c.nullable_wide("IsoPasswordData")?.map(|units| text(&units)).unwrap_or_default();
    Ok(PasswordHash { algorithm, hash, salt, spin_count, legacy: String::new() })
}

/// The hash of an "Iso" record that starts with the spin count and `skipped` other bytes.
pub(super) fn password_after(c: &mut Cursor<'_>, skipped: usize) -> Read<PasswordHash> {
    let spin_count = c.u32("a password's record")?;
    c.skip(skipped, "a password's record")?;
    password(c, spin_count)
}

/// The password attributes of `sheetProtection`, `protectedRange` and `fileSharing`; `legacy` names the short hash's.
pub(super) fn password_attributes(password: &PasswordHash, legacy: &'static str) -> Attributes {
    let mut out = Vec::new();
    if !password.legacy.is_empty() {
        out.push((legacy, password.legacy.clone()));
    }
    if !password.hash.is_empty() {
        out.extend([
            ("algorithmName", password.algorithm.clone()),
            ("hashValue", password.hash.clone()),
            ("saltValue", password.salt.clone()),
            ("spinCount", password.spin_count.to_string()),
        ]);
    }
    out
}

/// The attributes of `sheetProtection` from BrtSheetProtection (2.4.792) and the hash of the record before it; none for
/// the record of a sheet without protection, which Excel always writes. The objects can be protected without the cells
/// (Excel, 25 Dec 2026), although 2.4.792 calls the options undefined there.
pub(super) fn sheet_attributes(c: &mut Cursor<'_>, before: Option<PasswordHash>) -> Read<Option<Attributes>> {
    const WHAT: &str = "BrtSheetProtection";
    let verifier = legacy(c.u16(WHAT)?);
    let contents = c.u32(WHAT)? != 0;
    let held = before.unwrap_or_else(|| PasswordHash { legacy: verifier, ..PasswordHash::default() });
    let mut out = password_attributes(&held, "password");
    if contents {
        out.push(("sheet", "1".into()));
    }
    for (name, absent) in OPTIONS {
        let refused = c.u32(WHAT)? == 0;
        if refused != absent {
            out.push((name, u8::from(refused).to_string()));
        }
    }
    Ok(Some(out).filter(|out| !out.is_empty()))
}

/// The attributes of `workbookProtection` from BrtBookProtection (2.4.311) and the hashes, the workbook's and the
/// revisions', of the record before it.
pub(super) fn book_attributes(c: &mut Cursor<'_>, before: Option<(PasswordHash, PasswordHash)>) -> Read<Attributes> {
    const WHAT: &str = "BrtBookProtection";
    let (book, revisions, flags) = (c.u16(WHAT)?, c.u16(WHAT)?, c.u16(WHAT)?);
    let plain = |verifier| PasswordHash { legacy: legacy(verifier), ..PasswordHash::default() };
    let (book, revisions) = before.unwrap_or_else(|| (plain(book), plain(revisions)));
    let mut out = Vec::new();
    for (held, names) in [
        (book, ["workbookPassword", "workbookAlgorithmName", "workbookHashValue", "workbookSaltValue", "workbookSpinCount"]),
        (revisions, ["revisionsPassword", "revisionsAlgorithmName", "revisionsHashValue", "revisionsSaltValue", "revisionsSpinCount"]),
    ] {
        if !held.legacy.is_empty() {
            out.push((names[0], held.legacy));
        }
        if !held.hash.is_empty() {
            out.extend([
                (names[1], held.algorithm),
                (names[2], held.hash),
                (names[3], held.salt),
                (names[4], held.spin_count.to_string()),
            ]);
        }
    }
    for (bit, name) in [(0, "lockStructure"), (1, "lockWindows"), (2, "lockRevision")] {
        if flags & (1 << bit) != 0 {
            out.push((name, "1".into()));
        }
    }
    Ok(out)
}

/// The two hashes of BrtBookProtectionIso (2.4.312).
pub(super) fn book_passwords(c: &mut Cursor<'_>) -> Read<(PasswordHash, PasswordHash)> {
    const WHAT: &str = "BrtBookProtectionIso";
    let (book, revisions) = (c.u32(WHAT)?, c.u32(WHAT)?);
    c.skip(2, WHAT)?;
    Ok((password(c, book)?, password(c, revisions)?))
}

/// The hash of BrtRangeProtectionIso (2.4.765): after the areas, the title and the security descriptor.
pub(super) fn range_password(c: &mut Cursor<'_>) -> Read<PasswordHash> {
    const WHAT: &str = "BrtRangeProtectionIso";
    let spin_count = c.u32(WHAT)?;
    super::sheet::sqref(c, WHAT)?;
    c.wide(WHAT)?;
    let size = c.u32(WHAT)? as usize;
    c.skip(size, WHAT)?;
    password(c, spin_count)
}

/// The attributes of `protectedRange` from BrtRangeProtection (2.4.763) and the hash of the record before it.
pub(super) fn range_attributes(c: &mut Cursor<'_>, before: Option<PasswordHash>) -> Read<Attributes> {
    const WHAT: &str = "BrtRangeProtection";
    let verifier = legacy(c.u16(WHAT)?);
    let held = before.unwrap_or_else(|| PasswordHash { legacy: verifier, ..PasswordHash::default() });
    let mut out = password_attributes(&held, "password");
    let (_, areas) = super::sheet::sqref(c, WHAT)?;
    out.push(("sqref", areas));
    out.push(("name", text(&c.wide(WHAT)?)));
    let size = c.u32(WHAT)? as usize;
    if size > 0 {
        let users = super::security::to_text(c.bytes(size, WHAT)?)
            .ok_or_else(|| Malformed("a security descriptor of a range that cannot be read".into()))?;
        out.push(("securityDescriptor", users));
    }
    Ok(out)
}

pub(super) fn record(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut out = header(kind, body.len());
    out.extend_from_slice(body);
    out
}

fn put_text(out: &mut Vec<u8>, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    out.extend((units.len() as u32).to_le_bytes());
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
}

/// An IsoPasswordData; empty for no hash.
fn put_password(out: &mut Vec<u8>, password: &PasswordHash) -> Result<(), String> {
    if password.hash.is_empty() {
        out.extend([0u8; 8]);
        out.extend(u32::MAX.to_le_bytes());
        return Ok(());
    }
    for value in [&password.hash, &password.salt] {
        // A text that doesn't come back the same would change the password.
        let bytes = crate::password::decode(value)
            .filter(|bytes| crate::password::encode(bytes) == **value)
            .ok_or("a password hash that is not base64")?;
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(bytes);
    }
    put_text(out, &password.algorithm);
    Ok(())
}

/// The 16-bit verifier a plain record holds: 0 beside a modern hash.
fn verifier(password: &PasswordHash) -> Result<u16, String> {
    if password.legacy.is_empty() || !password.hash.is_empty() {
        return Ok(0);
    }
    u16::from_str_radix(&password.legacy, 16).map_err(|_| "a short password hash that is not a number".into())
}

/// A record of protection, after the "Iso" one of a password with a modern hash. Both hold `fields`.
fn protected(kinds: [u16; 2], password: &PasswordHash, fields: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    if !password.hash.is_empty() {
        let mut body = password.spin_count.to_le_bytes().to_vec();
        body.extend_from_slice(fields);
        put_password(&mut body, password)?;
        out = record(kinds[0], &body);
    }
    let mut body = verifier(password)?.to_le_bytes().to_vec();
    body.extend_from_slice(fields);
    out.extend(record(kinds[1], &body));
    Ok(out)
}

/// The records of a sheet's protection. For a sheet without any, the record Excel writes in every sheet.
fn sheet_records(protection: Option<&SheetProtectionSave>) -> Result<Vec<u8>, String> {
    let mut allowed = [false; 15];
    let (mut contents, mut password) = (false, PasswordHash::default());
    // Objects, scenarios and both kinds of selection.
    let open = [0, 1, 10, 14];
    match protection {
        None => open.iter().for_each(|&option| allowed[option] = true),
        Some(SheetProtectionSave { contents: own, file }) => {
            (contents, password) = (*own, file.password.clone());
            for (option, refused) in open.into_iter().zip([file.objects, file.scenarios, file.no_select[0], file.no_select[1]]) {
                allowed[option] = !refused;
            }
            let commands = (0..15).filter(|option| !open.contains(option));
            commands.zip(file.allow).for_each(|(option, own)| allowed[option] = own);
        }
    }
    let fields: Vec<u8> = [contents].iter().chain(&allowed).flat_map(|&on| u32::from(on).to_le_bytes()).collect();
    protected([SHEET_ISO, SHEET], &password, &fields)
}

fn range_records(range: &EditRange) -> Result<Vec<u8>, String> {
    if range.areas.is_empty() || range.areas.len() >= MANY_AREAS {
        return Err(format!("a range of {} areas that may be edited", range.areas.len()));
    }
    let mut fields = (range.areas.len() as u32).to_le_bytes().to_vec();
    for area in &range.areas {
        let (first, last) = (area.first(), area.last());
        for edge in [first.row(), last.row(), first.column(), last.column()] {
            fields.extend((edge - 1).to_le_bytes());
        }
    }
    put_text(&mut fields, &range.name);
    let users = match &range.security {
        None => Vec::new(),
        Some(text) => super::security::from_text(text).ok_or("a security descriptor this program cannot write")?,
    };
    fields.extend((users.len() as u32).to_le_bytes());
    fields.extend(users);
    protected([RANGE_ISO, RANGE], &range.password, &fields)
}

/// `part` without its records of `kinds`, and `new` where the first of them was, else after the last of `after`.
fn replaced(part: &[u8], kinds: &[u16], after: &[u16], new: &[u8]) -> Result<Vec<u8>, String> {
    let spans = spans(part)?;
    let at = spans
        .iter()
        .find(|span| kinds.contains(&span.kind))
        .map(|span| span.start)
        .or_else(|| spans.iter().rfind(|span| after.contains(&span.kind)).map(|span| span.end))
        .ok_or("a part without the records that protection follows")?;
    let mut out = Vec::with_capacity(part.len() + new.len());
    for span in &spans {
        if span.start == at {
            out.extend_from_slice(new);
        }
        if !kinds.contains(&span.kind) {
            out.extend_from_slice(&part[span.start..span.end]);
        }
    }
    if at == part.len() {
        out.extend_from_slice(new);
    }
    Ok(out)
}

/// A worksheet part with its protection set as `protection` says (`Some(None)` takes it away) and with `ranges` as the
/// ranges that may be edited; `None` leaves either as it is.
pub(crate) fn rewrite_sheet(
    part: &[u8],
    protection: Option<Option<&SheetProtectionSave>>,
    ranges: Option<&[EditRange]>,
) -> Result<Vec<u8>, String> {
    let mut out = part.to_vec();
    if let Some(protection) = protection {
        out = replaced(&out, &[SHEET_ISO, SHEET], &[END_SHEET_DATA, SHEET_CALCULATION], &sheet_records(protection)?)?;
    }
    if let Some(ranges) = ranges {
        if spans(&out)?.iter().any(|span| [RANGE14, RANGE_ISO14].contains(&span.kind)) {
            return Err(format!("a range of {MANY_AREAS} areas or more that may be edited"));
        }
        let records = ranges.iter().map(range_records).collect::<Result<Vec<_>, _>>()?.concat();
        out = replaced(&out, &[RANGE_ISO, RANGE], &[END_SHEET_DATA, SHEET_CALCULATION, SHEET], &records)?;
    }
    Ok(out)
}

/// The workbook part with the protection of its structure and windows set, or taken away. The protection of a shared
/// workbook's revisions stays.
pub(crate) fn rewrite_book(part: &[u8], protection: Option<&BookProtection>) -> Result<Vec<u8>, String> {
    let bad = |error: Malformed| error.0;
    let (mut revisions, mut verifiers, mut flags) = (PasswordHash::default(), [0u16; 2], 0u16);
    let spans = spans(part)?;
    for span in &spans {
        let mut c = Cursor::new(&part[span.body..span.end]);
        match span.kind {
            BOOK_ISO => revisions = book_passwords(&mut c).map_err(bad)?.1,
            BOOK => {
                c.skip(2, "BrtBookProtection").map_err(bad)?;
                verifiers[1] = c.u16("BrtBookProtection").map_err(bad)?;
                flags = c.u16("BrtBookProtection").map_err(bad)? & 4;
            }
            _ => {}
        }
    }
    let mut book = PasswordHash::default();
    if let Some(protection) = protection {
        book = protection.password.clone();
        flags |= u16::from(protection.structure) | u16::from(protection.windows) << 1;
    }
    verifiers[0] = verifier(&book)?;
    let mut new = Vec::new();
    if !book.hash.is_empty() || !revisions.hash.is_empty() {
        let mut body = [book.spin_count.to_le_bytes(), revisions.spin_count.to_le_bytes()].concat();
        body.extend(flags.to_le_bytes());
        put_password(&mut body, &book)?;
        put_password(&mut body, &revisions)?;
        new = record(BOOK_ISO, &body);
        if verifiers != [0, 0] {
            return Err("a modern password hash beside a short one".into());
        }
    }
    if protection.is_some() || flags != 0 || verifiers[1] != 0 || !revisions.hash.is_empty() {
        let body: Vec<u8> = [verifiers[0], verifiers[1], flags].iter().flat_map(|word| word.to_le_bytes()).collect();
        new.extend(record(BOOK, &body));
    }
    // As the elements of an XML workbook lie: before the windows, else before the sheets.
    let before = spans
        .iter()
        .find(|span| [BEGIN_BOOK_VIEWS, BEGIN_SHEETS].contains(&span.kind))
        .ok_or("a workbook without sheets")?;
    let (head, tail) = (&part[..before.start], &part[before.start..]);
    let own = [BOOK_ISO, BOOK];
    Ok(if spans.iter().any(|span| own.contains(&span.kind)) {
        replaced(part, &own, &[], &new)?
    } else {
        [head, &new, tail].concat()
    })
}

/// The workbook part with its choice of showing objects, bits 13 and 14 of BrtWbProp's flags.
pub(crate) fn rewrite_display_objects(part: &[u8], display: DisplayObjects) -> Result<Vec<u8>, String> {
    let span = spans(part)?.into_iter().find(|span| span.kind == WORKBOOK_PROPERTIES && span.end - span.body >= 4);
    let at = span.ok_or("a workbook without its properties")?.body + 1;
    let mut out = part.to_vec();
    out[at] = out[at] & !0x60
        | match display {
            DisplayObjects::All => 0,
            DisplayObjects::Placeholders => 0x20,
            DisplayObjects::Hidden => 0x40,
        };
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_doc_model::value::GridArea;
    use calc_doc_model::value::{CellKey, SheetId};

    fn find(part: &[u8], kind: u16) -> Option<&[u8]> {
        spans(part).unwrap().iter().find(|span| span.kind == kind).map(|span| &part[span.body..span.end])
    }

    fn value<'a>(attributes: &'a Attributes, name: &str) -> Option<&'a str> {
        attributes.iter().find(|(own, _)| *own == name).map(|(_, value)| &**value)
    }

    #[test]
    fn a_sheet_without_protection_gets_the_record_that_excel_writes() {
        let mut expected = vec![0u8; 66];
        for option in [2, 3, 12, 16] {
            expected[2 + 4 * (option - 1)] = 1;
        }
        assert_eq!(sheet_records(None).unwrap(), record(SHEET, &expected));
        assert_eq!(sheet_attributes(&mut Cursor::new(&expected), None).unwrap(), None);
        // The objects alone.
        expected[6] = 0;
        assert_eq!(sheet_attributes(&mut Cursor::new(&expected), None).unwrap(), Some(vec![("objects", "1".to_owned())]));
    }

    #[test]
    fn ranges_keep_a_short_password_and_their_users() {
        let part = [record(END_SHEET_DATA, &[]), sheet_records(None).unwrap(), record(476, &[])].concat();
        let id = SheetId::from_parts(1, 0);
        let range = EditRange {
            name: "Mine".into(),
            areas: vec![GridArea::cell(CellKey::new(id, 4, 3).unwrap())],
            password: PasswordHash { legacy: "83AF".into(), ..PasswordHash::default() },
            security: Some("O:WDG:WDD:(A;;CC;;;WD)".into()),
        };
        let out = rewrite_sheet(&part, None, Some(&[range])).unwrap();
        assert_eq!(spans(&out).unwrap().iter().map(|span| span.kind).collect::<Vec<_>>(), [146, 535, 536, 476]);
        let held = range_attributes(&mut Cursor::new(find(&out, RANGE).unwrap()), None).unwrap();
        assert_eq!(value(&held, "password"), Some("83AF"));
        assert_eq!(value(&held, "sqref"), Some("C4"));
        assert_eq!(value(&held, "securityDescriptor"), Some("O:WDG:WDD:(A;;CC;;;WD)"));
        assert_eq!(rewrite_sheet(&out, None, Some(&[])).unwrap(), part);
    }

    #[test]
    fn the_revisions_of_a_shared_workbook_stay_protected() {
        let shared = record(BOOK, &[0xAF, 0x83, 0x34, 0x12, 5, 0]);
        let part = [record(WORKBOOK_PROPERTIES, &[0; 8]), shared, record(BEGIN_BOOK_VIEWS, &[])].concat();
        let held = |part: &[u8]| book_attributes(&mut Cursor::new(find(part, BOOK).unwrap()), None).unwrap();
        assert_eq!(value(&held(&part), "workbookPassword"), Some("83AF"));
        let out = held(&rewrite_book(&part, None).unwrap());
        assert_eq!(out, [("revisionsPassword", "1234".to_owned()), ("lockRevision", "1".to_owned())]);
    }
}
