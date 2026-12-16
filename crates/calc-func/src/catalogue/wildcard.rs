//! Excel's wildcard patterns: SEARCH and SEARCHB; MATCH, VLOOKUP, HLOOKUP, XMATCH and XLOOKUP
//! when they read wildcards; the criteria of COUNTIF, SUMIF, AVERAGEIF, the IFS functions and the
//! database functions.
//!
//! A pattern is written with three special characters: `*` matches any run of UTF-16 code units
//! (the empty run included), `?` matches one code unit, and `~` takes the code unit after it
//! literally, whatever it is (`~a` is `a`); a `~` at the end is dropped. Which texts a function
//! reads as patterns is its own rule: SEARCH reads every find_text, the lookups a text holding
//! `*`, `?` or `~`, the criteria a text holding `*` or `?`.
//!
//! Each maximal run of literal code units matches a stretch of text of the same number of code
//! units that the comparison operators hold equal to it ([`super::comparison::texts`]: case
//! ignored, under Excel's collation). The run is compared as a whole, not unit by unit: `a`, soft
//! hyphen, `b` matches `ab` followed by a soft hyphen, which `=` holds equal, while `ss` never
//! matches `ß` (a stretch of another length) and `a`, soft hyphen, `?` does not match a soft hyphen
//! followed by `aa` (the run `a` meets the soft hyphen).
//!
//! Measured on Excel 16.0 through the question service (2026-12-16, sweep280 text lane): 2,611
//! pairs of BMP characters related by case through SEARCH, SEARCHB, MATCH and XMATCH with and
//! without wildcards, COUNTIF, COUNTIFS, DCOUNTA, VLOOKUP and `=`, which all agreed with `=`; the
//! tilde grammar over 29 patterns and 19 texts in SEARCH, MATCH, XMATCH and COUNTIF; and the
//! stretch rule over soft hyphens, combining marks, ß and æ.

use super::comparison::{self, Want};

/// One element of a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Token {
    /// A literal code unit.
    Unit(u16),
    /// `?`: one code unit.
    One,
    /// `*`: any run of code units, the empty run included.
    Run,
}

/// A text the comparison cannot decide (it holds a code unit Excel's collation is not modelled
/// for): the caller refuses the call as not modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Undecided;

const STAR: u16 = b'*' as u16;
const QUESTION: u16 = b'?' as u16;
const TILDE: u16 = b'~' as u16;

/// Whether `units` holds `*`, `?` or `~`.
pub(crate) fn has_special(units: &[u16]) -> bool {
    units.iter().any(|&u| u == STAR || u == QUESTION || u == TILDE)
}

/// Whether `units` holds `*` or `?`.
pub(crate) fn has_wildcard(units: &[u16]) -> bool {
    units.iter().any(|&u| u == STAR || u == QUESTION)
}

/// The pattern `units` spell.
pub(crate) fn pattern(units: &[u16]) -> Vec<Token> {
    let mut tokens = Vec::with_capacity(units.len());
    let mut at = 0;
    while at < units.len() {
        tokens.push(match units[at] {
            TILDE => match units.get(at + 1) {
                Some(&next) => {
                    at += 1;
                    Token::Unit(next)
                }
                None => break,
            },
            STAR => Token::Run,
            QUESTION => Token::One,
            unit => Token::Unit(unit),
        });
        at += 1;
    }
    tokens
}

/// The literal pattern of `units`: each unit matched as itself.
pub(crate) fn literal(units: &[u16]) -> Vec<Token> {
    units.iter().map(|&unit| Token::Unit(unit)).collect()
}

/// The parts of a pattern between its runs, each of a fixed number of code units.
struct Groups<'p> {
    groups: Vec<&'p [Token]>,
}

impl<'p> Groups<'p> {
    fn of(pattern: &'p [Token]) -> Self {
        Groups {
            groups: pattern.split(|token| *token == Token::Run).collect(),
        }
    }
}

/// Whether `group` (no run) matches the code units of `text` from `at`, exactly its length.
fn group_at(group: &[Token], text: &[u16], at: usize) -> Result<bool, Undecided> {
    if at + group.len() > text.len() {
        return Ok(false);
    }
    let mut offset = 0;
    while offset < group.len() {
        if group[offset] == Token::One {
            offset += 1;
            continue;
        }
        let end = group[offset..]
            .iter()
            .position(|token| *token == Token::One)
            .map_or(group.len(), |n| offset + n);
        let run: Vec<u16> = group[offset..end]
            .iter()
            .map(|token| match token {
                Token::Unit(unit) => *unit,
                Token::One | Token::Run => unreachable!("a literal run holds units only"),
            })
            .collect();
        let stretch = &text[at + offset..at + end];
        if run != stretch {
            let equal = comparison::texts(&run, stretch, Want::Equality)
                .map_err(|_| Undecided)?
                .is_eq();
            if !equal {
                return Ok(false);
            }
        }
        offset = end;
    }
    Ok(true)
}

/// The first position from `from` at which `group` matches, no later than `last`.
fn group_from(
    group: &[Token],
    text: &[u16],
    from: usize,
    last: usize,
) -> Result<Option<usize>, Undecided> {
    let mut at = from;
    while at <= last && at + group.len() <= text.len() {
        if group_at(group, text, at)? {
            return Ok(Some(at));
        }
        at += 1;
    }
    Ok(None)
}

/// Whether `groups` (the parts after the first run) can be placed in order in `text` from
/// `from`, the last of them ending at the text's end when `anchored`. Each part is placed where
/// it first matches: a later place never leaves more room for the parts after it.
fn rest_fits(
    groups: &[&[Token]],
    text: &[u16],
    from: usize,
    anchored: bool,
) -> Result<bool, Undecided> {
    let Some((last, middle)) = groups.split_last() else {
        return Ok(true);
    };
    let end = if anchored {
        match text.len().checked_sub(last.len()) {
            Some(end) if end >= from => end,
            _ => return Ok(false),
        }
    } else {
        text.len()
    };
    let mut at = from;
    for group in middle {
        let found = match end.checked_sub(group.len()) {
            Some(latest) if latest >= at => group_from(group, text, at, latest)?,
            _ => None,
        };
        match found {
            Some(found) => at = found + group.len(),
            None => return Ok(false),
        }
    }
    if anchored {
        Ok(at <= end && group_at(last, text, end)?)
    } else {
        Ok(group_from(last, text, at, text.len())?.is_some())
    }
}

/// Whether `pattern` matches the whole of `text`.
pub(crate) fn matches(pattern: &[Token], text: &[u16]) -> Result<bool, Undecided> {
    let Groups { groups } = Groups::of(pattern);
    let (first, rest) = groups.split_first().expect("split gives one part at least");
    if rest.is_empty() {
        return Ok(text.len() == first.len() && group_at(first, text, 0)?);
    }
    Ok(group_at(first, text, 0)? && rest_fits(rest, text, first.len(), true)?)
}

/// The place in `starts` (ascending code-unit offsets into `text`) of the first at which
/// `pattern` matches a prefix of the text from there: SEARCH's scan.
pub(crate) fn first_start(
    pattern: &[Token],
    text: &[u16],
    starts: impl Iterator<Item = usize>,
) -> Result<Option<usize>, Undecided> {
    let Groups { groups } = Groups::of(pattern);
    let (first, rest) = groups.split_first().expect("split gives one part at least");
    for (place, start) in starts.enumerate() {
        if !group_at(first, text, start)? {
            continue;
        }
        // The parts after a run fit from here or from no later start.
        return Ok(rest_fits(rest, text, start + first.len(), false)?.then_some(place));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn whole(p: &str, t: &str) -> bool {
        matches(&pattern(&units(p)), &units(t)).unwrap()
    }

    fn search(p: &str, t: &str) -> Option<usize> {
        let t = units(t);
        first_start(&pattern(&units(p)), &t, 0..t.len()).unwrap()
    }

    /// Excel 16.0, question service, 2026-12-16 (text/tilde.txt, text/window.txt and
    /// text/collprobe.txt of the sweep280 text lane).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn patterns_match_as_excel_matched_them() {
        // The tilde takes any next unit literally; a final tilde is dropped.
        assert!(whole("~a", "a") && whole("a~", "a") && whole("~~", "~") && whole("~", ""));
        assert!(whole("~*", "*") && !whole("~*", "a") && whole("*~a", "~a") && whole("?~", "b"));
        assert_eq!(search("*~", "aaa"), Some(0));
        assert_eq!(search("~", "a~"), Some(0));
        assert_eq!(search("~~a", "x~a"), Some(1));
        // Case under the collation: ς is Σ, ı is not I.
        assert!(whole("ς", "Σ") && !whole("ı", "I") && whole("ǅ", "ǆ"));
        // Literal runs as stretches of their own length.
        let shy = "\u{ad}";
        assert_eq!(search(&format!("a{shy}b"), &format!("ab{shy}")), Some(0));
        assert_eq!(search("ab", &format!("a{shy}b")), None);
        assert_eq!(search("ss", "Straße"), None);
        assert_eq!(search(&format!("a?{shy}"), &format!("{shy}aa")), None);
        assert_eq!(search(&format!("a*{shy}b"), &format!("ab{shy}")), Some(0));
        assert!(whole(&format!("*a{shy}"), &format!("b{shy}a")));
        assert!(!whole("*é", "*e\u{301}"));
        assert_eq!(search("a", "a\u{301}"), Some(0));
        // Runs and single units.
        assert!(whole("*", "") && !whole("?", "") && whole("a*b*c", "aXbYc") && !whole("a*b", "ab c"));
        assert_eq!(search("c*b", "abcb"), Some(2));
        assert_eq!(search("a*b*c*e", "aXbXcXd"), None);
    }
}
