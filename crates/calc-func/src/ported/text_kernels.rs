//! The text kernels ported from OxFunc (crates/oxfunc_core/src/functions/ at 6fca3518):
//! text_slice_family.rs, text_search_replace_family.rs, text_scalar_misc.rs, text_unicode_fn.rs,
//! excel_casing.rs, clean_fn.rs, exact_fn.rs and date_fn.rs's `date_integer_floor`, with the
//! OxFunc surface layer (argument preparation, lifting, metadata) removed. The text family
//! fragment (`catalogue/text_functions.rs`) reads and coerces the arguments.
//!
//! Two kernels depart from OxFunc where Excel on this machine (16.0.20430, Windows locale en-ZA,
//! ANSI code page 1252) gave another result in a spot check: CHAR and CODE read and write the
//! code page 1252 (CHAR(128) is U+20AC, CODE of a character outside the code page is 63), and
//! SEARCH matches as Excel's wildcard patterns do ([`wildcard`]), case ignored beyond ASCII
//! (SEARCH("é","XÉ") is 2).

use crate::catalogue::wildcard;
use crate::value::{EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, WorksheetErrorCode};

pub(crate) fn text(units: Vec<u16>) -> ExcelText {
    ExcelText::from_utf16_code_units(units)
}

pub(crate) fn text_from_str(s: &str) -> ExcelText {
    ExcelText::from_utf16_code_units(s.encode_utf16().collect())
}

/// The whole number Excel takes from a number argument: x + 2^31 summed as the x87 sums it and
/// stored as a binary64, floored, less 2^31, so a value within about 2^-22 below a whole number
/// counts as that number (Excel, dc-wzxr3: TIME's arguments; the dates', LEFT's, DOLLAR's places
/// and every other caller's measured boundaries, 2^-22 + 2^-33 below a positive whole number and
/// 2^-23 + 2^-34 below one at most 0, are this sum's rounding). It is one rule for every value:
/// the two boundaries were a reading of it for -2^30 < x <= 2^31 (sweep280 text/r8: equal on
/// 45,121 values at and around those boundaries).
pub(crate) fn date_integer_floor(number: f64) -> f64 {
    const OFFSET: f64 = 2_147_483_648.0;
    crate::ported::excel_numeric::excel_x87_add(number, OFFSET).floor() - OFFSET
}

// --- slices (text_slice_family.rs) --------------------------------------------------------------

/// A character count from a number: LEFT and RIGHT (`tolerant`) use the date-argument floor,
/// MID plain truncation with signed 32-bit admission.
pub(crate) fn nonnegative_count(n: f64, tolerant: bool) -> Result<usize, WorksheetErrorCode> {
    if !n.is_finite() || n < 0.0 || (!tolerant && n >= 2147483648.0) {
        return Err(WorksheetErrorCode::Value);
    }
    let truncated = if tolerant {
        date_integer_floor(n)
    } else {
        n.trunc()
    };
    if truncated > usize::MAX as f64 {
        return Ok(usize::MAX);
    }
    Ok(truncated as usize)
}

/// MID's one-based start. Excel reads a start up to 2147483648.9999995 (truncated, at most 2^31),
/// one beyond the signed 32-bit bound the count has, and gives #VALUE! from 2147483649.0 (bisected
/// on Excel 16.0.20527 through the question service; the jnt_w111_text_dates rows hold 2147483648.5
/// as empty text and 4294967294.5 as #VALUE!).
pub(crate) fn mid_start(n: f64) -> Result<usize, WorksheetErrorCode> {
    if !n.is_finite() || n >= 2147483649.0 {
        return Err(WorksheetErrorCode::Value);
    }
    let truncated = n.trunc();
    if truncated < 1.0 {
        return Err(WorksheetErrorCode::Value);
    }
    Ok(truncated as usize)
}

fn unit_width(units: &[u16], offset: usize) -> usize {
    if (0xD800..=0xDBFF).contains(&units[offset])
        && units
            .get(offset + 1)
            .is_some_and(|next| (0xDC00..=0xDFFF).contains(next))
    {
        2
    } else {
        1
    }
}

/// The unit offset after the first `count` characters of `units`, a valid pair one character.
fn boundary(units: &[u16], count: usize) -> usize {
    let (mut offset, mut seen) = (0, 0);
    while offset < units.len() && seen < count {
        offset += unit_width(units, offset);
        seen += 1;
    }
    offset
}

fn character_boundary(text: &ExcelText, count: usize) -> usize {
    boundary(text.utf16_code_units(), count)
}

pub(crate) fn slice_character_count(text: &ExcelText) -> usize {
    std::char::decode_utf16(text.utf16_code_units().iter().copied()).count()
}

/// Where Version 2's forward scan of `units` ends: before an unmatched final high surrogate.
fn scan_end(units: &[u16]) -> usize {
    units.len() - usize::from(units.last().is_some_and(|unit| (0xD800..=0xDBFF).contains(unit)))
}

/// The characters LEFT and Version2 LEN count: a pair once, and a trailing unmatched high
/// surrogate not at all (the fn6 LEN control retains the isolated-high case).
pub(crate) fn len_character_count(text: &ExcelText) -> usize {
    scanned_characters(text.utf16_code_units())
}

fn scanned_characters(units: &[u16]) -> usize {
    std::char::decode_utf16(units[..scan_end(units)].iter().copied()).count()
}

/// The UTF-16 units of the first `count` characters of `units`, as Version 2 LEFT takes them: a
/// forward scan that ends at an unmatched final high surrogate before it has counted `count`
/// characters gives the raw count, `count` units, at most all of them (Excel 16.0.20625, cfr2 N08
/// and sweep280 text/r10 find1.txt: LEFT of two emoji and a lone high surrogate takes 4 units for
/// 2 and 3 for 3, LEFT of an emoji, "a", an emoji and one 5 units for 3 and 4 for 4).
fn left_units(units: &[u16], count: usize) -> usize {
    if scan_end(units) < units.len() && count > scanned_characters(units) {
        count.min(units.len())
    } else {
        boundary(units, count)
    }
}

pub(crate) fn take_left(text: &ExcelText, count: usize) -> ExcelText {
    let end = left_units(text.utf16_code_units(), count);
    ExcelText::from_utf16_code_units(text.utf16_code_units()[..end].to_vec())
}

pub(crate) fn take_right(text: &ExcelText, count: usize) -> ExcelText {
    let start = character_boundary(text, slice_character_count(text).saturating_sub(count));
    ExcelText::from_utf16_code_units(text.utf16_code_units()[start..].to_vec())
}

/// MID counts valid surrogate pairs once in Version 2, over the text as LEN counts it, without an
/// unmatched final high surrogate (Excel 16.0.20625, 2026-12-19, sweep280 text/r10 find1.txt and
/// repl1.txt: MID("ab"&H,3,1) and MID(H&H,2,1) are empty, MID("ab"&H,2,5) is "b"); MIDB keeps its
/// UTF-16 unit policy.
pub(crate) fn take_mid(
    text: &ExcelText,
    start_one_based: usize,
    count: usize,
    pairs: bool,
) -> ExcelText {
    let units = text.utf16_code_units();
    let units = if pairs { &units[..scan_end(units)] } else { units };
    let first = start_one_based.saturating_sub(1);
    let start = if pairs { boundary(units, first) } else { first };
    if count == 0 || start >= units.len() {
        return ExcelText::from_utf16_code_units(Vec::new());
    }
    let end = if pairs {
        boundary(units, first.saturating_add(count))
    } else {
        start.saturating_add(count).min(units.len())
    };
    ExcelText::from_utf16_code_units(units[start..end].to_vec())
}

// --- search and replace (text_search_replace_family.rs) ----------------------------------------

fn truncated(n: f64) -> Result<f64, WorksheetErrorCode> {
    if !n.is_finite() {
        return Err(WorksheetErrorCode::Value);
    }
    Ok(n.trunc())
}

/// A one-based start or instance number: at least 1.
pub(crate) fn positive(n: f64) -> Result<usize, WorksheetErrorCode> {
    let t = truncated(n)?;
    if t < 1.0 {
        return Err(WorksheetErrorCode::Value);
    }
    if t > usize::MAX as f64 {
        return Ok(usize::MAX);
    }
    Ok(t as usize)
}

/// SUBSTITUTE's text, or #VALUE! once it passes Excel's 32,767 units: it only grows from there, so
/// the answer is known before the rest is built (a 32,767-unit text with each unit replaced by
/// 32,767 would otherwise hold a billion units first).
pub(crate) fn substitute(
    text: &ExcelText,
    old_text: &ExcelText,
    new_text: &ExcelText,
    instance_num: Option<usize>,
) -> Result<ExcelText, WorksheetErrorCode> {
    let hay = text.utf16_code_units();
    let needle = old_text.utf16_code_units();
    let replacement = new_text.utf16_code_units();
    let mut out = Vec::with_capacity(hay.len());
    let mut index = 0usize;
    let mut occurrence = 0usize;
    while index < hay.len() {
        // An empty old_text is found nowhere.
        if !needle.is_empty() && hay[index..].starts_with(needle) {
            occurrence += 1;
            if instance_num.is_none() || instance_num == Some(occurrence) {
                out.extend_from_slice(replacement);
                index += needle.len();
                if out.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
                    return Err(WorksheetErrorCode::Value);
                }
                continue;
            }
        }
        out.push(hay[index]);
        index += 1;
    }
    if out.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return Err(WorksheetErrorCode::Value);
    }
    Ok(ExcelText::from_utf16_code_units(out))
}

pub(crate) fn replace(
    old_text: &ExcelText,
    start_num: usize,
    num_chars: usize,
    new_text: &ExcelText,
    pairs: bool,
) -> ExcelText {
    let units = old_text.utf16_code_units();
    let first = start_num.saturating_sub(1);
    // Version 2 keeps what LEFT takes of `start_num - 1` characters, and then drops what LEFT
    // takes of `num_chars` characters of the rest (Excel 16.0.20625, 2026-12-19, sweep280
    // text/r10 repl1.txt and find1.txt, 74 of 74 over texts ending in a lone high surrogate:
    // REPLACE(E&H,3,1,"XY") is E&"XY", REPLACE("a"&E&H,2,2,"XY") "a"&"XY"&H).
    let start_index = if pairs {
        left_units(units, first)
    } else {
        first.min(units.len())
    };
    let end_index = if pairs {
        start_index + left_units(&units[start_index..], num_chars)
    } else {
        start_index.saturating_add(num_chars).min(units.len())
    };
    let mut out = Vec::with_capacity(
        start_index + new_text.len_utf16_code_units() + units.len().saturating_sub(end_index),
    );
    out.extend_from_slice(&units[..start_index]);
    out.extend_from_slice(new_text.utf16_code_units());
    out.extend_from_slice(&units[end_index..]);
    ExcelText::from_utf16_code_units(out)
}

/// Whether `end` falls between two characters of `units`: not between the halves of a valid pair.
fn ends_character(units: &[u16], end: usize) -> bool {
    end == 0 || end >= units.len() || unit_width(units, end - 1) == 1
}

/// FIND's scan. Version 2 reads both texts as LEN counts them, each without an unmatched final
/// high surrogate ([`scan_end`]), and compares characters: it steps over a valid pair as one
/// character, and a match that would end between the halves of a pair is no match (Excel
/// 16.0.20625, cfr2 B05-arrays: FIND(H&H,"😀") is #VALUE!, H not found in the emoji); an empty
/// needle is found at any start up to one after the text's length (Excel 16.0.20625, sweep280 text/r10
/// find1.txt and text/r15 fd1.txt: FIND("a"&H,"ba") is 2, FIND(H&H,"a"&H) and FIND("b"&H&H,"ab"&H)
/// are #VALUE!, FIND(H,"ab"&H,4) is #VALUE!). FINDB reads code units.
pub(crate) fn find(
    find_text: &ExcelText,
    within_text: &ExcelText,
    start_num: usize,
    pairs: bool,
) -> Result<f64, WorksheetErrorCode> {
    fn read(units: &[u16], pairs: bool) -> &[u16] {
        if pairs { &units[..scan_end(units)] } else { units }
    }
    let (needle, hay) = (read(find_text.utf16_code_units(), pairs), read(within_text.utf16_code_units(), pairs));
    if needle.is_empty() {
        let length = if pairs {
            std::char::decode_utf16(hay.iter().copied()).count()
        } else {
            hay.len()
        };
        if start_num <= length + 1 {
            return Ok(start_num as f64);
        }
        return Err(WorksheetErrorCode::Value);
    }
    let mut index = if pairs { boundary(hay, start_num - 1) } else { start_num - 1 };
    let mut position = start_num;
    while index < hay.len() && needle.len() <= hay.len() - index {
        let end = index + needle.len();
        if &hay[index..end] == needle && (!pairs || ends_character(hay, end)) {
            return Ok(position as f64);
        }
        index += if pairs { unit_width(hay, index) } else { 1 };
        position += 1;
    }
    Err(WorksheetErrorCode::Value)
}

/// SEARCH's scan: the one-based position of the first start, from `start_num`, at which
/// `find_text` read as a wildcard pattern ([`wildcard`]) matches a prefix of what follows; `None`
/// when it matches nowhere. Starts and positions count characters when `pairs` (Version 2), code
/// units otherwise; the pattern reads code units in both. A start at the end of the text is never
/// a candidate, so an empty pattern needs a start inside the text (Excel 20527 fuzz sweep,
/// dc-j9k.166: SEARCH("","") is #VALUE!).
pub(crate) fn search(
    find_text: &ExcelText,
    within_text: &ExcelText,
    start_num: usize,
    pairs: bool,
) -> Result<Option<f64>, wildcard::Undecided> {
    let hay = within_text.utf16_code_units();
    let pattern = wildcard::Pattern::wildcards(find_text.utf16_code_units());
    let first = if pairs {
        character_boundary(within_text, start_num - 1)
    } else {
        start_num - 1
    };
    let starts = std::iter::successors(Some(first).filter(|&at| at < hay.len()), |&at| {
        Some(at + if pairs { unit_width(hay, at) } else { 1 }).filter(|&next| next < hay.len())
    });
    Ok(pattern.first_start(hay, starts)?.map(|place| (start_num + place) as f64))
}

// --- single texts (text_scalar_misc.rs, text_unicode_fn.rs, clean_fn.rs, exact_fn.rs) ----------

/// Code page 1252's characters at 0x80..=0x9F; an undefined position maps to the C1 control of
/// the same number, as Windows' conversion does.
const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x008D, 0x017D, 0x008F, 0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

/// CHAR: the character with code `n` of code page 1252, 1 to 255.
pub(crate) fn char_from_number(n: f64) -> Result<ExcelText, WorksheetErrorCode> {
    // Excel 20527 uses the same tolerant integer floor as date arguments here;
    // UNICHAR independently truncates instead.
    let n = date_integer_floor(n);
    if !(1.0..=255.0).contains(&n) {
        return Err(WorksheetErrorCode::Value);
    }
    let code = n as u16;
    let unit = if (0x80..=0x9F).contains(&code) {
        CP1252_HIGH[usize::from(code - 0x80)]
    } else {
        code
    };
    Ok(ExcelText::from_utf16_code_units(vec![unit]))
}

/// CODE returns the first code unit directly for U+0000 through U+00FF,
/// including C1 controls. For larger units it uses the Windows-1252 graphic
/// if present, or 63. Empty text is #VALUE! (dc-nrgei).
pub(crate) fn code_of_text(text: &ExcelText) -> Result<f64, WorksheetErrorCode> {
    let Some(&unit) = text.utf16_code_units().first() else {
        return Err(WorksheetErrorCode::Value);
    };
    if unit <= 0xFF {
        return Ok(f64::from(unit));
    }
    match CP1252_HIGH.iter().position(|&mapped| mapped == unit) {
        Some(at) => Ok((0x80 + at) as f64),
        None => Ok(63.0),
    }
}

pub(crate) fn trim_ascii_spaces(text: &ExcelText) -> ExcelText {
    let mut out = Vec::new();
    let mut pending_space = false;
    let mut started = false;
    // The text ends at its first U+0000 (Excel 16.0.20625, text12c.txt).
    for unit in crate::value_text::until_nul(text.utf16_code_units()) {
        if *unit == 32 {
            if started {
                pending_space = true;
            }
            continue;
        }
        if pending_space && !out.is_empty() {
            out.push(32);
        }
        out.push(*unit);
        started = true;
        pending_space = false;
    }
    ExcelText::from_utf16_code_units(out)
}

/// The longest text REPT repeats, in UTF-16 units: a longer one is #VALUE! whatever the count,
/// 0 included (Excel 16.0.20625, 2026-12-20, sweep280 text/round17 rp1, lt1 and the fresh fl1: of
/// 255 a's once 255; of 254 a's and "c" twice 510; of 127 emoji and "a" once 128; of 256, 1,000,
/// 16,384 or 32,767 units, held in a cell or built by REGEXREPLACE or MID, #VALUE! for counts 0,
/// 0.5, 0.9, 1, 1.5, 2 and an omitted count; of 128 emoji once #VALUE!). The count's own error
/// comes first (of 256 units and 1/0 #DIV/0!).
pub(crate) const REPT_TEXT_MAX_UTF16_CODE_UNITS: usize = 255;

pub(crate) fn rept(text: &ExcelText, count: f64) -> Result<ExcelText, WorksheetErrorCode> {
    // Excel checks the sign before truncating and admits a signed 32-bit count.
    if !count.is_finite() || !(0.0..2_147_483_648.0).contains(&count) {
        return Err(WorksheetErrorCode::Value);
    }
    let count = count.trunc();
    let units = text.utf16_code_units();
    if units.len() > REPT_TEXT_MAX_UTF16_CODE_UNITS {
        return Err(WorksheetErrorCode::Value);
    }
    // An empty result does not reach the worksheet text-length limit, regardless
    // of the admitted count. Avoid iterating even for very large counts.
    if units.is_empty() {
        return Ok(text.clone());
    }
    if count > EXCEL_TEXT_MAX_UTF16_CODE_UNITS as f64
        || units.len().saturating_mul(count as usize) > EXCEL_TEXT_MAX_UTF16_CODE_UNITS
    {
        return Err(WorksheetErrorCode::Value);
    }
    let count = count as usize;
    let mut out = Vec::with_capacity(units.len().saturating_mul(count));
    for _ in 0..count {
        out.extend_from_slice(units);
    }
    Ok(ExcelText::from_utf16_code_units(out))
}

pub(crate) fn unichar(n: f64) -> Result<ExcelText, WorksheetErrorCode> {
    // The truncated number is read as a 32-bit integer: below 1, or from 2^31 (no such integer), is
    // #VALUE!.
    let n = n.trunc();
    if !(1.0..2_147_483_648.0).contains(&n) {
        return Err(WorksheetErrorCode::Value);
    }
    let codepoint = n as u32;
    // A surrogate or a noncharacter (U+FDD0..=U+FDEF, and a plane-end pair, low 16 bits 0xFFFE or
    // 0xFFFF, tested on those bits alone, also above U+10FFFF) is #N/A; then a number past U+10FFFF
    // is #VALUE! (Excel 16.0.20625: ww21, dc-j9k.228, dc-j9k.198, dc-j9k.746; sweep280 whole r8 uc1:
    // UNICHAR(1179646) and UNICHAR(2147483646) #N/A, UNICHAR(1179600) and UNICHAR(1162704) #VALUE!).
    if (0xD800..=0xDFFF).contains(&codepoint)
        || (0xFDD0..=0xFDEF).contains(&codepoint)
        || (codepoint & 0xFFFF) >= 0xFFFE
    {
        return Err(WorksheetErrorCode::NA);
    }
    let scalar = char::from_u32(codepoint).ok_or(WorksheetErrorCode::Value)?;
    Ok(text_from_str(&scalar.to_string()))
}

/// UNICODE: the number of the text's first character. A high surrogate is a character only with
/// a low one after it, as a pair; alone it is #VALUE!, while any other unit, a low surrogate
/// alone among them, is the character of its own number (Excel 16.0.20625, 2026-12-19, sweep280
/// text/r10 chars1.txt: of U+DE00 alone, before "a" and before U+D83D 56832, of U+DDD0 56784; of
/// U+D83D alone, before itself, " ", U+0000, and of U+DBFF before U+DBFF U+DE00 #VALUE!).
pub(crate) fn unicode(text: &ExcelText) -> Result<f64, WorksheetErrorCode> {
    let units = text.utf16_code_units();
    match units.first() {
        None => Err(WorksheetErrorCode::Value),
        Some(&high @ 0xD800..=0xDBFF) => match units.get(1) {
            Some(&low @ 0xDC00..=0xDFFF) => {
                Ok(f64::from(0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(low) - 0xDC00)))
            }
            _ => Err(WorksheetErrorCode::Value),
        },
        Some(&unit) => Ok(f64::from(unit)),
    }
}

pub(crate) fn clean(text: &ExcelText) -> ExcelText {
    let filtered: Vec<u16> = text
        .utf16_code_units()
        .iter()
        .copied()
        // Excel strips C0 and C1, preserving DEL and the 1252 graphics.
        .filter(|&u| u >= 0x20 && !(0x80..=0x9f).contains(&u))
        .collect();
    ExcelText::from_utf16_code_units(filtered)
}

// --- casing (excel_casing.rs) ------------------------------------------------------------------

// Excel 16.0.20625.20206, dc-bunw0. Measured both directions over the
// BMP with space-separated characters and again on individual letters.
// Use Rust's single-character mapping only if both endpoints belong to
// Excel's casing repertoire. For example, Latin small lambda (U+019B)
// has a modern uppercase partner in Latin Extended-D, outside this set.
fn case_member(ch: char) -> bool {
    matches!(ch as u32,
        0x0041..=0x005a | 0x0061..=0x007a |
        0x00c0..=0x017e | 0x0180..=0x02af |
        0x0386..=0x03ce | 0x03d0..=0x03d6 | 0x03da..=0x03f1 |
        0x0400..=0x0513 | 0x0531..=0x0586 |
        0x1d7d | 0x1e00..=0x1e95 | 0x1ea0..=0x1ef9 |
        0x2132 | 0x214e | 0x2183..=0x2184 | 0x24b6..=0x24e9 |
        0x2c60..=0x2c6c | 0x2c75..=0x2c76 |
        0xff21..=0xff3a | 0xff41..=0xff5a
    )
}

/// Rust's single-character mapping of `ch`, where both ends belong to Excel's casing repertoire;
/// `ch` itself otherwise.
fn singleton_or_original(mapped: impl Iterator<Item = char>, original: char) -> char {
    let mut chars = mapped;
    match (chars.next(), chars.next()) {
        (Some(single), None) if case_member(original) && case_member(single) => single,
        _ => original,
    }
}

/// UPPER of one BMP character. Non-expanding ligatures and sharp s stay as they are.
fn upper_of(ch: char) -> char {
    match ch {
        'ß' => 'ß',
        'ά' => 'Α',
        'έ' => 'Ε',
        'ή' => 'Η',
        'ί' => 'Ι',
        'ό' => 'Ο',
        'ύ' => 'Υ',
        'ώ' => 'Ω',
        'ΐ' => 'Ϊ',
        'ΰ' => 'Ϋ',
        _ => singleton_or_original(ch.to_uppercase(), ch),
    }
}

// Excel's final sigma depends on the following separator, even at
// the start of a string. The separator set differs from PROPER's word
// boundaries. For example, an opening parenthesis keeps sigma medial,
// and so does a surrogate (half of a pair, or alone).
fn final_sigma(units: &[u16], index: usize) -> bool {
    units[index] == 0x03A3
        && units.get(index + 1).is_none_or(|&unit| {
            u8::try_from(unit).is_ok_and(|byte| {
                matches!(byte, 0 | b'\t' | b'\n' | b'\r' | b' '..=b'\'' | b'+'..=b'/' | b':'..=b'@' | b'['..=b']' | b'_' | b'{'..=b'}')
            })
        })
}

/// LOWER of one BMP character.
fn lower_of(ch: char, is_final_sigma: bool) -> char {
    match ch {
        'İ' => 'i',
        'ϒ' => 'υ',
        'ϓ' => 'ύ',
        'ϔ' => 'ϋ',
        // Georgian Asomtavruli lowers to Mkhedruli.
        'Ⴀ'..='Ⴥ' => char::from_u32(ch as u32 + 0x30).expect("Mkhedruli"),
        'Σ' if is_final_sigma => 'ς',
        _ => singleton_or_original(ch.to_lowercase(), ch),
    }
}

/// Whether a text is valid UTF-16.
pub(crate) fn is_well_formed(text: &ExcelText) -> bool {
    std::char::decode_utf16(text.utf16_code_units().iter().copied()).all(|c| c.is_ok())
}

/// `text` with each UTF-16 code unit mapped by `map`: Excel's case rules take one BMP character
/// to one, and keep a surrogate (half of a character outside the BMP, which stays as it is, or
/// alone) unchanged (fn1 UPPER, U+10428; fn3 LOWER and PROPER; sweep280 text/casing2.txt). What
/// follows a U+0000 keeps its case (text12b.txt: PROPER of "a", U+0000, "b" is "A", U+0000, "b").
fn mapped(text: &ExcelText, mut map: impl FnMut(&[u16], usize, char) -> char) -> ExcelText {
    let units = text.utf16_code_units();
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
    let out = (0..units.len())
        .map(|index| match char::from_u32(u32::from(units[index])) {
            Some(ch) if index < end => {
                let to = map(units, index, ch);
                u16::try_from(u32::from(to)).expect("a case rule keeps a character in the BMP")
            }
            _ => units[index],
        })
        .collect();
    self::text(out)
}

pub(crate) fn upper(text: &ExcelText) -> ExcelText {
    mapped(text, |_, _, ch| upper_of(ch))
}

pub(crate) fn lower(text: &ExcelText) -> ExcelText {
    mapped(text, |units, index, ch| lower_of(ch, final_sigma(units, index)))
}

// PROPER's word continuation class is independent of case conversion.
// To measure it, pass space-separated triples aXb to the worksheet and
// keep X if the trailing b stays lowercase. The micro sign
// continues a word but a circled letter starts a new one after itself.
// Excel 16.0.20625.20206 en-ZA, dc-bunw0. Inclusive ranges from all
// non-surrogate BMP units, with C0 controls and supplementary pairs
// acting as word boundaries. Coalesce consecutive units in serial order.
fn proper_letter(ch: char) -> bool {
    if ch.is_ascii() {
        return ch.is_ascii_alphabetic();
    }
    let Ok(unit) = u16::try_from(ch as u32) else { return false };
    #[rustfmt::skip]
    const LETTERS: &[(u16, u16)] = &[
        (0x0041, 0x005a), (0x0061, 0x007a), (0x00aa, 0x00aa), (0x00b5, 0x00b5), (0x00ba, 0x00ba),
        (0x00c0, 0x00d6), (0x00d8, 0x00f6), (0x00f8, 0x02b8), (0x02bb, 0x02c1), (0x02d0, 0x02d1),
        (0x02e0, 0x02e4), (0x02ee, 0x02ee), (0x0370, 0x0373), (0x0376, 0x0377), (0x037a, 0x037d),
        (0x0386, 0x0386), (0x0388, 0x038a), (0x038c, 0x038c), (0x038e, 0x03a1), (0x03a3, 0x03f5),
        (0x03f7, 0x0481), (0x048a, 0x0523), (0x0531, 0x0556), (0x0559, 0x0559), (0x0561, 0x0587),
        (0x05d0, 0x05ea), (0x05f0, 0x05f2), (0x0621, 0x064a), (0x066e, 0x066f), (0x0671, 0x06d3),
        (0x06d5, 0x06d5), (0x06e5, 0x06e6), (0x06ee, 0x06ef), (0x06fa, 0x06fc), (0x06ff, 0x06ff),
        (0x0710, 0x0710), (0x0712, 0x072f), (0x074d, 0x07a5), (0x07b1, 0x07b1), (0x07ca, 0x07ea),
        (0x07f4, 0x07f5), (0x07fa, 0x07fa), (0x0904, 0x0939), (0x093d, 0x093d), (0x0950, 0x0950),
        (0x0958, 0x0961), (0x0971, 0x0972), (0x097b, 0x097f), (0x0985, 0x098c), (0x098f, 0x0990),
        (0x0993, 0x09a8), (0x09aa, 0x09b0), (0x09b2, 0x09b2), (0x09b6, 0x09b9), (0x09bd, 0x09bd),
        (0x09ce, 0x09ce), (0x09dc, 0x09dd), (0x09df, 0x09e1), (0x09f0, 0x09f1), (0x0a05, 0x0a0a),
        (0x0a0f, 0x0a10), (0x0a13, 0x0a28), (0x0a2a, 0x0a30), (0x0a32, 0x0a33), (0x0a35, 0x0a36),
        (0x0a38, 0x0a39), (0x0a59, 0x0a5c), (0x0a5e, 0x0a5e), (0x0a72, 0x0a74), (0x0a85, 0x0a8d),
        (0x0a8f, 0x0a91), (0x0a93, 0x0aa8), (0x0aaa, 0x0ab0), (0x0ab2, 0x0ab3), (0x0ab5, 0x0ab9),
        (0x0abd, 0x0abd), (0x0ad0, 0x0ad0), (0x0ae0, 0x0ae1), (0x0b05, 0x0b0c), (0x0b0f, 0x0b10),
        (0x0b13, 0x0b28), (0x0b2a, 0x0b30), (0x0b32, 0x0b33), (0x0b35, 0x0b39), (0x0b3d, 0x0b3d),
        (0x0b5c, 0x0b5d), (0x0b5f, 0x0b61), (0x0b71, 0x0b71), (0x0b83, 0x0b83), (0x0b85, 0x0b8a),
        (0x0b8e, 0x0b90), (0x0b92, 0x0b95), (0x0b99, 0x0b9a), (0x0b9c, 0x0b9c), (0x0b9e, 0x0b9f),
        (0x0ba3, 0x0ba4), (0x0ba8, 0x0baa), (0x0bae, 0x0bb9), (0x0bd0, 0x0bd0), (0x0c05, 0x0c0c),
        (0x0c0e, 0x0c10), (0x0c12, 0x0c28), (0x0c2a, 0x0c33), (0x0c35, 0x0c39), (0x0c3d, 0x0c3d),
        (0x0c58, 0x0c59), (0x0c60, 0x0c61), (0x0c85, 0x0c8c), (0x0c8e, 0x0c90), (0x0c92, 0x0ca8),
        (0x0caa, 0x0cb3), (0x0cb5, 0x0cb9), (0x0cbd, 0x0cbd), (0x0cde, 0x0cde), (0x0ce0, 0x0ce1),
        (0x0d05, 0x0d0c), (0x0d0e, 0x0d10), (0x0d12, 0x0d28), (0x0d2a, 0x0d39), (0x0d3d, 0x0d3d),
        (0x0d60, 0x0d61), (0x0d7a, 0x0d7f), (0x0d85, 0x0d96), (0x0d9a, 0x0db1), (0x0db3, 0x0dbb),
        (0x0dbd, 0x0dbd), (0x0dc0, 0x0dc6), (0x0e01, 0x0e3a), (0x0e40, 0x0e4e), (0x0e81, 0x0e82),
        (0x0e84, 0x0e84), (0x0e87, 0x0e88), (0x0e8a, 0x0e8a), (0x0e8d, 0x0e8d), (0x0e94, 0x0e97),
        (0x0e99, 0x0e9f), (0x0ea1, 0x0ea3), (0x0ea5, 0x0ea5), (0x0ea7, 0x0ea7), (0x0eaa, 0x0eab),
        (0x0ead, 0x0eb0), (0x0eb2, 0x0eb3), (0x0ebd, 0x0ebd), (0x0ec0, 0x0ec4), (0x0ec6, 0x0ec6),
        (0x0edc, 0x0edd), (0x0f00, 0x0f00), (0x0f40, 0x0f47), (0x0f49, 0x0f6c), (0x0f88, 0x0f8b),
        (0x1000, 0x102a), (0x103f, 0x103f), (0x1050, 0x1055), (0x105a, 0x105d), (0x1061, 0x1061),
        (0x1065, 0x1066), (0x106e, 0x1070), (0x1075, 0x1081), (0x108e, 0x108e), (0x10a0, 0x10c5),
        (0x10d0, 0x10fa), (0x10fc, 0x10fc), (0x1100, 0x1159), (0x115f, 0x11a2), (0x11a8, 0x11f9),
        (0x1200, 0x1248), (0x124a, 0x124d), (0x1250, 0x1256), (0x1258, 0x1258), (0x125a, 0x125d),
        (0x1260, 0x1288), (0x128a, 0x128d), (0x1290, 0x12b0), (0x12b2, 0x12b5), (0x12b8, 0x12be),
        (0x12c0, 0x12c0), (0x12c2, 0x12c5), (0x12c8, 0x12d6), (0x12d8, 0x1310), (0x1312, 0x1315),
        (0x1318, 0x135a), (0x1380, 0x138f), (0x13a0, 0x13f4), (0x1401, 0x166c), (0x166f, 0x1676),
        (0x1681, 0x169a), (0x16a0, 0x16ea), (0x16ee, 0x16f0), (0x1700, 0x170c), (0x170e, 0x1711),
        (0x1720, 0x1731), (0x1740, 0x1751), (0x1760, 0x176c), (0x176e, 0x1770), (0x1780, 0x17b3),
        (0x17d7, 0x17d7), (0x17dc, 0x17dc), (0x1820, 0x1877), (0x1880, 0x18a8), (0x18aa, 0x18aa),
        (0x1900, 0x191c), (0x1950, 0x196d), (0x1970, 0x1974), (0x1980, 0x19a9), (0x19c1, 0x19c7),
        (0x1a00, 0x1a16), (0x1b05, 0x1b33), (0x1b45, 0x1b4b), (0x1b83, 0x1ba0), (0x1bae, 0x1baf),
        (0x1c00, 0x1c23), (0x1c4d, 0x1c4f), (0x1c5a, 0x1c7d), (0x1d00, 0x1dbf), (0x1e00, 0x1f15),
        (0x1f18, 0x1f1d), (0x1f20, 0x1f45), (0x1f48, 0x1f4d), (0x1f50, 0x1f57), (0x1f59, 0x1f59),
        (0x1f5b, 0x1f5b), (0x1f5d, 0x1f5d), (0x1f5f, 0x1f7d), (0x1f80, 0x1fb4), (0x1fb6, 0x1fbc),
        (0x1fbe, 0x1fbe), (0x1fc2, 0x1fc4), (0x1fc6, 0x1fcc), (0x1fd0, 0x1fd3), (0x1fd6, 0x1fdb),
        (0x1fe0, 0x1fec), (0x1ff2, 0x1ff4), (0x1ff6, 0x1ffc), (0x2071, 0x2071), (0x207f, 0x207f),
        (0x2090, 0x2094), (0x2102, 0x2102), (0x2107, 0x2107), (0x210a, 0x2113), (0x2115, 0x2115),
        (0x2119, 0x211d), (0x2124, 0x2124), (0x2126, 0x2126), (0x2128, 0x2128), (0x212a, 0x212d),
        (0x212f, 0x2139), (0x213c, 0x213f), (0x2145, 0x2149), (0x214e, 0x214e), (0x2160, 0x2188),
        (0x2c00, 0x2c2e), (0x2c30, 0x2c5e), (0x2c60, 0x2c6f), (0x2c71, 0x2c7d), (0x2c80, 0x2ce4),
        (0x2d00, 0x2d25), (0x2d30, 0x2d65), (0x2d6f, 0x2d6f), (0x2d80, 0x2d96), (0x2da0, 0x2da6),
        (0x2da8, 0x2dae), (0x2db0, 0x2db6), (0x2db8, 0x2dbe), (0x2dc0, 0x2dc6), (0x2dc8, 0x2dce),
        (0x2dd0, 0x2dd6), (0x2dd8, 0x2dde), (0x3005, 0x3007), (0x3021, 0x3029), (0x3031, 0x3035),
        (0x3038, 0x303c), (0x3041, 0x3096), (0x309d, 0x309f), (0x30a1, 0x30fa), (0x30fc, 0x30ff),
        (0x3105, 0x312d), (0x3131, 0x318e), (0x31a0, 0x31b7), (0x31f0, 0x31ff), (0x3400, 0x4db5),
        (0x4e00, 0x9fc3), (0xa000, 0xa48c), (0xa500, 0xa60c), (0xa610, 0xa61f), (0xa62a, 0xa62b),
        (0xa640, 0xa65f), (0xa662, 0xa66e), (0xa680, 0xa697), (0xa722, 0xa787), (0xa78b, 0xa78c),
        (0xa7fb, 0xa801), (0xa803, 0xa805), (0xa807, 0xa80a), (0xa80c, 0xa822), (0xa840, 0xa873),
        (0xa882, 0xa8b3), (0xa90a, 0xa925), (0xa930, 0xa946), (0xaa00, 0xaa28), (0xaa40, 0xaa42),
        (0xaa44, 0xaa4b), (0xac00, 0xd7a3), (0xf900, 0xfa2d), (0xfa30, 0xfa6a), (0xfa70, 0xfad9),
        (0xfb00, 0xfb06), (0xfb13, 0xfb17), (0xfb1d, 0xfb1d), (0xfb1f, 0xfb28), (0xfb2a, 0xfb36),
        (0xfb38, 0xfb3c), (0xfb3e, 0xfb3e), (0xfb40, 0xfb41), (0xfb43, 0xfb44), (0xfb46, 0xfbb1),
        (0xfbd3, 0xfd3d), (0xfd50, 0xfd8f), (0xfd92, 0xfdc7), (0xfdf0, 0xfdfb), (0xfe70, 0xfe74),
        (0xfe76, 0xfefc), (0xff21, 0xff3a), (0xff41, 0xff5a), (0xff66, 0xffbe), (0xffc2, 0xffc7),
        (0xffca, 0xffcf), (0xffd2, 0xffd7), (0xffda, 0xffdc),
    ];
    let i = LETTERS.partition_point(|&(_, end)| end < unit);
    LETTERS.get(i).is_some_and(|&(start, _)| start <= unit)
}

pub(crate) fn proper(text: &ExcelText) -> ExcelText {
    mapped(text, |units, index, ch| {
        // A word starts after anything but a letter: a surrogate is none, so a character outside
        // the BMP ends a word (fn3-proper-002).
        let after_letter =
            index > 0 && char::from_u32(u32::from(units[index - 1])).is_some_and(proper_letter);
        if !after_letter && proper_letter(ch) {
            // PROPER lowercases before capitalizing (dc-m118n). Its initial
            // Greek vowels retain tonos, unlike the UPPER mapping.
            match ch {
                'İ' => 'I',
                'ά' => 'Ά',
                'έ' => 'Έ',
                'ή' => 'Ή',
                'ί' => 'Ί',
                'ό' => 'Ό',
                'ύ' => 'Ύ',
                'ώ' => 'Ώ',
                'ϒ' => 'Υ',
                'ϓ' => 'Ύ',
                'ϔ' => 'Ϋ',
                'Ⴀ'..='Ⴥ' => lower_of(ch, false),
                _ => upper_of(ch),
            }
        } else {
            lower_of(ch, final_sigma(units, index))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> ExcelText {
        text_from_str(s)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn proper_reads_the_dotted_capital_i_as_i() {
        assert_eq!(proper(&t("İSTANBUL")), t("Istanbul"));
        assert_eq!(proper(&t("aİb")), t("Aib"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn char_and_code_read_code_page_1252() {
        assert_eq!(char_from_number(128.0), Ok(t("\u{20AC}")));
        assert_eq!(char_from_number(65.9), Ok(t("A")));
        assert_eq!(char_from_number(0.0), Err(WorksheetErrorCode::Value));
        assert_eq!(code_of_text(&t("\u{20AC}")), Ok(128.0));
        assert_eq!(code_of_text(&t("\u{03E8}")), Ok(63.0));
        assert_eq!(code_of_text(&t("")), Err(WorksheetErrorCode::Value));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn search_folds_case_beyond_ascii_and_reads_wildcards() {
        assert_eq!(search(&t("é"), &t("XÉ"), 1, false), Ok(Some(2.0)));
        assert_eq!(search(&t("σ"), &t("ΑΣ"), 1, false), Ok(Some(2.0)));
        // Excel 16.0, 2026-12-16 (sweep280 text/search.txt): ς and Σ are equal as = holds them.
        assert_eq!(search(&t("ς"), &t("ΑΣ"), 1, false), Ok(Some(2.0)));
        assert_eq!(search(&t("b*d"), &t("abcde"), 1, false), Ok(Some(2.0)));
        assert_eq!(search(&t("~*"), &t("a*b"), 1, false), Ok(Some(2.0)));
        assert_eq!(
            find(&t("B"), &t("abc"), 1, false),
            Err(WorksheetErrorCode::Value)
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn slices_count_surrogate_pairs_once() {
        let emoji = text(vec![0xD83D, 0xDE00, 0x41]);
        assert_eq!(len_character_count(&emoji), 2);
        assert_eq!(take_left(&emoji, 1), text(vec![0xD83D, 0xDE00]));
        assert_eq!(take_right(&emoji, 1), t("A"));
        // MID counts code units (dc-fl2).
        assert_eq!(take_mid(&emoji, 2, 5, false), text(vec![0xDE00, 0x41]));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn find_reads_both_texts_without_a_final_lone_high_surrogate() {
        // Excel 16.0.20625 (sweep280 text/r15 fd1.txt), H a lone high surrogate.
        let h = |s: &str| text(s.encode_utf16().chain([0xD83D]).collect());
        assert_eq!(find(&h("a"), &t("ba"), 1, true), Ok(2.0));
        assert_eq!(find(&h("b"), &t("ab"), 1, true), Ok(2.0));
        assert_eq!(find(&text(vec![0xD83D, 0xD83D]), &h("a"), 1, true), Err(WorksheetErrorCode::Value));
        assert_eq!(find(&h("a"), &t("ab"), 1, false), Err(WorksheetErrorCode::Value));
        // Excel (cfr2 S25-text-pieces): FIND("a"&H,"ab") is 1 and FIND(H&H,H&"a") is 1.
        assert_eq!(find(&h("a"), &t("ab"), 1, true), Ok(1.0));
        assert_eq!(find(&text(vec![0xD83D, 0xD83D]), &text(vec![0xD83D, 0x61]), 1, true), Ok(1.0));
        // Excel (cfr2 B05-arrays): FIND(A10&A10,A9) is #VALUE!, A9 "😀" and A10 its high half.
        assert_eq!(find(&text(vec![0xD83D, 0xD83D]), &text(vec![0xD83D, 0xDE00]), 1, true), Err(WorksheetErrorCode::Value));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn substitute_stops_once_past_excels_length() {
        let (a, b) = (text(vec![0x61; 32767]), text(vec![0x62; 32767]));
        assert_eq!(substitute(&a, &t("a"), &b, None), Err(WorksheetErrorCode::Value));
        assert_eq!(substitute(&a, &t("a"), &t("b"), None), Ok(text(vec![0x62; 32767])));
        assert_eq!(substitute(&t("ab"), &t(""), &t("x"), None), Ok(t("ab")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn lower_writes_a_final_sigma() {
        assert_eq!(lower(&t("ΑΣ")), t("ας"));
        assert_eq!(upper(&t("straße")), t("STRAßE"));
        assert_eq!(proper(&t("hello wORLD")), t("Hello World"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn unichar_plane_end_pairs_above_the_unicode_range_are_na() {
        // Fuzz fuzz-UNICHAR-r01-000132 and Touchstone neighbours.
        assert_eq!(unichar(f64::from_bits(0x41bffffffffffffe)), Err(WorksheetErrorCode::NA));
        for n in [536870911.0, 2147483647.0, 2147483646.0, 17825790.0, 17825791.0, 1114110.0 + 65536.0, 2162686.0] {
            assert_eq!(unichar(n), Err(WorksheetErrorCode::NA), "{n}");
        }
        for n in [1114112.0, 1114109.0 + 65536.0, 1179088.0, 1235968.0, 134217728.0, 536870912.0, 2147483645.0, 2147483648.0, 4294967294.0, 1e15, 2147483648.0 + 65534.0] {
            assert_eq!(unichar(n), Err(WorksheetErrorCode::Value), "{n}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_j9k_228_unichar_rejects_all_66_unicode_noncharacters_as_na() {
        // Excel 16.0.20625 (ww21, dc-j9k.228): all 66 Unicode noncharacters return #N/A.
        let mut count = 0usize;
        for cp in 0xFDD0_u32..=0xFDEF {
            count += 1;
            assert_eq!(unichar(cp as f64), Err(WorksheetErrorCode::NA), "U+{cp:04X}");
        }
        for plane in 0_u32..=0x10 {
            for low in [0xFFFE_u32, 0xFFFF] {
                let cp = (plane << 16) | low;
                count += 1;
                assert_eq!(unichar(cp as f64), Err(WorksheetErrorCode::NA), "U+{cp:04X}");
            }
            // Adjacent valid codepoint just below each plane's noncharacter pair succeeds.
            let valid = (plane << 16) | 0xFFFD;
            assert!(unichar(valid as f64).is_ok(), "U+{valid:04X} should be valid");
        }
        assert_eq!(count, 66);
        assert!(unichar(0xFDCF as f64).is_ok());
        assert!(unichar(0xFDF0 as f64).is_ok());
        // Surrogates remain #N/A; out-of-range remains #VALUE!.
        assert_eq!(unichar(0xD800 as f64), Err(WorksheetErrorCode::NA));
        assert_eq!(unichar(0xDFFF as f64), Err(WorksheetErrorCode::NA));
        assert_eq!(unichar(0.0), Err(WorksheetErrorCode::Value));
        assert_eq!(unichar(0x110000 as f64), Err(WorksheetErrorCode::Value));
    }
}
