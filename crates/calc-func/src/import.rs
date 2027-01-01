//! IMPORTCSV and IMPORTTEXT: the file a workbook names, read into a dynamic array.
//!
//! calc-func reads no file itself. A host that can read implements [`ImportRoute`] (path in, bytes
//! out) and registers an [`ImportFunction`] for each function ([`IMPORT_FUNCTIONS`]) under
//! [`IMPORT_PROVIDER`]; a host with no route calculates the catalogue entries instead, which give
//! what Excel gives when a file cannot be read. Excel runs the import on its async path (#BUSY!
//! first); the final value is what is modelled, and a route answers at once.
//!
//! Measured in Excel 16.0.20527 (64-bit) on 2026-11-08 over small files written for the purpose
//! (`tests/fixtures/import`, bead dc-z8c1); the build has both functions, which Microsoft lists
//! for the Insider Beta channel. The arguments:
//!
//! - `IMPORTCSV(path, [skip_rows], [take_rows], [text_only], [locale])` and
//!   `IMPORTTEXT(path, [delimiter], [skip_rows], [take_rows], [encoding], [text_only], [locale])`;
//!   one more argument than these is refused at entry. Both spill.
//! - **path.** Text, spaces around it trimmed, an absolute path (`C:\dir\file.csv`) or a
//!   `file:///` URL of one. A relative path, a folder, a missing file, a wildcard, empty text, a
//!   number and a logical are #VALUE!; an error is itself. An array lifts, and each element's
//!   import gives its first cell. A file with no bytes is #CALC!.
//! - **Order.** Every argument is read first, in order ([`typed`]): an error is the answer, a
//!   LAMBDA is #VALUE!, and a whole-number argument (skip_rows, take_rows, encoding, text_only)
//!   is read as a number, as every function reads one. Only then are the values checked and the
//!   file read; a host with no route gives the answer they decide, or #VALUE! for the file.
//! - **skip_rows, take_rows.** Whole numbers (a fraction truncates, TRUE is 1); text that is no
//!   number is #VALUE!.
//!   A negative skip drops rows from the end, a negative take keeps the last rows; skip applies
//!   first. No row left (skip past the end, take 0) is #CALC!. A take beyond the end takes all.
//! - **text_only.** 0 or FALSE converts fields to values; 1 or TRUE leaves every field text; any
//!   other number and text that is no number are #VALUE!. With a locale given, TRUE is #VALUE!.
//! - **locale.** A BCP 47 tag (`de-DE`, `de`); another number or text is #VALUE!. It sets the
//!   decimal and group separators and the date order of the conversion. The default is the
//!   operating system's: the host's profile in the calculation's environment, and without one
//!   a conversion is refused. Dates are read in the workbook's date system.
//! - **delimiter** (IMPORTTEXT). Text: a separator of any length, tab when omitted or empty. A row
//!   of ascending whole numbers (`{1,3}`) gives fixed widths: the columns start at those
//!   positions (counted from 0) and the text before the first is dropped. A scalar number is
//!   `{n}`, and a range gives its values. Descending, repeated and negative numbers, a column of
//!   numbers and an array of texts are #VALUE!; the first position that is no number decides,
//!   an error being itself.
//! - **encoding** (IMPORTTEXT). A Windows code page number; 0 is the system's (1252 here). A
//!   byte order mark (UTF-8, UTF-16 either way) decides first, whatever is given. The default is
//!   UTF-8 read leniently: an invalid byte or unfinished sequence is U+FFFD. 1, -1 and TRUE (which
//!   is 1) are #VALUE!, as is text that is no number.
//!
//! The file: rows end at `\n`, `\r\n` or `\r`, and a final end adds no row. A field starting with
//! `"` runs to the closing quote (`""` is one), may hold line ends, and takes what follows the
//! closing quote up to the delimiter (`"z"w` is `zw`); a quote anywhere else is a character, so
//! a space before it keeps it (` "x"`). An empty line is a row of one empty text. Fields are
//! not trimmed. The array is as wide as the widest row; a short row is padded with empty text,
//! and a field beyond the width of the first row returned is #VALUE!.
//!
//! Conversion (unless text_only): a field is read by the number-text grammar of the locale
//! (numbers with their group and decimal separators, a sign or parentheses, a percent sign,
//! the locale's currency, dates and times, which become serial numbers); TRUE and FALSE in any
//! case, spaces around them allowed, are logicals; a number whose exponent overflows is #NUM!;
//! anything else stays text, including the error names (`#N/A`). Whether a field overflows is
//! read by the same grammar and separators as its number. Surrounding quotes do not stop
//! the conversion (`"1"` is 1), and empty fields are empty text.

use crate::call::EvalServices;
use crate::kernel::{Exit, Site, Step};
use crate::locale::{CalcEnvironment, DateSystem, FormatProfile, LocaleId};
use crate::udf::{UserFunction, UserFunctionContext};
use crate::value::{
    ArrayShape, CalcArray, CalcValue, CoreRef, ExcelText, NumericMode, WorksheetErrorCode,
};
use std::{fmt, rc::Rc};

/// The provider key the import functions are registered under in a callable table.
pub use calc_catalogue::{IMPORT_PROVIDER, ImportKind};
/// The functions that use the route, by catalogue spelling.
pub const IMPORT_FUNCTIONS: [&str; 2] = [
    calc_catalogue::ported::find(
        calc_catalogue::ported::importing::ENTRIES,
        calc_catalogue::FunctionId::new(calc_catalogue::ported::importing::CODE, 1),
    )
    .spelling,
    calc_catalogue::ported::find(
        calc_catalogue::ported::importing::ENTRIES,
        calc_catalogue::FunctionId::new(calc_catalogue::ported::importing::CODE, 2),
    )
    .spelling,
];

/// A host's way to read a file: the whole file as bytes, for an absolute path (the `file:///`
/// form already turned into one), or `None` when it cannot (missing, a folder, no access).
pub trait ImportRoute: fmt::Debug {
    /// Read the file bytes for a path, if the provider makes them available.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
    /// Read the file bytes for a specific import function (`IMPORTCSV` vs `IMPORTTEXT`).
    /// Implementations that do not distinguish the function inherit [`Self::read`].
    fn read_kind(&self, _kind: ImportKind, path: &str) -> Option<Vec<u8>> {
        self.read(path)
    }
}

/// Why a call ends before it has an array: with the value Excel gives, or refused because the
/// answer is not modelled.
#[derive(Debug)]
enum Stop {
    Answer(CalcValue),
    Refused(&'static str),
}

type Failure = Stop;

fn value_error() -> Failure {
    Stop::Answer(CalcValue::error(WorksheetErrorCode::Value))
}

fn calc_error() -> Failure {
    Stop::Answer(CalcValue::error(WorksheetErrorCode::Calc))
}

/// How a row of the file is cut into fields.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Delimiter {
    Text(Vec<char>),
    Widths(Vec<usize>),
}

/// A text encoding the import reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Encoding {
    /// UTF-8, read leniently (the default).
    Utf8,
    Windows1252,
    Latin1,
    Ascii,
    Cp437,
    Utf16Le,
    Utf16Be,
    /// Another installed Windows code page, which this build does not decode.
    Page(i64),
}

/// One call's arguments, read.
#[derive(Debug)]
struct Request {
    path: String,
    delimiter: Delimiter,
    skip: Option<i64>,
    take: Option<i64>,
    encoding: Encoding,
    text_only: bool,
    locale: Option<String>,
}

/// A value as the call first reads it: a LAMBDA is #VALUE! (as wherever a value is read), and an
/// error is itself. A LAMBDA's worksheet core is #CALC!, so it is told apart before the error.
fn passes(value: &CalcValue) -> Result<(), Failure> {
    if value.callable_value().is_some() {
        return Err(value_error());
    }
    match value.core_ref() {
        CoreRef::Error(_) => Err(Stop::Answer(value.clone())),
        _ => Ok(()),
    }
}

/// What an argument is read as before the call looks at any of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// Taken as given: the path, IMPORTTEXT's delimiter and the locale.
    Given,
    /// A whole number: skip_rows, take_rows, encoding and text_only.
    Whole,
}

/// The slots of a call's arguments, in order.
fn slots(kind: ImportKind) -> &'static [Slot] {
    use Slot::{Given, Whole};
    match kind {
        ImportKind::Csv => &[Given, Whole, Whole, Whole, Given],
        ImportKind::Text => &[Given, Given, Whole, Whole, Whole, Whole, Given],
    }
}

/// The arguments as the call reads them first, in order and before any is checked: an error is
/// the answer, a LAMBDA is #VALUE! (as wherever a value is read), and a whole-number argument is
/// read as every function reads one ([`Site::whole_number_argument`]): a logical is 1 or 0, and
/// text is read as worksheet number coercion reads it under the call's locale (plain decimal
/// text, and by VALUE's grammar a percentage, a fraction, a date or grouped digits), other text
/// #VALUE!, so its own #VALUE! comes before a later argument's error. Omitted and blank arguments
/// stay so. Only then are the path, the delimiter, the numbers' ranges and the locale checked,
/// and the file read.
///
/// Excel 16.0.20527, the full witness bank (3,021 IMPORTCSV and 3,149 IMPORTTEXT calls, all
/// without a file): `IMPORTCSV(1,"bad",#REF!)` is #VALUE! and `IMPORTCSV(1,"1.5",#REF!)` is
/// #REF!, so the numeric text passes; with a file, `"x"` and `""` as skip_rows are #VALUE!
/// (fixtures/import, i2.11, i2.13) and TRUE is 1 (i2.12). That text such as `"50%"` reads by the
/// locale's number text, as in every other function's number argument, is not measured here.
fn typed(
    site: &Site<'_>,
    kind: ImportKind,
    arguments: &[CalcValue],
) -> Result<Vec<CalcValue>, Failure> {
    let mut typed = Vec::with_capacity(arguments.len());
    for (index, (value, &slot)) in arguments.iter().zip(slots(kind)).enumerate() {
        passes(value)?;
        let read = match (slot, value.core_ref()) {
            (Slot::Given, _) | (_, CoreRef::Missing | CoreRef::Empty | CoreRef::Array(_)) => {
                value.clone()
            }
            (Slot::Whole, _) => match site.whole_number_argument(index, value) {
                Ok(number) => CalcValue::number(number),
                Err(Exit::Error(code)) => return Err(Stop::Answer(CalcValue::error(code))),
                Err(Exit::Fault(_)) => {
                    return Err(Stop::Refused(
                        "an import count, code page or text_only given as text whose number is not modelled",
                    ));
                }
            },
        };
        typed.push(read);
    }
    Ok(typed)
}

/// What the call gives on a host that reads no file: the answer its arguments decide
/// ([`Request::read`]), else #VALUE! for the file it cannot read.
pub(crate) fn without_file(
    site: &Site<'_>,
    kind: ImportKind,
    arguments: &[CalcValue],
) -> Step<CalcValue> {
    match Request::read(site, kind, arguments) {
        Err(Stop::Answer(answer)) => Ok(answer),
        Err(Stop::Refused(_)) => Err(site.not_modelled(None)),
        Ok(_) => Ok(CalcValue::error(WorksheetErrorCode::Value)),
    }
}

/// A whole-number argument as [`typed`] read it: a number truncates, omitted or blank is none.
/// A count past the 64-bit range is held at its end: as a row count it is past every file's
/// rows either way, and as a code page or text_only it is no value they take (#VALUE!).
fn whole(value: &CalcValue) -> Result<Option<i64>, Failure> {
    match value.core_ref() {
        CoreRef::Missing | CoreRef::Empty => Ok(None),
        CoreRef::Number(number) if number.is_finite() => Ok(Some(number.trunc() as i64)),
        _ => Err(value_error()),
    }
}

/// A path the route can read: an absolute drive path, or a `file:///` URL of one. Excel gives
/// #VALUE! for a relative path and for a UNC path (`\\localhost\c$\...`, fixtures/import i5.32).
fn windows_path(text: &str) -> Option<String> {
    let trimmed = text.trim_matches(' ');
    let path = match trimmed.get(..8) {
        Some(head) if head.eq_ignore_ascii_case("file:///") => &trimmed[8..],
        _ => trimmed,
    };
    let mut chars = path.chars();
    let (drive, colon, slash) = (chars.next(), chars.next(), chars.next());
    let absolute = drive.is_some_and(|c| c.is_ascii_alphabetic())
        && colon == Some(':')
        && matches!(slash, Some('\\' | '/'));
    absolute.then(|| path.to_owned())
}

impl Request {
    fn read(site: &Site<'_>, kind: ImportKind, arguments: &[CalcValue]) -> Result<Self, Failure> {
        let typed = typed(site, kind, arguments)?;
        let missing = CalcValue::missing();
        let at = |index: usize| typed.get(index).unwrap_or(&missing);
        let (delimiter_at, skip_at, take_at, encoding_at, text_only_at, locale_at) = match kind {
            ImportKind::Csv => (None, 1, 2, None, 3, 4),
            ImportKind::Text => (Some(1), 2, 3, Some(4), 5, 6),
        };
        let path = match at(0).core_ref() {
            CoreRef::Text(text) => windows_path(&text.to_string_lossy()).ok_or_else(value_error)?,
            _ => return Err(value_error()),
        };
        let delimiter = match delimiter_at {
            None => Delimiter::Text(vec![',']),
            Some(index) => delimiter(at(index))?,
        };
        let skip = whole(at(skip_at))?;
        let take = whole(at(take_at))?;
        let encoding = match encoding_at {
            None => Encoding::Utf8,
            Some(index) => encoding(whole(at(index))?)?,
        };
        // 0 or FALSE converts, 1 or TRUE leaves text; 2, 3 and -1 are #VALUE! (i3.4 to i3.6).
        let text_only = match whole(at(text_only_at))? {
            None | Some(0) => false,
            Some(1) => true,
            Some(_) => return Err(value_error()),
        };
        let locale = match at(locale_at).core_ref() {
            CoreRef::Missing | CoreRef::Empty => None,
            CoreRef::Text(text) => Some(text.to_string_lossy()),
            _ => return Err(value_error()),
        };
        if text_only && locale.is_some() {
            return Err(value_error());
        }
        Ok(Self {
            path,
            delimiter,
            skip,
            take,
            encoding,
            text_only,
            locale,
        })
    }
}

/// IMPORTTEXT's delimiter, already read by [`typed`].
fn delimiter(value: &CalcValue) -> Result<Delimiter, Failure> {
    // The positions ascend as the whole numbers written, compared before any is cut to an index:
    // a position past every line's end only gives empty fields.
    let widths = |numbers: Vec<f64>| -> Result<Delimiter, Failure> {
        let mut last: Option<f64> = None;
        let mut widths = Vec::with_capacity(numbers.len());
        for number in numbers {
            let position = number.trunc();
            if !number.is_finite() || number < 0.0 || last.is_some_and(|last| last >= position) {
                return Err(value_error());
            }
            last = Some(position);
            widths.push(position as usize);
        }
        Ok(Delimiter::Widths(widths))
    };
    match value.core_ref() {
        CoreRef::Missing | CoreRef::Empty => Ok(Delimiter::Text(vec!['\t'])),
        CoreRef::Text(text) => {
            let chars: Vec<char> = text.to_string_lossy().chars().collect();
            Ok(Delimiter::Text(if chars.is_empty() {
                vec!['\t']
            } else {
                chars
            }))
        }
        CoreRef::Number(number) => widths(vec![number]),
        CoreRef::Logical(logical) => widths(vec![f64::from(u8::from(logical))]),
        CoreRef::Array(array) => {
            let shape = array.shape();
            if shape.rows != 1 {
                return Err(value_error());
            }
            // The positions are read in order: the first that is no number decides, an error
            // being itself.
            let mut numbers = Vec::with_capacity(shape.cols);
            for element in array.iter_row_major() {
                passes(element)?;
                match element.core_ref() {
                    CoreRef::Number(number) => numbers.push(number),
                    _ => return Err(value_error()),
                }
            }
            widths(numbers)
        }
        _ => Err(value_error()),
    }
}

/// The code page a whole number names, omitted being the default (UTF-8 read leniently).
fn encoding(page: Option<i64>) -> Result<Encoding, Failure> {
    match page {
        None | Some(65001) => Ok(Encoding::Utf8),
        Some(0 | 1252) => Ok(Encoding::Windows1252),
        Some(28591) => Ok(Encoding::Latin1),
        Some(20127) => Ok(Encoding::Ascii),
        Some(437) => Ok(Encoding::Cp437),
        Some(1200) => Ok(Encoding::Utf16Le),
        Some(1201) => Ok(Encoding::Utf16Be),
        // Windows takes every installed code page (850, 1250 to 1258, 932, 936, 20105, 65000
        // and 12000 were read); 1, 99999 and the negatives are #VALUE!. Only the pages above
        // are decoded here: the others are accepted as arguments and refused when a file's
        // bytes are to be read by them, so they are not answered with a guess.
        Some(page @ 2..=99998) => Ok(Encoding::Page(page)),
        Some(_) => Err(value_error()),
    }
}

// --- decoding -----------------------------------------------------------------------------------

/// Code page 1252, bytes 80 to 9F (the five unassigned bytes read as their C1 controls).
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];
/// Code page 437, bytes 80 to FF.
const CP437_HIGH: [char; 128] = [
    '\u{00C7}', '\u{00FC}', '\u{00E9}', '\u{00E2}', '\u{00E4}', '\u{00E0}', '\u{00E5}', '\u{00E7}',
    '\u{00EA}', '\u{00EB}', '\u{00E8}', '\u{00EF}', '\u{00EE}', '\u{00EC}', '\u{00C4}', '\u{00C5}',
    '\u{00C9}', '\u{00E6}', '\u{00C6}', '\u{00F4}', '\u{00F6}', '\u{00F2}', '\u{00FB}', '\u{00F9}',
    '\u{00FF}', '\u{00D6}', '\u{00DC}', '\u{00A2}', '\u{00A3}', '\u{00A5}', '\u{20A7}', '\u{0192}',
    '\u{00E1}', '\u{00ED}', '\u{00F3}', '\u{00FA}', '\u{00F1}', '\u{00D1}', '\u{00AA}', '\u{00BA}',
    '\u{00BF}', '\u{2310}', '\u{00AC}', '\u{00BD}', '\u{00BC}', '\u{00A1}', '\u{00AB}', '\u{00BB}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{2561}', '\u{2562}', '\u{2556}',
    '\u{2555}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{255C}', '\u{255B}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{255E}', '\u{255F}',
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{2567}',
    '\u{2568}', '\u{2564}', '\u{2565}', '\u{2559}', '\u{2558}', '\u{2552}', '\u{2553}', '\u{256B}',
    '\u{256A}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{258C}', '\u{2590}', '\u{2580}',
    '\u{03B1}', '\u{00DF}', '\u{0393}', '\u{03C0}', '\u{03A3}', '\u{03C3}', '\u{00B5}', '\u{03C4}',
    '\u{03A6}', '\u{0398}', '\u{03A9}', '\u{03B4}', '\u{221E}', '\u{03C6}', '\u{03B5}', '\u{2229}',
    '\u{2261}', '\u{00B1}', '\u{2265}', '\u{2264}', '\u{2320}', '\u{2321}', '\u{00F7}', '\u{2248}',
    '\u{00B0}', '\u{2219}', '\u{00B7}', '\u{221A}', '\u{207F}', '\u{00B2}', '\u{25A0}', '\u{00A0}',
];

fn utf16_text(bytes: &[u8], little: bool) -> String {
    let units = bytes.chunks(2).map(|pair| {
        let (a, b) = (pair[0], pair.get(1).copied().unwrap_or(0));
        if little {
            u16::from_le_bytes([a, b])
        } else {
            u16::from_be_bytes([a, b])
        }
    });
    char::decode_utf16(units)
        .map(|c| c.unwrap_or('\u{FFFD}'))
        .collect()
}

/// The file's text: a byte order mark decides first, whatever encoding was named.
fn decode(bytes: &[u8], encoding: Encoding) -> Result<String, Failure> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Ok(utf16_text(rest, true));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Ok(utf16_text(rest, false));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(rest).into_owned());
    }
    Ok(match encoding {
        Encoding::Page(_) => {
            return Err(Stop::Refused(
                "an import code page this build does not decode",
            ));
        }
        Encoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        Encoding::Utf16Le => utf16_text(bytes, true),
        Encoding::Utf16Be => utf16_text(bytes, false),
        Encoding::Latin1 => bytes.iter().map(|&b| char::from(b)).collect(),
        Encoding::Ascii => bytes
            .iter()
            .map(|&b| if b < 0x80 { char::from(b) } else { '?' })
            .collect(),
        Encoding::Windows1252 => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => CP1252_HIGH[usize::from(b - 0x80)],
                _ => char::from(b),
            })
            .collect(),
        Encoding::Cp437 => bytes
            .iter()
            .map(|&b| {
                if b < 0x80 {
                    char::from(b)
                } else {
                    CP437_HIGH[usize::from(b - 0x80)]
                }
            })
            .collect(),
    })
}

// --- rows and fields ----------------------------------------------------------------------------

fn matches_at(chars: &[char], at: usize, delimiter: &[char]) -> bool {
    chars.get(at..at + delimiter.len()) == Some(delimiter)
}

/// How a workbook opens a text file: what separates its fields, whether separators in a row count as
/// one, and the mark around a field that holds one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFields {
    /// The characters that end a field.
    pub delimiters: Vec<char>,
    /// Whether delimiters that follow each other are one.
    pub consecutive: bool,
    /// The mark around a field.
    pub qualifier: Option<char>,
}

/// The rows of a text file as a workbook opens it. A byte order mark names the encoding; a file without
/// one is in the code page given, by default the Windows one (1252 here). None when this build does not
/// decode that code page.
pub fn text_file_rows(bytes: &[u8], fields: &TextFields, page: Option<i64>) -> Option<Vec<Vec<String>>> {
    let encoding = match page {
        None | Some(1252) => Encoding::Windows1252,
        Some(437) => Encoding::Cp437,
        Some(65001) => Encoding::Utf8,
        Some(_) if bytes.is_ascii() => Encoding::Ascii,
        Some(_) => return None,
    };
    let text = decode(bytes, encoding).ok()?;
    Some(split_rows(&text, fields.qualifier, |chars, at| {
        let ends = |at: usize| chars.get(at).is_some_and(|c| fields.delimiters.contains(c));
        match fields.consecutive {
            true => (at..).take_while(|&at| ends(at)).count(),
            false => usize::from(ends(at)),
        }
    }))
}

/// `bytes` read by the Windows code page 1252.
pub fn windows_1252_text(bytes: &[u8]) -> String {
    decode(bytes, Encoding::Windows1252).unwrap_or_default()
}

/// `text` in the Windows code page 1252; a character it lacks is `?`.
pub fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| match u32::from(c) {
            code @ (0..=0x7F | 0xA0..=0xFF) => code as u8,
            _ => CP1252_HIGH.iter().position(|&high| high == c).map_or(b'?', |at| at as u8 + 0x80),
        })
        .collect()
}

/// The rows of a delimited text, each a list of field texts (see the module notes).
fn delimited_rows(text: &str, delimiter: &[char]) -> Vec<Vec<String>> {
    split_rows(text, Some('"'), |chars, at| if matches_at(chars, at, delimiter) { delimiter.len() } else { 0 })
}

/// The rows of `text`: `delimiter` gives the length of the delimiter at a position, 0 for none there.
fn split_rows(text: &str, quote: Option<char>, delimiter: impl Fn(&[char], usize) -> usize) -> Vec<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut at = 0;
    let mut field_start = true;
    while at < chars.len() {
        let c = chars[at];
        if field_start && Some(c) == quote {
            at += 1;
            while at < chars.len() {
                if Some(chars[at]) == quote {
                    if chars.get(at + 1).copied() == quote {
                        field.push(c);
                        at += 2;
                        continue;
                    }
                    at += 1;
                    break;
                }
                field.push(chars[at]);
                at += 1;
            }
            field_start = false;
        } else if let length @ 1.. = delimiter(&chars, at) {
            row.push(std::mem::take(&mut field));
            at += length;
            field_start = true;
        } else if c == '\r' || c == '\n' {
            at += 1;
            if c == '\r' && chars.get(at) == Some(&'\n') {
                at += 1;
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
            field_start = true;
        } else {
            field.push(c);
            at += 1;
            field_start = false;
        }
    }
    if !row.is_empty() || !field.is_empty() || !field_start {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// Field values for a local comma QueryTable with the default double-quote qualifier.
/// The caller checks the saved text settings and validates the output dimensions.
pub fn local_comma_query_values(
    bytes: &[u8],
    mut environment: CalcEnvironment,
) -> Result<Vec<Vec<Option<CalcValue>>>, &'static str> {
    if bytes.len() > 1024 * 1024 || !bytes.is_ascii() || bytes.contains(&b'\t') || bytes.contains(&0) {
        return Err("The text query requires an unsupported file size, character set or delimiter");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "The text query encoding is unsupported")?;
    environment.profile = environment.profile.or_else(|| FormatProfile::for_culture("en-US"))
        .and_then(|profile| profile.with_separators(".", ","));
    if environment.profile.is_none() {
        return Err("The text query number format is unavailable");
    }
    delimited_rows(text, &[',']).into_iter().map(|row| {
        row.into_iter().map(|field| {
            if field.is_empty() {
                Ok(None)
            } else {
                convert(&field, &environment).map(Some)
                    .map_err(|_| "The text query contains an unsupported field value")
            }
        }).collect()
    }).collect()
}

/// The rows of a fixed-width text: columns start at the given positions.
fn fixed_rows(text: &str, widths: &[usize]) -> Vec<Vec<String>> {
    let mut lines = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let mut line = Vec::new();
    while at < chars.len() {
        let c = chars[at];
        at += 1;
        if c == '\r' || c == '\n' {
            if c == '\r' && chars.get(at) == Some(&'\n') {
                at += 1;
            }
            lines.push(std::mem::take(&mut line));
        } else {
            line.push(c);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
        .into_iter()
        .map(|line| {
            widths
                .iter()
                .enumerate()
                .map(|(index, &start)| {
                    let end = widths.get(index + 1).copied().unwrap_or(line.len());
                    let (start, end) = (start.min(line.len()), end.min(line.len()));
                    line[start..end].iter().collect()
                })
                .collect()
        })
        .collect()
}

/// Skip, then take, by the module notes: a negative count works from the end.
fn window(mut rows: Vec<Vec<String>>, skip: Option<i64>, take: Option<i64>) -> Vec<Vec<String>> {
    if let Some(skip) = skip {
        let count = usize::try_from(skip.unsigned_abs())
            .unwrap_or(usize::MAX)
            .min(rows.len());
        if skip >= 0 {
            rows.drain(..count);
        } else {
            rows.truncate(rows.len() - count);
        }
    }
    if let Some(take) = take {
        let count = usize::try_from(take.unsigned_abs())
            .unwrap_or(usize::MAX)
            .min(rows.len());
        if take >= 0 {
            rows.truncate(count);
        } else {
            rows.drain(..rows.len() - count);
        }
    }
    rows
}

// --- conversion ---------------------------------------------------------------------------------

/// The number-text profile of a call: the locale named, or the host's own settings, which are
/// the operating system's in Excel (Excel's answers in fixtures/import were taken on a Windows
/// set to en-ZA with the comma as its decimal separator and the space as its group separator).
fn profile(locale: Option<&str>, host: Option<FormatProfile>) -> Result<FormatProfile, Failure> {
    let Some(tag) = locale else {
        return host.ok_or(Stop::Refused(
            "an import whose default locale is the host's, which this calculation does not give",
        ));
    };
    let tag = tag.trim();
    // An import reads the region's own thousands separator, not the space Excel works with elsewhere:
    // "1 000,5" with an ordinary space is text under fr-FR (fixtures/import i8.11).
    let for_culture = |tag: &str| {
        let profile = FormatProfile::for_culture(tag)?;
        let own = if profile.id == LocaleId::FrFr { "\u{202F}" } else { profile.thousands_separator };
        Some(FormatProfile { thousands_separator: own, ..profile })
    };
    if let Some(profile) = for_culture(tag) {
        return Ok(profile);
    }
    // A language alone names its main region (`de` is `de-DE`).
    if tag.len() == 2 && tag.is_ascii() {
        let region = tag.to_ascii_uppercase();
        if let Some(profile) = for_culture(&format!("{tag}-{region}")) {
            return Ok(profile);
        }
    }
    Err(value_error())
}

fn text_value(text: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_utf16_code_units(
        text.encode_utf16().collect(),
    ))
}

/// A number in the import's own grammar (the same under every locale, with the locale's
/// separators and currency): a sign before, parentheses around or a minus after; a `%` before or
/// after; the locale's currency symbol before or after; digits with the group separator anywhere
/// among them (`1.5` is 15 where the group separator is the point), the decimal separator, an
/// exponent. A space after a sign, a second sign and a decimal point with no digit are not it.
/// The group separator is not checked to group three digits: under en-US, en-GB and ja-JP
/// `1,5` is 15, `2,25` is 225 and `-1,5` is -15 (fixtures/import i8.6, i8.18, i8.21).
/// A number whose exponent takes it past binary64 is infinite, which the field gives as #NUM!:
/// the same grammar, with the same separators, decides whether a field is a number and whether
/// it overflows (`1E+400` is #NUM! under every locale measured, fixtures/import i8.1 to i8.16,
/// while `1.5e3`, no number where the point is no separator, stays text).
fn own_number(field: &str, profile: &FormatProfile) -> Option<f64> {
    let mut text = field.trim_matches(' ');
    let mut negative = false;
    if let Some(inner) = text
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        negative = true;
        text = inner;
    } else if let Some(rest) = text.strip_prefix('-') {
        negative = true;
        text = rest;
    } else if let Some(rest) = text.strip_prefix('+') {
        text = rest;
    } else if let Some(rest) = text.strip_suffix('-') {
        negative = true;
        text = rest;
    }
    // A space next to the sign is not part of a number.
    if text.starts_with(' ') || text.ends_with(' ') {
        return None;
    }
    let mut percent = false;
    if let Some(rest) = text.strip_prefix('%') {
        percent = true;
        text = rest.trim_start_matches(' ');
    } else if let Some(rest) = text.strip_suffix('%') {
        percent = true;
        text = rest.trim_end_matches(' ');
    }
    let currency = profile.currency_symbol;
    if !currency.is_empty() {
        if let Some(rest) = text.strip_prefix(currency) {
            text = rest.trim_start_matches(' ');
        } else if let Some(rest) = text.strip_suffix(currency) {
            text = rest.trim_end_matches(' ');
        }
    }
    let (decimal, group) = (profile.decimal_separator, profile.thousands_separator);
    let mut digits = String::new();
    let (mut seen_digit, mut seen_decimal) = (false, false);
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            digits.push(c);
            seen_digit = true;
            rest = &rest[1..];
        } else if rest.starts_with(decimal) && !seen_decimal {
            digits.push('.');
            seen_decimal = true;
            rest = &rest[decimal.len()..];
        } else if rest.starts_with(group) && group != decimal && seen_digit && !seen_decimal {
            // A group separator belongs before the decimal separator (`2.000,25` is no number
            // under en-US).
            rest = &rest[group.len()..];
        } else if (c == 'e' || c == 'E') && seen_digit {
            let exponent = &rest[1..];
            let body = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits.push('e');
            digits.push_str(exponent);
            rest = "";
        } else {
            return None;
        }
    }
    if !seen_digit {
        return None;
    }
    if digits.starts_with('.') {
        digits.insert(0, '0');
    }
    if digits.contains(".e") {
        digits = digits.replace(".e", ".0e");
    }
    if digits.ends_with('.') {
        digits.push('0');
    }
    let mut number: f64 = digits.parse().ok()?;
    if percent {
        number /= 100.0;
    }
    // Minus zero is zero.
    Some(if negative && number != 0.0 {
        -number
    } else {
        number
    })
}

/// Whether `text` starts as `yyyy-m-d`, a date written year first.
fn iso_date(text: &str) -> bool {
    let mut parts = text.splitn(3, '-');
    let (Some(year), Some(month), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let day = rest.split([' ', 'T']).next().unwrap_or_default();
    let digits = |part: &str, most: usize| {
        (1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit())
    };
    year.len() == 4 && digits(year, 4) && digits(month, 2) && digits(day, 2)
}

/// A field as the call's conversion reads it.
fn convert(field: &str, environment: &CalcEnvironment) -> Result<CalcValue, Failure> {
    if field.is_empty() {
        return Ok(text_value(field));
    }
    let trimmed = field.trim_matches(' ');
    if trimmed.eq_ignore_ascii_case("TRUE") {
        return Ok(CalcValue::logical(true));
    }
    if trimmed.eq_ignore_ascii_case("FALSE") {
        return Ok(CalcValue::logical(false));
    }
    let profile = environment
        .profile
        .as_ref()
        .expect("a conversion has a profile");
    match own_number(field, profile) {
        Some(number) if number.is_infinite() => {
            return Ok(CalcValue::error(WorksheetErrorCode::Num));
        }
        Some(number) => return Ok(CalcValue::number(number)),
        None => {}
    }
    // Dates and times are read by VALUE's grammar under the locale. What it reads as a number is
    // not the import's: `- 1` is text here and -1 there.
    // A symbol beyond ASCII that is no digit or space is in no date or time.
    if field.chars().any(|c| !c.is_ascii())
        && field
            .chars()
            .all(|c| c.is_ascii() || !(c.is_numeric() || c.is_whitespace()))
    {
        return Ok(text_value(field));
    }
    let units: Vec<u16> = field.encode_utf16().collect();
    // A year first and four digits long is read the same under every locale.
    let year_first = FormatProfile {
        short_date_order: crate::locale::DateComponentOrder::Ymd,
        ..*profile
    };
    let context = crate::value_text::ReadContext::new(
        if iso_date(trimmed) { &year_first } else { profile },
        environment.date_system,
        environment.now,
    );
    match crate::value_text::read(&units, &context) {
        Ok(crate::value_text::Reading::DateTime(serial)) => Ok(CalcValue::number(serial)),
        Ok(crate::value_text::Reading::Number(_)) | Err(crate::value_text::Unread::Rejected) => {
            Ok(text_value(field))
        }
        Err(crate::value_text::Unread::NotModelled) => Err(Stop::Refused(
            "an import field that is not modelled as number text in this locale",
        )),
    }
}

/// The imported array of one call's bytes, under the calculation's settings when it has them.
fn build(
    request: &Request,
    bytes: &[u8],
    host: Option<CalcEnvironment>,
) -> Result<CalcValue, Failure> {
    let text = decode(bytes, request.encoding)?;
    let rows = match &request.delimiter {
        Delimiter::Text(delimiter) => delimited_rows(&text, delimiter),
        Delimiter::Widths(widths) => fixed_rows(&text, widths),
    };
    let rows = window(rows, request.skip, request.take);
    let Some(first) = rows.first() else {
        return Err(calc_error());
    };
    // The first row sets the width, and one column more holds #VALUE! where a longer row has a
    // field past it, however many it has (ragged3.csv's third row has two: i6.3 is 3 by 4).
    let base = first.len();
    let width = if rows.iter().any(|row| row.len() > base) {
        base + 1
    } else {
        base
    };
    // Conversion reads dates in the workbook's date system and yearless dates by its clock.
    let environment = if request.text_only {
        None
    } else {
        let host = host.unwrap_or(CalcEnvironment::dates(DateSystem::System1900));
        Some(CalcEnvironment {
            profile: Some(profile(request.locale.as_deref(), host.profile)?),
            ..host
        })
    };
    let mut cells = Vec::with_capacity(rows.len() * width);
    for row in &rows {
        for column in 0..width {
            cells.push(match row.get(column) {
                Some(_) if column >= base => CalcValue::error(WorksheetErrorCode::Value),
                Some(field) => match &environment {
                    Some(environment) => convert(field, environment)?,
                    None => text_value(field),
                },
                None => text_value(""),
            });
        }
    }
    let shape = ArrayShape {
        rows: rows.len(),
        cols: width,
    };
    match CalcArray::new(shape, cells) {
        Some(array) if shape.rows == 1 && shape.cols == 1 => {
            Ok(array.get(0, 0).cloned().expect("one cell"))
        }
        Some(array) => Ok(CalcValue::array(array)),
        None => Err(Stop::Refused("an import's cells do not fill its shape")),
    }
}

// --- the function -------------------------------------------------------------------------------

/// One of the import functions as a host registers it, bound to the host's route.
#[derive(Debug)]
pub struct ImportFunction {
    id: crate::catalogue::FunctionId,
    kind: ImportKind,
    route: Rc<dyn ImportRoute>,
}

impl ImportFunction {
    /// The function of [`IMPORT_FUNCTIONS`] spelled `spelling`, on `route`.
    pub fn new(spelling: &str, route: Rc<dyn ImportRoute>) -> Option<Self> {
        let target = crate::catalogue()
            .resolve_surface(crate::Notation::Call, spelling)
            .ok()?;
        if target.spelling() != spelling {
            return None;
        }
        let crate::EntryKind::HostRoute {
            route: crate::HostRouteKind::Import(kind),
            ..
        } = target.kind()
        else {
            return None;
        };
        Some(Self {
            id: target.id(),
            kind,
            route,
        })
    }

    fn element(&self, site: &Site<'_>, arguments: &[CalcValue]) -> Result<CalcValue, Failure> {
        let request = Request::read(site, self.kind, arguments)?;
        let Some(bytes) = self.route.read_kind(self.kind, &request.path) else {
            return Err(value_error());
        };
        build(&request, &bytes, site.environment().copied())
    }

    /// The call under the calculation's settings, when it has them: the arguments are read as
    /// the catalogue's functions read theirs ([`Site`]).
    fn calculated(
        &self,
        arguments: &[CalcValue],
        host: Option<CalcEnvironment>,
    ) -> Result<CalcValue, Failure> {
        let mode = NumericMode::Fast;
        let services = EvalServices::new(&mode);
        let services = match host.as_ref() {
            Some(environment) => services.with_environment(environment),
            None => services,
        };
        self.lifted_call(&Site::new(self.id, &services), arguments)
    }

    fn lifted_call(&self, site: &Site<'_>, arguments: &[CalcValue]) -> Result<CalcValue, Failure> {
        // IMPORTTEXT's delimiter may be an array of widths: it is an argument, not a lift.
        let held = if self.kind == ImportKind::Text {
            arguments.get(1).cloned()
        } else {
            None
        };
        let mut lifting = arguments.to_vec();
        if held.is_some() {
            lifting[1] = CalcValue::missing();
        }
        let (shape, mut elements) = crate::fetch::lifted(&lifting);
        if let Some(delimiter) = held {
            for element in &mut elements {
                element[1] = delimiter.clone();
            }
        }
        if elements.len() == 1 {
            return self.element(site, &elements[0]);
        }
        // Each element of a lifted call gives its first cell.
        let mut cells = Vec::with_capacity(elements.len());
        for element in &elements {
            let value = match self.element(site, element) {
                Ok(value) => value,
                Err(Stop::Answer(value)) => value,
                Err(refused) => return Err(refused),
            };
            cells.push(match value.as_array() {
                Some(array) => array.get(0, 0).cloned().expect("a non-empty array"),
                None => value,
            });
        }
        CalcArray::new(shape, cells)
            .map(CalcValue::array)
            .ok_or(Stop::Refused(
                "a lifted import's cells do not fill its shape",
            ))
    }
}

impl UserFunction for ImportFunction {
    fn always_beyond_arguments(&self) -> Option<crate::BeyondArguments> {
        Some(crate::BeyondArguments::LiveData)
    }

    fn call(&self, arguments: &[CalcValue]) -> Result<CalcValue, String> {
        match self.calculated(arguments, None) {
            Ok(value) | Err(Stop::Answer(value)) => Ok(value),
            Err(Stop::Refused(why)) => Err(why.to_owned()),
        }
    }

    fn call_with_context(
        &self,
        arguments: &[CalcValue],
        context: &mut dyn UserFunctionContext,
    ) -> Result<CalcValue, String> {
        let arguments = arguments
            .iter()
            .map(|value| match value.as_reference() {
                Some(reference) => context.argument_values_of(reference),
                None => Ok(value.clone()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        match self.calculated(&arguments, context.environment()) {
            Ok(value) | Err(Stop::Answer(value)) => Ok(value),
            Err(Stop::Refused(why)) => Err(context.refuse_by(why, "dc-zmk")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str, tag: &str) -> CalcValue {
        let environment = CalcEnvironment {
            profile: FormatProfile::for_culture(tag),
            ..CalcEnvironment::dates(DateSystem::System1900)
        };
        match convert(text, &environment) {
            Ok(value) => value,
            Err(_) => panic!("{text} under {tag} is answered"),
        }
    }

    /// One grammar, with the locale's separators, decides both whether a field is a number and
    /// whether it overflows: a group mark before an overflowing exponent is still #NUM!, and a
    /// point that is no separator keeps the field text however large its exponent.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn overflow_is_read_by_the_numbers_own_grammar() {
        let num = CalcValue::error(WorksheetErrorCode::Num);
        assert_eq!(field("1E+400", "en-US"), num);
        assert_eq!(field("1,000e306", "en-US"), num);
        assert_eq!(field("1.000,5e306", "de-DE"), num);
        assert_eq!(field("1,5e3", "de-DE"), CalcValue::number(1500.0));
        assert_eq!(field("1,000e3", "en-US"), CalcValue::number(1_000_000.0));
        assert_eq!(field("1,5e400", "en-US"), num);
        // The group mark groups no fixed number of digits: Excel gives 15, 225 and -15 for
        // `1,5`, `2,25` and `-1,5` under en-US (fixtures/import i8.6).
        assert_eq!(field("1,5", "en-US"), CalcValue::number(15.0));
        assert_eq!(field("2,25", "en-US"), CalcValue::number(225.0));
        assert_eq!(field("-1,5", "en-US"), CalcValue::number(-15.0));
        // A point that is the group mark is one too: `1.5` is 15 under de-DE (i3.22).
        assert_eq!(field("1.5", "de-DE"), CalcValue::number(15.0));
        assert_eq!(field("1.5e400", "fr-FR"), text_value("1.5e400"));
    }

    #[derive(Debug)]
    struct Handle;

    impl crate::value::OpaqueCallable for Handle {
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// A LAMBDA, whose worksheet core is #CALC!.
    fn a_lambda() -> CalcValue {
        CalcValue::callable(crate::value::CallableValue::new(
            crate::value::CallableArityShape::exact(1),
            "LAMBDA(x,x)",
            std::sync::Arc::new(Handle),
        ))
    }

    /// A LAMBDA read as an argument, or as a position of IMPORTTEXT's widths, is #VALUE!, in its
    /// place among the arguments; its #CALC! core is not taken for an error argument.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_lambda_argument_is_value_not_its_calc_core() {
        let mode = NumericMode::Fast;
        let services = EvalServices::new(&mode);
        let site = Site::new(
            calc_catalogue::FunctionId::new(calc_catalogue::ported::importing::CODE, 2),
            &services,
        );
        let value = CalcValue::error(WorksheetErrorCode::Value);
        let reference = CalcValue::error(WorksheetErrorCode::Ref);
        let path = text_value("C:\\none\\test.txt");
        let read = |kind, arguments: &[CalcValue]| match Request::read(&site, kind, arguments) {
            Err(Stop::Answer(answer)) => answer,
            other => panic!("{arguments:?} is answered, not {other:?}"),
        };
        assert_eq!(read(ImportKind::Csv, &[a_lambda()]), value);
        assert_eq!(
            read(ImportKind::Csv, &[a_lambda(), reference.clone()]),
            value
        );
        assert_eq!(
            read(
                ImportKind::Csv,
                &[path.clone(), reference.clone(), a_lambda()]
            ),
            reference
        );
        assert_eq!(read(ImportKind::Text, &[path.clone(), a_lambda()]), value);
        let widths = CalcArray::new(
            ArrayShape { rows: 1, cols: 2 },
            vec![CalcValue::number(1.0), a_lambda()],
        )
        .expect("two cells");
        assert_eq!(
            read(ImportKind::Text, &[path, CalcValue::array(widths)]),
            value
        );
    }
}
