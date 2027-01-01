//! The format-code compiler: one pass from a code to its checked sections, the one reader of a
//! code's structure that TEXT, cell display and CELL's colour use. Only the decimal and group
//! tokens come from the regional settings; every rule here holds for every locale. Excel reads the
//! whole code before it formats anything, so a code it rejects is #VALUE! for every value, a
//! number, a text or a logical, whichever section the value would use (Excel 16.0.20625 en-ZA
//! through Touchstone, lane fxc2 dc-l9ro1 and sweep280 numbers/TEXT-brackets.txt,
//! TEXT-conditions.txt, TEXT-signs.txt, TEXT-items.txt and TEXT-runs.txt).
//!
//! **Sections.** A code splits at `;` outside quotes; `\`, `_` and `*` take the next character with
//! them. It has at most four sections. The last may be a text section (`@`); a text section before
//! the last is rejected, and a fourth section holds text, literals or General only (`0;0;0;0`,
//! `0;0;0;%` and `0;0;0;d` are rejected, `0;0;0;General` is accepted).
//!
//! **Bracket tokens**, wherever they stand in a section: a colour (`[Red]` and the seven other
//! names in any case, trailing spaces allowed; `[ColorN]` with N from 1 to 56, leading zeros and
//! spaces allowed), a condition, a digit style (`[DBNum1]` to `[DBNum4]`), a currency or locale tag
//! (`[$R-1C09]`) and an elapsed field (`[h]`). Anything else (`[Foo]`, `[Color57]`, `[NatNum1]`,
//! `[]`, `[ Red]`) and an unclosed `[` are rejected, and so is a second token of one kind in a
//! section. A section of colours, conditions and digit styles alone writes General.
//!
//! **Conditions** stand in the first two sections only. A condition is an operator (`<`, `<=`,
//! `<>`, `>`, `>=`, `=`) and the longest number that reads after it, 0 when none does: `[=>5]` is
//! `=0`, `[><5]` is `>0`, `[>1,5]` is `>1`, `[>a]` is `>0`.
//!
//! **Items.** A section holds at most 32 items: a run of digit placeholders with its decimal point
//! and group tokens, a run of literal text, and each `%`, `/`, exponent, `@`, `General` and date
//! or time field (`"0x"` sixteen times is accepted, with one more `0` rejected).
//!
//! **Kinds.** A section takes a kind from its first typed token: a number token (`0 # ? 1-9`, the
//! decimal point, `%`, `E+` `E-`), a date token (`y`, `b`, `e`, `d`, `m`, `h`, `s`, `aaa`, `AM/PM`,
//! `A/P`, an elapsed `[h]`) or the text placeholder `@`, and a token of another kind rejects the
//! code. After a date token the decimal point is a literal or starts fractional seconds, which take
//! `0`s only (`Y.0`; `Y.#` and `Y.1` are rejected), and `/` is a date separator. In a number
//! section `/` is a fraction: a digit or the point must stand before it and a digit after it
//! (`./0` and `0/a0` are accepted, `%/0`, `-/0` and `0/a` are not); a `/` with no kind before it is
//! rejected (`/0`, `X/Y`). An exponent takes a digit before it and one after it (`E-0` and `0E-` are
//! rejected), and a section takes one (`0E+0E+0`, `0E+0.0E+0` and `0;0E+0E+0` are rejected, Excel
//! 16.0.20625, 2026-12-19, sweep280 text/r10 exp2.txt). A calendar prefix (`B1`, `B2` first in the section, one after another allowed) takes
//! no digit after it. A `_`, `*` or `\` with nothing after it, an unclosed quote and a bare `E` are
//! rejected.

use std::cell::RefCell;
use std::rc::Rc;

use super::datetime::{DateTimeFormat, classify_datetime_format};
use super::numerals::NumberingStyle;
use super::{Failure, FormatColor};
use crate::locale::LocaleId;

/// The kind a section takes from its first typed token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Number,
    Date,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Operator {
    Less,
    LessEqual,
    NotEqual,
    Greater,
    GreaterEqual,
    Equal,
}

/// A section's condition: `[>100]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Condition {
    operator: Operator,
    threshold: f64,
}

impl Condition {
    /// The token's inside (`>100`), `None` when it is no condition, and an error when its
    /// threshold rejects the code ([`leading_number`]).
    fn read(token: &str, decimal: char) -> Option<Result<Self, Failure>> {
        let (operator, rest) = match token.as_bytes() {
            [b'<', b'=', ..] => (Operator::LessEqual, &token[2..]),
            [b'<', b'>', ..] => (Operator::NotEqual, &token[2..]),
            [b'<', ..] => (Operator::Less, &token[1..]),
            [b'>', b'=', ..] => (Operator::GreaterEqual, &token[2..]),
            [b'>', ..] => (Operator::Greater, &token[1..]),
            [b'=', ..] => (Operator::Equal, &token[1..]),
            _ => return None,
        };
        Some(leading_number(rest, decimal).map(|threshold| Self { operator, threshold }).ok_or(Failure::Value))
    }

    /// Whether `value` meets the condition. The value less the threshold decides: negative is
    /// less, +0 or a positive number whose high 16 bits are zero (below 2^-1026) equal, as the
    /// sections without conditions read a number as zero ([`crate::catalogue::excel_hi16_zero`]),
    /// and anything else greater (Excel 16.0.20625: TEXT(EXP(-740),"[=0]""z"";""nz""") is "z").
    fn holds(self, value: f64) -> bool {
        let difference = crate::ported::excel_numeric::excel_x87_sub(value, self.threshold);
        let order = if difference < 0.0 {
            std::cmp::Ordering::Less
        } else if crate::catalogue::excel_hi16_zero(difference) {
            std::cmp::Ordering::Equal
        } else {
            std::cmp::Ordering::Greater
        };
        match self.operator {
            Operator::Less => order.is_lt(),
            Operator::LessEqual => order.is_le(),
            Operator::NotEqual => order.is_ne(),
            Operator::Greater => order.is_gt(),
            Operator::GreaterEqual => order.is_ge(),
            Operator::Equal => order.is_eq(),
        }
    }

    /// Whether the section with this condition writes a number without its minus sign: when the
    /// condition admits negative numbers only (`[<0]`, `[<=-1]`, `[=-5]`; `[<=0]` and `[<1]`
    /// write the minus).
    fn negative_only(self) -> bool {
        let t = self.threshold;
        match self.operator {
            Operator::Less => t <= 0.0,
            Operator::LessEqual | Operator::Equal => t < 0.0,
            _ => false,
        }
    }

    /// Whether the section that takes the numbers this first section's condition leaves writes
    /// them without the minus sign: when the condition is an inequality whose threshold is 0 or
    /// below (`[>0]`, `[>=0]`, `[>-1]`, `[<=-1]`; after `[>9]`, `[>=1]` and `[=0]` the minus is
    /// written).
    fn leaves_negatives(self) -> bool {
        self.operator != Operator::Equal && self.threshold <= 0.0
    }
}

/// The longest decimal number at the start of `text` after spaces, 0 when none, read as VALUE reads
/// number text ([`crate::value_text::decimal`]): its first 15 digits, a value below the normal range
/// as 0, and `None` when its decimal point lies past 308 places either way, which rejects the code
/// (Excel 16.0.20625, 2026-12-17, sweep280 text/r5 switchsub.txt and condrange.txt: `[>9.99e307]`,
/// `[>1e-309]` and `[>-1e307]` are read, `[=1e308]`, `[>1.7e308]`, `[<1e309]` and `[>1e-400]` make
/// TEXT #VALUE!, and `[=2.2250738585072E-308]` is `[=0]`), and `None` for an exponent letter
/// without digits.
fn leading_number(text: &str, decimal: char) -> Option<f64> {
    let text = text.trim_start_matches(' ');
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    let negative = chars.first() == Some(&'-');
    if matches!(chars.first(), Some('+' | '-')) {
        at = 1;
    }
    let mut digits = String::new();
    let mut fraction_digits = 0i64;
    while let Some(&c) = chars.get(at).filter(|c| c.is_ascii_digit()) {
        digits.push(c);
        at += 1;
    }
    if chars.get(at) == Some(&decimal) {
        at += 1;
        while let Some(&c) = chars.get(at).filter(|c| c.is_ascii_digit()) {
            digits.push(c);
            fraction_digits += 1;
            at += 1;
        }
    }
    if digits.is_empty() {
        return Some(0.0);
    }
    let mut exponent = 0i64;
    if let Some('e' | 'E') = chars.get(at) {
        let mut next = at + 1;
        let exponent_negative = chars.get(next) == Some(&'-');
        if matches!(chars.get(next), Some('+' | '-')) {
            next += 1;
        }
        let first_digit = next;
        while let Some(&c) = chars.get(next).filter(|c| c.is_ascii_digit()) {
            exponent = (exponent * 10 + i64::from(c as u8 - b'0')).min(1_000_000);
            next += 1;
        }
        // An exponent letter after the digits needs digits of its own (r14 t2: `[>1e]`, `[>1E]`,
        // `[>1e+]`, `[>1ex]` and `[=5e]` make TEXT #VALUE!; `[>1x]`, `[>1e5x]` and `[>e5]` are read).
        if next == first_digit {
            return None;
        }
        if exponent_negative {
            exponent = -exponent;
        }
    }
    let magnitude = crate::value_text::decimal(&digits, exponent - fraction_digits)?;
    Some(if negative { -magnitude } else { magnitude })
}

/// One section, its bracket tokens read: what the section shows (`body`, with colours,
/// conditions and digit styles dropped, a currency symbol quoted and an elapsed field kept), and
/// the facts the tokens give. The locale tag's facts (names, calendar, digits) are the first
/// section's in every section; its position and its currency symbol are each section's own.
pub(crate) struct Section {
    /// The section as written.
    pub(crate) text: String,
    pub(crate) body: String,
    pub(crate) kind: Option<Kind>,
    /// What the body is as a date, with the decimal token the code was compiled for.
    pub(crate) dated: DateTimeFormat,
    pub(crate) condition: Option<Condition>,
    pub(crate) color: Option<FormatColor>,
    /// A section of colours, conditions and digit styles alone writes General.
    pub(crate) general: bool,
    pub(crate) name_locale: Option<LocaleId>,
    pub(crate) name_lcid: Option<u32>,
    /// The sublanguage (bits 10 to 15) of a locale tag written as a number, which can change a long
    /// month name ([`super::names::windows_long_month`]).
    pub(crate) sublanguage: Option<u16>,
    pub(crate) locale_declared: bool,
    /// A `[$...]` tag, which can name a currency without a locale.
    pub(crate) tagged: bool,
    pub(crate) packed_calendar: Option<u8>,
    pub(crate) locale_position: Option<usize>,
    pub(crate) numbering: Option<NumberingStyle>,
    /// A system long date or time tag: a number section writes the regional settings' pattern
    /// instead of its own body.
    pub(crate) system: Option<SystemPattern>,
}

/// The patterns of the regional settings a tag names ([`locale_tag`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SystemPattern {
    LongDate,
    Time,
}

impl Section {
    /// Whether a literal of this number or text section holds an ASCII letter, quoted or alone: a
    /// literal that names the locale's currency symbol in another case is written as the symbol,
    /// so its letters' case reads the regional settings (an escaped letter does not). `General`, an exponent and a
    /// calendar prefix are no literals.
    pub(crate) fn literal_letters(&self) -> bool {
        let chars: Vec<char> = self.body.chars().collect();
        let mut at = 0;
        while let Some(&c) = chars.get(at) {
            let rest = || chars[at..].iter().take(7).collect::<String>();
            match c {
                '"' => {
                    let close = chars[at + 1..].iter().position(|&q| q == '"').map_or(chars.len(), |p| at + 1 + p);
                    if chars[at + 1..close].iter().any(char::is_ascii_alphabetic) {
                        return true;
                    }
                    at = close + 1;
                }
                // An escaped letter is written as it is.
                '\\' | '_' | '*' => at += 2,
                'E' | 'e' if matches!(chars.get(at + 1), Some('+' | '-')) => at += 2,
                'b' | 'B' if at == 0 && matches!(chars.get(1), Some('1' | '2')) => at += 2,
                _ if rest().eq_ignore_ascii_case("general") => at += 7,
                _ if c.is_ascii_alphabetic() => return true,
                _ => at += 1,
            }
        }
        false
    }
}

/// A compiled format code: its checked sections.
pub(crate) struct Code {
    pub(crate) sections: Vec<Section>,
}

/// The section a number is written with: `None` for the General a lone conditioned section
/// leaves, and whether the minus sign is left out (the section shows the magnitude).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) section: Option<usize>,
    pub(crate) magnitude: bool,
}

impl Code {
    /// How many sections are for numbers: up to three, not counting a last text section.
    pub(super) fn number_sections(&self) -> usize {
        let count = self.sections.len();
        let text_last = count <= 3 && count > 1 && self.sections[count - 1].kind == Some(Kind::Text);
        let count = (if text_last { count - 1 } else { count }).min(3);
        if count == 3 && self.passes_over_a_dated_third() { 2 } else { count }
    }

    /// Whether a third section takes no number, so that the second takes every number the first leaves: a section of
    /// date fields alone with a language tag that names no currency symbol, after a first section with a condition
    /// that is not itself of date fields alone, and a second without one (Excel 16.0.20729, 2026-12-25,
    /// functions-text-round-3: of 7295.92, "[>40000]0;""n"";[$-409]mm" writes n and of -5 it writes -n, while
    /// "[>40000]yy;;[$-409]mm", "[>40000]0;;mm", "[>40000]0;;[$-409]mm:ss" and "[>40000]0;;[$R-1C09]mm" write the
    /// third section).
    fn passes_over_a_dated_third(&self) -> bool {
        let [first, second, third, ..] = self.sections.as_slice() else { return false };
        let dates_alone = |section: &Section| {
            section.kind == Some(Kind::Date) && super::datetime::shown_parts(&section.body) == (true, false)
        };
        first.condition.is_some()
            && second.condition.is_none()
            && third.locale_position.is_some()
            && third.text.contains("[$-")
            && first.kind.is_some()
            && !dates_alone(first)
            && dates_alone(third)
    }

    /// The section a number is written with. Without conditions: one section for every number;
    /// two split at zero, the negatives in the second, written without their minus sign; three
    /// for the positive, the negative and the other numbers. A condition replaces the first
    /// section's default `>0` or the second's `<0`; with a conditioned first section and two
    /// sections, the second takes every other number, and a lone conditioned section leaves them
    /// to General. A number that meets no section is #VALUE!.
    pub(crate) fn for_number(&self, value: f64) -> Result<Choice, Failure> {
        let count = self.number_sections();
        let first = self.sections[0].condition;
        let second = self.sections.get(1).and_then(|section| section.condition).filter(|_| count > 1);
        let at = |section, magnitude| Ok(Choice { section: Some(section), magnitude });
        // A positive number whose high 16 bits are zero (below 2^-1026) is zero here, as it is
        // to a condition ([`Condition::holds`]; r14 s02text: `=TEXT(2^-1027,"0;[=0]""zero"";0")`
        // is "zero", 2^-1026 "0").
        let positive = value > 0.0 && !crate::catalogue::excel_hi16_zero(value);
        if first.is_none() && second.is_none() {
            return match count {
                1 => at(0, false),
                2 if value < 0.0 => at(1, true),
                2 => at(0, false),
                _ if positive => at(0, false),
                _ if value < 0.0 => at(1, true),
                _ => at(2, false),
            };
        }
        match first {
            Some(condition) if condition.holds(value) => return at(0, condition.negative_only()),
            None if positive => return at(0, false),
            _ => {}
        }
        if count == 1 {
            // A text section after the lone conditioned section writes no number (r14 t3:
            // TEXT(3,"[>5]0;@") and TEXT(7,"[<5]0;""x""@") are #VALUE!, TEXT(3,"[>5]0") is 3).
            if self.sections.len() > 1 {
                return Err(Failure::Value);
            }
            let magnitude = first.is_some_and(Condition::leaves_negatives);
            return Ok(Choice { section: None, magnitude });
        }
        match (second, first) {
            (Some(condition), _) if condition.holds(value) => return at(1, condition.negative_only()),
            (Some(_), _) => {}
            (None, Some(first)) if count == 2 => return at(1, first.leaves_negatives()),
            (None, _) if value < 0.0 => return at(1, true),
            (None, _) => {}
        }
        if count == 3 { at(2, false) } else { Err(Failure::Value) }
    }

    /// The section a text is written with: the fourth, or a last section holding `@` (Excel
    /// 16.0.20625: TEXT("a", "; @") is " a").
    pub(crate) fn for_text(&self) -> Option<usize> {
        match self.sections.len() {
            4 => Some(3),
            n if self.sections[n - 1].kind == Some(Kind::Text) => Some(n - 1),
            _ => None,
        }
    }
}

/// The sections of a code, split at `;` outside quotes; `\`, `_` and `*` take the next
/// character with them (Excel 16.0.20625: "Y_;" is one section).
pub(crate) fn split(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut escaped) = (false, false);
    for ch in code.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' | '_' | '*' if !quoted => {
                current.push(ch);
                escaped = true;
            }
            '"' => {
                current.push(ch);
                quoted = !quoted;
            }
            ';' if !quoted => out.push(std::mem::take(&mut current)),
            _ => current.push(ch),
        }
    }
    out.push(current);
    out
}
/// How many compiled codes a thread keeps.
const KEPT_CODES: usize = 16;

/// A code, its decimal and group tokens, and what they compile to.
type KeptCode = (String, char, Option<char>, Result<Rc<Code>, Failure>);

thread_local! {
    /// The codes compiled last, the newest at the end: a column of TEXT formulas has one for all its cells.
    static KEPT: RefCell<Vec<KeptCode>> = const { RefCell::new(Vec::new()) };
}

/// `code` compiled with the decimal and group tokens of its regional settings.
pub(crate) fn compile(code: &str, decimal: char, group: Option<char>) -> Result<Rc<Code>, Failure> {
    let kept = KEPT.with_borrow(|kept| {
        let found = kept.iter().rev().find(|held| held.0 == code && (held.1, held.2) == (decimal, group));
        found.map(|held| held.3.clone())
    });
    if let Some(compiled) = kept {
        return compiled;
    }
    let compiled = compile_anew(code, decimal, group).map(Rc::new);
    KEPT.with_borrow_mut(|kept| {
        if kept.len() == KEPT_CODES {
            drop(kept.remove(0));
        }
        kept.push((code.to_owned(), decimal, group, compiled.clone()));
    });
    compiled
}

fn compile_anew(code: &str, decimal: char, group: Option<char>) -> Result<Code, Failure> {
    let raw = split(&super::accents::plain(code, decimal, group)?);
    if raw.len() > 4 {
        return Err(Failure::Value);
    }
    let mut sections = Vec::with_capacity(raw.len());
    for (index, text) in raw.iter().enumerate() {
        let mut section = brackets(text, decimal)?;
        let chars: Vec<char> = text.chars().collect();
        section.kind = section_kind(&chars, decimal, group)?;
        // A section that begins with A/P spoils the code whichever section writes the value (Excel 16.0.20729 en-ZA,
        // docs/reviews/smart-fuzzer/short-time.md: TEXT(1,"0;A/P") and TEXT(1,"[$-409]A/P h") are #VALUE!).
        if section.body.get(..3).is_some_and(|head| head.eq_ignore_ascii_case("a/p")) {
            return Err(Failure::Value);
        }
        section.dated = classify_datetime_format(&section.body, decimal);
        if section.dated == DateTimeFormat::InvalidDateTime {
            return Err(Failure::Value);
        }
        if section.condition.is_some() && (index >= 2 || section.kind == Some(Kind::Text)) {
            return Err(Failure::Value);
        }
        sections.push(section);
    }
    let last = sections.len() - 1;
    for (index, section) in sections.iter().enumerate() {
        match section.kind {
            Some(Kind::Text) if index < last => return Err(Failure::Value),
            Some(Kind::Number | Kind::Date) if index == 3 => return Err(Failure::Value),
            _ => {}
        }
    }
    let (first, rest) = sections.split_first_mut().expect("a code has a section");
    for section in rest {
        section.name_locale = first.name_locale;
        section.name_lcid = first.name_lcid;
        section.sublanguage = first.sublanguage;
        section.locale_declared = first.locale_declared;
        section.tagged = first.tagged;
        section.packed_calendar = first.packed_calendar;
        section.numbering = first.numbering;
        // The first section alone decides about the system's date or time (docs/reviews/smart-fuzzer/
        // system-sections.md: TEXT(45000,"[<1]h:mm;[$-F800]yyyy-mm-dd") is 2023-03-15).
        // A later section with digits writes its number all the same (functions/text-system-tags 0042:
        // TEXT(-1,"[$-F800]dddd;0") is 1).
        section.system = first.system.filter(|_| section.kind != Some(Kind::Number));
    }
    Ok(Code { sections })
}

/// Whether the bracket tokens of `code` reject it, a fact that reads no regional setting.
pub(crate) fn brackets_rejected(code: &str) -> bool {
    let raw = split(code);
    raw.len() > 4 || raw.iter().any(|section| brackets(section, '.') == Err(Failure::Value))
}

impl PartialEq for Section {
    fn eq(&self, other: &Self) -> bool {
        self.body == other.body
    }
}

impl std::fmt::Debug for Section {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Section").field("body", &self.body).field("kind", &self.kind).finish()
    }
}

/// A colour token's inside: one of the eight names, trailing spaces allowed, or `ColorN`.
fn color(token: &str) -> Option<FormatColor> {
    let lower = token.to_ascii_lowercase();
    let named = match lower.trim_end_matches(' ') {
        "black" => Some(FormatColor::Black),
        "blue" => Some(FormatColor::Blue),
        "cyan" => Some(FormatColor::Cyan),
        "green" => Some(FormatColor::Green),
        "magenta" => Some(FormatColor::Magenta),
        "red" => Some(FormatColor::Red),
        "white" => Some(FormatColor::White),
        "yellow" => Some(FormatColor::Yellow),
        _ => None,
    };
    named.or_else(|| {
        let digits = lower.strip_prefix("color")?.trim_start_matches(' ');
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| digits.trim_start_matches('0').parse::<u8>().ok())
            .flatten()
            .filter(|index| (1..=56).contains(index))
            .map(FormatColor::Palette)
    })
}

/// A digit style token's inside: `DBNum1` to `DBNum4` in any case.
fn digit_style(token: &str) -> Option<u8> {
    let lower = token.to_ascii_lowercase();
    let digit = lower.strip_prefix("dbnum")?;
    matches!(digit, "1" | "2" | "3" | "4").then(|| digit.as_bytes()[0] - b'0')
}

fn is_elapsed(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    super::thai_letters::is_elapsed(token)
        || !lower.is_empty() && lower.chars().all(|c| matches!(c, 'h' | 'm' | 's')) && lower.chars().all(|c| Some(c) == lower.chars().next())
}

/// A section with its bracket tokens read (see [`Section`]).
fn brackets(section: &str, decimal: char) -> Result<Section, Failure> {
    let mut out = Section {
        text: section.to_owned(),
        body: String::new(),
        kind: None,
        dated: DateTimeFormat::Other,
        condition: None,
        color: None,
        general: false,
        name_locale: None,
        name_lcid: None,
        sublanguage: None,
        locale_declared: false,
        tagged: false,
        packed_calendar: None,
        locale_position: None,
        numbering: None,
        system: None,
    };
    let (mut tag_seen, mut elapsed_seen, mut style_seen) = (false, false, false);
    let mut style = None;
    let mut chars = section.chars().peekable();
    let (mut quoted, mut escaped) = (false, false);
    while let Some(ch) = chars.next() {
        if escaped {
            out.body.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' | '_' | '*' if !quoted => {
                out.body.push(ch);
                escaped = true;
            }
            '"' => {
                out.body.push(ch);
                quoted = !quoted;
            }
            '[' if !quoted => {
                let mut token = String::new();
                let mut closed = false;
                for next in chars.by_ref() {
                    if next == ']' {
                        closed = true;
                        break;
                    }
                    token.push(next);
                }
                if !closed {
                    return Err(Failure::Value);
                }
                if is_elapsed(&token) {
                    if std::mem::replace(&mut elapsed_seen, true) {
                        return Err(Failure::Value);
                    }
                    out.body.push('[');
                    out.body.push_str(&token);
                    out.body.push(']');
                } else if let Some(tag) = token.strip_prefix('$') {
                    if std::mem::replace(&mut tag_seen, true) {
                        return Err(Failure::Value);
                    }
                    locale_tag(&mut out, tag)?;
                    out.tagged = true;
                } else if let Some(condition) = Condition::read(&token, decimal) {
                    if out.condition.replace(condition?).is_some() {
                        return Err(Failure::Value);
                    }
                } else if let Some(color) = color(&token) {
                    if out.color.replace(color).is_some() {
                        return Err(Failure::Value);
                    }
                } else if let Some(digits) = digit_style(&token) {
                    if std::mem::replace(&mut style_seen, true) {
                        return Err(Failure::Value);
                    }
                    style = Some(digits);
                } else {
                    return Err(Failure::Value);
                }
            }
            _ => out.body.push(ch),
        }
    }
    out.general = out.body.is_empty() && !tag_seen && (out.condition.is_some() || out.color.is_some() || style_seen);
    if out.numbering.is_none()
        && let Some(style) = style
    {
        out.numbering = digit_numbering(out.name_lcid, style)?;
    }
    Ok(out)
}

/// The numbering a digit style token selects under the section's language, wherever the two stand
/// in it: `[DBNum1]` to `[DBNum3]` are the numbering systems 0x1B to 0x1D under Japanese, 0x24 to
/// 0x26 under Korean, 0x1E to 0x20 under simplified Chinese and 0x21 to 0x23 under traditional
/// Chinese that a locale tag's high byte names, and `[DBNum4]` and any other language (Korean Johab
/// too) write the digits as they are (Excel 16.0.20625, 2026-12-17, sweep280 text/r5 dbnum.txt and
/// follow2.txt with 1024.5 and General: "[$-411][DBNum1]" is 千二十四.五 as "[$-1B000411]" is,
/// "[$-C04][DBNum2]" 壹仟零貳拾肆.伍 as "[$-22000411]", "[$-1004][DBNum2]" 壹仟零贰拾肆.伍,
/// "[$-812][DBNum1]", "[$-409][DBNum1]" and "[DBNum1]" 1024.5). A tag of those languages not listed
/// here is not measured.
fn digit_numbering(lcid: Option<u32>, style: u8) -> Result<Option<NumberingStyle>, Failure> {
    const FIRST: [(u16, Option<u8>); 13] = [
        (0x0011, Some(0x1b)),
        (0x0411, Some(0x1b)),
        (0x0012, Some(0x24)),
        (0x0412, Some(0x24)),
        (0x0812, None),
        (0x0004, Some(0x1e)),
        (0x0804, Some(0x1e)),
        (0x1004, Some(0x1e)),
        (0x7804, Some(0x1e)),
        (0x0404, Some(0x21)),
        (0x0c04, Some(0x21)),
        (0x1404, Some(0x21)),
        (0x7c04, Some(0x21)),
    ];
    let Some(lcid) = lcid.and_then(|key| u16::try_from(key).ok()) else { return Ok(None) };
    // A tag that names the language alone numbers as the language does (Excel 16.0.20625,
    // 2026-12-17, sweep280 text/r6 tags2.txt: "[$-F804][DBNum2]" writes 贰 as "[$-4]" does,
    // "[$-F404][DBNum2]" 貳 as "[$-404]").
    let lcid = if lcid >> 10 == ALONE { lcid & LANGUAGE } else { lcid };
    let first = match FIRST.iter().find(|(known, _)| *known == lcid) {
        Some(&(_, first)) => first,
        None if matches!(lcid & 0x3ff, 0x04 | 0x11 | 0x12) => return Err(Failure::NotModelled),
        None => None,
    };
    Ok(first.filter(|_| style <= 3).and_then(|first| NumberingStyle::from_locale(u32::from(first + style - 1) << 24)))
}

/// The language bits of a locale number, and the sublanguage (bits 10 to 15) that names a language
/// alone.
const LANGUAGE: u16 = 0x3ff;
const ALONE: u16 = 0x3e;

/// The key of the names a locale number writes ([`super::names`]): the LCID of the first country of
/// its language for the sublanguages 0x3D and 0x3F (`[$-F4xx]`, `[$-FCxx]`), the number itself
/// otherwise, whose lists the table holds as Excel wrote them (the language alone `[$-xx]` and
/// `[$-F8xx]` among them) or does not hold when Excel writes the host's. Language 0 keeps its system
/// tags (`F800`, `F400`) and writes the host's names under `FC00` (Excel 16.0.20625, 2026-12-17,
/// sweep280 text/r6 tags*.txt: "[$-F401]dddd" and "[$-FC01]dddd" write الأربعاء, "[$-F43C]mmmm"
/// March as "[$-43C]" does; r9 subs*.txt: "[$-FD01]mmmm" writes the pseudo-locale's [Μäŕςћ !!] as
/// "[$-501]" does).
fn country_of(lcid: u16) -> u32 {
    let language = lcid & LANGUAGE;
    u32::from(match lcid >> 10 {
        0x3d | 0x3f if language != 0 => 0x400 | language,
        _ => lcid,
    })
}

/// A currency or locale tag's inside after `$`: a symbol, then `-` and the locale. The packed
/// locale carries the calendar in its third byte and the name locale in its low word. A name
/// locale F800 or F400, or `x-sysdate` or `x-systime`, is the system long date or time: a number
/// section writes the regional settings' pattern instead of its body, its literals too (Excel
/// 16.0.20625, 2026-12-17, sweep280 text/r5 systags.txt: "[$-F800]dddd", "[$-F800]0",
/// "\"a\"[$-F800]dddd" and "[$-1F800]dddd" all write 15 March 2023 for 45000.75, "[$-F400]0.00"
/// 18:00:00, while "[$-F800]@" writes the number as General and "[$-xx-sysdate]dddd" Wednesday).
fn locale_tag(out: &mut Section, body: &str) -> Result<(), Failure> {
    let (symbol, locale) = body.split_once('-').unwrap_or((body, ""));
    if !locale.is_empty() {
        let value = u32::from_str_radix(locale, 16).ok();
        out.system = match value.map(|value| value & 0xffff) {
            Some(0xf800) => Some(SystemPattern::LongDate),
            Some(0xf400) => Some(SystemPattern::Time),
            _ if locale.eq_ignore_ascii_case("x-sysdate") => Some(SystemPattern::LongDate),
            _ if locale.eq_ignore_ascii_case("x-systime") => Some(SystemPattern::Time),
            _ => None,
        };
        if out.system.is_some() {
            return Ok(());
        }
        out.locale_declared = true;
        out.locale_position = Some(out.body.chars().count());
        out.numbering = value.and_then(NumberingStyle::from_locale);
        // The third byte's low seven bits name the calendar; bit 7 is not read, and a byte that names no
        // calendar (0, 24 and above) leaves the low word's names ("[$-86F807]" is the Hijri calendar
        // as "[$-6F807]" is, "[$-91F807]" calendar 17, "[$-98F807]mmmm" and "[$-80F807]mmmm" Mai as
        // "[$-F807]" writes; Excel 16.0.20625, 2026-12-20, sweep280 text/r16 hb1, hb2).
        out.packed_calendar = value.map(|value| ((value >> 16) & 0x7f) as u8).filter(|calendar| (1..=23).contains(calendar));
        // A locale that is a name is read as the name, before it is read as a number: "[$-DE]mmmm"
        // writes März and "[$-0DE]mmmm" March, the host's (Excel 16.0.20625, 2026-12-18, sweep280
        // text/r9 bare*.txt and subs9.txt, kept as functions-text-tag-bare-*).
        let named = super::names::named_locale(locale);
        let number = match named {
            Some(_) => None,
            None => value.map(|value| value as u16),
        };
        out.name_lcid = named.or_else(|| number.map(country_of));
        out.sublanguage = number.map(|number| number >> 10);
        out.name_locale = out
            .name_lcid
            .and_then(|key| u16::try_from(key).ok())
            .and_then(LocaleId::from_excel_lcid)
            .or_else(|| LocaleId::from_bcp47_language_tag(locale));
    }
    // The tag's symbol is written as it is, escaped: a literal naming the locale's currency
    // symbol in another case would become the symbol (Excel 16.0.20625, sweep280
    // numbers/TEXT-currency.txt: TEXT(5,"[$r]0") is r5, TEXT(5,"0\r") 5r, TEXT(5,"0r") 5R).
    for c in symbol.chars() {
        out.body.push('\\');
        out.body.push(c);
    }
    Ok(())
}

/// What the last item of a section was, to count runs as one item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Run {
    None,
    Digits,
    Literal,
}

/// The most items a section holds.
const ITEM_LIMIT: usize = 32;

/// The kind of one section, or `Err(Value)` when Excel rejects it.
fn section_kind(section: &[char], decimal: char, group: Option<char>) -> Result<Option<Kind>, Failure> {
    let mut kind: Option<Kind> = None;
    let mut calendar = false;
    // A date section's decimal point, then the `0`s of fractional seconds after it, at most three
    // (Excel 16.0.20625: TEXT(0.004, "Y.0000") and TEXT("abc", "Y.0000") are #VALUE!).
    let mut seconds_point = false;
    let mut sub_second_places = 0;
    // A number token that can stand before a fraction's `/`: a digit or the point.
    let mut digit_or_point = false;
    // A fraction's `/` or an exponent waiting for a digit after it.
    let mut open_slash = false;
    let mut open_exponent = false;
    let mut exponent_seen = false;
    let mut digit_seen = false;
    // A `:` takes no digit after it but the parts of a second (`:.0`, which is a time without a field).
    let mut colon = false;
    let mut first = true;
    let (mut items, mut run) = (0usize, Run::None);
    let item = |items: &mut usize, run: &mut Run, next: Run| {
        if next == Run::None || *run != next {
            *items += 1;
        }
        *run = next;
    };
    let mut at = 0;
    let n = section.len();
    let lower = |i: usize| section.get(i).map(|c| c.to_ascii_lowercase());
    let reject = Err(Failure::Value);
    while at < n {
        let c = section[at];
        let was_first = first;
        first = false;
        let mut point_now = false;
        match c {
            '"' => match section[at + 1..].iter().position(|&q| q == '"') {
                Some(close) => {
                    item(&mut items, &mut run, Run::Literal);
                    at += close + 2;
                }
                None => return reject,
            },
            '\\' | '_' | '*' => {
                if at + 1 >= n {
                    return reject;
                }
                item(&mut items, &mut run, Run::Literal);
                at += 2;
            }
            '[' => {
                // The bracket reader has checked the token; an unclosed one never reaches here.
                let close = section[at + 1..].iter().position(|&q| q == ']').map_or(n - 1, |p| at + 1 + p);
                let inner: String = section[at + 1..close].iter().collect::<String>().to_ascii_lowercase();
                if is_elapsed(&inner) {
                    date(&mut kind)?;
                    item(&mut items, &mut run, Run::None);
                }
                // Colours, conditions and locale tags leave the section's kind as it is.
                first = was_first;
                at = close + 1;
            }
            '0' | '#' | '?' | '1'..='9' => {
                if calendar {
                    return reject;
                }
                if (kind == Some(Kind::Date) || colon) && c == '0' && seconds_point {
                    date(&mut kind)?;
                    point_now = true;
                    sub_second_places += 1;
                    if sub_second_places > 3 {
                        return reject;
                    }
                    item(&mut items, &mut run, Run::Digits);
                } else {
                    if colon {
                        return reject;
                    }
                    number(&mut kind)?;
                    digit_or_point = true;
                    digit_seen = true;
                    open_slash = false;
                    open_exponent = false;
                    item(&mut items, &mut run, if c.is_ascii_digit() && c != '0' { Run::Literal } else { Run::Digits });
                }
                at += 1;
            }
            '%' => {
                number(&mut kind)?;
                item(&mut items, &mut run, Run::None);
                at += 1;
            }
            _ if c == decimal => {
                if kind == Some(Kind::Date) || calendar || colon {
                    point_now = kind == Some(Kind::Date) || colon;
                    sub_second_places = 0;
                    item(&mut items, &mut run, if point_now { Run::Digits } else { Run::Literal });
                } else {
                    number(&mut kind)?;
                    digit_or_point = true;
                    item(&mut items, &mut run, Run::Digits);
                }
                at += 1;
            }
            _ if Some(c) == group && run == Run::Digits => at += 1,
            ':' => {
                colon = true;
                item(&mut items, &mut run, Run::Literal);
                at += 1;
            }
            // An exponent takes a digit before it and one after it (`E-0` and `0E-` are rejected).
            'E' => {
                if !matches!(section.get(at + 1), Some('+' | '-')) || !digit_seen || exponent_seen {
                    return reject;
                }
                number(&mut kind)?;
                open_exponent = true;
                exponent_seen = true;
                item(&mut items, &mut run, Run::None);
                at += 2;
            }
            '@' => {
                match kind {
                    Some(Kind::Number | Kind::Date) => return reject,
                    _ => kind = Some(Kind::Text),
                }
                item(&mut items, &mut run, Run::None);
                at += 1;
            }
            '/' => {
                match kind {
                    Some(Kind::Text) => return reject,
                    Some(Kind::Number) => {
                        if !digit_or_point {
                            return reject;
                        }
                        open_slash = true;
                        item(&mut items, &mut run, Run::None);
                    }
                    None if !calendar => return reject,
                    _ => item(&mut items, &mut run, Run::Literal),
                }
                at += 1;
            }
            // A prefix may follow another (`b1B1yyyy-mm-dd`).
            'b' | 'B' if was_first && matches!(section.get(at + 1), Some('1' | '2')) => {
                calendar = true;
                first = true;
                at += 2;
            }
            _ if section[at..].iter().take(7).collect::<String>().eq_ignore_ascii_case("general") => {
                item(&mut items, &mut run, Run::None);
                at += 7;
            }
            _ if lower(at) == Some('a') => {
                let run_length = section[at..].iter().take_while(|&&x| x == c).count();
                let am_pm = section[at..].iter().take(5).collect::<String>().eq_ignore_ascii_case("am/pm");
                let a_p = section[at..].iter().take(3).collect::<String>().eq_ignore_ascii_case("a/p");
                if am_pm || a_p || run_length >= 3 {
                    date(&mut kind)?;
                    item(&mut items, &mut run, Run::None);
                    at += if am_pm { 5 } else if a_p { 3 } else { run_length };
                } else {
                    item(&mut items, &mut run, Run::Literal);
                    at += 1;
                }
            }
            _ if super::thai_letters::field(c).is_some() || matches!(lower(at), Some('y' | 'b' | 'e' | 'g' | 'd' | 'm' | 'h' | 's' | super::region_codes::MONTH | super::region_codes::MINUTE)) => {
                date(&mut kind)?;
                // A run of one letter is one field (`dddd`).
                let letter = lower(at);
                let run_length = (at..n).take_while(|&i| lower(i) == letter && section[i] != 'E').count();
                item(&mut items, &mut run, Run::None);
                at += run_length;
            }
            _ => {
                item(&mut items, &mut run, Run::Literal);
                at += 1;
            }
        }
        seconds_point = point_now;
        if items > ITEM_LIMIT {
            return reject;
        }
    }
    if open_slash || open_exponent {
        return reject;
    }
    Ok(kind)
}

fn number(kind: &mut Option<Kind>) -> Result<(), Failure> {
    match kind {
        Some(Kind::Date | Kind::Text) => Err(Failure::Value),
        _ => {
            *kind = Some(Kind::Number);
            Ok(())
        }
    }
}

fn date(kind: &mut Option<Kind>) -> Result<(), Failure> {
    match kind {
        Some(Kind::Number | Kind::Text) => Err(Failure::Value),
        _ => {
            *kind = Some(Kind::Date);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rejected(code: &str) -> bool {
        compile(code, '.', Some(' ')).is_err()
    }

    // Excel 16.0.20625 en-ZA through Touchstone (lane fxc2, 2026-12-12): TEXT("a", code).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn codes_excel_rejects() {
        for code in [
            "_", "4_", "-_", "*", "\\", "\"", "/", "/0", "X/Y", "%/0", "-/0", "0/a", "0/", "E", "0E", "aE", "Y0", "0Y",
            "Y1", "1Y", "e0", "0e", ".Y", "Y.#", "Y.1", "b10", "b1#", "@0", "0@", "@.", "@%", "Y@", "@Y", "@;", "@;0",
            "c/ac./c", "1e2", "/4_YXZab-1", "E-0", "0E-", "%E-", "E-;", "Y2a", "5b", "40ab", " b1", "/Y", "/b",
            // sweep280 numbers/TEXT-brackets.txt and TEXT-review.txt (Excel 16.0.20625, 2026-12-17).
            "[Foo]0", "[Color57]0", "[Color0]0", "[Color]0", "[Color100]0", "[ Red]0", "[Re d]0", "[DBNum0]0",
            "[DBNum5]0", "[NatNum1]0", "[]0", "[ ]0", "[1]0", "[0", "[Red][Blue]0", "[Red]0[Blue]", "[Red][Color3]0",
            "[DBNum1][DBNum2]0", "[>1][<5]0", "[ >1]0", "[!=5]0", "0;0;0;0;0", ";;;;", "0;0;0;0", "0;0;0;%",
            "0;0;0;.", "0;0;0;d", "[>1]0;[Foo]0", "0;0;[Foo]0", "[>1]@", "[Red][Blue]@", "[>9]0;0;[>2]0",
        ] {
            assert!(rejected(code), "{code:?} is rejected by Excel");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn codes_excel_accepts() {
        for code in [
            "", " ", "a", "aa", "aaa", "0", "1", ".", "%", "@", "@@", ";@", ";;;", "Y.", "Y.0", "e.0", "b.0", "Y/", "b1",
            "b1%", "b1.", "b1/", "b1@", "b1Y", "./0", "0/0", "1/0", "_/0", "0_/", "43,-1/02", "34/ Z3014", ".5X32a/5",
            "_ b.c", "b,", "-__b_X.", "aY", "hh:mm:ss", "[h]:mm:ss", "0.00;-0.00;\"zero\";@", "yyyy-mm-dd", "General",
            "0.0E+0", "\"@\"", "0 \"h\"", "b1B1yyyy-mm-dd", "[$-41E]B1bbbb",
            "[Color56]0", "[Color 10]0", "[Color056]0", "[color9]0", "[Red ]0", "[RED]0", "[DBNum1]0", "[dbnum4]0",
            "0[Red]", "[Red][>1]0", "[Red][DBNum1]0", "[$R-1C09][Red]0", "[> 1]0", "[>a]0", "[>]0", "[=>5]0",
            "[><5]0", "[==5]0", "0;0;0;General", "0;0;0;\"t\"", "0;0;0;[Red]", "[Red]", "[>1];[<0]",
        ] {
            assert!(!rejected(code), "{code:?} is accepted by Excel");
        }
    }

    // sweep280 numbers/TEXT-items.txt and TEXT-runs.txt: a section holds at most 32 items.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_section_holds_32_items() {
        let rept = |s: &str, n| s.repeat(n);
        for (code, excel_rejects) in [
            (rept("%", 32), false),
            (rept("%", 33), true),
            (format!("0{}", rept("%", 31)), false),
            (format!("0{}", rept("%", 32)), true),
            (rept("0x", 16), false),
            (format!("{}0", rept("0x", 16)), true),
            (format!("{}0", rept("x0", 16)), false),
            (format!("0.{}", rept("0x", 16)), false),
            (format!("0.{}", rept("0x", 17)), true),
            (format!("{}0.0", rept("0x", 15)), false),
            (format!("{}.0", rept("0x", 16)), true),
            (format!("{}0,", rept("0x", 15)), false),
            (format!("{}0E+0", rept("0x", 14)), false),
            (format!("{}0E+0", rept("0x", 15)), true),
            (format!("{}/0", rept("0x", 15)), false),
            (format!("{}0/0", rept("0x", 15)), true),
            (rept("d-", 16), false),
            (format!("{}d", rept("d-", 16)), true),
            (rept("d", 40), false),
            (rept("@x", 16), false),
            (format!("{}@", rept("@x", 16)), true),
            (rept("x", 40), false),
            (rept("0", 40), false),
            (format!("0x;{}0", rept("0x", 16)), true),
        ] {
            assert_eq!(rejected(&code), excel_rejects, "{code:?}");
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_condition_reads_the_longest_number() {
        for (token, operator, threshold) in [
            (">a", Operator::Greater, 0.0),
            (">", Operator::Greater, 0.0),
            (">1,5", Operator::Greater, 1.0),
            (">1 000", Operator::Greater, 1.0),
            (">1.5.5", Operator::Greater, 1.5),
            (">1e3", Operator::Greater, 1000.0),
            (">1a", Operator::Greater, 1.0),
            (">--1", Operator::Greater, 0.0),
            (">  -2.5", Operator::Greater, -2.5),
            ("=>5", Operator::Equal, 0.0),
            ("=<5", Operator::Equal, 0.0),
            ("==5", Operator::Equal, 0.0),
            ("><5", Operator::Greater, 0.0),
            ("<>5", Operator::NotEqual, 5.0),
        ] {
            assert_eq!(Condition::read(token, '.'), Some(Ok(Condition { operator, threshold })), "{token}");
        }
    }
}
