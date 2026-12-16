//! Text kernels ported from OxFunc (crates/oxfunc_core/src/functions/ at 6fca3518):
//! number_regex_translate_family.rs (NUMBERVALUE and the REGEX functions' pattern engine, the
//! slice of PCRE2 that OxFunc admits), text_delim_family.rs (TEXTBEFORE, TEXTAFTER) and
//! array_text_split_family.rs (TEXTSPLIT, ARRAYTOTEXT), with the OxFunc surface layer removed.
//!
//! The pattern engine reads literals, `.`, the classes `\d \D \w \W \s \S \h`, bracketed classes
//! and ranges, Unicode letters (`\p{L}`, `\P{L}` and the POSIX alpha class),
//! the anchors `^ $ \A \Z \z \b \B`, alternation, capturing, named and non-capturing
//! groups, the quantifiers `* + ? {n} {n,} {n,m}` and their lazy forms on characters, groups and
//! backreferences, numbered and named backreferences, lookahead, bounded lookbehind (each to
//! 255 characters) and the inline options `(?i)` and `(?-i)`, as a tree matched by backtracking
//! in PCRE2's order (dc-zmk.12; captures and optional groups dc-ebb.6, repeats and lookahead
//! dc-ebb.7). Other options, atomic groups, possessive repeats, conditions, recursion, verbs and
//! POSIX classes other than `[:alpha:]` and `[:^alpha:]` return [`PatternError::Unsupported`]. An unclosed bracketed class
//! does not compile in PCRE2, and the call is `#VALUE!` ([`PatternError::Invalid`]): Excel 16.0.20527 gives
//! `REGEXTEST("hello","[")`, `REGEXEXTRACT("abc","[")` and `REGEXREPLACE("abc","[","x")` as
//! `#VALUE!`, and `REGEXTEST("","^$")` as TRUE (the jnt oracle, sheet jnt_text_formats, answered
//! by the question service with the same formula text).

mod letters;

use crate::value::{ExcelText, WorksheetErrorCode};

/// Why a pattern gives no matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatternError {
    /// A pattern the engine does not read: the REGEX call is refused as not modelled.
    Unsupported,
    /// A pattern PCRE2 does not compile (an unclosed bracketed class): the call is `#VALUE!`.
    Invalid,
}
use PatternError::{Invalid, Unsupported};

/// A character atom or a zero-width anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RegexAtom {
    Literal(char),
    Any,
    Digit,
    NotDigit,
    Word,
    NotWord,
    Space,
    NotSpace,
    HorizontalSpace,
    StartOfText,
    EndOfText,
    /// `$` and `\Z`: the end of the text, or before a CR, LF or CR LF that ends it (PCRE2
    /// without multiline, newline convention ANYCRLF).
    EndOfLine,
    WordBoundary,
    NotWordBoundary,
    Class(RegexClass),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RegexClass {
    negated: bool,
    items: Vec<RegexClassItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RegexClassItem {
    Letter { negated: bool },
    Single(char),
    Range(char, char, Option<Vec<char>>),
    Digit,
    Word,
    Space,
    HorizontalSpace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RegexClassPiece {
    RangeDash,
    Letter { negated: bool },
    Literal(char),
    Digit,
    Word,
    Space,
    HorizontalSpace,
}

/// Whether a part of the pattern compares letters by case: as the call says, or as an inline
/// `(?i)` or `(?-i)` before it in its group says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fold {
    AsCalled,
    Caseless,
    Exact,
}

/// The pattern as a tree (dc-zmk.12): PCRE2's sequences, alternatives, groups, repeats,
/// backreferences and assertions.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Atom(RegexAtom, Fold),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Group {
        capture: Option<usize>,
        body: Box<Node>,
    },
    Repeat {
        body: Box<Node>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    Backreference(usize, Fold),
    /// A lookahead, or a lookbehind whose body matches from `min` to `max` characters.
    Look {
        behind: Option<(usize, usize)>,
        negate: bool,
        body: Box<Node>,
    },
}

fn is_word_char(ch: char) -> bool {
    // Fn3 retains Mn and Pc membership; the PCRE2 pattern specification describes
    // these additions to Unicode word characters. Keep one predicate for boundaries too.
    ch.is_alphanumeric()
        || calc_value::is_nonspacing_mark(ch)
        || calc_value::is_connector_punctuation(ch)
}

fn chars_equal(lhs: char, rhs: char, case_sensitive: bool) -> bool {
    if case_sensitive {
        lhs == rhs
    } else {
        calc_value::unicode_simple_case_fold(lhs) == calc_value::unicode_simple_case_fold(rhs)
    }
}

fn range_contains(
    ch: char,
    start: char,
    end: char,
    folded: &Option<Vec<char>>,
    case_sensitive: bool,
) -> bool {
    if case_sensitive {
        ch >= start && ch <= end
    } else {
        folded.as_ref().is_some_and(|range| {
            range
                .binary_search(&calc_value::unicode_simple_case_fold(ch))
                .is_ok()
        })
    }
}

// Fold the complete admitted range, rather than folding just its endpoints:
// a fold can reverse or collapse interior characters (for example Greek sigma).
// Wider caseless ranges stay unsupported; case-sensitive matching needs no table.
fn folded_range(start: char, end: char) -> Option<Vec<char>> {
    if end < start || end as u32 - start as u32 > 4096 {
        return None;
    }
    let mut folded: Vec<_> = (start as u32..=end as u32)
        .filter_map(char::from_u32)
        .map(calc_value::unicode_simple_case_fold)
        .collect();
    folded.sort_unstable();
    folded.dedup();
    Some(folded)
}

fn class_item_matches(item: &RegexClassItem, ch: char, case_sensitive: bool) -> bool {
    match item {
        RegexClassItem::Single(expected) => chars_equal(ch, *expected, case_sensitive),
        RegexClassItem::Range(start, end, folded) => {
            range_contains(ch, *start, *end, folded, case_sensitive)
        }
        // The POSIX alpha class here means general category L. Alphabetic
        // also includes e.g. Hebrew points and Roman numerals (dc-xeaft).
        RegexClassItem::Letter { negated } => letters::contains(ch) != *negated,
        RegexClassItem::Digit => ch.is_ascii_digit(),
        RegexClassItem::Word => is_word_char(ch),
        RegexClassItem::Space => ch.is_whitespace(),
        RegexClassItem::HorizontalSpace => ch == ' ' || ch == '\t',
    }
}

fn is_word_boundary(chars: &[char], position: usize) -> bool {
    let before = position
        .checked_sub(1)
        .and_then(|index| chars.get(index))
        .copied()
        .is_some_and(is_word_char);
    let after = chars.get(position).copied().is_some_and(is_word_char);
    before != after
}

fn zero_width_atom_matches(atom: &RegexAtom, chars: &[char], position: usize) -> Option<bool> {
    Some(match atom {
        RegexAtom::StartOfText => position == 0,
        RegexAtom::EndOfText => position == chars.len(),
        // `$` and `\Z`: the end, or before a newline that ends the text. Excel's newline
        // convention is PCRE2's ANYCRLF: CR, LF or CR LF, not VT, FF, NEL or U+2028 (Excel
        // 16.0.20625, lane fxc1 2026-12-11: "b$" finds b in "ab\n", "ab\r" and "ab\r\n", not
        // in "ab\u{2028}" or "ab\n\n"; "b\r?$" finds "b\r" in "ab\r\n").
        RegexAtom::EndOfLine => matches!(
            &chars[position.min(chars.len())..],
            [] | ['\n'] | ['\r'] | ['\r', '\n']
        ),
        RegexAtom::WordBoundary => is_word_boundary(chars, position),
        RegexAtom::NotWordBoundary => !is_word_boundary(chars, position),
        _ => return None,
    })
}

fn atom_consumes_character(atom: &RegexAtom) -> bool {
    !matches!(
        atom,
        RegexAtom::StartOfText
            | RegexAtom::EndOfText
            | RegexAtom::EndOfLine
            | RegexAtom::WordBoundary
            | RegexAtom::NotWordBoundary
    )
}

fn consuming_atom_matches(atom: &RegexAtom, ch: char, case_sensitive: bool) -> bool {
    match atom {
        RegexAtom::Literal(expected) => chars_equal(ch, *expected, case_sensitive),
        RegexAtom::Any => ch != '\n' && ch != '\r',
        RegexAtom::Digit => ch.is_ascii_digit(),
        RegexAtom::NotDigit => !ch.is_ascii_digit(),
        RegexAtom::Word => is_word_char(ch),
        RegexAtom::NotWord => !is_word_char(ch),
        RegexAtom::Space => ch.is_whitespace(),
        RegexAtom::NotSpace => !ch.is_whitespace(),
        RegexAtom::HorizontalSpace => ch == ' ' || ch == '\t',
        RegexAtom::Class(class) => {
            let found = class
                .items
                .iter()
                .any(|item| class_item_matches(item, ch, case_sensitive));
            if class.negated { !found } else { found }
        }
        RegexAtom::StartOfText
        | RegexAtom::EndOfText
        | RegexAtom::EndOfLine
        | RegexAtom::WordBoundary
        | RegexAtom::NotWordBoundary => false,
    }
}

type MatchRange = (usize, usize);

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RegexMatch {
    pub whole: MatchRange,
    pub groups: Vec<Option<MatchRange>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RegexMatches {
    pub chars: Vec<char>,
    pub found: Vec<RegexMatch>,
    pub group_count: usize,
    /// Each group's name, by number from 0 (group 1), for `${name}` in a replacement.
    pub group_names: Vec<Option<String>>,
}

type Found = Result<Option<usize>, PatternError>;

/// One instruction of a compiled pattern. The matcher runs them with an explicit stack of
/// choices, so the text's length never deepens the call stack; only an assertion inside an
/// assertion nests a call, as deep as the pattern nests them.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Inst {
    Char(RegexAtom, Fold),
    Assert(RegexAtom),
    /// Try `first`, and on failure `second`.
    Split { first: usize, second: usize },
    Jump(usize),
    /// Record the position in capture slot `n` (group `n / 2`, its start or end).
    Save(usize),
    Backreference(usize, Fold),
    /// A repeated character atom, matched as a run and given back one character at a time.
    RepeatChar { atom: RegexAtom, fold: Fold, min: usize, max: Option<usize>, greedy: bool },
    /// Record the position where an unbounded loop's iteration starts.
    Mark(usize),
    /// After an iteration: back to `to` unless it matched nothing (PCRE2 ends the loop then).
    Again { reg: usize, to: usize },
    Look { program: usize, behind: Option<(usize, usize)>, negate: bool },
    Match,
}

/// A compiled pattern: the main program first, then each assertion's.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Program {
    programs: Vec<Vec<Inst>>,
    registers: usize,
}

/// The most instructions a pattern compiles to before it is refused (counted repeats copy their
/// group).
const PROGRAM_LIMIT: usize = 50_000;

fn compile(root: &Node) -> Result<Program, PatternError> {
    let mut program = Program { programs: vec![Vec::new()], registers: 0 };
    let mut main = Vec::new();
    emit(root, &mut main, &mut program)?;
    main.push(Inst::Match);
    program.programs[0] = main;
    Ok(program)
}

fn emit(node: &Node, out: &mut Vec<Inst>, program: &mut Program) -> Result<(), PatternError> {
    if out.len() > PROGRAM_LIMIT {
        return Err(Unsupported);
    }
    match node {
        Node::Atom(atom, fold) => out.push(if atom_consumes_character(atom) {
            Inst::Char(atom.clone(), *fold)
        } else {
            Inst::Assert(atom.clone())
        }),
        Node::Seq(items) => {
            for item in items {
                emit(item, out, program)?;
            }
        }
        Node::Alt(alternatives) => {
            let mut jumps = Vec::new();
            let (last, rest) = alternatives.split_last().expect("an alternation has alternatives");
            for alternative in rest {
                let split = out.len();
                out.push(Inst::Split { first: split + 1, second: 0 });
                emit(alternative, out, program)?;
                jumps.push(out.len());
                out.push(Inst::Jump(0));
                let next = out.len();
                out[split] = Inst::Split { first: split + 1, second: next };
            }
            emit(last, out, program)?;
            let end = out.len();
            for jump in jumps {
                out[jump] = Inst::Jump(end);
            }
        }
        Node::Group { capture, body } => {
            if let Some(index) = capture {
                out.push(Inst::Save(2 * index));
            }
            emit(body, out, program)?;
            if let Some(index) = capture {
                out.push(Inst::Save(2 * index + 1));
            }
        }
        Node::Repeat { body, min, max, greedy } => {
            if let Node::Atom(atom, fold) = body.as_ref()
                && atom_consumes_character(atom)
            {
                out.push(Inst::RepeatChar { atom: atom.clone(), fold: *fold, min: *min, max: *max, greedy: *greedy });
                return Ok(());
            }
            for _ in 0..*min {
                emit(body, out, program)?;
            }
            match max {
                None => {
                    let reg = program.registers;
                    program.registers += 1;
                    let top = out.len();
                    out.push(Inst::Split { first: 0, second: 0 });
                    let start = out.len();
                    out.push(Inst::Mark(reg));
                    emit(body, out, program)?;
                    out.push(Inst::Again { reg, to: top });
                    let exit = out.len();
                    out[top] = if *greedy {
                        Inst::Split { first: start, second: exit }
                    } else {
                        Inst::Split { first: exit, second: start }
                    };
                }
                Some(max) => {
                    let mut splits = Vec::new();
                    for _ in *min..*max {
                        splits.push(out.len());
                        out.push(Inst::Split { first: 0, second: 0 });
                        emit(body, out, program)?;
                        if out.len() > PROGRAM_LIMIT {
                            return Err(Unsupported);
                        }
                    }
                    let end = out.len();
                    for split in splits {
                        out[split] = if *greedy {
                            Inst::Split { first: split + 1, second: end }
                        } else {
                            Inst::Split { first: end, second: split + 1 }
                        };
                    }
                }
            }
        }
        Node::Backreference(index, fold) => out.push(Inst::Backreference(*index, *fold)),
        Node::Look { behind, negate, body } => {
            let mut sub = Vec::new();
            emit(body, &mut sub, program)?;
            sub.push(Inst::Match);
            program.programs.push(sub);
            out.push(Inst::Look { program: program.programs.len() - 1, behind: *behind, negate: *negate });
        }
    }
    Ok(())
}

/// A choice to come back to, or a change to undo, on the matcher's stack.
enum Frame {
    Alt { pc: usize, position: usize },
    Slot { slot: usize, old: Option<usize> },
    Register { reg: usize, old: usize },
    Run { pc: usize, start: usize, min: usize, count: usize, current: usize, greedy: bool },
}

/// Where a run of a program may end: anywhere (an assertion ahead), at one position (an
/// assertion behind), or anywhere but an empty match's start (the whole pattern).
#[derive(Clone, Copy)]
enum End {
    Any,
    At(usize),
    NotEmptyAt(Option<usize>),
}

struct RegexMatcher<'a> {
    chars: &'a [char],
    program: &'a Program,
    case_sensitive: bool,
    /// Capture slots: group `n`'s start at `2n`, its end at `2n + 1`.
    slots: Vec<Option<usize>>,
    registers: Vec<usize>,
    group_count: usize,
    remaining_steps: usize,
    /// A match may not end here: PCRE2's NOTEMPTY_ATSTART retry at an empty match's position.
    reject_empty_at: Option<usize>,
    /// The pattern holds a CR or an LF itself (PCRE2_HASCRORLF), which stops the CR LF skip.
    names_cr_or_lf: bool,
}

impl RegexMatcher<'_> {
    fn spend(&mut self, steps: usize) -> Result<(), PatternError> {
        self.remaining_steps = self.remaining_steps.checked_sub(steps).ok_or(Unsupported)?;
        Ok(())
    }

    fn case_sensitive(&self, fold: Fold) -> bool {
        match fold {
            Fold::AsCalled => self.case_sensitive,
            Fold::Caseless => false,
            Fold::Exact => true,
        }
    }

    fn groups(&self) -> Vec<Option<MatchRange>> {
        (0..self.group_count)
            .map(|i| match (self.slots[2 * i], self.slots[2 * i + 1]) {
                (Some(start), Some(end)) if start <= end => Some((start, end)),
                _ => None,
            })
            .collect()
    }

    /// A whole match starting at `position`: its end.
    fn match_at(&mut self, position: usize) -> Found {
        self.run(0, position, End::NotEmptyAt(self.reject_empty_at))
    }

    /// Run program `index` from `position`; the first way through, in PCRE2's order, gives where
    /// it ends.
    fn run(&mut self, index: usize, position: usize, end: End) -> Found {
        let program = &self.program.programs[index];
        let mut stack: Vec<Frame> = Vec::new();
        let mut pc = 0usize;
        let mut position = position;
        loop {
            self.spend(1)?;
            let mut failed = false;
            match &program[pc] {
                Inst::Match => {
                    let accepted = match end {
                        End::Any => true,
                        End::At(target) => position == target,
                        End::NotEmptyAt(rejected) => rejected != Some(position),
                    };
                    if accepted {
                        return Ok(Some(position));
                    }
                    failed = true;
                }
                Inst::Char(atom, fold) => {
                    let case_sensitive = self.case_sensitive(*fold);
                    match self.chars.get(position) {
                        Some(&ch) if consuming_atom_matches(atom, ch, case_sensitive) => {
                            position += 1;
                            pc += 1;
                        }
                        _ => failed = true,
                    }
                }
                Inst::Assert(atom) => {
                    if zero_width_atom_matches(atom, self.chars, position) == Some(true) {
                        pc += 1;
                    } else {
                        failed = true;
                    }
                }
                Inst::Split { first, second } => {
                    stack.push(Frame::Alt { pc: *second, position });
                    pc = *first;
                }
                Inst::Jump(to) => pc = *to,
                Inst::Save(slot) => {
                    stack.push(Frame::Slot { slot: *slot, old: self.slots[*slot] });
                    self.slots[*slot] = Some(position);
                    pc += 1;
                }
                Inst::Backreference(index, fold) => match (self.slots[2 * index], self.slots[2 * index + 1]) {
                    (Some(start), Some(stop)) if start <= stop => {
                        self.spend(stop - start)?;
                        let case_sensitive = self.case_sensitive(*fold);
                        let same = self.chars.get(position..position + stop - start).is_some_and(|actual| {
                            actual.iter().zip(&self.chars[start..stop]).all(|(&a, &b)| chars_equal(a, b, case_sensitive))
                        });
                        if same {
                            position += stop - start;
                            pc += 1;
                        } else {
                            failed = true;
                        }
                    }
                    // A group that has not matched fails its reference (PCRE2's default).
                    _ => failed = true,
                },
                Inst::RepeatChar { atom, fold, min, max, greedy } => {
                    let case_sensitive = self.case_sensitive(*fold);
                    let count = self.chars[position.min(self.chars.len())..]
                        .iter()
                        .take(max.unwrap_or(usize::MAX))
                        .take_while(|&&ch| consuming_atom_matches(atom, ch, case_sensitive))
                        .count();
                    self.spend(count)?;
                    if count < *min {
                        failed = true;
                    } else {
                        let current = if *greedy { count } else { *min };
                        stack.push(Frame::Run { pc: pc + 1, start: position, min: *min, count, current, greedy: *greedy });
                        position += current;
                        pc += 1;
                    }
                }
                Inst::Mark(reg) => {
                    stack.push(Frame::Register { reg: *reg, old: self.registers[*reg] });
                    self.registers[*reg] = position;
                    pc += 1;
                }
                Inst::Again { reg, to } => {
                    pc = if position != self.registers[*reg] { *to } else { pc + 1 };
                }
                Inst::Look { program: sub, behind, negate } => {
                    let saved = self.slots.clone();
                    let holds = match behind {
                        None => self.run(*sub, position, End::Any)?.is_some(),
                        Some((shortest, longest)) => {
                            let mut holds = false;
                            for length in *shortest..=*longest {
                                let Some(start) = position.checked_sub(length) else {
                                    break;
                                };
                                if self.run(*sub, start, End::At(position))?.is_some() {
                                    holds = true;
                                    break;
                                }
                                self.slots.clone_from(&saved);
                            }
                            holds
                        }
                    };
                    if holds != *negate {
                        // A positive assertion keeps the captures it set, undone on backtracking.
                        if !*negate {
                            for (slot, old) in saved.iter().enumerate() {
                                if self.slots[slot] != *old {
                                    stack.push(Frame::Slot { slot, old: *old });
                                }
                            }
                        } else {
                            self.slots = saved;
                        }
                        pc += 1;
                    } else {
                        self.slots = saved;
                        failed = true;
                    }
                }
            }
            if failed {
                // Undo back to the latest choice and take it.
                loop {
                    match stack.pop() {
                        None => return Ok(None),
                        Some(Frame::Alt { pc: next, position: at }) => {
                            pc = next;
                            position = at;
                            break;
                        }
                        Some(Frame::Slot { slot, old }) => self.slots[slot] = old,
                        Some(Frame::Register { reg, old }) => self.registers[reg] = old,
                        Some(Frame::Run { pc: next, start, min, count, current, greedy }) => {
                            let other = if greedy {
                                (current > min).then(|| current - 1)
                            } else {
                                (current < count).then(|| current + 1)
                            };
                            if let Some(current) = other {
                                stack.push(Frame::Run { pc: next, start, min, count, current, greedy });
                                pc = next;
                                position = start + current;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Every match, as PCRE2's global loop finds them (pcre2demo): search from where the last
    /// match ended; after an empty match, first try a non-empty match anchored at the same place
    /// and, when there is none, search again one character on. Excel 16.0.20625 through
    /// Touchstone (lane fxc1, 2026-12-11, dc-mnvil): REGEXEXTRACT("ab",".*?",1) is
    /// {"","a","","b",""}, ("aab","a*?",1) {"","a","","a","",""}, ("ab","a*",1) {"a","",""},
    /// ("a😀b",".*?",1) steps over the emoji as one character.
    fn find(&mut self, limit: Option<usize>) -> Result<Vec<RegexMatch>, PatternError> {
        let mut found = Vec::new();
        let length = self.chars.len();
        // Each character's offset in UTF-16 units, as Excel's text and PCRE2 count them.
        let units: Vec<usize> = self
            .chars
            .iter()
            .scan(0, |offset, ch| {
                let at = *offset;
                *offset += ch.len_utf16();
                Some(at)
            })
            .collect();
        let total_units: usize = self.chars.iter().map(|ch| ch.len_utf16()).sum();
        let mut start = 0;
        let mut after_empty = false;
        loop {
            let hit = if after_empty {
                self.reject_empty_at = Some(start);
                let end = self.match_at(start);
                self.reject_empty_at = None;
                end?.map(|end| (start, end))
            } else {
                let mut hit = None;
                let mut position = start;
                while position <= length {
                    if let Some(end) = self.match_at(position)? {
                        hit = Some((position, end));
                        break;
                    }
                    self.slots.fill(None);
                    position += 1;
                    // PCRE2's bump-along passes over an LF just after a CR when the pattern
                    // names neither (REGEXREPLACE("c\u{e9}\r\n_","\\B","-") puts no "-"
                    // between the CR and the LF).
                    if !self.names_cr_or_lf
                        && self.chars.get(position) == Some(&'\n')
                        && self.chars[position - 1] == '\r'
                    {
                        position += 1;
                    }
                }
                hit
            };
            match hit {
                Some((begin, end)) => {
                    found.push(RegexMatch {
                        whole: (begin, end),
                        groups: self.groups(),
                    });
                    // A scan for the first n matches stops at the n-th: a later step into a
                    // surrogate pair is never taken (REGEXREPLACE("a\u{1F600}b","x*","-",2) is
                    // "a-\u{1F600}b", with occurrence -1 it is #VALUE!).
                    if limit == Some(found.len()) {
                        break;
                    }
                    self.slots.fill(None);
                    start = end;
                    after_empty = begin == end;
                }
                None if after_empty && start < length => {
                    self.slots.fill(None);
                    // The step is one UTF-16 unit: before a character outside the BMP it lands
                    // inside the surrogate pair and the call is #VALUE!, as a pattern that does
                    // not compile is (Excel: ("a\u{1F600}b","a*",1) and ("a\u{1F600}b","\b",1)
                    // are #VALUE!, REGEXREPLACE alike; ".*?" takes the emoji in its retry).
                    if u32::from(self.chars[start]) > 0xffff {
                        return Err(Invalid);
                    }
                    // The step is two units at an LF after a CR, when a unit is left after the
                    // LF: the CR LF test reads one unit late. Before the first unit it reads the
                    // unit that holds the text's length, which is a CR for 13 units. x* gives 4
                    // matches in "a\r\nb", 3 in "\r\n" and in "\r\nb", 5 in "ab\r\n"; b*? in
                    // "a\r\nb" never reaches the b; a 13-unit text that starts with LF gives 13
                    // (12 and 14 units give 13 and 15); REGEXREPLACE("a\r\nb","x*","-") is
                    // "-a-\r-\nb-".
                    let unit = units[start];
                    let before = if start == 0 { total_units as u32 } else { u32::from(self.chars[start - 1]) };
                    let crlf = before == u32::from('\r') && self.chars[start] == '\n';
                    after_empty = false;
                    if crlf && unit + 1 < total_units && start + 1 < length {
                        // Two units from the LF land inside a character outside the BMP after it.
                        if u32::from(self.chars[start + 1]) > 0xffff {
                            return Err(Invalid);
                        }
                        start += 2;
                    } else {
                        start += 1;
                    }
                }
                None => break,
            }
        }
        Ok(found)
    }
}

/// Every node of a pattern, depth first.
fn walk<'a>(node: &'a Node, visit: &mut dyn FnMut(&'a Node)) {
    visit(node);
    match node {
        Node::Seq(items) | Node::Alt(items) => items.iter().for_each(|item| walk(item, visit)),
        Node::Group { body, .. } | Node::Repeat { body, .. } | Node::Look { body, .. } => walk(body, visit),
        Node::Atom(..) | Node::Backreference(..) => {}
    }
}

/// Whether a pattern's literals or classes hold CR or LF.
fn pattern_names_cr_or_lf(root: &Node) -> bool {
    let mut named = false;
    walk(root, &mut |node| {
        if let Node::Atom(atom, _) = node {
            named |= match atom {
                RegexAtom::Literal(ch) => matches!(ch, '\r' | '\n'),
                RegexAtom::Class(class) => class.items.iter().any(|item| match item {
                    RegexClassItem::Single(ch) => matches!(ch, '\r' | '\n'),
                    RegexClassItem::Range(low, high, _) => (*low..=*high).contains(&'\n') || (*low..=*high).contains(&'\r'),
                    _ => false,
                }),
                _ => false,
            };
        }
    });
    named
}

/// The shortest and longest match of a lookbehind's body; #VALUE! when it has no longest or
/// it passes PCRE2's 255 characters (Excel 16.0.20527: "(?<=\d{1,3})a" compiles, "(?<=\d+)a"
/// is #VALUE!).
fn lookbehind_lengths(node: &Node) -> Result<(usize, usize), PatternError> {
    Ok(match node {
        Node::Atom(atom, _) => {
            if atom_consumes_character(atom) { (1, 1) } else { (0, 0) }
        }
        Node::Seq(items) => {
            let mut total = (0usize, 0usize);
            for item in items {
                let (low, high) = lookbehind_lengths(item)?;
                total = (total.0 + low, total.1 + high);
            }
            total
        }
        Node::Alt(items) => {
            let mut range = (usize::MAX, 0usize);
            for item in items {
                let (low, high) = lookbehind_lengths(item)?;
                range = (range.0.min(low), range.1.max(high));
            }
            range
        }
        Node::Group { body, .. } => lookbehind_lengths(body)?,
        Node::Repeat { body, min, max, .. } => {
            let (low, high) = lookbehind_lengths(body)?;
            let max = max.ok_or(Invalid)?;
            (low.saturating_mul(*min), high.saturating_mul(max))
        }
        Node::Backreference(..) => return Err(Unsupported),
        Node::Look { .. } => (0, 0),
    })
    .and_then(|(low, high): (usize, usize)| if high > 255 { Err(Invalid) } else { Ok((low, high)) })
}

fn escaped_literal_char(ch: char) -> Option<char> {
    Some(match ch {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'f' => '\u{000c}',
        'v' => '\u{000b}',
        'e' => '\u{001b}',
        '\\' | '.' | '*' | '+' | '?' | '[' | ']' | '(' | ')' | '|' | '^' | '$' | '/' | '{' | '}' => ch,
        _ => return None,
    })
}

fn letter_property(chars: &[char], index: &mut usize) -> Result<(), PatternError> {
    if !chars[*index..].starts_with(&['{', 'L', '}']) {
        return Err(Unsupported);
    }
    *index += 3;
    Ok(())
}

fn parse_escape_atom(chars: &[char], index: &mut usize) -> Result<RegexAtom, PatternError> {
    let Some(ch) = chars.get(*index).copied() else {
        return Err(Unsupported);
    };
    *index += 1;
    Ok(match ch {
        'p' | 'P' => {
            letter_property(chars, index)?;
            RegexAtom::Class(RegexClass {
                negated: false,
                items: vec![RegexClassItem::Letter { negated: ch == 'P' }],
            })
        }
        'd' => RegexAtom::Digit,
        'D' => RegexAtom::NotDigit,
        'w' => RegexAtom::Word,
        'W' => RegexAtom::NotWord,
        's' => RegexAtom::Space,
        'S' => RegexAtom::NotSpace,
        'h' => RegexAtom::HorizontalSpace,
        'A' => RegexAtom::StartOfText,
        'Z' => RegexAtom::EndOfLine,
        'z' => RegexAtom::EndOfText,
        'b' => RegexAtom::WordBoundary,
        'B' => RegexAtom::NotWordBoundary,
        ch => {
            let Some(literal) = escaped_literal_char(ch) else {
                // Any other escape sequence is not part of the admitted slice: refused, never a
                // silently wrong literal match.
                return Err(Unsupported);
            };
            RegexAtom::Literal(literal)
        }
    })
}

fn parse_class_piece(chars: &[char], index: &mut usize) -> Result<RegexClassPiece, PatternError> {
    let Some(ch) = chars.get(*index).copied() else {
        return Err(Unsupported);
    };
    if ch == '\\' {
        *index += 1;
        let Some(escaped) = chars.get(*index).copied() else {
            return Err(Unsupported);
        };
        *index += 1;
        return match escaped {
            'p' | 'P' => {
                letter_property(chars, index)?;
                Ok(RegexClassPiece::Letter { negated: escaped == 'P' })
            }
            'd' => Ok(RegexClassPiece::Digit),
            'w' => Ok(RegexClassPiece::Word),
            's' => Ok(RegexClassPiece::Space),
            'h' => Ok(RegexClassPiece::HorizontalSpace),
            // Negated shorthands are not supported inside character classes.
            'D' | 'W' | 'S' => Err(Unsupported),
            '-' => Ok(RegexClassPiece::Literal('-')),
            ch => {
                let Some(literal) = escaped_literal_char(ch) else {
                    // Unrecognized escape inside a character class: refused, not a silent literal.
                    return Err(Unsupported);
                };
                Ok(RegexClassPiece::Literal(literal))
            }
        };
    }
    *index += 1;
    Ok(if ch == '-' { RegexClassPiece::RangeDash } else { RegexClassPiece::Literal(ch) })
}

fn parse_char_class(chars: &[char], index: &mut usize) -> Result<RegexAtom, PatternError> {
    let mut negated = false;
    if matches!(chars.get(*index), Some('^')) {
        negated = true;
        *index += 1;
    }

    let mut pieces = Vec::new();
    while let Some(ch) = chars.get(*index).copied() {
        if ch == ']' {
            break;
        }
        if ch == '[' && chars.get(*index + 1) == Some(&':') {
            let negative = chars.get(*index + 2) == Some(&'^');
            *index += 2 + usize::from(negative);
            if !chars[*index..].starts_with(&['a', 'l', 'p', 'h', 'a', ':', ']']) {
                return Err(Unsupported);
            }
            *index += 7;
            pieces.push(RegexClassPiece::Letter { negated: negative });
            continue;
        }
        // POSIX collating and equivalence elements are not literal characters.
        if ch == '[' && matches!(chars.get(*index + 1), Some('.' | '=')) {
            return Err(Unsupported);
        }
        pieces.push(parse_class_piece(chars, index)?);
    }

    if *index >= chars.len() {
        // The pattern ends inside the class: PCRE2 does not compile it.
        return Err(Invalid);
    }
    if pieces.is_empty() {
        // A `]` first in a class is a literal there, which the engine does not read.
        return Err(Unsupported);
    }
    *index += 1;

    let mut items = Vec::new();
    let endpoint = |piece: &RegexClassPiece| match piece {
        RegexClassPiece::Literal(ch) => Some(*ch),
        RegexClassPiece::RangeDash => Some('-'),
        _ => None,
    };
    let mut i = 0usize;
    while i < pieces.len() {
        if let [left, RegexClassPiece::RangeDash, right, ..] = &pieces[i..] {
            // A letter property cannot be a range endpoint. An escaped
            // hyphen is a literal, even between two properties.
            if matches!(left, RegexClassPiece::Letter { .. }) || matches!(right, RegexClassPiece::Letter { .. }) {
                return Err(Invalid);
            }
            if let (Some(start), Some(end)) = (endpoint(left), endpoint(right)) {
                // A range out of order does not compile: REGEXTEST("a","[ω-α]") is #VALUE!
                // (Excel 16.0.20625.20174, dc-zmk.12).
                if end < start {
                    return Err(Invalid);
                }
                items.push(RegexClassItem::Range(start, end, folded_range(start, end)));
                i += 3;
                continue;
            }
        }
        match &pieces[i] {
            RegexClassPiece::RangeDash => items.push(RegexClassItem::Single('-')),
            RegexClassPiece::Literal(ch) => items.push(RegexClassItem::Single(*ch)),
            RegexClassPiece::Letter { negated } => items.push(RegexClassItem::Letter { negated: *negated }),
            RegexClassPiece::Digit => items.push(RegexClassItem::Digit),
            RegexClassPiece::Word => items.push(RegexClassItem::Word),
            RegexClassPiece::Space => items.push(RegexClassItem::Space),
            RegexClassPiece::HorizontalSpace => items.push(RegexClassItem::HorizontalSpace),
        }
        i += 1;
    }

    Ok(RegexAtom::Class(RegexClass { negated, items }))
}

fn regex_group_name(chars: &[char], index: &mut usize) -> Result<String, PatternError> {
    let start = *index;
    let first = chars.get(start).ok_or(Unsupported)?;
    if !first.is_ascii_alphabetic() && *first != '_' {
        return Err(Unsupported);
    }
    while chars
        .get(*index)
        .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
    {
        *index += 1;
    }
    if chars.get(*index) != Some(&'>') {
        return Err(Unsupported);
    }
    let name = chars[start..*index].iter().collect();
    *index += 1;
    Ok(name)
}

/// A counted repeat `{n}`, `{n,}` or `{n,m}` at `at` (the brace): its bounds and the index after
/// it, or `None` when the brace does not start one (PCRE2 reads it as a literal then).
fn counted_repeat(chars: &[char], at: usize) -> Result<Option<(usize, Option<usize>, usize)>, PatternError> {
    let digits = |from: usize| chars[from..].iter().take_while(|ch| ch.is_ascii_digit()).count();
    let number = |from: usize, len: usize| -> Result<usize, PatternError> {
        let text: String = chars[from..from + len].iter().collect();
        // PCRE2 bounds a repeat count at 65535.
        text.parse::<usize>().ok().filter(|&n| n <= 65_535).ok_or(Invalid)
    };
    let low_len = digits(at + 1);
    // `{,n}` is `{0,n}` (Excel 16.0.20625.20174, dc-zmk.12: REGEXEXTRACT("a{,2}","a{,2}") is
    // "a"); `{,}` stays a literal.
    if low_len == 0 {
        let high_len = if chars.get(at + 1) == Some(&',') { digits(at + 2) } else { 0 };
        if high_len == 0 || chars.get(at + 2 + high_len) != Some(&'}') {
            return Ok(None);
        }
        return Ok(Some((0, Some(number(at + 2, high_len)?), at + 3 + high_len)));
    }
    let low = number(at + 1, low_len)?;
    let mut index = at + 1 + low_len;
    let high = match chars.get(index) {
        Some('}') => Some(low),
        Some(',') => {
            index += 1;
            let high_len = digits(index);
            let high = if high_len == 0 { None } else { Some(number(index, high_len)?) };
            index += high_len;
            if chars.get(index) != Some(&'}') {
                return Ok(None);
            }
            high
        }
        _ => return Ok(None),
    };
    if high.is_some_and(|high| high < low) {
        return Err(Invalid);
    }
    Ok(Some((low, high, index + 1)))
}

pub(crate) struct RegexPattern {
    root: Node,
    program: Program,
    group_count: usize,
    extended: bool,
    nodes: usize,
    group_names: Vec<Option<String>>,
}

/// The pattern parser: recursive descent over PCRE2's syntax, the slice the engine reads.
struct Parser<'a> {
    chars: &'a [char],
    index: usize,
    names: Vec<Option<String>>,
    open: Vec<usize>,
    highest_reference: usize,
    extended: bool,
}

impl Parser<'_> {
    /// Alternatives up to a `)` or the end. An inline `(?i)` holds to the end of the group,
    /// across its later alternatives, as in PCRE2.
    fn alternatives(&mut self, mut fold: Fold) -> Result<Node, PatternError> {
        let mut alternatives = vec![self.sequence(&mut fold)?];
        while self.chars.get(self.index) == Some(&'|') {
            self.extended = true;
            self.index += 1;
            alternatives.push(self.sequence(&mut fold)?);
        }
        Ok(if alternatives.len() == 1 { alternatives.pop().expect("one alternative") } else { Node::Alt(alternatives) })
    }

    fn sequence(&mut self, fold: &mut Fold) -> Result<Node, PatternError> {
        let mut items: Vec<Node> = Vec::new();
        while let Some(ch) = self.chars.get(self.index).copied() {
            if ch == '|' || ch == ')' {
                break;
            }
            let start = self.index;
            self.index += 1;
            let item = match ch {
                '.' => Node::Atom(RegexAtom::Any, *fold),
                '\\' if self.chars.get(self.index).is_some_and(|d| ('1'..='9').contains(d)) => {
                    self.extended = true;
                    let number = self.chars[self.index].to_digit(10).expect("a digit") as usize;
                    self.index += 1;
                    if self.chars.get(self.index).is_some_and(char::is_ascii_digit) {
                        // \10 and beyond read by PCRE2's rules for octal escapes.
                        return Err(Unsupported);
                    }
                    if self.open.contains(&(number - 1)) {
                        return Err(Unsupported);
                    }
                    self.highest_reference = self.highest_reference.max(number);
                    Node::Backreference(number - 1, *fold)
                }
                '\\' if self.chars[self.index..].starts_with(&['k', '<']) => {
                    self.extended = true;
                    self.index += 2;
                    let name = regex_group_name(self.chars, &mut self.index)?;
                    // A name no group has does not compile.
                    let capture = self.names.iter().position(|group| group.as_ref() == Some(&name)).ok_or(Invalid)?;
                    if self.open.contains(&capture) {
                        return Err(Unsupported);
                    }
                    Node::Backreference(capture, *fold)
                }
                '\\' => Node::Atom(parse_escape_atom(self.chars, &mut self.index)?, *fold),
                '[' => Node::Atom(parse_char_class(self.chars, &mut self.index)?, *fold),
                '^' => Node::Atom(RegexAtom::StartOfText, *fold),
                '$' => Node::Atom(RegexAtom::EndOfLine, *fold),
                '(' => match self.group(fold)? {
                    Some(group) => group,
                    None => continue,
                },
                '*' | '+' | '?' => return Err(if start == 0 || items.is_empty() { Invalid } else { Unsupported }),
                '{' => match counted_repeat(self.chars, start)? {
                    // A counted repeat with nothing before it does not compile.
                    Some(_) => return Err(Invalid),
                    None => Node::Atom(RegexAtom::Literal('{'), *fold),
                },
                other => Node::Atom(RegexAtom::Literal(other), *fold),
            };
            let item = self.quantified(item)?;
            items.push(item);
        }
        Ok(if items.len() == 1 { items.pop().expect("one item") } else { Node::Seq(items) })
    }

    /// A group after its `(`: `None` for an inline option, which changes `fold` for the rest of
    /// the enclosing group.
    fn group(&mut self, fold: &mut Fold) -> Result<Option<Node>, PatternError> {
        self.extended = true;
        let rest = &self.chars[self.index..];
        let (kind, skip) = if rest.starts_with(&['?', '<', '=']) {
            ("behind", 3)
        } else if rest.starts_with(&['?', '<', '!']) {
            ("not-behind", 3)
        } else if rest.starts_with(&['?', '=']) {
            ("ahead", 2)
        } else if rest.starts_with(&['?', '!']) {
            ("not-ahead", 2)
        } else if rest.starts_with(&['?', ':']) {
            ("plain", 2)
        } else if rest.starts_with(&['?', '<']) {
            ("named", 2)
        } else if rest.starts_with(&['?', 'i', ')']) || rest.starts_with(&['?', '-', 'i', ')']) {
            *fold = if rest[1] == 'i' { Fold::Caseless } else { Fold::Exact };
            self.index += if rest[1] == 'i' { 3 } else { 4 };
            return Ok(None);
        } else if rest.starts_with(&['?', 'i', ':']) {
            ("caseless", 3)
        } else if rest.starts_with(&['?', '-', 'i', ':']) {
            ("exact", 4)
        } else if rest.first() == Some(&'?') || rest.first() == Some(&'*') {
            // Other options, atomic groups, conditions, recursion and verbs are not read.
            return Err(Unsupported);
        } else {
            ("capture", 0)
        };
        self.index += skip;
        let capture = match kind {
            "capture" => {
                self.names.push(None);
                Some(self.names.len() - 1)
            }
            "named" => {
                let name = regex_group_name(self.chars, &mut self.index)?;
                if self.names.iter().any(|group| group.as_ref() == Some(&name)) {
                    return Err(Unsupported);
                }
                self.names.push(Some(name));
                Some(self.names.len() - 1)
            }
            _ => None,
        };
        if let Some(capture) = capture {
            self.open.push(capture);
        }
        let inner_fold = match kind {
            "caseless" => Fold::Caseless,
            "exact" => Fold::Exact,
            _ => *fold,
        };
        let body = self.alternatives(inner_fold)?;
        if self.chars.get(self.index) != Some(&')') {
            // An unclosed group does not compile in PCRE2: REGEXTEST("a","(") is #VALUE!
            // (Excel 16.0.20625, dc-zf7xt).
            return Err(Invalid);
        }
        self.index += 1;
        if capture.is_some() {
            self.open.pop();
        }
        let body = Box::new(body);
        Ok(Some(match kind {
            "behind" | "not-behind" => Node::Look {
                behind: Some(lookbehind_lengths(&body)?),
                negate: kind == "not-behind",
                body,
            },
            "ahead" | "not-ahead" => Node::Look { behind: None, negate: kind == "not-ahead", body },
            _ => Node::Group { capture, body },
        }))
    }

    /// The item with the quantifier after it, if any.
    fn quantified(&mut self, item: Node) -> Result<Node, PatternError> {
        let counted = self.chars.get(self.index) == Some(&'{');
        let (min, max, after) = match self.chars.get(self.index) {
            Some('*') => (0, None, self.index + 1),
            Some('+') => (1, None, self.index + 1),
            Some('?') => (0, Some(1), self.index + 1),
            Some('{') => match counted_repeat(self.chars, self.index)? {
                Some(repeat) => repeat,
                None => return Ok(item),
            },
            _ => return Ok(item),
        };
        let repeatable = match &item {
            Node::Atom(atom, _) => atom_consumes_character(atom),
            Node::Group { .. } | Node::Backreference(..) => true,
            _ => false,
        };
        if !repeatable {
            return Err(Unsupported);
        }
        self.index = after;
        let greedy = match self.chars.get(self.index) {
            Some('?') => {
                self.index += 1;
                self.extended = true;
                false
            }
            // Possessive repeats are not read.
            Some('+') => return Err(Unsupported),
            _ => true,
        };
        // A lazy or counted repeat, or a repeated group or backreference, is the extended syntax.
        self.extended |= !greedy || counted || !matches!(item, Node::Atom(..));
        // Another quantifier straight after is not read ("a**", "a{2}{3}").
        if matches!(self.chars.get(self.index), Some('*' | '+' | '?')) {
            return Err(Unsupported);
        }
        Ok(Node::Repeat { body: Box::new(item), min, max, greedy })
    }
}

pub(crate) fn parse_regex_pattern(pattern: &str) -> Result<RegexPattern, PatternError> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut parser = Parser {
        chars: &chars,
        index: 0,
        names: Vec::new(),
        open: Vec::new(),
        highest_reference: 0,
        extended: false,
    };
    let root = parser.alternatives(Fold::AsCalled)?;
    if parser.index < chars.len() {
        // A `)` with no `(` does not compile.
        return Err(Invalid);
    }
    // A reference to a group the pattern does not have does not compile: REGEXTEST("a","(a)\2")
    // is #VALUE! (Excel 16.0.20527).
    if parser.highest_reference > parser.names.len() {
        return Err(Invalid);
    }
    let mut nodes = 0;
    walk(&root, &mut |_| nodes += 1);
    let program = compile(&root)?;
    Ok(RegexPattern {
        root,
        program,
        group_count: parser.names.len(),
        extended: parser.extended,
        nodes,
        group_names: parser.names,
    })
}

/// The character positions of whole matches and their numbered capture groups.
pub(crate) fn regex_matches(
    text: &str,
    pattern: &str,
    case_sensitive: bool,
    first_only: bool,
) -> Result<RegexMatches, PatternError> {
    regex_matches_up_to(text, pattern, case_sensitive, first_only.then_some(1))
}

/// The first `limit` matches (every match for `None`) and the pattern's group names by number.
pub(crate) fn regex_matches_up_to(
    text: &str,
    pattern: &str,
    case_sensitive: bool,
    limit: Option<usize>,
) -> Result<RegexMatches, PatternError> {
    parse_regex_pattern(pattern)?.matches(text, case_sensitive, limit)
}

impl RegexPattern {
    pub(crate) fn matches(
        &self,
        text: &str,
        case_sensitive: bool,
        limit: Option<usize>,
    ) -> Result<RegexMatches, PatternError> {
        let chars: Vec<char> = text.chars().collect();
        // Bound the backtracking work for the extended syntax.
        if self.extended && self.nodes > 512 {
            return Err(Unsupported);
        }
        // The fn3 readings admit Unicode range closure through the same simple fold as
        // literals. A caseless range beyond the bounded table remains a typed refusal.
        let mut wide_caseless_range = false;
        walk(&self.root, &mut |node| {
            if let Node::Atom(RegexAtom::Class(class), fold) = node {
                let caseless = match fold {
                    Fold::AsCalled => !case_sensitive,
                    Fold::Caseless => true,
                    Fold::Exact => false,
                };
                wide_caseless_range |= caseless
                    && class.items.iter().any(|item| matches!(item, RegexClassItem::Range(_, _, None)));
            }
        });
        if wide_caseless_range {
            return Err(Unsupported);
        }
        let found = RegexMatcher {
            chars: &chars,
            program: &self.program,
            case_sensitive,
            slots: vec![None; 2 * self.group_count],
            registers: vec![0; self.program.registers],
            group_count: self.group_count,
            remaining_steps: if self.extended { 1_000_000 } else { usize::MAX },
            reject_empty_at: None,
            names_cr_or_lf: pattern_names_cr_or_lf(&self.root),
        }
        .find(limit)?;
        Ok(RegexMatches {
            chars,
            found,
            group_count: self.group_count,
            group_names: self.group_names.clone(),
        })
    }
}

// --- NUMBERVALUE (number_regex_translate_family.rs) ---------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumberValueError {
    Syntax,
    Range,
}

/// The characters NUMBERVALUE skips wherever they stand, separators or not: space, tab, line feed
/// and carriage return (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "12" & c & "34" is 1234 for
/// these four, with c also the decimal separator, and #VALUE! for VT, FF and the other spaces).
pub(crate) fn numbervalue_ignores(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r')
}

pub(crate) fn numbervalue(
    text: &ExcelText,
    decimal_separator: Option<char>,
    group_separator: Option<char>,
) -> Result<f64, NumberValueError> {
    if decimal_separator.is_some() && decimal_separator == group_separator {
        return Err(NumberValueError::Syntax);
    }
    let mut raw: String = text
        .to_string_lossy()
        .chars()
        .filter(|&ch| !numbervalue_ignores(ch))
        .collect();
    if raw.is_empty() {
        // NUMBERVALUE("") is 0 (Microsoft's NUMBERVALUE page).
        return Ok(0.0);
    }
    let mut percent_count = 0u32;
    while raw.ends_with('%')
        && decimal_separator != Some('%')
        && group_separator != Some('%')
    {
        raw.pop();
        percent_count += 1;
    }
    // Percent signs alone are 0 too (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "%", "%%",
    // "%%%", " %" and "% " are 0 with any separators).
    if raw.is_empty() {
        return Ok(0.0);
    }
    let mut chars = raw.chars().peekable();
    let mut sign = 1.0;
    let mut sign_taken = false;
    let mut group_removed = false;
    // Excel 20625 (dc-3k5n): a single prefix percent can fall on
    // either side of the sign. As with the sign, an explicit separator
    // takes priority. This numeric form needs no host date grammar.
    let mut prefix_percent = false;
    while let Some(ch) = chars.peek().copied() {
        if decimal_separator == Some(ch) {
            break;
        }
        match ch {
            _ if group_separator == Some(ch) => group_removed = true,
            '+' | '-' if !sign_taken => {
                sign = if ch == '-' { -1.0 } else { 1.0 };
                sign_taken = true;
            }
            '%' if !prefix_percent => prefix_percent = true,
            _ => break,
        }
        chars.next();
    }
    let mut normalized = String::new();
    let mut seen_digit = false;
    let mut seen_decimal = false;
    let mut seen_explicit_decimal = false;
    let mut seen_exponent = false;
    for ch in chars {
        if decimal_separator == Some(ch) {
            if seen_decimal || seen_exponent {
                return Err(NumberValueError::Syntax);
            }
            normalized.push('.');
            seen_decimal = true;
            seen_explicit_decimal = true;
            continue;
        }
        if group_separator == Some(ch) && !seen_explicit_decimal {
            group_removed = true;
            continue;
        }
        // The explicit decimal character is translated to the parser's dot;
        // a dot already present remains valid unless selected as the group.
        if ch == '.' {
            if seen_decimal || seen_exponent || group_separator == Some(ch) {
                return Err(NumberValueError::Syntax);
            }
            normalized.push('.');
            seen_decimal = true;
            continue;
        }
        if ch.is_ascii_digit() {
            normalized.push(ch);
            seen_digit = true;
            continue;
        }
        if matches!(ch, 'e' | 'E') && seen_digit && !seen_exponent {
            normalized.push('e');
            seen_exponent = true;
            continue;
        }
        if matches!(ch, '+' | '-') && normalized.ends_with('e') {
            normalized.push(ch);
            continue;
        }
        return Err(NumberValueError::Syntax);
    }
    // Text made only of group separators empties to 0 like "" (Excel fuzz row
    // fuzz-NUMBERVALUE-r01-000138, a digit group separator on the text "0", dc-j9k.730).
    if normalized.is_empty() && group_removed && !sign_taken {
        return Ok(0.0);
    }
    if !seen_digit {
        return Err(NumberValueError::Syntax);
    }
    let (mantissa, exponent) = if let Some((mantissa, exponent)) = normalized.split_once('e') {
        if matches!(exponent, "" | "+" | "-") {
            return Err(NumberValueError::Syntax);
        }
        (
            mantissa,
            exponent
                .parse::<i64>()
                .map_err(|_| NumberValueError::Range)?,
        )
    } else {
        (normalized.as_str(), 0)
    };
    let fraction_digits = mantissa
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len());
    let digits = mantissa.replace('.', "");
    // The leading percent moves the decimal point before the range
    // check ("%2e309" is 2e307). Trailing percents scale after storage.
    let scale = exponent
        .checked_sub(fraction_digits as i64 + if prefix_percent { 2 } else { 0 })
        .ok_or(NumberValueError::Range)?;
    let position = scale
        .checked_add(digits.trim_start_matches('0').len() as i64)
        .ok_or(NumberValueError::Range)?;
    // NUMBERVALUE checks this range even for an all-zero coefficient and before
    // applying trailing percents (fn12's explicit-separator Excel controls).
    if !(-308..=308).contains(&position) {
        return Err(NumberValueError::Range);
    }
    let mut value = crate::value_text::decimal(&digits, scale).ok_or(NumberValueError::Range)?;
    value *= sign;
    Ok(numbervalue_percent(value, percent_count))
}

/// The existing NUMBERVALUE percent arithmetic, shared with its host reader.
pub(crate) fn numbervalue_percent(mut value: f64, percent_count: u32) -> f64 {
    for _ in 0..percent_count {
        value /= 100.0;
    }
    // Excel 20625 (dc-3k5n) publishes a subnormal scaled amount as
    // zero, just as it does when reading the decimal coefficient.
    if value.is_subnormal() { 0.0 } else { value }
}

// --- TEXTBEFORE and TEXTAFTER (text_delim_family.rs) -------------------------------------------

/// The code units TEXTBEFORE, TEXTAFTER and TEXTSPLIT match in: with match_mode 1, those of
/// LOWER of the whole text, so σ matches Σ inside a word and ς only a final Σ (Excel 16.0,
/// 2026-12-16, sweep280 text/casepairs.txt: 2,611 pairs of BMP characters related by case, every
/// one as LOWER of the text and of the delimiter compare; TEXTSPLIT of Σ splits at ς, TEXTBEFORE
/// of Σ followed by z at σ). LOWER keeps the length, so a match's place holds in the text.
fn matched_units(text: &ExcelText, case_insensitive: bool) -> Vec<u16> {
    if case_insensitive {
        super::text_kernels::lower(text).utf16_code_units().to_vec()
    } else {
        text.utf16_code_units().to_vec()
    }
}

/// Whether TEXTBEFORE or TEXTAFTER is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Before,
    After,
}

/// What a TEXTBEFORE or TEXTAFTER call finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Delimited {
    Text(ExcelText),
    /// The delimiter's instance is not found: #N/A, or the call's if_not_found.
    NotFound,
    /// The instance number is 0 or beyond the text's nonempty length: #VALUE!.
    BadInstance,
}

/// The length of the longest of `needles` found in `folded` at `at`.
fn longest_at(folded: &[u16], needles: &[Vec<u16>], at: usize) -> Option<usize> {
    needles
        .iter()
        .filter(|needle| at + needle.len() <= folded.len() && folded[at..at + needle.len()] == needle[..])
        .map(Vec::len)
        .max()
}

/// TEXTBEFORE or TEXTAFTER over any of `delimiters`.
///
/// The delimiters are found at their starts: at each start the longest that matches there is
/// taken. A positive instance counts them from the left, the scan moving on past each one found; a
/// negative instance counts them from the right, the scan stepping back from the last start by the
/// length found, so a delimiter found next may reach into the one found before it (Excel 16.0,
/// 2026-12-16, sweep280 text/overlap.txt: TEXTAFTER("abc",{"a","ab"},1) is c,
/// TEXTAFTER("abab",{"a","aba"},2) #N/A, TEXTBEFORE("abc",{"bc","c"},-1) ab, TEXTAFTER("xabab",
/// {"b","ab"},-2) empty, while TEXTBEFORE("aaa","aa",-2) is #N/A, dc-n59z1).
///
/// An empty delimiter, alone or among others, is found at once: at the start for a positive
/// instance and at the end for a negative one, at any instance; in a text of one code unit it is
/// found at the end for either (Excel 16.0, 2026-12-16, sweep280 text/textbefore.txt: "", {""} and
/// {"","-"} alike over a, abc, the empty text and an emoji at instances -2 to 2000000000;
/// Excel 16.0.20625, lt2 dc-6hlvj).
pub(crate) fn delimited(
    side: Side,
    text: &ExcelText,
    delimiters: &[ExcelText],
    instance: isize,
    case_insensitive: bool,
    match_end: bool,
) -> Delimited {
    let requested = instance.unsigned_abs();
    if instance == 0 {
        return Delimited::BadInstance;
    }
    if delimiters.iter().any(|d| d.utf16_code_units().is_empty()) {
        let at_end = instance < 0 || text.len_utf16_code_units() == 1;
        let whole = match (side, at_end) {
            (Side::Before, true) | (Side::After, false) => text.clone(),
            _ => ExcelText::from_utf16_code_units(Vec::new()),
        };
        return Delimited::Text(whole);
    }
    // The first search of empty text is still a valid search, with no delimiter to find.
    // Excel 16.0.20430: TEXTBEFORE("","-") and TEXTAFTER("","-") are #N/A (the
    // recorded typed Value2 cases w111typed-00274 and w111typed-00266, dc-zsn.7).
    if requested > text.len_utf16_code_units().max(1) {
        return Delimited::BadInstance;
    }
    let units = text.utf16_code_units();
    let folded = matched_units(text, case_insensitive);
    let needles: Vec<Vec<u16>> = delimiters.iter().map(|d| matched_units(d, case_insensitive)).collect();
    // The boundaries: (start, length) of each delimiter found, in the order of the scan.
    let mut boundaries = Vec::new();
    if instance < 0 {
        let mut at = units.len().checked_sub(1);
        while let Some(start) = at {
            at = match longest_at(&folded, &needles, start) {
                Some(length) => {
                    boundaries.push((start, length));
                    start.checked_sub(length)
                }
                None => start.checked_sub(1),
            };
        }
        if match_end {
            boundaries.push((0, 0));
        }
    } else {
        let mut at = 0usize;
        while at < units.len() {
            match longest_at(&folded, &needles, at) {
                Some(length) => {
                    boundaries.push((at, length));
                    at += length;
                }
                None => at += 1,
            }
        }
        if match_end {
            boundaries.push((units.len(), 0));
        }
    }
    match boundaries.get(requested - 1) {
        Some(&(start, length)) => Delimited::Text(ExcelText::from_utf16_code_units(match side {
            Side::Before => units[..start].to_vec(),
            Side::After => units[start + length..].to_vec(),
        })),
        None => Delimited::NotFound,
    }
}

// --- TEXTSPLIT (array_text_split_family.rs) -----------------------------------------------------

/// TEXTSPLIT's rows of cells: one left-to-right scan of `text`. At each position the column
/// delimiters are tried before the row delimiters, the longest of a set that matches there taken,
/// so a delimiter in both sets splits columns and a row delimiter inside a longer column delimiter
/// is never reached (Excel 20527, Touchstone 2026-11-26, dc-j9k.548 and .549; Excel 16.0,
/// 2026-12-16, sweep280 text/overlap.txt: TEXTSPLIT("xaby",{"a","ab"}) is x and y, as with
/// {"ab","a"}, while TEXTSPLIT("xaby","a","ab") is x and by). With `ignore_empty` an empty cell is dropped
/// and an empty row is dropped; a non-empty row of only delimiters still has one empty cell.
pub(crate) fn split_grid(
    text: &ExcelText,
    columns: Option<&[ExcelText]>,
    rows_by: Option<&[ExcelText]>,
    ignore_empty: bool,
    case_insensitive: bool,
) -> Vec<Vec<ExcelText>> {
    let units = text.utf16_code_units();
    let folded = matched_units(text, case_insensitive);
    let empty = || ExcelText::from_utf16_code_units(Vec::new());
    let fold_all = |delimiters: Option<&[ExcelText]>| -> Vec<Vec<u16>> {
        delimiters.unwrap_or(&[]).iter().map(|d| matched_units(d, case_insensitive)).collect()
    };
    let columns = fold_all(columns);
    let rows_by = fold_all(rows_by);
    let mut out: Vec<Vec<ExcelText>> = Vec::new();
    let mut cells: Vec<ExcelText> = Vec::new();
    let mut cell_start = 0usize;
    let mut at = 0usize;
    let find = |delimiters: &[Vec<u16>], at: usize| longest_at(&folded, delimiters, at);
    let end_row = |out: &mut Vec<Vec<ExcelText>>, cells: &mut Vec<ExcelText>| {
        // With ignore_empty a row left with no cell is dropped (Excel 16.0.20625, dc-j9k.545).
        if !cells.is_empty() || !ignore_empty {
            if cells.is_empty() {
                cells.push(empty());
            }
            out.push(std::mem::take(cells));
        } else {
            cells.clear();
        }
    };
    while at < units.len() {
        if let Some(length) = find(&columns, at) {
            if at > cell_start || !ignore_empty {
                cells.push(ExcelText::from_utf16_code_units(units[cell_start..at].to_vec()));
            }
            at += length;
            cell_start = at;
        } else if let Some(length) = find(&rows_by, at) {
            if at > cell_start || !ignore_empty {
                cells.push(ExcelText::from_utf16_code_units(units[cell_start..at].to_vec()));
            }
            end_row(&mut out, &mut cells);
            at += length;
            cell_start = at;
        } else {
            at += 1;
        }
    }
    if cell_start < units.len() || !ignore_empty {
        cells.push(ExcelText::from_utf16_code_units(units[cell_start..].to_vec()));
    }
    end_row(&mut out, &mut cells);
    // Nothing left after ignore_empty: the caller answers #CALC! (Excel 16.0.20625, dc-j9k.545).
    out
}

/// A worksheet error's literal, as ARRAYTOTEXT and VALUETOTEXT write it.
pub(crate) fn error_literal(code: WorksheetErrorCode) -> &'static str {
    match code {
        WorksheetErrorCode::Null => "#NULL!",
        WorksheetErrorCode::Div0 => "#DIV/0!",
        WorksheetErrorCode::Value => "#VALUE!",
        WorksheetErrorCode::Ref => "#REF!",
        WorksheetErrorCode::Name => "#NAME?",
        WorksheetErrorCode::Num => "#NUM!",
        WorksheetErrorCode::NA => "#N/A",
        WorksheetErrorCode::Busy => "#BUSY!",
        WorksheetErrorCode::GettingData => "#GETTING_DATA",
        WorksheetErrorCode::Spill => "#SPILL!",
        WorksheetErrorCode::Calc => "#CALC!",
        WorksheetErrorCode::Field => "#FIELD!",
        WorksheetErrorCode::Blocked => "#BLOCKED!",
        WorksheetErrorCode::Connect => "#CONNECT!",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> ExcelText {
        ExcelText::from_interop_assignment(s)
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn regex_slice_matches_and_refuses_the_rest() {
        let RegexMatches { chars, found, .. } =
            regex_matches("ab12cd345", "[0-9]+", true, false).unwrap();
        let found: Vec<String> = found
            .iter()
            .map(|m| {
                let (start, end) = m.whole;
                chars[start..end].iter().collect()
            })
            .collect();
        assert_eq!(found, ["12", "345"]);
        // Alternation reads in order (Excel 16.0.20527, dc-zmk.12: REGEXEXTRACT("ab","(a|ab)")
        // is "a").
        assert_eq!(regex_matches("ab", "(a|ab)", true, true).unwrap().found[0].whole, (0, 1));
        assert_eq!(
            regex_matches("abc", "^a", true, true).unwrap().found[0].whole,
            (0, 1)
        );
        assert_eq!(regex_matches("bab", "^a", true, true).unwrap().found, []);
        // Excel 16.0.20527: REGEXTEST("","^$") is TRUE (the jnt oracle, jnt_text_formats).
        assert_eq!(
            regex_matches("", "^$", true, true).unwrap().found[0].whole,
            (0, 0)
        );
        assert_eq!(
            regex_matches("ab", "b$", true, false).unwrap().found[0].whole,
            (1, 2)
        );
        // `$` before a final newline (Excel 16.0.20625: REGEXEXTRACT("ab\n","b$") is "b").
        assert_eq!(regex_matches("ab\n", "b$", true, true).unwrap().found[0].whole, (1, 2));
        // An unclosed class does not compile: #VALUE! (REGEXTEST("hello","[") in Excel).
        assert_eq!(regex_matches("hello", "[", true, true), Err(Invalid));
        assert_eq!(regex_matches("hello", "a[bc", true, true), Err(Invalid));
        assert_eq!(regex_matches("hello", "[^", true, true), Err(Invalid));
        assert_eq!(regex_matches("a]", "[]a]", true, true), Err(Unsupported));
        assert_eq!(regex_matches("a", "[[:alpha:]]", true, true).unwrap().found[0].whole, (0, 1));
        assert_eq!(regex_matches("a", "[[:digit:]]", true, true), Err(Unsupported));
        assert_eq!(regex_matches("a", r"\p{M}", true, true), Err(Unsupported));
        assert!(regex_matches("ABC", "b", false, true).unwrap().found.len() == 1);
    }

    /// A negative instance searches from the end, so overlapping delimiters pair up from the right
    /// (Excel 16.0.20625, Touchstone 2026-11-30, GridCraft sweep dc-n59z1: TEXTBEFORE("aaa","aa",-1) is "a",
    /// TEXTAFTER("aaa","aa",-1) is "", TEXTBEFORE("AaA","aa",-1,1) is "A").
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_negative_instance_pairs_overlapping_delimiters_from_the_right() {
        let aa = [t("aa")];
        assert_eq!(delimited(Side::Before, &t("aaa"), &aa, -1, false, false), Delimited::Text(t("a")));
        assert_eq!(delimited(Side::After, &t("aaa"), &aa, -1, false, false), Delimited::Text(t("")));
        assert_eq!(delimited(Side::Before, &t("AaA"), &aa, -1, true, false), Delimited::Text(t("A")));
        assert_eq!(delimited(Side::Before, &t("aaa"), &aa, 1, false, false), Delimited::Text(t("")));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_unbalanced_group_does_not_compile() {
        assert_eq!(regex_matches("a", "(", true, true), Err(Invalid));
        assert_eq!(regex_matches("a", "a)", true, true), Err(Invalid));
        assert!(regex_matches("a", "(a)", true, true).is_ok());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn delimiters_before_and_after() {
        let text = t("a-b-c");
        let dash = [t("-")];
        assert_eq!(
            delimited(Side::Before, &text, &dash, 1, false, false),
            Delimited::Text(t("a"))
        );
        assert_eq!(
            delimited(Side::After, &text, &dash, -1, false, false),
            Delimited::Text(t("c"))
        );
        assert_eq!(
            delimited(Side::Before, &text, &dash, 3, false, false),
            Delimited::NotFound
        );
        assert_eq!(
            delimited(Side::Before, &text, &dash, 3, false, true),
            Delimited::Text(t("a-b-c"))
        );
        assert_eq!(
            delimited(Side::Before, &text, &dash, 0, false, false),
            Delimited::BadInstance
        );
        assert_eq!(
            split_grid(&t("a,b,,c"), Some(&[t(",")]), None, true, false),
            vec![vec![t("a"), t("b"), t("c")]]
        );
        assert_eq!(split_grid(&t("a,b,,c"), Some(&[t(",")]), None, false, false)[0].len(), 4);
        assert_eq!(
            numbervalue(&t("2.500,27"), Some(','), Some('.')),
            Ok(2500.27)
        );
        assert_eq!(numbervalue(&t("3.5%"), Some('.'), Some(',')), Ok(0.035));
    }
    /// Excel 16.0.20625 through Touchstone (lane fxc1, 2026-12-11, dc-mnvil): every match as
    /// PCRE2's global loop finds them, Excel's CR LF steps and the UTF-16 step into a pair.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn all_matches_retry_an_empty_match_and_step_as_excel() {
        let all = |text: &str, pattern: &str| -> Result<Vec<String>, PatternError> {
            let found = regex_matches(text, pattern, true, false)?;
            Ok(found.found.iter().map(|m| found.chars[m.whole.0..m.whole.1].iter().collect()).collect())
        };
        let texts = |items: &[&str]| -> Result<Vec<String>, PatternError> { Ok(items.iter().map(|s| s.to_string()).collect()) };
        assert_eq!(all("ab", ".*?"), texts(&["", "a", "", "b", ""]));
        assert_eq!(all("aab", "a*?"), texts(&["", "a", "", "a", "", ""]));
        assert_eq!(all("ab", "a*"), texts(&["a", "", ""]));
        assert_eq!(all("a\u{1F600}b", ".*?"), texts(&["", "a", "", "\u{1F600}", "", "b", ""]));
        // A step onto the second unit of a surrogate pair is #VALUE! (Invalid).
        assert_eq!(all("a\u{1F600}b", "a*"), Err(Invalid));
        assert_eq!(all("\u{1F600}", ""), Err(Invalid));
        // The CR LF step reads one unit late; before the text it reads the length unit.
        assert_eq!(all("a\r\nb", "x*").map(|m| m.len()), Ok(4));
        assert_eq!(all("a\r\nb", "b*?"), texts(&["", "", "", ""]));
        assert_eq!(all("\r\n", "x*").map(|m| m.len()), Ok(3));
        assert_eq!(all("ab\r\n", "x*").map(|m| m.len()), Ok(5));
        assert_eq!(all("\nbbbbbbbbbbbb", "x*").map(|m| m.len()), Ok(13));
        assert_eq!(all("\nbbbbbbbbbbb", "x*").map(|m| m.len()), Ok(13));
        // PCRE2's bump-along passes over the LF of a CR LF.
        assert_eq!(all("c\r\n_", "\\B").map(|m| m.len()), Ok(0));
    }
}
