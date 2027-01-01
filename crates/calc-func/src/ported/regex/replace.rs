//! REGEXREPLACE's replacement text, read as PCRE2's extended substitution reads it (pcre2api,
//! "Creating a new string with substitutions", PCRE2_SUBSTITUTE_EXTENDED and
//! PCRE2_SUBSTITUTE_UNSET_EMPTY, as Excel 16.0.20625 shows):
//!
//! - `$$` is a dollar; `$n`, `${n}` and `$<n>` insert group `n` (`$0` and `$&` the match), `$name`,
//!   `${name}` and `$<name>` a named group; `` $` `` the text before the match, `$'` the text after
//!   it, `$_` the whole text; `$*MARK` and `${*MARK}` the mark name; `${n:-text}` group `n` or the
//!   text when it is unset, `${n:+set:unset}` one text or the other. A group that took no part in
//!   the match inserts nothing. `$` before anything else is an error.
//! - A backslash escapes as in a pattern: `\n \t \r \f \e \a`, `\b` a backspace, `\v` a vertical
//!   tab, `\cX`, `\x..`, `\o{..}`, `\N{U+..}`, three octal digits, `\1` to `\99` a group, `\Q...\E`
//!   quoting, `\g<1>` and `\g<name>` a group, and any other character but a letter or digit stands for itself; `\0`, other letters
//!   and a trailing backslash are errors.
//! - `\U` and `\L` force the case of every letter after them up to `\E`; `\u` and `\l` force the
//!   next one, and with `\L` or `\U` after them the rest go the other way; `\u` after `\U` ends it
//!   (Excel: "\U\uxy" is "Xy", "\u\L" then "aXY" is "Axy", "\l\U" then "axy" is "aXY").
//!
//! An error only matters once a substitution is made: without a match the text comes back as it is.

use super::parse::{is_name_char, is_name_start};
use super::PatternError::{self, Invalid, TooLong};
use super::{RegexMatch, RegexMatches};
use crate::ported::text_kernels as tk;
use crate::value::ExcelText;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Upper,
    Lower,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Group {
    Number(usize),
    Name(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(char),
    Group(Group),
    Before,
    After,
    Subject,
    Mark,
    /// A `$` before anything it may not stand before, inside `${n:...}`: an error only when that text is used.
    Bad,
    /// `${n:-text}` and `${n:+set:unset}`.
    Choice { group: Group, set: Vec<Piece>, unset: Vec<Piece> },
    /// `\U` or `\L` from here on.
    Rest(Case),
    /// `\u` or `\l`: the next letter.
    Next(Case),
    /// `\E`.
    End,
}

/// A replacement PCRE2 rejects is [`Invalid`], `#VALUE!` once a substitution is made.
type Read<T> = Result<T, PatternError>;

/// How deep `${n:-...}` and `${n:+...}` may stand inside each other; one deeper is `#VALUE!` (Excel 16.0.20729).
const NEST_LIMIT: usize = 10;

/// The longest text a call builds, in UTF-16 code units (Excel 16.0.20729: 65,535 characters stand in the cell and are
/// saved whole, 65,536 are `#CALC!`).
const OUTPUT_LIMIT: usize = 65_535;

struct Reader<'a> {
    p: &'a [char],
    i: usize,
    /// The `${n:...}` around the reader.
    depth: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.p.get(self.i).copied()
    }

    fn eat(&mut self, ch: char) -> bool {
        let found = self.peek() == Some(ch);
        self.i += usize::from(found);
        found
    }

    /// Pieces up to the end, or (inside `${...}`) up to an unescaped `stop` character.
    fn pieces(&mut self, stops: &[char]) -> Read<Vec<Piece>> {
        let mut out = Vec::new();
        while let Some(ch) = self.peek() {
            if stops.contains(&ch) {
                return Ok(out);
            }
            self.i += 1;
            match ch {
                // The text of a choice is read when it is used (Excel 16.0.20729, engine cases ms-matchgrid-branch and
                // -fallback: "${2:+$!:N}" is N where group 2 is unset, while "${2:+\\q:N}" is #VALUE!).
                '$' if self.depth > 0 && self.peek() != Some('{') => {
                    let after = self.i;
                    let piece = self.dollar().unwrap_or(Piece::Bad);
                    if piece == Piece::Bad {
                        self.i = after;
                    }
                    out.push(piece);
                }
                '$' => out.push(self.dollar()?),
                '\\' => self.backslash(&mut out)?,
                ch => out.push(Piece::Text(ch)),
            }
        }
        if stops.is_empty() { Ok(out) } else { Err(Invalid) }
    }

    fn number(&mut self) -> Option<usize> {
        let start = self.i;
        while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            self.i += 1;
        }
        (self.i > start).then(|| self.p[start..self.i].iter().collect::<String>().parse().unwrap_or(usize::MAX))
    }

    fn name(&mut self) -> Option<String> {
        if !self.peek().is_some_and(is_name_start) {
            return None;
        }
        let start = self.i;
        while self.peek().is_some_and(is_name_char) {
            self.i += 1;
        }
        Some(self.p[start..self.i].iter().collect())
    }

    fn group(&mut self) -> Option<Group> {
        self.number().map(Group::Number).or_else(|| self.name().map(Group::Name))
    }

    fn dollar(&mut self) -> Read<Piece> {
        let Some(ch) = self.peek() else { return Err(Invalid) };
        self.i += 1;
        Ok(match ch {
            '$' => Piece::Text('$'),
            '&' => Piece::Group(Group::Number(0)),
            '`' => Piece::Before,
            '\'' => Piece::After,
            // `$_` is the subject even before name characters (Excel: "$_x" with a group named _x
            // gives the text and an x).
            '_' => Piece::Subject,
            // The name after `$*` must be MARK, read as a group name is (Excel: "$*MARK-" and
            // "$*MARK\u{b2}" insert the mark, "$*MARKx" is #VALUE!).
            '*' => {
                if self.name().as_deref() != Some("MARK") {
                    return Err(Invalid);
                }
                Piece::Mark
            }
            // `$<...>` takes a name, not a number (Excel: "$<n>" inserts group n, "$<1>" is #VALUE!).
            '<' => {
                let group = self.name().map(Group::Name).ok_or(Invalid)?;
                if !self.eat('>') {
                    return Err(Invalid);
                }
                Piece::Group(group)
            }
            '{' => {
                if self.eat('*') {
                    if !self.eat_word("MARK") || !self.eat('}') {
                        return Err(Invalid);
                    }
                    return Ok(Piece::Mark);
                }
                let group = self.group().ok_or(Invalid)?;
                if self.eat('}') {
                    return Ok(Piece::Group(group));
                }
                if !self.eat(':') {
                    return Err(Invalid);
                }
                self.depth += 1;
                if self.depth > NEST_LIMIT {
                    return Err(Invalid);
                }
                let piece = if self.eat('-') {
                    let unset = self.pieces(&['}'])?;
                    Piece::Choice { set: vec![Piece::Group(group.clone())], group, unset }
                } else if self.eat('+') {
                    let set = self.pieces(&[':', '}'])?;
                    let unset = if self.eat(':') { self.pieces(&['}'])? } else { Vec::new() };
                    Piece::Choice { group, set, unset }
                } else {
                    return Err(Invalid);
                };
                if !self.eat('}') {
                    return Err(Invalid);
                }
                self.depth -= 1;
                piece
            }
            ch if ch.is_ascii_digit() || is_name_start(ch) => {
                self.i -= 1;
                Piece::Group(self.group().ok_or(Invalid)?)
            }
            _ => return Err(Invalid),
        })
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let count = word.chars().count();
        if self.p.get(self.i..self.i + count).is_some_and(|got| got.iter().copied().eq(word.chars())) {
            self.i += count;
            true
        } else {
            false
        }
    }

    /// A code point in braces after `\x{`, `\o{` or `\N{U+`.
    fn braced(&mut self, radix: u32) -> Read<char> {
        let mut value = 0u64;
        let mut digits = 0;
        while self.peek() == Some(' ') {
            self.i += 1;
        }
        while let Some(d) = self.peek().and_then(|d| d.to_digit(radix)) {
            value = (value * u64::from(radix) + u64::from(d)).min(u64::from(u32::MAX));
            digits += 1;
            self.i += 1;
        }
        while self.peek() == Some(' ') {
            self.i += 1;
        }
        if digits == 0 || !self.eat('}') {
            return Err(Invalid);
        }
        u32::try_from(value).ok().and_then(char::from_u32).ok_or(Invalid)
    }

    fn backslash(&mut self, out: &mut Vec<Piece>) -> Read<()> {
        let Some(ch) = self.peek() else { return Err(Invalid) };
        self.i += 1;
        let text = match ch {
            'a' => '\u{7}',
            'b' => '\u{8}',
            'e' => '\u{1b}',
            'f' => '\u{c}',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\u{b}',
            'c' => {
                let Some(next) = self.peek() else { return Err(Invalid) };
                if !(' '..='~').contains(&next) {
                    return Err(Invalid);
                }
                self.i += 1;
                char::from((next.to_ascii_uppercase() as u8) ^ 0x40)
            }
            'x' => {
                if self.eat('{') {
                    self.braced(16)?
                } else {
                    let mut value = 0;
                    let mut digits = 0;
                    while digits < 2 {
                        let Some(d) = self.peek().and_then(|d| d.to_digit(16)) else { break };
                        value = value * 16 + d;
                        digits += 1;
                        self.i += 1;
                    }
                    if digits == 0 {
                        return Err(Invalid);
                    }
                    char::from_u32(value).expect("a code point")
                }
            }
            'o' => {
                if !self.eat('{') {
                    return Err(Invalid);
                }
                self.braced(8)?
            }
            // As in a pattern, spaces may follow the brace, not the U+ (Excel: "\N{  U+41}" is A,
            // "\N{U+ 41}" is #VALUE!).
            'N' => {
                if !self.eat('{') {
                    return Err(Invalid);
                }
                while self.peek() == Some(' ') {
                    self.i += 1;
                }
                if !self.eat_word("U+") || self.peek() == Some(' ') {
                    return Err(Invalid);
                }
                self.braced(16)?
            }
            '0'..='9' => {
                let start = self.i - 1;
                let digits: Vec<u32> = self.p[start..].iter().take(3).map_while(|d| d.to_digit(8)).collect();
                if digits.len() == 3 {
                    let value = digits.iter().fold(0, |v, d| v * 8 + d);
                    if value > 0o377 {
                        return Err(Invalid);
                    }
                    self.i = start + 3;
                    char::from_u32(value).expect("a code point")
                } else if ch == '0' {
                    // \0 with one or two octal digits after it is a character; alone it is not
                    // read (Excel: "\01" is U+0001, "\0" is #VALUE!).
                    let more: Vec<u32> = self.p[self.i..].iter().take(2).map_while(|d| d.to_digit(8)).collect();
                    if more.is_empty() {
                        return Err(Invalid);
                    }
                    self.i += more.len();
                    char::from_u32(more.iter().fold(0, |v, d| v * 8 + d)).expect("a code point")
                } else {
                    // All the decimal digits name the group, as `$` and the pattern's backreference
                    // read them (r14 s15: "\109" after ten groups is #VALUE!, after 109 group 109).
                    let mut number = ch.to_digit(10).expect("a digit") as usize;
                    while let Some(d) = self.peek().and_then(|d| d.to_digit(10)) {
                        number = number.saturating_mul(10).saturating_add(d as usize);
                        self.i += 1;
                    }
                    out.push(Piece::Group(Group::Number(number)));
                    return Ok(());
                }
            }
            // `\g<1>` and `\g<name>` insert a group (engine cases ms-matchgrid-escape and -occurrence); "\g{1}" is
            // an error.
            'g' => {
                if !self.eat('<') {
                    return Err(Invalid);
                }
                let group = self.group().ok_or(Invalid)?;
                if !self.eat('>') {
                    return Err(Invalid);
                }
                out.push(Piece::Group(group));
                return Ok(());
            }
            'Q' => {
                while let Some(ch) = self.peek() {
                    self.i += 1;
                    if ch == '\\' && self.peek() == Some('E') {
                        self.i += 1;
                        break;
                    }
                    out.push(Piece::Text(ch));
                }
                return Ok(());
            }
            'E' => {
                out.push(Piece::End);
                return Ok(());
            }
            'U' | 'L' => {
                out.push(Piece::Rest(if ch == 'U' { Case::Upper } else { Case::Lower }));
                return Ok(());
            }
            'u' | 'l' => {
                out.push(Piece::Next(if ch == 'u' { Case::Upper } else { Case::Lower }));
                return Ok(());
            }
            ch if ch.is_ascii_alphanumeric() => return Err(Invalid),
            ch => ch,
        };
        out.push(Piece::Text(text));
        Ok(())
    }
}

/// The parsed replacement, or the error PCRE2 gives for it.
pub(crate) struct Replacement(Read<Vec<Piece>>);

pub(crate) fn parse_replacement(replacement: &str) -> Replacement {
    let chars: Vec<char> = replacement.chars().collect();
    Replacement(Reader { p: &chars, i: 0, depth: 0 }.pieces(&[]))
}

/// Text with its case forced as Excel's UPPER and LOWER force it: the replacement's case escapes
/// go through Excel's own casing, not PCRE2's tables (Excel: "\\L" leaves U+1E9E and U+A7DC as
/// they are and "\\U" leaves U+10428; Σ lowers to ς before the end or a separator, so "\\LΣΣ"
/// is "σς" and "\\lΣΣ" is "ςΣ"). Where UPPER and LOWER stop at a U+0000, the escapes case the text
/// after it too, each piece between them as a text of its own (Excel 16.0.20625, cfr2
/// 12-text-functions: with N for U+0000, REGEXREPLACE("a"&N&"b","(a"&N&"b)","\\U$1") is "A"&N&"B"
/// and REGEXREPLACE("A"&N&"B","(A"&N&"B)","\\L$1") "a"&N&"b").
fn forced(chars: &[char], case: Case) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    for (index, piece) in chars.split(|&ch| ch == '\0').enumerate() {
        if index > 0 {
            out.push('\0');
        }
        let text = ExcelText::from_utf16_code_units(piece.iter().collect::<String>().encode_utf16().collect());
        let cased = match case {
            Case::Upper => tk::upper(&text),
            Case::Lower => tk::lower(&text),
        };
        out.extend(cased.to_string_lossy().chars());
    }
    out
}

/// The case forcing in effect: one letter's, and the rest's, whose characters are cased together
/// as one piece.
#[derive(Default)]
struct Forcing {
    next: Option<Case>,
    rest: Option<Case>,
    pending: Vec<char>,
}

impl Forcing {
    fn push(&mut self, out: &mut Vec<char>, ch: char) {
        if let Some(case) = self.next.take() {
            self.flush(out);
            out.extend(forced(&[ch], case));
        } else if self.rest.is_some() {
            self.pending.push(ch);
        } else {
            out.push(ch);
        }
    }

    fn flush(&mut self, out: &mut Vec<char>) {
        if let Some(case) = self.rest {
            if !self.pending.is_empty() {
                out.extend(forced(&self.pending, case));
                self.pending.clear();
            }
        }
    }

    fn set_rest(&mut self, out: &mut Vec<char>, case: Case) {
        self.flush(out);
        self.rest = Some(case);
    }

    fn set_next(&mut self, out: &mut Vec<char>, case: Case) {
        self.flush(out);
        self.next = Some(case);
        self.rest = None;
    }

    fn end(&mut self, out: &mut Vec<char>) {
        self.flush(out);
        self.next = None;
        self.rest = None;
    }
}

struct Context<'a> {
    matches: &'a RegexMatches,
    found: &'a RegexMatch,
}

impl Context<'_> {
    fn group_range(&self, group: &Group) -> Read<Option<(usize, usize)>> {
        Ok(match group {
            Group::Number(0) => Some(self.found.whole),
            Group::Number(n) if *n <= self.matches.group_count => self.found.groups[n - 1],
            Group::Number(_) => return Err(Invalid),
            Group::Name(name) => {
                let mut numbers = self
                    .matches
                    .group_names
                    .iter()
                    .enumerate()
                    .filter(|(_, known)| known.as_deref() == Some(name.as_str()))
                    .map(|(at, _)| at)
                    .peekable();
                if numbers.peek().is_none() {
                    return Err(Invalid);
                }
                // A duplicated name inserts the first of its groups that is set.
                numbers.find_map(|at| self.found.groups[at])
            }
        })
    }

    fn expand(&self, pieces: &[Piece], forcing: &mut Forcing, out: &mut Vec<char>) -> Read<()> {
        let chars = &self.matches.chars;
        for piece in pieces {
            if out.len() + forcing.pending.len() > OUTPUT_LIMIT {
                return Err(TooLong);
            }
            let range = match piece {
                Piece::Text(ch) => {
                    forcing.push(out, *ch);
                    continue;
                }
                Piece::Group(group) => self.group_range(group)?,
                Piece::Bad => return Err(Invalid),
                Piece::Before => Some((0, self.found.whole.0)),
                Piece::After => Some((self.found.whole.1, chars.len())),
                Piece::Subject => Some((0, chars.len())),
                Piece::Mark => {
                    for ch in self.found.mark.iter().flat_map(|mark| mark.chars()) {
                        forcing.push(out, ch);
                    }
                    continue;
                }
                Piece::Choice { group, set, unset } => {
                    let chosen = if self.group_range(group)?.is_some() { set } else { unset };
                    self.expand(chosen, forcing, out)?;
                    continue;
                }
                Piece::Rest(case) => {
                    forcing.set_rest(out, *case);
                    continue;
                }
                Piece::Next(case) => {
                    forcing.set_next(out, *case);
                    continue;
                }
                Piece::End => {
                    forcing.end(out);
                    continue;
                }
            };
            if let Some((from, to)) = range {
                for &ch in &chars[from..to] {
                    forcing.push(out, ch);
                }
            }
        }
        Ok(())
    }
}

/// The text with the selected matches replaced. Excel has no length cap at a cell's 32,767 characters
/// (LEN(REGEXREPLACE(REPT("a",20000),"a","bb")) is 40000); a text past [`OUTPUT_LIMIT`] is [`TooLong`].
pub(crate) fn substitute(matches: &RegexMatches, selected: &[RegexMatch], replacement: &Replacement) -> Read<Vec<char>> {
    let pieces = replacement.0.as_ref().map_err(|error| *error)?;
    let chars = &matches.chars;
    let mut out = Vec::with_capacity(chars.len());
    let mut cursor = 0;
    for found in selected {
        let (start, end) = found.whole;
        out.extend_from_slice(&chars[cursor..start.max(cursor)]);
        let mut forcing = Forcing::default();
        Context { matches, found }.expand(pieces, &mut forcing, &mut out)?;
        forcing.flush(&mut out);
        cursor = end.max(cursor);
    }
    out.extend_from_slice(&chars[cursor.min(chars.len())..]);
    if out.iter().map(|ch| ch.len_utf16()).sum::<usize>() > OUTPUT_LIMIT { Err(TooLong) } else { Ok(out) }
}
