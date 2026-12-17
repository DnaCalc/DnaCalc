//! How long PCRE2's compiled form of a pattern is, in 16-bit code units: Excel's PCRE2 refuses a
//! pattern whose compiled form passes 64K units ("regular expression is too large", pcre2limits),
//! and the call is `#VALUE!`.
//!
//! The length is known exactly only for the pieces Excel was measured on (Excel 16.0.20625,
//! 2026-12-16, text/r2/limits*.txt): a literal character costs 2 units, a class of two or more
//! characters below U+0100 17, a non-capturing group 4 more than its body, a fixed repeat of a
//! group one copy per count, an optional copy of `{0,m}` 5 more than the group, and the pattern
//! itself 5, and 65,536 units compile (`REPT("b",32765)&"$"` compiles and `&"$$"` does not,
//! `REPT("b",32766)` does not, `REPT("[bc]",3850)` compiles and 3855
//! does not, `(?:ab){8190}` compiles and `{8200}` does not, `(?:ab){0,5000}` compiles and
//! `{0,5100}` does not). Every other piece is given a range, so a pattern is refused only when
//! even its shortest reading is too long, and a pattern whose ranges straddle the limit is not
//! modelled.

use super::class::{Item, Set};
use super::parse::Node;

/// The longest compiled pattern, in code units.
pub(super) const LIMIT: u64 = 65_536;

/// The fewest and the most code units a piece compiles to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Units {
    pub(super) low: u64,
    pub(super) high: u64,
}

impl Units {
    const fn exact(n: u64) -> Units {
        Units { low: n, high: n }
    }

    const fn between(low: u64, high: u64) -> Units {
        Units { low, high }
    }

    fn plus(self, other: Units) -> Units {
        Units { low: self.low.saturating_add(other.low), high: self.high.saturating_add(other.high) }
    }

    fn times(self, n: u64) -> Units {
        Units { low: self.low.saturating_mul(n), high: self.high.saturating_mul(n) }
    }
}

/// The whole pattern: its pieces inside the outer bracket, its closing bracket and the end.
pub(super) fn pattern(root: &Node) -> Units {
    node(root).plus(Units::exact(5))
}

fn is_single(node: &Node) -> bool {
    matches!(node, Node::Char { .. } | Node::Set(_) | Node::AnyChar | Node::NotNewline)
}

fn node(piece: &Node) -> Units {
    match piece {
        Node::Empty => Units::exact(0),
        // A character of the BMP is 2 units, and a caseless one 3 when it matches more than one other
        // character (Excel 16.0.20625, 2026-12-17, sweep280 text/r5 casesize.txt: caseless,
        // REPT(c,32765)&"$" compiles for é, ß, a and i, REPT(c,21843)&"$" and not 21844 for k, σ,
        // U+01C5 and Ω).
        Node::Char { ch, caseless } => match (u32::from(*ch) > 0xffff, caseless.on) {
            (false, false) => Units::exact(2),
            (false, true) => {
                let matched = super::unicode::caseless_set(*ch, caseless.turkish)
                    .filter(|&other| super::unicode::caseless_equal(*ch, other, *caseless))
                    .count();
                Units::exact(if matched > 2 { 3 } else { 2 })
            }
            (true, false) => Units::between(2, 3),
            (true, true) => Units::between(2, 8),
        },
        Node::Set(set) => class(set),
        // An anchor or boundary is one opcode (`$` measured).
        Node::Assert(_) => Units::exact(1),
        Node::AnyChar | Node::NotNewline | Node::Linebreak { .. } | Node::Grapheme | Node::Keep => Units::between(1, 3),
        // A sequence of one piece is a group the parser kept as a group.
        Node::Seq(items) if items.len() == 1 => node(&items[0]).plus(Units::exact(4)),
        Node::Seq(items) => items.iter().fold(Units::exact(0), |sum, item| sum.plus(node(item))),
        Node::Alt(branches) => branches
            .iter()
            .fold(Units::exact(2 * (branches.len() as u64 - 1)), |sum, branch| sum.plus(node(branch))),
        Node::Capture { body, .. } => node(body).plus(Units::exact(5)),
        Node::Atomic(body) => node(body).plus(Units::between(4, 6)),
        Node::Look { behind, body, .. } => node(body).plus(if *behind { Units::between(4, 10) } else { Units::between(4, 6) }),
        Node::Repeat { body, min, max, .. } => repeat(body, u64::from(*min), max.map(u64::from)),
        Node::Backref { .. } | Node::Call(_) => Units::between(2, 6),
        // A condition on one group is 6 units more than its branch, and 8 more than its two
        // (Excel 16.0.20625, 2026-12-17, sweep280 text/r5 condsize.txt and follow.txt:
        // "()(?:(?(1)a)){5460}" compiles and {5461} does not, "()(?:(?(1)a|b)){4095}" and not
        // {4096}, "(?<n>)(?:(?(<n>)a)){5460}" and not {5461}).
        Node::Cond { yes, no, cond: super::parse::Cond::Group(target) } if target.groups().len() == 1 => {
            let second = if matches!(**no, Node::Empty) { Units::exact(0) } else { node(no).plus(Units::exact(2)) };
            node(yes).plus(second).plus(Units::exact(6))
        }
        Node::Cond { yes, no, cond: _ } => node(yes).plus(node(no)).plus(Units::between(4, 12)).plus(cond_body(piece)),
        Node::Verb { name, .. } => {
            let name = name.as_ref().map_or(0, |name| name.encode_utf16().count() as u64);
            Units::between(1, 4 + name)
        }
        Node::ScriptRun { body, .. } => node(body).plus(Units::between(4, 12)),
        Node::Scan { groups, body } => node(body).plus(Units::between(4, 8 + 2 * groups.len() as u64)),
    }
}

fn cond_body(cond: &Node) -> Units {
    match cond {
        Node::Cond { cond: super::parse::Cond::Assert { body, .. }, .. } => node(body).plus(Units::between(4, 10)),
        _ => Units::exact(0),
    }
}

/// A class of two or more characters below U+0100, read case-sensitively, is a 256-bit map
/// (17 units), and a class of one such character is that character; anything else may need PCRE2's extended
/// class, whose length grows with its items.
fn class(set: &Set) -> Units {
    let mut count = 0u64;
    let mut small = !set.caseless.on;
    let mut items = 0u64;
    walk_items(set, &mut |item| {
        items += 1;
        match item {
            Item::Char(ch) => {
                count += 1;
                small &= u32::from(*ch) < 0x100;
            }
            Item::Range(from, to) => {
                count += u64::from(u32::from(*to).saturating_sub(u32::from(*from))) + 1;
                small &= u32::from(*to) < 0x100;
            }
            Item::Class { .. } | Item::Nested(_) => small = false,
        }
    });
    if small && set.operands.len() == 1 && count == 1 {
        // One character is compiled as that character, or as "not it" (`REPT("[a]",3000)`
        // compiles).
        Units::exact(2)
    } else if small && count >= 2 && set.operands.len() == 1 {
        Units::exact(17)
    } else {
        Units::between(1, 24 + 6 * items)
    }
}

fn walk_items(set: &Set, visit: &mut dyn FnMut(&Item)) {
    for item in set.operands.iter().flatten() {
        visit(item);
        if let Item::Nested(inner) = item {
            walk_items(inner, visit);
        }
    }
}

/// A repeated character or class takes its repeat into one opcode; a repeated group is copied, a
/// fixed count once per count and each optional copy of `{n,m}` with 5 units of brackets more.
fn repeat(body: &Node, min: u64, max: Option<u64>) -> Units {
    let one = node(body);
    if is_single(body) {
        return match (min, max) {
            (0 | 1, None) | (0, Some(1)) => one.plus(Units::between(0, 1)),
            (n, Some(m)) if n == m || n == 0 => one.plus(Units::between(1, 3)),
            _ => one.times(2).plus(Units::between(1, 4)),
        };
    }
    // The body is a group (a kept group, a capture, an assertion): `one` holds its brackets.
    let group = if matches!(body, Node::Seq(items) if items.len() != 1) || matches!(body, Node::Alt(_)) {
        one.plus(Units::exact(4))
    } else {
        one
    };
    match (min, max) {
        (0, Some(1)) | (0, None) => group.plus(Units::between(1, 2)),
        (1, None) => group.plus(Units::between(0, 2)),
        (n, None) => group.times(n).plus(Units::between(0, 2)),
        (n, Some(m)) => {
            let optional = (m - n.min(m)).min(u64::from(u32::MAX));
            let copies = group.times(n).plus(group.plus(Units::exact(5)).times(optional));
            Units { low: copies.low.saturating_sub(5), high: copies.high.saturating_add(2) }
        }
    }
}
