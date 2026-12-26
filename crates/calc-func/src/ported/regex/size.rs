//! How long PCRE2's compiled form of a pattern is, in 16-bit code units: Excel's PCRE2 refuses a
//! pattern whose compiled form passes 65,536 units ("regular expression is too large",
//! pcre2limits), and the call is `#VALUE!`.
//!
//! Every length here was measured in Excel (16.0.20625, 2026-12-18, sweep280 text/r8 size-*.txt
//! and s2..s6-*.txt, about 2,100 questions): each piece was placed in a pattern filled to exactly
//! 65,536 units if the piece had the length tried, and compiled there and not one unit further.
//! They read as PCRE2's opcodes with a one-unit link and a one-unit count: an opcode is one unit, a
//! BMP character one unit and one outside it two, a link or a group number one.
//!
//! - The pattern: its bracket, its closing bracket and the end, 5 units.
//! - A character: 2 (3 outside the BMP). Caseless, a character with one other case is the same;
//!   one with more (k, σ, U+01C5) is 3, a property-list test.
//! - `.`, `\N`, `\R`, `\X`, `\K`, `\h`, `\v` (and their negations), an anchor or boundary, and an
//!   ASCII-only `\d`, `\s` or `\w`: 1. A property, and `\d`, `\s`, `\w` under UCP: 3 (`\p{Any}`
//!   is 1).
//! - A group: 4 and its body (a capture 5, a lookbehind 4 and per branch 2 for a fixed length or 3
//!   for a varying one, none for a branch that matches nothing). Alternatives 2 for each `|`.
//! - A back reference 2 (one to a duplicated name 3), caseless one more; a call 2.
//! - A condition: 2, its test (a group or recursion 2, a duplicated name 3, DEFINE or VERSION 1, an
//!   assertion as the assertion), its branch, 2 and the second branch if there is one, and 2.
//! - A verb 1, or 3 and its name's units; `(*ACCEPT)` 3 more for each capture it is inside.
//! - A script run 4 and its body, an atomic one 8; `(*scan_substring:...)` 4 and 2 per group.
//! - Classes and repeats: [`class`] and [`repeat`].

use super::class::{Class, Item, Set, SetOp};
use super::compile::Widths;
use super::parse::{Cond, Node, Verb};

/// The longest compiled pattern, in code units.
pub(super) const LIMIT: u64 = 65_536;

/// The code units a piece compiles to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Units(pub(super) u64);

impl Units {
    fn plus(self, other: Units) -> Units {
        Units(self.0.saturating_add(other.0))
    }

    fn times(self, n: u64) -> Units {
        Units(self.0.saturating_mul(n))
    }
}

fn exact(n: u64) -> Units {
    Units(n)
}

/// The whole pattern: its pieces inside the outer bracket, its closing bracket and the end, and
/// once for each class written as a list of characters, that list but the 2 units it keeps in
/// PCRE2's working code. A repeated group is copied from that working code, so every copy after
/// the first holds the list as 2 units (Excel: a class of six characters from U+0100 is 13, and
/// `(?:[...]){3}` 35, 17 for its first copy and 9 for each other; `(?:(?:[...]){2}){2}` 52).
pub(super) fn pattern(root: &Node) -> Units {
    Sizer { widths: Widths::of(root) }.node(root, 0).plus(exact(5 + lists(root)))
}

/// What the classes written as lists of characters hold beyond the 2 units of working code each.
fn lists(node: &Node) -> u64 {
    match node {
        Node::Set(set) => compiled(set).1,
        Node::Seq(items) | Node::Alt(items) => items.iter().map(lists).sum(),
        Node::Capture { body, .. }
        | Node::Atomic(body)
        | Node::Look { body, .. }
        | Node::Repeat { body, .. }
        | Node::ScriptRun { body, .. }
        | Node::Scan { body, .. } => lists(body),
        Node::Cond { cond, yes, no } => {
            let test = if let Cond::Assert { body, .. } = cond { lists(body) } else { 0 };
            test + lists(yes) + lists(no)
        }
        _ => 0,
    }
}

/// The units a character takes inside an opcode.
fn units(ch: char) -> u64 {
    ch.len_utf16() as u64
}

/// How a single item takes a quantifier.
#[derive(Clone, Copy)]
enum Single {
    /// A character, a caseless character or a negated one: the repeat replaces its opcode
    /// (`b*` 2, `b{2}` 3 with the count).
    Char(Units),
    /// A type (`.`, `\d`, `\R`, a property list): a repeat opcode in front of it (`.*` 2, `\d*` 4).
    Type(Units),
    /// A class: a quantifier after it, 1 unit, or 3 with its counts.
    Class(Units),
    /// A back reference: quantified as a class, and possessive only inside an atomic group.
    Reference(Units),
}

struct Sizer<'n> {
    widths: Widths<'n>,
}

impl Sizer<'_> {
    /// `captures` counts the capture groups the piece is inside, for `(*ACCEPT)`.
    fn node(&self, piece: &Node, captures: u64) -> Units {
        if let Some(single) = self.single(piece) {
            let (Single::Char(n) | Single::Type(n) | Single::Class(n) | Single::Reference(n)) = single;
            return n;
        }
        match piece {
            Node::Empty => exact(0),
            Node::Assert(_) | Node::Keep => exact(1),
            // A sequence of one piece is a non-capturing group the parser kept.
            Node::Seq(items) if items.len() == 1 => self.node(&items[0], captures).plus(exact(4)),
            Node::Seq(items) => items.iter().fold(exact(0), |sum, item| sum.plus(self.node(item, captures))),
            Node::Alt(branches) => branches
                .iter()
                .fold(exact(2 * (branches.len() as u64 - 1)), |sum, branch| sum.plus(self.node(branch, captures))),
            Node::Capture { body, .. } => self.node(body, captures + 1).plus(exact(5)),
            Node::Atomic(body) => self.node(body, captures).plus(exact(4)),
            Node::Look { behind, body, .. } => self.look(*behind, body, captures),
            Node::Repeat { body, min, max, possessive, .. } => self.repeat(body, *min, *max, *possessive, captures),
            Node::Call(_) => exact(2),
            Node::Cond { cond, yes, no } => {
                let test = match cond {
                    Cond::Group(target) => exact(if target.groups().len() > 1 { 3 } else { 2 }),
                    Cond::Recursion(_) => exact(2),
                    Cond::Define | Cond::Version(_) => exact(1),
                    Cond::Assert { behind, body, .. } => self.look(*behind, body, captures),
                };
                let second = if matches!(**no, Node::Empty) { exact(0) } else { self.node(no, captures).plus(exact(2)) };
                exact(4).plus(test).plus(self.node(yes, captures)).plus(second)
            }
            Node::Verb { verb, name } => {
                let name = match verb {
                    Verb::Mark(name) | Verb::SkipTo(name) => Some(name),
                    _ => name.as_ref(),
                };
                let own = name.map_or(1, |name| 3 + name.encode_utf16().count() as u64);
                let closes = if matches!(verb, Verb::Accept(_)) { 3 * captures } else { 0 };
                exact(own + closes)
            }
            Node::ScriptRun { atomic, body } => self.node(body, captures).plus(exact(if *atomic { 8 } else { 4 })),
            Node::Scan { groups, body } => self.node(body, captures).plus(exact(4 + 2 * groups.len() as u64)),
            Node::Char { .. } | Node::Set(_) | Node::AnyChar | Node::NotNewline | Node::Linebreak { .. } | Node::Grapheme | Node::Backref { .. } => {
                unreachable!("a single item")
            }
        }
    }

    /// An assertion: 4 and its body; a lookbehind also gives each branch its length check, 2 for
    /// a fixed length, 3 for a varying one, none for a branch of no characters
    /// (`(?<=b)` 8, `(?<=b?)` 9, `(?<=\b)` 5, `(?<=|b)` 10).
    fn look(&self, behind: bool, body: &Node, captures: u64) -> Units {
        let mut units = self.node(body, captures).plus(exact(4));
        if behind {
            let branches: Vec<&Node> = match body {
                Node::Alt(branches) => branches.iter().collect(),
                body => vec![body],
            };
            for branch in branches {
                units = units.plus(exact(match self.widths.width(branch, 0) {
                    Ok((0, Some(0))) => 0,
                    Ok((low, Some(high))) if low == high => 2,
                    _ => 3,
                }));
            }
        }
        units
    }

    fn single(&self, piece: &Node) -> Option<Single> {
        Some(match piece {
            Node::Char { ch, caseless } => {
                let others = super::unicode::caseless_set(*ch, caseless.turkish)
                    .filter(|&other| caseless.on && super::unicode::caseless_equal(*ch, other, *caseless))
                    .count();
                if others > 2 { Single::Type(exact(3)) } else { Single::Char(exact(1 + units(*ch))) }
            }
            Node::Set(set) => class(set),
            Node::AnyChar | Node::NotNewline | Node::Linebreak { .. } | Node::Grapheme => Single::Type(exact(1)),
            Node::Backref { target, caseless } => {
                Single::Reference(exact(2 + u64::from(target.groups().len() > 1) + u64::from(caseless.on)))
            }
            _ => return None,
        })
    }

    /// A repeated piece. A character or a type takes its repeat into one opcode, a count one unit
    /// more; `{0}` and `{1}` leave it as it is, a minimum of one before a range writes the piece
    /// once and the range after it, `{n,}` the count and a star (Excel: `b{1,2}` 5, `b{2,4}` 6,
    /// `b{2,}` 5, `\d{2,}` 9). A class or a reference takes a quantifier of 1 unit, 3 with counts.
    /// A group is copied: a fixed count once per count, an open end on the last copy, and each
    /// optional copy after the first 5 units more than the group, inside the brackets of the one
    /// before it; `{0}` and an optional group 1 more (`(?:b){0,3}` 29, `(?:b){2,4}` 30). A
    /// possessive repeat of a group is wrapped as an atomic group, 4 more, but for `{0}+`, and
    /// `*+` and `++` of a plain group, a capture or an atomic group, which have opcodes of their
    /// own. An assertion repeated without end is taken as repeated once more than its minimum. A
    /// repeated call is written bare for its fixed copies, and as a group of the call for its
    /// optional ones (`(?1){2}` 4, `(?1){2,}` 11, `(?1)*` 7).
    fn repeat(&self, body: &Node, min: u32, max: Option<u32>, possessive: bool, captures: u64) -> Units {
        let (min, max) = (u64::from(min), max.map(u64::from));
        if let Some(single) = self.single(body) {
            // A possessive repeat has opcodes of its own but for a reference, and for a type
            // written once before a range of more (Excel: `.{1,4}+` 8, `\d{1,3}+` 12, `b{1,4}+` 5,
            // `[bc]{1,4}+` 20, `\1*+` 7, `\1{2}+` 9): those are wrapped as an atomic group, 4 more.
            let wrapped = possessive
                && match single {
                    Single::Reference(_) => !matches!((min, max), (0, Some(0)) | (1, Some(1))),
                    Single::Type(_) => min == 1 && max.is_some_and(|m| m > 1),
                    Single::Char(_) | Single::Class(_) => false,
                };
            let units = match single {
                Single::Class(one) | Single::Reference(one) => one.plus(exact(match (min, max) {
                    (0, Some(0)) | (1, Some(1)) => 0,
                    (0 | 1, None) | (0, Some(1)) => 1,
                    _ => 3,
                })),
                Single::Char(one) | Single::Type(one) => {
                    let opcode = exact(u64::from(matches!(single, Single::Type(_))));
                    let repeated = one.plus(opcode);
                    let counted = repeated.plus(exact(1));
                    match (min, max) {
                        (0, Some(0)) | (1, Some(1)) => one,
                        (0 | 1, None) | (0, Some(1)) => repeated,
                        (n, Some(m)) if n == m || n == 0 => counted,
                        (1, Some(_)) => one.plus(counted),
                        (_, Some(_)) => counted.times(2),
                        (_, None) => counted.plus(repeated),
                    }
                }
            };
            return if wrapped { units.plus(exact(4)) } else { units };
        }
        // A plain group, a capture, an atomic group and a call have opcodes of their own for `*+`
        // and `++`; every other possessive repeat but `{0}+` is wrapped as an atomic group, 4 more
        // (Excel: `(?:b)*+` 7, `(?:b){2}+` 16, `(*sr:b)++` 10, `(?(1)b|c)++` 16).
        let own_opcodes = matches!(body, Node::Seq(items) if items.len() == 1)
            || matches!(body, Node::Capture { .. } | Node::Atomic(_) | Node::Call(_));
        let wrapped = |copies: Units, max: Option<u64>| {
            let own_opcode = (own_opcodes && max.is_none() && min <= 1) || max == Some(0);
            if possessive && !own_opcode { copies.plus(exact(4)) } else { copies }
        };
        if let Node::Call(_) = body {
            let bare = exact(2);
            let group = bare.plus(exact(4));
            let copies = match (min, max) {
                (0, Some(0)) | (0, None) => group.plus(exact(1)),
                (1, None) => group,
                (n, Some(m)) if n == m => bare.times(n),
                (n, None) => bare.times(n).plus(group).plus(exact(1)),
                (n, Some(m)) => bare.times(n).plus(group.plus(exact(1))).plus(group.plus(exact(5)).times(m.saturating_sub(n + 1))),
            };
            return wrapped(copies, max);
        }
        let bracketed = matches!(
            body,
            Node::Seq(items) if items.len() == 1
        ) || matches!(
            body,
            Node::Capture { .. } | Node::Atomic(_) | Node::Look { .. } | Node::Cond { .. } | Node::ScriptRun { .. } | Node::Scan { .. }
        );
        let group = self.node(body, captures).plus(exact(if bracketed { 0 } else { 4 }));
        // An assertion, `(*scan_substring:...)` too, repeated without end is taken as repeated once
        // more than its minimum (Excel: `(?=b)+` 13, as `(?=b){1,2}`; `(*scan_substring:(1)b)++` 21).
        let max = match (body, max) {
            (Node::Look { .. } | Node::Scan { .. }, None) => Some(min + 1),
            (_, max) => max,
        };
        let copies = match (min, max) {
            (0, Some(0)) | (0, None) => group.plus(exact(1)),
            (n, None) => group.times(n),
            (n, Some(m)) if n == m => group.times(n),
            (n, Some(m)) => group.times(n).plus(group.plus(exact(1))).plus(group.plus(exact(5)).times(m.saturating_sub(n + 1))),
        };
        wrapped(copies, max)
    }
}

/// A class's characters as sorted, merged ranges, and how many property tests it holds.
#[derive(Default)]
struct Members {
    ranges: Vec<(u32, u32)>,
    properties: u64,
}

const MAX: u32 = 0x10_ffff;

impl Members {
    fn add(&mut self, low: u32, high: u32) {
        self.ranges.push((low, high));
    }

    /// Characters given by an escape or a POSIX class, or their complement.
    fn add_listed(&mut self, ranges: &[(u32, u32)], negated: bool) {
        if !negated {
            ranges.iter().for_each(|&(low, high)| self.add(low, high));
            return;
        }
        let mut next = 0;
        for &(low, high) in ranges {
            if low > next {
                self.add(next, low - 1);
            }
            next = high + 1;
        }
        if next <= MAX {
            self.add(next, MAX);
        }
    }

    fn merged(mut self) -> Members {
        self.ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::new();
        for (low, high) in self.ranges {
            match merged.last_mut() {
                Some(last) if low <= last.1.saturating_add(1) => last.1 = last.1.max(high),
                _ => merged.push((low, high)),
            }
        }
        Members { ranges: merged, properties: self.properties }
    }
}

/// The characters of `\h` and `\v`, as PCRE2 lists them in a class.
const HORIZONTAL: &[(u32, u32)] =
    &[(0x09, 0x09), (0x20, 0x20), (0xa0, 0xa0), (0x1680, 0x1680), (0x180e, 0x180e), (0x2000, 0x200a), (0x202f, 0x202f), (0x205f, 0x205f), (0x3000, 0x3000)];
const VERTICAL: &[(u32, u32)] = &[(0x0a, 0x0d), (0x85, 0x85), (0x2028, 0x2029)];

/// The ASCII characters a test of ASCII characters only matches.
fn ascii_ranges(class: &Class) -> Vec<(u32, u32)> {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for code in 0u32..0x80 {
        let ch = char::from_u32(code).expect("ASCII");
        if class.matches(ch) {
            match ranges.last_mut() {
                Some(last) if last.1 + 1 == code => last.1 = code,
                _ => ranges.push((code, code)),
            }
        }
    }
    ranges
}

/// Gathers a plain class's members; false for a nested class PCRE2 compiles as an expression.
fn gather(set: &Set, members: &mut Members) -> bool {
    if set.operands.len() != 1 {
        return false;
    }
    for item in &set.operands[0] {
        match item {
            Item::Char(ch) => add_char(set, *ch, *ch, members),
            Item::Range(low, high) => add_char(set, *low, *high, members),
            Item::Class { class, negated } => match class {
                Class::Any => members.add_listed(&[(0, MAX)], *negated),
                Class::HorizontalSpace => members.add_listed(HORIZONTAL, *negated),
                Class::VerticalSpace => members.add_listed(VERTICAL, *negated),
                Class::Ascii(_)
                | Class::Digit { ascii: true }
                | Class::Space { ascii: true }
                | Class::Word { ascii: true }
                | Class::HexDigit { fullwidth: false } => {
                    members.add_listed(&ascii_ranges(class), *negated)
                }
                _ => members.properties += 1,
            },
            Item::Nested(inner) => {
                if inner.negated || !gather(inner, members) {
                    return false;
                }
            }
        }
    }
    true
}

/// A listed character or range, and when the class is caseless every other case of each of its
/// characters that has one: the members of Unicode's case sets and, under Turkish casing, U+0130
/// and U+0131, which pair with i and I there. A range holding none of them adds nothing, however
/// wide (Excel, kept as functions-regex-caseless-range and -caseless-range-fresh: `(?i)[\x{3000}-\x{3400}]`
/// 7 units and `(?i)[\x{4e00}-\x{9fff}]` 7, no map for i and I; `(*TURKISH_CASING)(?i)[\x{3000}-\x{3400}i]`
/// 25, i bringing U+0130; `(?i)[\x{3000}-\x{3400}\x{130}]` 9, U+0130 alone outside Turkish casing).
fn add_char(set: &Set, low: char, high: char, members: &mut Members) {
    let (low, high) = (u32::from(low), u32::from(high));
    members.add(low, high);
    if !set.caseless.on {
        return;
    }
    let turkish: &[u32] = if set.caseless.turkish { &[0x130, 0x131] } else { &[] };
    let cased = super::tables::CASE_SETS.iter().map(|&(member, _)| member).chain(turkish.iter().copied());
    for ch in cased.filter(|code| (low..=high).contains(code)).filter_map(char::from_u32) {
        for other in super::unicode::caseless_set(ch, set.caseless.turkish) {
            if other != ch && super::unicode::caseless_equal(ch, other, set.caseless) {
                members.add(u32::from(other), u32::from(other));
            }
        }
    }
}

/// What a set compiles to.
///
/// - An escape outside brackets is a type: 1, or 3 for a property test (`\d`, `\w`, `\s` under
///   UCP, `\p`), but `\p{Any}` 1.
/// - In brackets, a class written as one character is that character ([`written_character`]).
///   Otherwise PCRE2 gathers the class: its characters (an escape that lists characters, `\h`,
///   `\v`, `[:blank:]` and the ASCII-only tests, adds them; caseless adds every other case) and
///   its property tests. Then: every character is `\p{Any}`, 1; all from U+0100 up, a 256-bit map,
///   17, whatever the property tests; with no property test, no character is an empty class, 17,
///   and characters below U+0100 only a 256-bit map, 17.
/// - Anything else is an extended class: 4 (its opcode, link, flags and end), the 256-bit map, 16,
///   when a character below U+0100 is in it, 3 for each property test, and its characters from
///   U+0100 up ([`high_part`]).
/// - A Perl extended class `(?[...])` is an expression of classes ([`perl_class`]), and so is a
///   class in brackets that PCRE2 does not gather: one whose operands an operator joins, or that
///   holds a negated nested class ([`Expression::of`]).
fn class(set: &Set) -> Single {
    compiled(set).0
}

/// [`class`], and the units its list of characters holds beyond the 2 the working code keeps.
fn compiled(set: &Set) -> (Single, u64) {
    if !set.bracketed
        && let [Item::Class { class, .. }] = set.operands[0].as_slice()
    {
        return (Single::Type(exact(match class {
            Class::Any
            | Class::HorizontalSpace
            | Class::VerticalSpace
            | Class::Digit { ascii: true }
            | Class::Space { ascii: true }
            | Class::Word { ascii: true } => 1,
            _ => 3,
        })), 0);
    }
    if let Some(single) = written_character(set) {
        return (single, 0);
    }
    let mut members = Members::default();
    if set.extended || !gather(set, &mut members) {
        let (units, list) = perl_class(&Expression::of(set));
        return (Single::Class(exact(units)), list);
    }
    let Members { ranges, properties } = members.merged();
    // Characters that cover everything, or everything from U+0100 up, leave the property tests
    // nothing to add (Excel: `[\v\V\d]` 1, `[\x{100}-\x{10ffff}\d]` 17).
    let all_high = ranges.iter().any(|&(low, high)| low <= 0x100 && high == MAX);
    match (ranges.as_slice(), set.negated) {
        ([(0, MAX)], false) => return (Single::Type(exact(1)), 0),
        ([(0, MAX)], true) => return (Single::Class(exact(17)), 0),
        ([], negated) if properties == 0 => return (if negated { Single::Type(exact(1)) } else { Single::Class(exact(17)) }, 0),
        _ if all_high => return (Single::Class(exact(17)), 0),
        _ if properties == 0 && ranges.iter().all(|&(_, high)| high < 0x100) => return (Single::Class(exact(17)), 0),
        _ => {}
    }
    let map = if ranges.first().is_some_and(|&(low, _)| low < 0x100) { 16 } else { 0 };
    let high: Vec<(u32, u32)> = ranges.iter().filter(|&&(_, high)| high >= 0x100).map(|&(low, high)| (low.max(0x100), high)).collect();
    let (code, list) = high_part(&high);
    (Single::Class(exact(3 + map + code + 3 * properties)), list)
}

/// A class written as one character, or as two that are each other's only other case, compiles as
/// that character, negated or not, caseless in the second case: what is written decides, not the
/// characters it holds (Excel: `[b-b]` and `[\x{100}]` 2, `[bB]` and `[\x{101}\x{100}]` 2,
/// `[bb]` 17, `[\x{426}\x{426}]` 6, `[kK]` 17, as k has a third case, `(?i)[k]` 3).
fn written_character(set: &Set) -> Option<Single> {
    if set.extended || set.operands.len() != 1 {
        return None;
    }
    let one = |item: &Item| match *item {
        Item::Char(ch) => Some(ch),
        Item::Range(low, high) if low == high => Some(low),
        _ => None,
    };
    match set.operands[0].as_slice() {
        [item] => {
            let ch = one(item)?;
            let others = super::unicode::caseless_set(ch, set.caseless.turkish)
                .filter(|&other| set.caseless.on && super::unicode::caseless_equal(ch, other, set.caseless))
                .count();
            Some(if others > 2 { Single::Type(exact(3)) } else { Single::Char(exact(1 + units(ch))) })
        }
        [first, second] => {
            let (a, b) = (one(first)?, one(second)?);
            let mut pair: Vec<char> = super::unicode::caseless_set(a, false).collect();
            pair.sort_unstable();
            let mut written = vec![a, b];
            written.sort_unstable();
            (pair == written).then(|| Single::Char(exact(1 + units(a))))
        }
        _ => None,
    }
}

/// A class's characters from U+0100 up, after its opcode, link and flags: up to five ranges as a
/// list of items, 1 unit each and the characters (a single character or a range), and the end, 1
/// (Excel: `[\x{100}\x{200}]` 8, `[\x{100}-\x{105}\x{200}]` 9, `[\x{1F600}-\x{1F64F}]` 9).
///
/// From six ranges on, a list of characters in three kinds, U+0100 to U+7FFF and U+8000 to U+FFFF
/// in one unit each, and from U+10000 in two: a word for the kinds, a count for each kind of three
/// or more entries (in that kind's width), the one-unit entries, padding to an even offset from
/// the class's opcode, the two-unit entries, and the end. A single character is one entry, a range
/// its first and last character, each in its own kind, but a range is written without its first
/// character when it opens its kind at the kind's first character, and without its last when that
/// is the last of a one-unit kind (Excel: six singles 13 and seven 13, six ranges 19, from U+0100
/// 17, from U+8000 17; `[\x{1680}\x{180e}\x{2000}-\x{200a}\x{202f}\x{205f}\x{3000}]` 13,
/// `[\H]` 37, five singles and U+8000 to U+FFFF 11, six ranges outside the BMP 31).
///
/// Given as the units in the working code and the units of a list beyond them ([`pattern`]).
fn high_part(ranges: &[(u32, u32)]) -> (u64, u64) {
    if ranges.len() <= 5 {
        let item = |&(low, high): &(u32, u32)| {
            let unit = |code: u32| if code > 0xffff { 2 } else { 1 };
            if low == high { 1 + unit(low) } else { 1 + unit(low) + unit(high) }
        };
        return (1 + ranges.iter().map(item).sum::<u64>(), 0);
    }
    const KINDS: [(u32, u32); 3] = [(0x100, 0x7fff), (0x8000, 0xffff), (0x1_0000, MAX)];
    let kind = |code: u32| KINDS.iter().position(|&(low, high)| (low..=high).contains(&code)).expect("from U+0100");
    let mut entries = [0u64; 3];
    let mut opened = [false; 3];
    for &(low, high) in ranges {
        let (first, last) = (kind(low), kind(high));
        if !(low != high && low == KINDS[first].0 && !opened[first]) {
            entries[first] += 1;
        }
        if low != high && !(last < 2 && high == KINDS[last].1) {
            entries[last] += 1;
        }
        opened[first..=last].iter_mut().for_each(|kind| *kind = true);
    }
    let counts = u64::from(entries[0] >= 3) + u64::from(entries[1] >= 3) + 2 * u64::from(entries[2] >= 3);
    let narrow = entries[0] + entries[1];
    let padding = (4 + counts + narrow) % 2;
    let list = 1 + counts + narrow + padding + 2 * entries[2] + 1;
    // The working code keeps the word for the kinds and the end ([`pattern`]).
    (2, list - 2)
}

/// A Perl extended class `(?[...])`: an expression of plain classes, its operators written after
/// their operands. PCRE2 10.46 (pcre2_compile_class.c, `compile_class_nested`, `compile_class_operand`,
/// `fold_binary`, `fold_negation`; BSD licence, read for its compiled form) reports the larger of
/// what its length pass reserves and the item it writes:
///
/// - Reserved: 3 (the opcode, the link and the flags) and each operand: a class of characters below
///   U+0100 only, 17 (its opcode and its map, kept while the operands are combined), any other class
///   its length without a map; and 1 for each operator that is written (and each negated `^`).
/// - Written: the characters below U+0100 are one 256-bit map of the whole class, 16, when an
///   operand holds such a character (an operand of them only, negated or not, or a class with one).
///   Above U+00FF, an operand of low characters only is nothing (or everything when negated), and an
///   operator with such a side is folded away (x + nothing is x, x & everything is x, x ^ everything
///   is !x); a `!` takes no unit, but a `^` it reaches one ([`Expression::not`]). What is left of one operand is that class
///   (an empty one or everything above U+00FF 17, all characters 1, otherwise its length and the map);
///   of more, 3, the map, the operands and the operators. `-` is `&` and `!` of its right side.
///
/// Excel 16.0.20625, sweep280 text/r10 ecl (38 pieces bisected) and r8 (45): `(?[[b]])` 20,
/// `(?[[b]+[c]])` 37 (reserved), `(?[[\x{100}]+[\x{200}]])` 16, `(?[[b\x{100}]])` 22 and
/// `(?[[b\x{100}]+[c\x{200}]])` 32 (written), `(?[[b]+\d+\w])` 35. `None` for an operand that is not a
/// plain class of characters and properties.
fn perl_class(root: &Set) -> (u64, u64) {
    let mut walk = Expression::default();
    let value = walk.node(root);
    let reserved = 3 + walk.reserved + value.xors().1;
    let map = if walk.map { 16 } else { 0 };
    let written = match value {
        Value::Nothing | Value::Everything => {
            // Everything below U+0100 too is a single opcode; the reservation is reported.
            if value == Value::Everything && (0..0x100).filter_map(char::from_u32).all(|ch| root.matches(ch)) {
                return (reserved, walk.lists);
            }
            17
        }
        Value::Class(n) => n + map,
        Value::Compound(_) => 3 + map + value.length(),
    };
    (reserved.max(written), walk.lists)
}

/// What part of an extended class gives above U+00FF once folded: no character, every character,
/// one class of the given length, or an expression.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Nothing,
    Everything,
    Class(u64),
    Compound(Compound),
}

/// An expression of classes: its operands' and operators' units, and its `^` operators, those a
/// `!` reaches and the others.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Compound {
    units: u64,
    xors: u64,
    negated_xors: u64,
}

impl Value {
    /// The units written: a negated `^` takes one more.
    fn length(self) -> u64 {
        match self {
            Value::Class(n) => n,
            Value::Compound(c) => c.units + c.negated_xors,
            Value::Nothing | Value::Everything => 0,
        }
    }

    /// The `^` operators a `!` has reached, and the others, of a part.
    fn xors(self) -> (u64, u64) {
        match self {
            Value::Compound(c) => (c.xors, c.negated_xors),
            _ => (0, 0),
        }
    }
}

/// The walk over an extended class: what its length pass reserves (operands and operators), whether
/// it needs the map of characters below U+0100, and the units its operands' lists of characters
/// hold ([`pattern`]).
#[derive(Default)]
struct Expression {
    reserved: u64,
    map: bool,
    lists: u64,
}

impl Expression {
    /// A class as the root of an extended class, whose one operand is the expression (a Perl
    /// extended class is parsed so).
    ///
    /// A class in brackets that PCRE2 does not gather compiles as the Perl extended class of the
    /// same sets: each operand is the union, left to right, of its parts, each nested class
    /// (negated or not) and each run of items between them taken as one class; the operands are
    /// joined by the class's operator, left to right; and `[^` negates the whole. Excel
    /// 16.0.20625, 2026-12-20, sweep280 text/round17/rx ns1 to ns5 (each class bisected in a
    /// pattern filled to the limit): `[[^a]]` and `[^[^a]]` 20, `[\d[^a]]` and `[^\d[^a]]` 27,
    /// `[\x{100}[^a]]` 26, `[a[^b]]` and `[a-z&&[^aeiou]]` 37, as `(?[[a]+[^b]])` and the others
    /// are; `[a[b][^c]]` 54, as `(?[[a]+[b]+[^c]])` (`(?[[ab]+[^c]])` would be 37); `[b[^\x{101}]c]`
    /// 43, as `(?[[b]+[^\x{101}]+[c]])` (`(?[[bc]+[^\x{101}]])` would be 26).
    fn of(set: &Set) -> Set {
        if set.extended {
            return set.clone();
        }
        let class = |operands: Vec<Vec<Item>>, negated: bool, extended: bool| Set {
            bracketed: true,
            negated,
            operands,
            op: SetOp::Union,
            caseless: set.caseless,
            extended,
        };
        let operand = |items: &Vec<Item>| {
            let mut parts: Vec<Set> = Vec::new();
            let mut run: Vec<Item> = Vec::new();
            for item in items {
                if let Item::Nested(inner) = item {
                    if !run.is_empty() {
                        parts.push(class(vec![std::mem::take(&mut run)], false, false));
                    }
                    parts.push((**inner).clone());
                } else {
                    run.push(item.clone());
                }
            }
            if !run.is_empty() {
                parts.push(class(vec![run], false, false));
            }
            parts.into_iter().reduce(|left, right| Set::combine(SetOp::Union, left, right, set.caseless))
        };
        let joined = set
            .operands
            .iter()
            .filter_map(operand)
            .reduce(|left, right| Set::combine(set.op, left, right, set.caseless))
            .unwrap_or_else(|| class(vec![Vec::new()], false, false));
        let expression = if set.negated { class(vec![vec![Item::Nested(Box::new(joined))]], true, true) } else { joined };
        class(vec![vec![Item::Nested(Box::new(expression))]], false, true)
    }

    /// A part of an extended class: an operator or `!` over its operands, each one nested class
    /// (or items read as one class), or one plain class.
    fn node(&mut self, set: &Set) -> Value {
        if !set.extended {
            return self.operand(set);
        }
        let sides: Vec<Value> = set
            .operands
            .iter()
            .map(|items| match items.as_slice() {
                [Item::Nested(inner)] => self.node(inner),
                items => self.operand(&Set { bracketed: true, negated: false, operands: vec![items.to_vec()], op: SetOp::Union, caseless: set.caseless, extended: false }),
            })
            .collect();
        let mut sides = sides.into_iter();
        let Some(first) = sides.next() else { return Value::Nothing };
        if set.negated {
            return Self::not(first);
        }
        sides.fold(first, |first, second| match set.op {
            SetOp::Union => self.or(first, second),
            SetOp::Intersection => self.and(first, second),
            SetOp::Difference => self.and(first, Self::not(second)),
            SetOp::SymmetricDifference => self.xor(first, second),
        })
    }

    /// One plain class: how it is reserved and what it gives above U+00FF. One PCRE2 does not
    /// gather is an expression itself ([`Expression::of`]).
    fn operand(&mut self, set: &Set) -> Value {
        let mut members = Members::default();
        if !gather(set, &mut members) {
            return self.node(&Self::of(set));
        }
        let Members { ranges, properties } = members.merged();
        let low = |code: u32| code < 0x100;
        let listed_low = ranges.first().is_some_and(|&(start, _)| low(start));
        let all_high = ranges.iter().any(|&(start, end)| start <= 0x100 && end == MAX);
        let high_listed = ranges.iter().any(|&(_, end)| !low(end));
        let every = if set.negated { ranges.is_empty() && properties == 0 } else { ranges.as_slice() == [(0, MAX)] };
        if every {
            // Every character: one opcode.
            self.reserved += 1;
            return Value::Everything;
        }
        if all_high || (properties == 0 && !high_listed) {
            // A map class: what it holds above U+00FF is all or nothing. One that holds everything
            // above, or a character below U+0100, needs the map.
            self.reserved += 17;
            let above = all_high != set.negated;
            self.map |= above || (0..0x100).filter_map(char::from_u32).any(|ch| set.matches(ch));
            return if above { Value::Everything } else { Value::Nothing };
        }
        let high: Vec<(u32, u32)> = ranges.iter().filter(|&&(_, end)| !low(end)).map(|&(start, end)| (start.max(0x100), end)).collect();
        let (code, list) = high_part(&high);
        let length = 3 + code + 3 * properties;
        self.reserved += length;
        self.lists += list;
        self.map |= listed_low;
        Value::Class(length)
    }

    /// An operator written over two parts: one unit, and one more `^` when it is one.
    fn compound(&mut self, first: Value, second: Value, xor: bool) -> Value {
        self.reserved += 1;
        let units = |value: Value| match value {
            Value::Compound(c) => c.units,
            other => other.length(),
        };
        let ((a, na), (b, nb)) = (first.xors(), second.xors());
        Value::Compound(Compound {
            units: units(first) + units(second) + 1,
            xors: a + b + u64::from(xor),
            negated_xors: na + nb,
        })
    }

    /// `!` takes no unit: it is a class's own negation, and over `&` and `|` it reaches their
    /// operands; each `^` it reaches takes a unit more while it is negated, and a second `!` takes
    /// it back (Excel, sweep280 text/r10 ecl/e4 and e5: `(?[!(\d+\w)])` 18 as `(?[\d+\w])`,
    /// `(?[!(\d^\w)])` 19, `(?[!!(\d^\w)])` 18, `(?[!(\d^\w^\s)])` 28, `(?[!((\d^\w)&(\s^\p{Lu}))])`
    /// 36, `(?[\s-(\d^\w)])` 27).
    fn not(value: Value) -> Value {
        match value {
            Value::Nothing => Value::Everything,
            Value::Everything => Value::Nothing,
            Value::Class(n) => Value::Class(n),
            Value::Compound(c) => Value::Compound(Compound { xors: c.negated_xors, negated_xors: c.xors, ..c }),
        }
    }

    fn or(&mut self, first: Value, second: Value) -> Value {
        match (first, second) {
            (Value::Nothing, other) | (other, Value::Nothing) => other,
            (Value::Everything, _) | (_, Value::Everything) => Value::Everything,
            _ => self.compound(first, second, false),
        }
    }

    fn and(&mut self, first: Value, second: Value) -> Value {
        match (first, second) {
            (Value::Everything, other) | (other, Value::Everything) => other,
            (Value::Nothing, _) | (_, Value::Nothing) => Value::Nothing,
            _ => self.compound(first, second, false),
        }
    }

    fn xor(&mut self, first: Value, second: Value) -> Value {
        match (first, second) {
            (Value::Nothing, other) | (other, Value::Nothing) => other,
            (Value::Everything, other) | (other, Value::Everything) => Self::not(other),
            _ => self.compound(first, second, true),
        }
    }
}
