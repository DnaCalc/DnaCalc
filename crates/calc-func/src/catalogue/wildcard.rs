//! Excel's wildcard patterns: SEARCH and SEARCHB; MATCH, VLOOKUP, HLOOKUP, XMATCH and XLOOKUP
//! when they read wildcards; the criteria of COUNTIF, SUMIF, AVERAGEIF, the IFS functions and the
//! database functions.
//!
//! A pattern is written with three special characters: `*` matches any run of UTF-16 code units
//! (the empty run included), `?` matches one code unit, and `~` takes the code unit after it
//! literally, whatever it is (`~a` is `a`); a `~` at the end is dropped. Which texts a function
//! reads as patterns is its own rule: SEARCH reads every find_text, the lookups a text holding
//! `*`, `?` or `~` (a text holding none reads the same either way), the criteria a text holding
//! `*` or `?`.
//!
//! Each maximal run of literal code units matches a stretch of text of the same number of code
//! units that the collation holds equal to it as a whole ([`super::comparison::stretch_equal`]:
//! case ignored; a soft hyphen passed over; U+30FC after `a` weighing as `a`). The run is compared
//! as a whole, not unit by unit: `a`, soft hyphen, `b` matches `ab` followed by a soft hyphen,
//! while `ss` never matches `ß` (a stretch of another length) and `a`, soft hyphen, `?` does not
//! match a soft hyphen followed by `aa` (the run `a` meets the soft hyphen).
//!
//! A pattern is prepared once ([`Pattern`]) and matched against each text. Where the collation
//! cannot decide a stretch (a unit it holds no weights for), the match is undecided only when
//! the answer depends on that stretch: `a*b` over `a`, U+FC5E-like unit, `bc` finds the `b` after
//! it, and `?x?d` fails on its last unit whatever the second is.
//!
//! Measured on Excel 16.0 through the question service (2026-12-16, sweep280 text lane): 2,611
//! pairs of BMP characters related by case through SEARCH, SEARCHB, MATCH and XMATCH with and
//! without wildcards, COUNTIF, COUNTIFS, DCOUNTA, VLOOKUP and `=`, which all agreed with `=`; the
//! tilde grammar over 29 patterns and 19 texts in SEARCH, MATCH, XMATCH and COUNTIF; the stretch
//! rule over soft hyphens, combining marks, ß and æ; and the prolonged-sound and iteration marks
//! after Latin letters (text/r3/pslm.txt, labels.txt).

use super::comparison;

/// A text the comparison cannot decide where the answer depends on it (it holds a code unit
/// Excel's collation is not modelled for): the caller refuses the call as not modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Undecided;

const STAR: u16 = b'*' as u16;
const QUESTION: u16 = b'?' as u16;
const TILDE: u16 = b'~' as u16;

/// Whether `units` holds `*` or `?`.
pub(crate) fn has_wildcard(units: &[u16]) -> bool {
    units.iter().any(|&u| u == STAR || u == QUESTION)
}

/// Whether the pattern `units` matches `text` as a whole with every code unit for itself, capitals and small
/// letters apart, as the lookups match on a sheet with the Lotus evaluation option.
pub(crate) fn matches_units(units: &[u16], text: &[u16]) -> bool {
    match units {
        [] => text.is_empty(),
        [STAR, rest @ ..] => (0..=text.len()).any(|from| matches_units(rest, &text[from..])),
        [QUESTION, rest @ ..] => !text.is_empty() && matches_units(rest, &text[1..]),
        [TILDE] => text.is_empty(),
        [TILDE, unit, rest @ ..] | [unit, rest @ ..] => {
            text.first() == Some(unit) && matches_units(rest, &text[1..])
        }
    }
}

/// A truth that may be undecided, combined as Kleene's logic combines it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Truth {
    Yes,
    No,
    Unknown,
}

impl Truth {
    fn and(self, other: impl FnOnce() -> Truth) -> Truth {
        match self {
            Truth::No => Truth::No,
            Truth::Yes => other(),
            Truth::Unknown => match other() {
                Truth::No => Truth::No,
                _ => Truth::Unknown,
            },
        }
    }

    fn decided(self) -> Result<bool, Undecided> {
        match self {
            Truth::Yes => Ok(true),
            Truth::No => Ok(false),
            Truth::Unknown => Err(Undecided),
        }
    }
}

/// A piece of a group: a literal run, or `?`s.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Run(Vec<u16>),
    Any(usize),
}

/// The part of a pattern between two `*`s: a fixed number of code units.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Group {
    len: usize,
    pieces: Vec<Piece>,
}

impl Group {
    fn push_unit(&mut self, unit: u16) {
        self.len += 1;
        match self.pieces.last_mut() {
            Some(Piece::Run(run)) => run.push(unit),
            _ => self.pieces.push(Piece::Run(vec![unit])),
        }
    }

    fn push_any(&mut self) {
        self.len += 1;
        match self.pieces.last_mut() {
            Some(Piece::Any(n)) => *n += 1,
            _ => self.pieces.push(Piece::Any(1)),
        }
    }

    /// Whether the group matches the code units of `text` from `at`, exactly its length. A run
    /// that fails decides at once, however an earlier one came out.
    fn at(&self, text: &[u16], at: usize) -> Truth {
        if at + self.len > text.len() {
            return Truth::No;
        }
        let mut offset = at;
        let mut truth = Truth::Yes;
        for piece in &self.pieces {
            match piece {
                Piece::Any(n) => offset += n,
                Piece::Run(run) => {
                    match comparison::stretch_equal(run, &text[offset..offset + run.len()]) {
                        Ok(true) => {}
                        Ok(false) => return Truth::No,
                        Err(_) => truth = Truth::Unknown,
                    }
                    offset += run.len();
                }
            }
        }
        truth
    }
}

/// A wildcard pattern, prepared once: its groups, split at each `*`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    /// The groups in order; one more than the pattern has `*`s.
    groups: Vec<Group>,
}

impl Pattern {
    /// The pattern `units` spell.
    pub(crate) fn wildcards(units: &[u16]) -> Pattern {
        let mut groups = vec![Group { len: 0, pieces: Vec::new() }];
        let mut at = 0;
        while at < units.len() {
            let group = groups.last_mut().expect("a group");
            match units[at] {
                TILDE => match units.get(at + 1) {
                    Some(&next) => {
                        group.push_unit(next);
                        at += 1;
                    }
                    None => break,
                },
                STAR => groups.push(Group { len: 0, pieces: Vec::new() }),
                QUESTION => group.push_any(),
                unit => group.push_unit(unit),
            }
            at += 1;
        }
        Pattern { groups }
    }

    /// The pattern followed by `*`, unless it ends with one: a prefix of the text.
    pub(crate) fn then_anything(mut self) -> Pattern {
        if self.groups.len() == 1 || self.groups.last().is_some_and(|group| group.len > 0) {
            self.groups.push(Group { len: 0, pieces: Vec::new() });
        }
        self
    }

    /// The text the pattern is when it holds no `*` and no `?`: one literal run.
    pub(crate) fn literal(&self) -> Option<&[u16]> {
        match self.groups.as_slice() {
            [group] => match group.pieces.as_slice() {
                [] => Some(&[]),
                [Piece::Run(run)] => Some(run),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the pattern matches the whole of `text`.
    pub(crate) fn matches(&self, text: &[u16]) -> Result<bool, Undecided> {
        let (first, rest) = self.groups.split_first().expect("one group at least");
        let Some((last, middle)) = rest.split_last() else {
            return if text.len() == first.len { first.at(text, 0).decided() } else { Ok(false) };
        };
        // The last group ends at the text's end and the first starts at its start.
        let Some(end) = text.len().checked_sub(last.len).filter(|&end| end >= first.len) else {
            return Ok(false);
        };
        first
            .at(text, 0)
            .and(|| last.at(text, end))
            .and(|| place(middle, text, first.len, end))
            .decided()
    }

    /// The place in `starts` (ascending code-unit offsets into `text`) of the first at which the
    /// pattern matches a prefix of the text from there: SEARCH's scan.
    pub(crate) fn first_start(
        &self,
        text: &[u16],
        starts: impl Iterator<Item = usize>,
    ) -> Result<Option<usize>, Undecided> {
        let (first, rest) = self.groups.split_first().expect("one group at least");
        for (place_in_starts, start) in starts.enumerate() {
            let here = first.at(text, start);
            if here == Truth::No {
                continue;
            }
            // The groups after a `*` fit from here or from no later start.
            return match here.and(|| place(rest, text, start + first.len, text.len())) {
                Truth::Yes => Ok(Some(place_in_starts)),
                Truth::No => Ok(None),
                Truth::Unknown => Err(Undecided),
            };
        }
        Ok(None)
    }
}

/// Whether `groups` can be placed in order in `text` between `from` and `end`. Each is placed
/// where it first matches: a later place never leaves more room for the groups after it. A place
/// the comparison cannot decide before the first that matches leaves the answer undecided only
/// if the groups after it could fit from there and do not fit from the one that matches.
fn place(groups: &[Group], text: &[u16], from: usize, end: usize) -> Truth {
    let Some((group, rest)) = groups.split_first() else {
        return Truth::Yes;
    };
    let Some(latest) = end.checked_sub(group.len).filter(|&latest| latest >= from) else {
        return Truth::No;
    };
    let mut unknown = None;
    for at in from..=latest {
        match group.at(text, at) {
            Truth::No => {}
            Truth::Unknown => {
                unknown.get_or_insert(at);
            }
            Truth::Yes => {
                let after = place(rest, text, at + group.len, end);
                return match (after, unknown) {
                    (Truth::Yes, _) | (_, None) => after,
                    (_, Some(u)) => Truth::Unknown.and(|| place(rest, text, u + group.len, end)),
                };
            }
        }
    }
    match unknown {
        Some(u) => Truth::Unknown.and(|| place(rest, text, u + group.len, end)),
        None => Truth::No,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn whole(p: &str, t: &str) -> bool {
        Pattern::wildcards(&units(p)).matches(&units(t)).unwrap()
    }

    fn search(p: &str, t: &str) -> Option<usize> {
        let t = units(t);
        Pattern::wildcards(&units(p)).first_start(&t, 0..t.len()).unwrap()
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_pattern_of_units_minds_capitals() {
        let matches = |p: &str, t: &str| matches_units(&units(p), &units(t));
        assert!(matches("b*", "b.x") && matches("b?x", "b.x") && matches("*x", "b.x") && matches("~*", "*"));
        assert!(!matches("B*", "b.x") && !matches("b", "b.x") && !matches("~*", "b") && !matches("?", ""));
    }

    /// Excel 16.0, question service, 2026-12-16 (text/tilde.txt, text/window.txt,
    /// text/collprobe.txt and text/r3/pslm.txt of the sweep280 text lane).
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
        // A stretch is weighed as a whole: the prolonged-sound mark repeats the a before it.
        assert_eq!(search("aa", "a\u{30fc}"), Some(0));
        assert_eq!(search("a*a", "a\u{30fc}"), None);
        // Runs and single units.
        assert!(whole("*", "") && !whole("?", "") && whole("a*b*c", "aXbYc") && !whole("a*b", "ab c"));
        assert_eq!(search("c*b", "abcb"), Some(2));
        assert_eq!(search("a*b*c*e", "aXbXcXd"), None);
        // A U+0000 weighs nothing but is a unit of its own (Excel 16.0.20625, text12b.txt and
        // bands.txt: SEARCH("a*b") is 1, SEARCH("?b") 2, "a*b*d" and "?x?d" are not found).
        let odd = "a\u{0}bc";
        assert_eq!(search("a*b", odd), Some(0));
        assert!(whole("a*b*c", odd) && !whole("a*b*d", odd) && !whole("?x?d", odd));
        assert_eq!(Pattern::wildcards(&units("?b")).first_start(&units(odd), 0..4), Ok(Some(1)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_prefix_pattern_ends_with_one_run() {
        let prefix = Pattern::wildcards(&units("a*")).then_anything();
        assert_eq!(prefix, Pattern::wildcards(&units("a*")));
        assert_eq!(Pattern::wildcards(&units("ab")).then_anything(), Pattern::wildcards(&units("ab*")));
        assert_eq!(Pattern::wildcards(&[]).then_anything(), Pattern::wildcards(&units("*")));
    }
}
