//! The tree compiled to instructions for the backtracking matcher.

use std::cell::RefCell;
use std::collections::HashMap;

use super::PatternError::{self, Invalid, Unsupported};
use super::class::{Caseless, Set};
use super::parse::{Assertion, Cond, Node, Parsed, Settings, Verb};

/// A test of one character.
#[derive(Clone, Debug)]
pub(super) enum Single {
    Char(char),
    Caseless { ch: char, caseless: Caseless },
    Set(Box<Set>),
    Any,
    NotNewline,
}

#[derive(Clone, Debug)]
pub(super) enum Inst {
    One(Single),
    /// A single-character item repeated: matched as a run and given back one at a time. `class`:
    /// PCRE2 repeats a character class (not a character, a negated character or a type such as
    /// `\d`) by taking a frame before it gives anything back, so a greedy one holds a frame even
    /// when it took only its minimum.
    Run { single: Single, min: usize, max: Option<usize>, greedy: bool, possessive: bool, class: bool },
    Linebreak { anycrlf: bool },
    Grapheme,
    Assert(Assertion),
    /// Try `first`; on failure `second`. `alternative` tags the choice of an alternation's next
    /// branch, for `(*THEN)`.
    Split { first: usize, second: usize, alternative: Option<u32> },
    AltEnter(u32),
    Jump(usize),
    /// A place where PCRE2 takes a frame ([`super::vm`]): a group's branch, the BRAZERO before an
    /// optional group, a call.
    Frame,
    Open(usize),
    Close(usize),
    /// A counted loop: `reg` holds the count and `reg + 1` where the iteration began.
    LoopInit(usize),
    /// `frames`: each iteration past the minimum takes a frame (a repeated group, not a repeated
    /// reference or `\X`, which PCRE2 repeats in one frame).
    Loop { reg: usize, min: u32, max: Option<u32>, greedy: bool, body: usize, exit: usize, frames: bool },
    LoopBody(usize),
    LoopEnd { reg: usize, test: usize, min: u32, unbounded: bool },
    /// `reg` holds the stack height where the atomic group began.
    AtomicStart(usize),
    /// The end of an atomic stretch: its choices go. With `hold` the frames PCRE2 took inside stay
    /// on its heap until backtracking passes the stretch (an atomic group); without, they go too
    /// (a possessive repeat's iteration).
    AtomicEnd { reg: usize, hold: bool },
    LookStart { negate: bool, atomic: bool, cond_else: Option<usize>, end: usize },
    /// A substring scan: like a positive lookahead, from the start of the first set group of
    /// `groups` to its end.
    ScanStart { groups: Vec<usize>, end: usize },
    /// Where a script run begins, kept in `reg`.
    RunStart(usize),
    /// The text since the run began must be a script run.
    RunEnd(usize),
    /// Step back for one branch of a lookbehind: by `max` characters, then fewer, to `min`.
    Behind { min: usize, max: usize },
    BehindEnd,
    LookEnd,
    Backref { groups: Vec<usize>, caseless: Caseless },
    Call(usize),
    IfGroup { groups: Vec<usize>, no: usize },
    IfRecursion { groups: Option<Vec<usize>>, no: usize },
    Accept(Vec<usize>),
    Fail,
    Commit,
    Prune,
    Skip,
    SkipTo(String),
    Then(Option<u32>),
    Mark(String),
    SetMark(String),
    Keep,
    Match,
}

pub(super) struct Program {
    pub(super) insts: Vec<Inst>,
    /// Where each group's code starts, by number (0 the whole pattern).
    pub(super) group_start: Vec<usize>,
    /// Each group's lookbehind width, when fixed, for calls and references in lookbehinds.
    pub(super) registers: usize,
    pub(super) groups: usize,
    pub(super) settings: Settings,
    /// The pattern names CR or LF itself (PCRE2_HASCRORLF), which stops the CR LF bump-along skip.
    pub(super) names_cr_or_lf: bool,
    /// The one character (with its other cases) every match starts with, when there is one:
    /// PCRE2 moves on to the next position holding it without trying the others, so a verb there
    /// is never reached (Excel: "(*COMMIT)abc" and "(*COMMIT)(a)bc" find "abc" in "xyzabc", with
    /// (*NO_START_OPT) nothing; "(*COMMIT)[ab]bc" and "(*COMMIT)(?:a|b)bc" find nothing, as no
    /// single first character is known).
    pub(super) first: Option<Single>,
    /// The code unit every match holds after its start, with its other case ([`required_unit`],
    /// PCRE2's last code unit): where it is missing from the rest of the text there is no match,
    /// and PCRE2 does not search.
    pub(super) required: Option<([u16; 2], bool)>,
    /// Every branch starts with `^` in multiline mode: PCRE2 tries only the search start and the
    /// places after a newline, a CR LF counting as one (Excel: "(?m)^\n" and "(?m)(^\n)" do not
    /// match "a\r\nb", "(*CR)(?m)^\n" and "(?m)^\n|x" do).
    pub(super) startline: bool,
    /// The fewest UTF-16 units PCRE2 reckons a match to take ([`Least`]).
    pub(super) least: usize,
    /// Every branch starts with `\A`, `\G` or `^` outside multiline mode (PCRE2's anchored
    /// pattern): it bounds how far PCRE2 looks for a required character ([`super::search`]).
    pub(super) anchored: bool,
}

/// The longest lookbehind branch of several lengths PCRE2 compiles (its max_lookbehind), and the
/// longest of one length, in characters.
const LOOKBEHIND_LIMIT: usize = 255;
const FIXED_LOOKBEHIND_LIMIT: usize = 65_535;

struct Compiler<'a> {
    insts: Vec<Inst>,
    registers: usize,
    group_start: Vec<Option<usize>>,
    alternations: u32,
    /// The alternations around the item being compiled, innermost last; `None` where an
    /// assertion begins.
    enclosing: Vec<Option<u32>>,
    parsed: &'a Parsed,
    widths: Widths<'a>,
    /// The pattern holds (*THEN): PCRE2 then takes a frame for every branch of every group.
    has_then: bool,
    /// The pattern holds a subroutine call, so no repeat is known to end the pattern.
    has_call: bool,
    /// The comparisons auto-possessification has left: PCRE2 allows 999 in a whole pattern, one
    /// for each repeat it looks at, and leaves every later repeat as it is written.
    comparisons: u32,
}

/// What follows an item, for PCRE2's auto-possessification.
#[derive(Clone, Copy)]
enum Follow<'n> {
    End,
    /// The end of an atomic group or a lookahead: a greedy repeat there may give nothing back.
    GroupEnd,
    /// These items, then what follows them.
    Items(&'n [Node], &'n Follow<'n>),
    /// The end of a group that is matched once, a capture or not, then what follows it.
    Out { capture: bool, then: &'n Follow<'n> },
    Unknown,
}

/// How a group takes PCRE2 frames for its branches: one for each branch tried (a capture, an
/// atomic group or assertion, a repeated group that can match nothing, the whole pattern), one
/// for each but the last (a plain group), or none (the frame is taken around the group).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Branches {
    All,
    NotLast,
    None,
}

fn single(node: &Node) -> Option<Single> {
    Some(match node {
        Node::Char { ch, caseless } if caseless.on => Single::Caseless { ch: *ch, caseless: *caseless },
        Node::Char { ch, .. } => Single::Char(*ch),
        Node::Set(set) => Single::Set(set.clone()),
        Node::AnyChar => Single::Any,
        Node::NotNewline => Single::NotNewline,
        _ => return None,
    })
}

impl Compiler<'_> {
    fn emit(&mut self, inst: Inst) -> usize {
        self.insts.push(inst);
        self.insts.len() - 1
    }

    fn register(&mut self, count: usize) -> usize {
        let reg = self.registers;
        self.registers += count;
        reg
    }

    fn here(&self) -> usize {
        self.insts.len()
    }

    fn node(&mut self, node: &Node) -> Result<(), PatternError> {
        self.node_before(node, Follow::Unknown)
    }

    /// A group's body, its branches taking frames as `branches` says.
    fn group_body(&mut self, body: &Node, branches: Branches) -> Result<(), PatternError> {
        self.group_body_before(body, branches, Follow::Unknown)
    }

    /// A group's body whose branches end where `follow` says.
    fn group_body_before(&mut self, body: &Node, branches: Branches, follow: Follow<'_>) -> Result<(), PatternError> {
        let branches = if self.has_then && branches == Branches::NotLast { Branches::All } else { branches };
        match body {
            Node::Alt(items) => self.alternation(items, branches, |c, branch| c.node_before(branch, follow)),
            body => {
                if branches == Branches::All {
                    self.emit(Inst::Frame);
                }
                self.node_before(body, follow)
            }
        }
    }

    fn node_before(&mut self, node: &Node, follow: Follow<'_>) -> Result<(), PatternError> {
        if self.insts.len() > 1_000_000 {
            return Err(Unsupported);
        }
        if let Some(single) = single(node) {
            self.emit(Inst::One(single));
            return Ok(());
        }
        match node {
            Node::Empty => {}
            Node::Char { .. } | Node::Set(_) | Node::AnyChar | Node::NotNewline => unreachable!("a single"),
            Node::Linebreak { anycrlf } => {
                self.emit(Inst::Linebreak { anycrlf: *anycrlf });
            }
            Node::Grapheme => {
                self.emit(Inst::Grapheme);
            }
            Node::Assert(assertion) => {
                self.emit(Inst::Assert(*assertion));
            }
            // A sequence of one piece is a non-capturing group.
            Node::Seq(items) if items.len() == 1 => self.group_body_before(&items[0], Branches::NotLast, Follow::Out { capture: false, then: &follow })?,
            Node::Seq(items) => {
                for (at, item) in items.iter().enumerate() {
                    self.node_before(item, Follow::Items(&items[at + 1..], &follow))?;
                }
            }
            Node::Alt(branches) => {
                let out = Follow::Out { capture: false, then: &follow };
                self.alternation(branches, Branches::NotLast, |c, branch| c.node_before(branch, out))?;
            }
            // A called group's frames are the call's: it starts after the capture's own frame.
            Node::Capture { index, body } => {
                let open = self.emit(Inst::Open(*index));
                self.group_start[*index].get_or_insert(open);
                self.group_body_before(body, Branches::All, Follow::Out { capture: true, then: &follow })?;
                self.emit(Inst::Close(*index));
            }
            // PCRE2 keeps the frames of an atomic group, its own and those inside, once it has
            // matched: it only stops backtracking into them.
            Node::Atomic(body) => {
                self.emit(Inst::Frame);
                let reg = self.register(1);
                self.emit(Inst::AtomicStart(reg));
                self.group_body_before(body, Branches::None, Follow::GroupEnd)?;
                self.emit(Inst::AtomicEnd { reg, hold: true });
            }
            Node::Repeat { body, min, max, greedy, possessive } => {
                self.repeat(body, *min, *max, *greedy, *possessive, follow)?;
            }
            Node::Backref { target, caseless } => {
                self.emit(Inst::Backref { groups: target.groups().to_vec(), caseless: *caseless });
            }
            Node::Call(target) => {
                self.emit(Inst::Call(target.groups()[0]));
            }
            Node::Look { behind, negate, atomic, body } => {
                self.look(*behind, *negate, *atomic, None, body)?;
            }
            Node::Cond { cond, yes, no } => self.conditional(cond, yes, no)?,
            Node::Verb { verb, name } => {
                if let Some(name) = name {
                    self.emit(Inst::SetMark(name.clone()));
                }
                let inst = match verb {
                    Verb::Accept(groups) => Inst::Accept(groups.clone()),
                    Verb::Fail => Inst::Fail,
                    Verb::Commit => Inst::Commit,
                    Verb::Prune => Inst::Prune,
                    Verb::Skip => Inst::Skip,
                    Verb::SkipTo(name) => Inst::SkipTo(name.clone()),
                    Verb::Then => Inst::Then(self.enclosing.last().copied().flatten()),
                    Verb::Mark(name) => Inst::Mark(name.clone()),
                };
                self.emit(inst);
            }
            Node::Keep => {
                self.emit(Inst::Keep);
            }
            // `(*asr:...)` is `(*sr:(?>...))`: the body is atomic and the run is checked on what
            // it took (Excel: REGEXEXTRACT("ab"&"\u{3b1}","(*asr:\w+)") is the alpha alone).
            Node::ScriptRun { atomic, body } => {
                self.emit(Inst::Frame);
                let reg = self.register(1);
                self.emit(Inst::RunStart(reg));
                let atomic = atomic.then(|| self.register(1));
                if let Some(reg) = atomic {
                    self.emit(Inst::AtomicStart(reg));
                }
                self.group_body(body, Branches::None)?;
                if let Some(reg) = atomic {
                    self.emit(Inst::AtomicEnd { reg, hold: true });
                }
                self.emit(Inst::RunEnd(reg));
            }
            Node::Scan { groups, body } => {
                self.emit(Inst::Frame);
                let start = self.emit(Inst::ScanStart { groups: groups.iter().flat_map(|t| t.groups().to_vec()).collect(), end: 0 });
                self.enclosing.push(None);
                self.group_body(body, Branches::None)?;
                self.enclosing.pop();
                self.emit(Inst::LookEnd);
                let end = self.here();
                self.insts[start] = Inst::ScanStart { groups: groups.iter().flat_map(|t| t.groups().to_vec()).collect(), end };
            }
        }
        Ok(())
    }

    /// Branches tried in order; each but the last leaves a choice for the next.
    fn alternation<T>(
        &mut self,
        branches: &[T],
        frames: Branches,
        mut branch: impl FnMut(&mut Self, &T) -> Result<(), PatternError>,
    ) -> Result<(), PatternError> {
        let id = self.alternations;
        self.alternations += 1;
        self.emit(Inst::AltEnter(id));
        self.enclosing.push(Some(id));
        let mut jumps = Vec::new();
        let (last, rest) = branches.split_last().expect("branches");
        for item in rest {
            let split = self.emit(Inst::Split { first: 0, second: 0, alternative: Some(id) });
            if frames != Branches::None {
                self.emit(Inst::Frame);
            }
            branch(self, item)?;
            jumps.push(self.emit(Inst::Jump(0)));
            let next = self.here();
            self.insts[split] = Inst::Split { first: split + 1, second: next, alternative: Some(id) };
        }
        if frames == Branches::All {
            self.emit(Inst::Frame);
        }
        branch(self, last)?;
        self.enclosing.pop();
        let end = self.here();
        for jump in jumps {
            self.insts[jump] = Inst::Jump(end);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn repeat(&mut self, body: &Node, min: u32, max: Option<u32>, greedy: bool, possessive: bool, follow: Follow<'_>) -> Result<(), PatternError> {
        if max == Some(0) {
            // Never matched here, but a group inside may still be called.
            let jump = self.emit(Inst::Jump(0));
            self.node(body)?;
            let end = self.here();
            self.insts[jump] = Inst::Jump(end);
            return Ok(());
        }
        if let Some(single) = single(body) {
            // PCRE2 makes a repeat possessive when what follows cannot start with a character it
            // takes, or nothing follows (pcre2pattern, "auto-possessification"): it then holds no
            // frame (Excel: REPT("a?b",n) takes none, REPT("a?",10) needs 11 frames). A repeat
            // of a fixed count is not looked at.
            let possessive = possessive || (max != Some(min) && self.auto_possessive(&single, greedy, follow));
            let class = matches!(&single, Single::Set(set) if is_class(set));
            self.emit(Inst::Run {
                class,
                single,
                min: min as usize,
                max: max.map(|m| m as usize),
                greedy: greedy || possessive,
                possessive,
            });
            return Ok(());
        }
        // A repeated group that can match nothing is PCRE2's SBRA, which takes a frame for each
        // branch; the group PCRE2 puts around a repeated call takes none (Excel: "^(a(?1)?)$" and
        // 399 empty groups match 1,700 a's, 3,000 not). A repeated reference or \X repeats within
        // one frame.
        // A possessive repeat (PCRE2's BRAPOS) reuses one frame for every iteration (Excel:
        // "(?:a)*+" and 400 empty groups match 20,047 a's).
        let group = !possessive && !matches!(body, Node::Backref { .. } | Node::Grapheme | Node::Linebreak { .. } | Node::Assert(_));
        let can_be_empty = self.can_be_empty(body);
        let atomic = possessive.then(|| self.register(1));
        if let Some(reg) = atomic {
            self.emit(Inst::AtomicStart(reg));
        }
        // What follows an iteration is known only for one that does not come again.
        let follow = match max {
            Some(1) if possessive => Follow::GroupEnd,
            Some(1) => follow,
            _ => Follow::Unknown,
        };
        let body_frames = |c: &mut Self| -> Result<(), PatternError> {
            match body {
                Node::Seq(items) if items.len() == 1 && can_be_empty => {
                    c.group_body_before(&items[0], Branches::All, Follow::Out { capture: false, then: &follow })
                }
                body => c.node_before(body, follow),
            }
        };
        if min == 0 && max == Some(1) {
            // The optional path is a frame of its own (BRAZERO, or BRAMINZERO for the rest of the
            // pattern when lazy).
            let split = self.emit(Inst::Split { first: 0, second: 0, alternative: None });
            if greedy {
                if group {
                    self.emit(Inst::Frame);
                }
                body_frames(self)?;
                let end = self.here();
                self.insts[split] = Inst::Split { first: split + 1, second: end, alternative: None };
            } else {
                let skip = self.here();
                if group {
                    self.emit(Inst::Frame);
                }
                let jump = self.emit(Inst::Jump(0));
                let body_pc = self.here();
                body_frames(self)?;
                let end = self.here();
                self.insts[jump] = Inst::Jump(end);
                self.insts[split] = Inst::Split { first: skip, second: body_pc, alternative: None };
            }
        } else {
            let reg = self.register(2);
            self.emit(Inst::LoopInit(reg));
            let test = self.emit(Inst::Loop { reg, min, max, greedy, body: 0, exit: 0, frames: group });
            let body_pc = self.emit(Inst::LoopBody(reg));
            body_frames(self)?;
            self.emit(Inst::LoopEnd { reg, test, min, unbounded: max.is_none() });
            let exit = self.here();
            self.insts[test] = Inst::Loop { reg, min, max, greedy, body: body_pc, exit, frames: group };
        }
        // A possessive repeat lets go of each iteration's frames as it ends (PCRE2's KETRPOS).
        if let Some(reg) = atomic {
            self.emit(Inst::AtomicEnd { reg, hold: false });
        }
        Ok(())
    }

    /// A single repeat whose next mandatory item can never start where it stops, past optional
    /// single items that cannot either, or a greedy one that ends the pattern, an atomic group or a
    /// lookahead. A lazy repeat stays lazy at an end: its shortest match is the match.
    ///
    /// PCRE2 makes 999 such comparisons in a pattern and then no more, so a repeat after the 999th
    /// keeps its frames (Excel 16.0.20625, 2026-12-17: with 400 empty groups after them,
    /// REPT("(?>a?)",2800) matches 2,800 a's and 2,850 copies do not, REPT("(?>a?+)",4611) matches
    /// 4,611; with 300 groups 3,500 and not 3,800; REPT("(?=a?)a",2800) and not 2,900;
    /// REPT("(?>a?b?)",2307) and not 4,611; sweep280 text/r6 budget.txt).
    fn auto_possessive(&mut self, run: &Single, greedy: bool, follow: Follow<'_>) -> bool {
        !self.parsed.settings.no_auto_possess && self.never_starts(run, greedy, follow, false)
    }

    /// PCRE2's compare_opcodes: whether what follows can never start with a character of the run. `entered` says that the
    /// reading went into a group to get here; then the end of an atomic group or a lookahead decides nothing. PCRE2 loses
    /// that note for every branch but the last and for what follows an optional group, and so makes a repeat possessive
    /// that must give something back: REGEXTEST("c","c*(a)?+c") and REGEXTEST("a","a*(?>|c)a") are FALSE in Excel
    /// (16.0.20729, 2 January 2027).
    fn never_starts(&mut self, run: &Single, greedy: bool, follow: Follow<'_>, entered: bool) -> bool {
        if self.comparisons == 0 {
            return false;
        }
        self.comparisons -= 1;
        self.read_on(run, greedy, follow, entered)
    }

    /// [`Self::never_starts`] going on within one comparison.
    fn read_on(&mut self, run: &Single, greedy: bool, mut follow: Follow<'_>, entered: bool) -> bool {
        loop {
            match follow {
                Follow::End => return greedy && !self.has_call,
                Follow::GroupEnd => return greedy && !entered,
                Follow::Unknown => return false,
                Follow::Out { capture, then } => {
                    if !greedy || (capture && self.has_call) {
                        return false;
                    }
                    follow = *then;
                }
                Follow::Items([], then) => follow = *then,
                Follow::Items([next, rest @ ..], then) => {
                    let after = Follow::Items(rest, then);
                    let (body, min, max, possessive) = match next {
                        Node::Empty | Node::Repeat { max: Some(0), .. } if !matches!(next, Node::Repeat { body, .. } if is_group(body)) => {
                            follow = after;
                            continue;
                        }
                        Node::Repeat { body, min, max, possessive, .. } => (&**body, *min, *max, *possessive),
                        next => (next, 1, Some(1), false),
                    };
                    // No character but one that may end a line stands before the end of the text.
                    if let Node::Assert(end @ (super::parse::Assertion::End | super::parse::Assertion::EndOrFinalNewline)) = body {
                        return match run {
                            Single::Char(ch) | Single::Caseless { ch, .. } => {
                                *end == super::parse::Assertion::End || !matches!(ch, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}')
                            }
                            _ => false,
                        };
                    }
                    if let Some(other) = single(body) {
                        if !disjoint(run, &other) {
                            return false;
                        }
                        if min > 0 {
                            return true;
                        }
                        follow = after;
                        continue;
                    }
                    return self.into_group(run, greedy, body, (min, max, possessive), after);
                }
            }
        }
    }

    /// [`Self::read_on`] where a group comes next.
    fn into_group(&mut self, run: &Single, greedy: bool, body: &Node, (min, max, possessive): (u32, Option<u32>, bool), after: Follow<'_>) -> bool {
        let (content, capture, atomic) = match body {
            Node::Seq(items) => (&items[0], false, false),
            Node::Alt(_) => (body, false, false),
            Node::Capture { body, .. } => (&**body, true, false),
            Node::Atomic(body) => (&**body, false, true),
            _ => return false,
        };
        if max == Some(0) || (max.is_none() && (possessive || !matches_something(body))) {
            return false;
        }
        // A possessive repeat is an atomic group around the repeat.
        let after = if possessive { Follow::GroupEnd } else { after };
        if min == 0 && !self.never_starts(run, greedy, after, false) {
            return false;
        }
        // A group that comes again a set number of times reads as one that comes once: its turns start alike.
        let end = match max {
            _ if atomic => Follow::GroupEnd,
            Some(_) => Follow::Out { capture, then: &after },
            None => Follow::Unknown,
        };
        let (last, others) = content.as_branches().split_last().expect("branches");
        for branch in others {
            let items = [branch.clone()];
            if !self.never_starts(run, greedy, Follow::Items(branch_items(branch, &items), &end), false) {
                return false;
            }
        }
        let items = [last.clone()];
        self.read_on(run, greedy, Follow::Items(branch_items(last, &items), &end), true)
    }

    fn can_be_empty(&self, node: &Node) -> bool {
        self.widths.width(node, 0).is_ok_and(|(low, _)| low == 0)
    }

    fn look(&mut self, behind: bool, negate: bool, atomic: bool, cond_else: Option<usize>, body: &Node) -> Result<(), PatternError> {
        // A positive assertion's frame stays once it has matched; a negative one's, or one used as
        // a condition, goes with it (Excel: REPT("(?=a)a",n) takes n frames, REPT("(?!b)a",n) and
        // REPT("(?(?=a)a|b)",n) none).
        let kept = !negate && cond_else.is_none();
        if kept {
            self.emit(Inst::Frame);
        }
        let start = self.emit(Inst::LookStart { negate, atomic, cond_else, end: 0 });
        if !kept {
            self.emit(Inst::Frame);
        }
        self.enclosing.push(None);
        if behind {
            let branches: Vec<&Node> = match body {
                Node::Alt(branches) => branches.iter().collect(),
                body => vec![body],
            };
            let mut widths = Vec::new();
            for branch in &branches {
                let (min, max) = self.widths.width(branch, 0)?;
                let max = max.ok_or(Invalid)?;
                // A branch of one length may be long; one of several lengths is held to 255
                // (Excel: "(?<=a{256})x" compiles, "(?<=a{1,256})x" is #VALUE!).
                if max > if min == max { FIXED_LOOKBEHIND_LIMIT } else { LOOKBEHIND_LIMIT } {
                    return Err(Invalid);
                }
                widths.push((min, max));
            }
            let mut index = 0;
            self.alternation(&branches, Branches::None, |c, branch| {
                let (min, max) = widths[index];
                index += 1;
                c.emit(Inst::Behind { min, max });
                c.node(branch)?;
                c.emit(Inst::BehindEnd);
                Ok(())
            })?;
        } else {
            // An assertion that is not atomic may have to give back (Excel: REGEXEXTRACT("aaab","^(?*(a+))a\1b") is "aaab").
            self.node_before(body, if atomic { Follow::GroupEnd } else { Follow::Unknown })?;
        }
        self.enclosing.pop();
        self.emit(Inst::LookEnd);
        let end = self.here();
        let Inst::LookStart { end: slot, .. } = &mut self.insts[start] else { unreachable!() };
        *slot = end;
        Ok(())
    }

    fn conditional(&mut self, cond: &Cond, yes: &Node, no: &Node) -> Result<(), PatternError> {
        // A condition on a group or a call takes a frame (Excel: REPT("(?(1)a)",n) takes n).
        if matches!(cond, Cond::Group(_) | Cond::Recursion(_)) {
            self.emit(Inst::Frame);
        }
        let test = match cond {
            Cond::Group(target) => self.emit(Inst::IfGroup { groups: target.groups().to_vec(), no: 0 }),
            Cond::Recursion(target) => self.emit(Inst::IfRecursion { groups: target.as_ref().map(|t| t.groups().to_vec()), no: 0 }),
            Cond::Define | Cond::Version(false) => self.emit(Inst::Jump(0)),
            Cond::Version(true) => {
                // Always the first branch; the second is never reached.
                self.node(yes)?;
                let jump = self.emit(Inst::Jump(0));
                self.node(no)?;
                let end = self.here();
                self.insts[jump] = Inst::Jump(end);
                return Ok(());
            }
            Cond::Assert { behind, negate, body } => {
                let start = self.here();
                self.look(*behind, *negate, true, Some(0), body)?;
                start
            }
        };
        self.node(yes)?;
        let jump = self.emit(Inst::Jump(0));
        let no_pc = self.here();
        self.node(no)?;
        let end = self.here();
        self.insts[jump] = Inst::Jump(end);
        match &mut self.insts[test] {
            Inst::IfGroup { no, .. } | Inst::IfRecursion { no, .. } => *no = no_pc,
            Inst::Jump(to) => *to = if matches!(cond, Cond::Version(false)) { no_pc } else { end },
            Inst::LookStart { cond_else, .. } => *cond_else = Some(no_pc),
            _ => unreachable!(),
        }
        Ok(())
    }

}

/// The fewest and most characters.
type Width = Result<(usize, Option<usize>), PatternError>;

/// How wide the nodes and groups of the pattern under `root` are.
pub(super) struct Widths<'n> {
    root: &'n Node,
    groups: RefCell<HashMap<usize, Width>>,
}

impl<'n> Widths<'n> {
    pub(super) fn of(root: &'n Node) -> Self {
        Widths { root, groups: RefCell::default() }
    }

    /// The fewest and most characters a node matches (`None` when unbounded), for lookbehinds.
    pub(super) fn width(&self, node: &Node, depth: usize) -> Width {
        if depth > 1000 {
            return Err(Invalid);
        }
        Ok(match node {
            Node::Empty | Node::Assert(_) | Node::Look { .. } | Node::Verb { .. } | Node::Keep => (0, Some(0)),
            Node::Char { .. } | Node::Set(_) | Node::AnyChar | Node::NotNewline => (1, Some(1)),
            Node::Linebreak { .. } => (1, Some(2)),
            Node::Grapheme => (1, None),
            Node::Seq(items) => {
                let mut total = (0usize, Some(0usize));
                for item in items {
                    // A branch ends at (*ACCEPT) (Excel: "(?<=a(*ACCEPT)x)bc" finds "bc" in "abc").
                    if matches!(item, Node::Verb { verb: Verb::Accept(_), .. }) {
                        break;
                    }
                    let (low, high) = self.width(item, depth + 1)?;
                    total = (total.0.saturating_add(low), total.1.zip(high).map(|(a, b)| a.saturating_add(b)));
                }
                total
            }
            Node::Alt(items) => {
                let mut range = (usize::MAX, Some(0usize));
                for item in items {
                    let (low, high) = self.width(item, depth + 1)?;
                    range = (range.0.min(low), range.1.zip(high).map(|(a, b)| a.max(b)));
                }
                range
            }
            Node::Capture { body, .. } | Node::Atomic(body) | Node::ScriptRun { body, .. } => self.width(body, depth + 1)?,
            Node::Scan { .. } => (0, Some(0)),
            Node::Repeat { body, min, max, .. } => {
                let (low, high) = self.width(body, depth + 1)?;
                let high = match (high, max) {
                    (Some(0), _) => Some(0),
                    (Some(high), Some(max)) => Some(high.saturating_mul(*max as usize)),
                    _ => None,
                };
                (low.saturating_mul(*min as usize), high)
            }
            Node::Backref { target, .. } => {
                let mut range: Option<(usize, Option<usize>)> = None;
                for &group in target.groups() {
                    let width = self.group_width(group, depth)?;
                    range = Some(match range {
                        None => width,
                        Some(r) => (r.0.min(width.0), r.1.zip(width.1).map(|(a, b)| a.max(b))),
                    });
                }
                let range = range.unwrap_or((0, Some(0)));
                // A reference in a lookbehind must have a fixed length.
                if Some(range.0) != range.1 {
                    return Err(Invalid);
                }
                range
            }
            Node::Call(target) => self.group_width(target.groups()[0], depth)?,
            // A DEFINE group matches nothing where it stands: its group is only called (r14 s15:
            // REGEXTEST("bc","(?<=(?(DEFINE)a+)b)c") is TRUE). Any other condition is either branch,
            // a VERSION test too ("(?<=(?(VERSION>=1)a|b+))c" is #VALUE!).
            Node::Cond { cond: Cond::Define, .. } => (0, Some(0)),
            Node::Cond { yes, no, .. } => {
                let (a, b) = (self.width(yes, depth + 1)?, self.width(no, depth + 1)?);
                (a.0.min(b.0), a.1.zip(b.1).map(|(x, y)| x.max(y)))
            }
        })
    }

    /// The width of a group, for a call or reference in a lookbehind. A number given to more
    /// than one group by `(?|...)` does not compile there (Excel: "(?|(a)|(b))(?<=\1)x" is
    /// #VALUE!).
    fn group_width(&self, group: usize, depth: usize) -> Width {
        if group == 0 {
            return Err(Invalid);
        }
        // Worked out once: groups that each call the one before them twice would double the work with every group.
        // A group met again while it is worked out calls itself and has no width.
        if let Some(known) = self.groups.borrow().get(&group) {
            return *known;
        }
        self.groups.borrow_mut().insert(group, Err(Invalid));
        let mut bodies = Vec::new();
        find_groups(self.root, group, &mut bodies);
        let width = match bodies.as_slice() {
            [body] => self.width(body, depth + 1),
            _ => Err(Invalid),
        };
        self.groups.borrow_mut().insert(group, width);
        width
    }
}

/// Every capture numbered `group`.
fn find_groups<'n>(node: &'n Node, group: usize, found: &mut Vec<&'n Node>) {
    match node {
        Node::Capture { index, body } => {
            if *index == group {
                found.push(body);
            }
            find_groups(body, group, found);
        }
        Node::Seq(items) | Node::Alt(items) => items.iter().for_each(|item| find_groups(item, group, found)),
        Node::Atomic(body) | Node::Repeat { body, .. } | Node::Look { body, .. } | Node::ScriptRun { body, .. } | Node::Scan { body, .. } => {
            find_groups(body, group, found)
        }
        Node::Cond { cond, yes, no } => {
            if let Cond::Assert { body, .. } = cond {
                find_groups(body, group, found);
            }
            find_groups(yes, group, found);
            find_groups(no, group, found);
        }
        _ => {}
    }
}

fn has_call(node: &Node) -> bool {
    any_node(node, &|node| matches!(node, Node::Call(_)))
}

/// Whether `test` holds for a node or any node inside it.
fn any_node(node: &Node, test: &dyn Fn(&Node) -> bool) -> bool {
    test(node)
        || match node {
            Node::Seq(items) | Node::Alt(items) => items.iter().any(|item| any_node(item, test)),
            Node::Capture { body, .. }
            | Node::Atomic(body)
            | Node::Repeat { body, .. }
            | Node::Look { body, .. }
            | Node::ScriptRun { body, .. }
            | Node::Scan { body, .. } => any_node(body, test),
            Node::Cond { cond, yes, no } => {
                matches!(cond, Cond::Assert { body, .. } if any_node(body, test)) || any_node(yes, test) || any_node(no, test)
            }
            _ => false,
        }
}

/// Whether a set is one PCRE2 compiles as a character class: one written in brackets (`[\d]` too),
/// but not a negated character; an escape type such as `\d` or `\p{L}` is not (Excel 16.0.20625,
/// 2026-12-17, sweep280 text/r6 budget.txt and budget2.txt: after REPT("[bc]?",999) or REPT("[\d]?",999), REPT("(?>a?)",676)
/// and 899 empty groups no longer match 676 a's; after REPT("b?",999), REPT("\d?",999) or
/// REPT("[^a]?",999), 677 do and 678 do not).
fn is_class(set: &super::class::Set) -> bool {
    use super::class::Item;
    set.bracketed && !matches!(set.operands.as_slice(), [items] if matches!(items.as_slice(), [Item::Char(_)]))
}

/// Two single-character tests no character passes both of (for auto-possessification; sets are
/// compared with characters only).
fn disjoint(a: &Single, b: &Single) -> bool {
    let forms = |single: &Single| -> Option<Vec<char>> {
        match single {
            Single::Char(ch) => Some(vec![*ch]),
            Single::Caseless { ch, caseless } => {
                Some(super::unicode::caseless_set(*ch, caseless.turkish).filter(|&other| super::unicode::caseless_equal(other, *ch, *caseless)).collect())
            }
            _ => None,
        }
    };
    let passes = |single: &Single, ch: char| match single {
        Single::Char(c) => *c == ch,
        Single::Caseless { ch: c, caseless } => super::unicode::caseless_equal(ch, *c, *caseless),
        Single::Set(set) => set.matches(ch),
        // PCRE2 never holds a `.*` back against a character: which characters end a line is the
        // newline convention's (Excel: "(*CR).*\n" matches "a\nb", "(*LF).*\r" "a\rb").
        Single::Any | Single::NotNewline => true,
    };
    match (forms(a), forms(b)) {
        (Some(chars), _) => chars.iter().all(|&ch| !passes(b, ch)),
        (None, Some(chars)) => chars.iter().all(|&ch| !passes(a, ch)),
        (None, None) => false,
    }
}

/// Whether the pattern itself holds a CR or an LF: a literal, or one listed in a class.
fn names_cr_or_lf(node: &Node) -> bool {
    any_node(node, &|node| match node {
        Node::Char { ch, .. } => matches!(ch, '\r' | '\n'),
        Node::Set(set) => set.lists('\r') || set.lists('\n'),
        _ => false,
    })
}

/// A branch's items: a branch that is no sequence is one item, given in `alone`.
fn branch_items<'n>(branch: &'n Node, alone: &'n [Node; 1]) -> &'n [Node] {
    match branch {
        Node::Seq(items) if items.len() != 1 => items,
        _ => alone,
    }
}

/// The branches of a group, or the item itself.
fn branches(node: &Node) -> &[Node] {
    let inside = match node {
        Node::Capture { body, .. } | Node::Atomic(body) | Node::Look { body, .. } | Node::ScriptRun { body, .. } => &**body,
        Node::Seq(items) if items.len() == 1 => &items[0],
        node => node,
    };
    match inside {
        Node::Alt(items) => items,
        node => std::slice::from_ref(node),
    }
}

/// The item PCRE2 takes a branch to start with (first_significant_code). It steps over a group repeated `{0}` by its first
/// branch only, so a second branch is read as the start of the pattern: REGEXTEST("bA","(a|^b){0}A") is FALSE in Excel, as
/// if the pattern were anchored.
fn first_item(branch: &Node) -> Option<&Node> {
    let items = match branch {
        Node::Seq(items) if items.len() != 1 => items.as_slice(),
        node => std::slice::from_ref(node),
    };
    for item in items {
        match item {
            Node::Empty | Node::Cond { cond: Cond::Define, .. } | Node::Verb { verb: Verb::Mark(_), .. } => {}
            Node::Repeat { body, max: Some(0), .. } => {
                if let [_, second, ..] = branches(body) {
                    return first_item(second);
                }
            }
            item => return Some(item),
        }
    }
    None
}

/// The one character every branch of a lookahead at the start of a pattern starts with (PCRE2's find_firstassertedcu).
/// PCRE2 reads it past a group repeated `{0}` as [`first_item`] does: REGEXTEST("","(?=(|c){0})") is FALSE in Excel.
fn asserted_first(branches: &[Node], in_assertion: bool) -> Option<Single> {
    let mut found: Option<Single> = None;
    for branch in branches {
        let first = match first_item(branch)? {
            Node::Seq(items) => asserted_first(items[0].as_branches(), in_assertion)?,
            Node::Alt(items) => asserted_first(items, in_assertion)?,
            Node::Capture { body, .. } | Node::Atomic(body) | Node::ScriptRun { body, .. } => asserted_first(body.as_branches(), in_assertion)?,
            Node::Look { behind: false, negate: false, body, .. } => asserted_first(body.as_branches(), true)?,
            Node::Repeat { body, min: 1.., .. } if in_assertion => single(body)?,
            item if in_assertion => single(item)?,
            _ => return None,
        };
        let literal = match &first {
            Single::Char(_) => true,
            Single::Caseless { ch, caseless } => !multicase(*ch, *caseless) && ch.len_utf16() == 1,
            _ => false,
        };
        if !literal || found.as_ref().is_some_and(|found| !same_single(found, &first)) {
            return None;
        }
        found = Some(first);
    }
    found
}

/// What a pattern can be known to start with.
#[derive(Clone, Copy)]
struct Starts<'p> {
    parsed: &'p Parsed,
    /// Lines rather than the text: `^` in multiline mode, or a `.*` that stops at a newline.
    lines: bool,
    /// A leading `.*` counts: not inside an atomic group, an assertion or a group referred back to, nor in a pattern with
    /// (*PRUNE) or (*SKIP).
    dot_star: bool,
}

impl Starts<'_> {
    fn every_branch(self, branches: &[Node]) -> bool {
        use super::parse::Assertion;
        branches.iter().all(|branch| match first_item(branch) {
            Some(Node::Assert(Assertion::StartLine)) => self.lines,
            Some(Node::Assert(Assertion::Start)) => true,
            Some(Node::Assert(Assertion::SearchStart)) => !self.lines,
            Some(Node::Repeat { body, min: 0, max: None, .. }) => {
                self.dot_star && matches!((&**body, self.lines), (Node::AnyChar, false) | (Node::NotNewline, true))
            }
            Some(Node::Seq(items)) => self.every_branch(items[0].as_branches()),
            Some(Node::Alt(items)) => self.every_branch(items),
            Some(Node::Capture { index, body }) => {
                let referred = any_node(&self.parsed.root, &|node| matches!(node, Node::Backref { target, .. } if target.groups().contains(index)));
                Starts { dot_star: self.dot_star && !referred, ..self }.every_branch(body.as_branches())
            }
            Some(Node::Atomic(body)) | Some(Node::Look { behind: false, negate: false, body, .. }) => {
                Starts { dot_star: false, ..self }.every_branch(body.as_branches())
            }
            _ => false,
        })
    }
}

impl Node {
    fn as_branches(&self) -> &[Node] {
        match self {
            Node::Alt(items) => items,
            node => std::slice::from_ref(node),
        }
    }
}

fn starts(parsed: &Parsed, lines: bool) -> bool {
    let stops = any_node(&parsed.root, &|node| matches!(node, Node::Verb { verb: Verb::Prune | Verb::Skip | Verb::SkipTo(_), .. }));
    Starts { parsed, lines, dot_star: !stops && !parsed.settings.no_dotstar_anchor }.every_branch(parsed.root.as_branches())
}

/// Whether every branch starts with `\A`, `\G` or `^` outside multiline mode, or a `.*` that passes newlines: PCRE2 then
/// tries only where the search starts.
fn anchored(parsed: &Parsed) -> bool {
    starts(parsed, false)
}

/// Whether every branch starts with `^` or `.*`: PCRE2 then tries only the starts of lines.
fn startline(parsed: &Parsed) -> bool {
    !anchored(parsed) && starts(parsed, true)
}

/// The fewest characters PCRE2 reckons a match to take (find_minlength). It is too many for some patterns: a branch that
/// refers to the group it stands in is left out, although a reference repeated no times can match nothing. Excel
/// 16.0.20729: REGEXTEST("b","(a|\1{0,2}?).") is FALSE, over "bb" TRUE; REGEXTEST("a","(.*(?1)a)aa") is FALSE, over "aaaa"
/// it meets the recursion loop, #VALUE!.
struct Least<'p> {
    /// Each group with the groups it stands in.
    groups: HashMap<usize, (&'p Node, Vec<usize>)>,
    /// Groups whose number stands on more than one.
    repeated: Vec<usize>,
    /// The groups a reference is being followed into.
    following: Vec<usize>,
    backrefs: HashMap<usize, usize>,
    count: usize,
}

impl<'p> Least<'p> {
    /// 0 where PCRE2 does not reckon it: a pattern that can match nothing, or a complex one.
    fn of(parsed: &'p Parsed) -> usize {
        if !matches_something(&parsed.root) {
            return 0;
        }
        let mut least = Least { groups: HashMap::new(), repeated: Vec::new(), following: Vec::new(), backrefs: HashMap::new(), count: 0 };
        least.find_groups(&parsed.root, &mut Vec::new());
        if any_node(&parsed.root, &|node| matches!(node, Node::Backref { target, .. } if target.groups().iter().any(|&group| group > 128))) {
            return 0;
        }
        least.group(parsed.root.as_branches(), &mut vec![0]).unwrap_or(0)
    }

    fn find_groups(&mut self, node: &'p Node, inside: &mut Vec<usize>) {
        match node {
            Node::Capture { index, body } => {
                if self.groups.contains_key(index) {
                    self.repeated.push(*index);
                } else {
                    self.groups.insert(*index, (body, inside.clone()));
                }
                inside.push(*index);
                self.find_groups(body, inside);
                inside.pop();
            }
            Node::Seq(items) | Node::Alt(items) => items.iter().for_each(|item| self.find_groups(item, inside)),
            Node::Atomic(body)
            | Node::Repeat { body, .. }
            | Node::Look { body, .. }
            | Node::ScriptRun { body, .. }
            | Node::Scan { body, .. } => self.find_groups(body, inside),
            Node::Cond { cond, yes, no } => {
                if let Cond::Assert { body, .. } = cond {
                    self.find_groups(body, inside);
                }
                self.find_groups(yes, inside);
                self.find_groups(no, inside);
            }
            _ => {}
        }
    }

    /// The shortest branch, the ones with a recursion left out but for the first.
    fn group(&mut self, branches: &'p [Node], inside: &mut Vec<usize>) -> Option<usize> {
        self.count += 1;
        if self.count > 1001 {
            return None;
        }
        let mut shortest: Option<usize> = None;
        for branch in branches {
            let mut recursion = false;
            let length = self.branch(branch, inside, &mut recursion)?.min(usize::from(u16::MAX));
            if shortest.is_none_or(|shortest| !recursion && length < shortest) {
                shortest = Some(length);
            }
            if shortest == Some(0) {
                break;
            }
        }
        shortest
    }

    fn branch(&mut self, branch: &'p Node, inside: &mut Vec<usize>, recursion: &mut bool) -> Option<usize> {
        match branch {
            Node::Seq(items) if items.len() != 1 => {
                let mut length = 0;
                for item in items {
                    length += self.item(item, inside, recursion)?;
                    if length >= usize::from(u16::MAX) {
                        break;
                    }
                }
                Some(length)
            }
            item => self.item(item, inside, recursion),
        }
    }

    fn item(&mut self, item: &'p Node, inside: &mut Vec<usize>, recursion: &mut bool) -> Option<usize> {
        Some(match item {
            Node::Char { .. } | Node::Set(_) | Node::AnyChar | Node::NotNewline | Node::Linebreak { .. } | Node::Grapheme => 1,
            Node::Empty | Node::Assert(_) | Node::Keep | Node::Look { .. } | Node::Scan { .. } | Node::Verb { .. } => 0,
            Node::Seq(items) => self.group(items[0].as_branches(), inside)?,
            Node::Alt(items) => self.group(items, inside)?,
            Node::Atomic(body) | Node::ScriptRun { body, .. } => self.group(body.as_branches(), inside)?,
            Node::Capture { index, body } => {
                inside.push(*index);
                let length = self.group(body.as_branches(), inside);
                inside.pop();
                length?
            }
            Node::Cond { no, .. } if matches!(**no, Node::Empty) => 0,
            Node::Cond { yes, no, .. } => {
                let mut met = false;
                let first = self.branch(yes, inside, &mut met)?;
                let mut met = false;
                let second = self.branch(no, inside, &mut met)?;
                if first == 0 || met { first } else { first.min(second) }
            }
            // A group that can match nothing counts as nothing in its endless turn; a reference is followed even when its
            // least number is 0.
            Node::Repeat { body, min: 0, .. } if !matches!(**body, Node::Backref { .. }) => 0,
            Node::Repeat { body, min, max: None, .. } if matches!(**body, Node::Call(_)) || is_group(body) && !matches_something(body) => {
                // The turns before the last are groups of their own.
                let length = if *min > 1 { self.item(body, inside, recursion)? } else { 0 };
                length.saturating_mul(*min as usize - 1)
            }
            Node::Repeat { body, min, .. } => self.item(body, inside, recursion)?.saturating_mul(*min as usize),
            Node::Backref { target, .. } => {
                let mut least = usize::MAX;
                for &group in target.groups() {
                    let length = match self.backrefs.get(&group) {
                        Some(&length) => length,
                        None => {
                            let length = if self.repeated.contains(&group) { 0 } else { self.referred(group, inside, recursion)? };
                            self.backrefs.insert(group, length);
                            length
                        }
                    };
                    least = least.min(length);
                }
                if least == usize::MAX { 0 } else { least }
            }
            Node::Call(target) => self.referred(target.groups()[0], inside, recursion)?,
        })
    }

    /// The length of a group referred to; 0 with a recursion when the reference stands in it.
    fn referred(&mut self, group: usize, inside: &[usize], recursion: &mut bool) -> Option<usize> {
        if inside.contains(&group) || self.following.contains(&group) {
            *recursion = true;
            return Some(0);
        }
        let (body, outer) = self.groups.get(&group)?;
        let (body, mut outer) = (*body, outer.clone());
        outer.push(group);
        outer.push(0);
        self.following.push(group);
        let length = self.group(body.as_branches(), &mut outer);
        self.following.pop();
        length
    }
}

fn is_group(node: &Node) -> bool {
    matches!(node, Node::Seq(_) | Node::Alt(_) | Node::Capture { .. } | Node::Atomic(_) | Node::ScriptRun { .. } | Node::Cond { .. })
}

/// Whether PCRE2 is sure that the node takes a character; of a reference or a call it is not.
fn matches_something(node: &Node) -> bool {
    match node {
        Node::Char { .. } | Node::Set(_) | Node::AnyChar | Node::NotNewline | Node::Linebreak { .. } | Node::Grapheme => true,
        Node::Seq(items) => items.iter().any(matches_something),
        Node::Alt(items) => items.iter().all(matches_something),
        Node::Capture { body, .. } | Node::Atomic(body) | Node::ScriptRun { body, .. } => matches_something(body),
        Node::Repeat { body, min, .. } => *min > 0 && matches_something(body),
        Node::Cond { yes, no, .. } => matches_something(yes) && matches_something(no),
        _ => false,
    }
}

/// The pattern as it is matched: a repeated assertion is never tried with a maximum of 0, may be
/// skipped with a minimum of 0, and is tried once otherwise (Excel: REGEXEXTRACT("ab","(?=(a)){0}\1")
/// is #N/A, "(?=(a)){2}a" captures "a"); a repeated (*ACCEPT) is taken at most once.
fn as_matched(node: &Node) -> Node {
    let each = |items: &[Node]| items.iter().map(as_matched).collect();
    let boxed = |body: &Node| Box::new(as_matched(body));
    match node {
        Node::Repeat { body, min, max, greedy, possessive } => {
            let (greedy, possessive) = (*greedy, *possessive);
            match &**body {
                Node::Look { .. } => match (*min, *max) {
                    (_, Some(0)) => Node::Repeat { body: boxed(body), min: 0, max: Some(0), greedy, possessive },
                    (0, _) => Node::Repeat { body: boxed(body), min: 0, max: Some(1), greedy, possessive },
                    _ => as_matched(body),
                },
                Node::Verb { verb: Verb::Accept(_), .. } => {
                    Node::Repeat { body: boxed(body), min: *min, max: max.map(|m| m.min(1)), greedy, possessive }
                }
                _ => Node::Repeat { body: boxed(body), min: *min, max: *max, greedy, possessive },
            }
        }
        Node::Seq(items) => Node::Seq(each(items)),
        Node::Alt(items) => Node::Alt(each(items)),
        Node::Capture { index, body } => Node::Capture { index: *index, body: boxed(body) },
        Node::Atomic(body) => Node::Atomic(boxed(body)),
        Node::Look { behind, negate, atomic, body } => Node::Look { behind: *behind, negate: *negate, atomic: *atomic, body: boxed(body) },
        Node::Cond { cond, yes, no } => {
            let cond = match cond {
                Cond::Assert { behind, negate, body } => Cond::Assert { behind: *behind, negate: *negate, body: boxed(body) },
                cond => cond.clone(),
            };
            Node::Cond { cond, yes: boxed(yes), no: boxed(no) }
        }
        Node::ScriptRun { atomic, body } => Node::ScriptRun { atomic: *atomic, body: boxed(body) },
        Node::Scan { groups, body } => Node::Scan { groups: groups.clone(), body: boxed(body) },
        leaf => leaf.clone(),
    }
}

pub(super) fn compile(written: &Parsed) -> Result<Program, PatternError> {
    let matched = Parsed { root: as_matched(&written.root), groups: written.groups, group_names: written.group_names.clone(), settings: written.settings };
    let parsed = &matched;
    let mut compiler = Compiler {
        insts: Vec::new(),
        registers: parsed.groups + 1,
        group_start: vec![None; parsed.groups + 1],
        alternations: 0,
        enclosing: Vec::new(),
        parsed,
        widths: Widths::of(&parsed.root),
        has_then: any_node(&parsed.root, &|node| matches!(node, Node::Verb { verb: Verb::Then, .. })),
        has_call: has_call(&parsed.root),
        comparisons: 999,
    };
    // The whole pattern is a group with a frame for each branch tried; a call of it (?R) starts
    // there too.
    compiler.group_start[0] = Some(0);
    match &parsed.root {
        Node::Alt(items) => compiler.alternation(items, Branches::All, |c, branch| c.node_before(branch, Follow::End))?,
        root => {
            compiler.emit(Inst::Frame);
            compiler.node_before(root, Follow::End)?;
        }
    }
    compiler.emit(Inst::Match);
    Ok(Program {
        group_start: compiler.group_start.iter().map(|start| start.unwrap_or(0)).collect(),
        registers: compiler.registers,
        insts: compiler.insts,
        groups: parsed.groups,
        settings: parsed.settings,
        names_cr_or_lf: names_cr_or_lf(&parsed.root),
        first: if parsed.settings.no_start_optimize || anchored(parsed) {
            None
        } else {
            match first_chars(&parsed.root) {
                Some((set, false)) => match set.as_slice() {
                    [one @ (Single::Char(_) | Single::Caseless { .. }), rest @ ..] if rest.iter().all(|other| same_single(one, other)) => {
                        Some(one.clone())
                    }
                    _ => None,
                },
                // Else one that a lookahead at the start asks for, unless the required unit is the same.
                _ => asserted_first(parsed.root.as_branches(), false).filter(|first| match (first, required_unit(&parsed.root, false)) {
                    (Single::Char(ch) | Single::Caseless { ch, .. }, Some(([unit, _], _))) => u32::from(*ch) != u32::from(unit),
                    _ => true,
                }),
            }
        },
        // (*NO_START_OPT) also stops the required-character check (Excel:
        // REGEXTEST("b","(*NO_START_OPT)(?R)z") meets the recursion loop, #VALUE!).
        required: if parsed.settings.no_start_optimize || has_accept(&parsed.root) {
            None
        } else {
            required_unit(&parsed.root, anchored(parsed))
        },
        startline: !parsed.settings.no_start_optimize && startline(parsed),
        anchored: anchored(parsed),
        least: if parsed.settings.no_start_optimize || has_accept(&parsed.root) { 0 } else { Least::of(parsed) },
    })
}

/// The characters a node's match can start with, and whether it can match nothing; `None` when
/// that is not worked out (references, calls, conditions, `(*ACCEPT)`).
fn first_chars(node: &Node) -> Option<(Vec<Single>, bool)> {
    if let Some(single) = single(node) {
        return Some((vec![single], false));
    }
    Some(match node {
        // A multiline `^` ends PCRE2's search for a first character (the start-of-line search
        // runs instead).
        Node::Assert(super::parse::Assertion::StartLine) => return None,
        Node::Empty | Node::Assert(_) | Node::Keep | Node::Look { .. } => (Vec::new(), true),
        Node::Verb { verb: Verb::Accept(_), .. } => return None,
        Node::Verb { .. } => (Vec::new(), true),
        Node::Linebreak { .. } => (vec![Single::Set(Box::new(Set::of(super::class::Class::VerticalSpace, false)))], false),
        Node::Seq(items) => {
            let mut set = Vec::new();
            for item in items {
                let (first, empty) = first_chars(item)?;
                set.extend(first);
                if !empty {
                    return Some((set, false));
                }
            }
            (set, true)
        }
        Node::Alt(items) => {
            let mut set = Vec::new();
            let mut empty = false;
            for item in items {
                let (first, can_be_empty) = first_chars(item)?;
                set.extend(first);
                empty |= can_be_empty;
            }
            (set, empty)
        }
        Node::Capture { body, .. } | Node::Atomic(body) | Node::ScriptRun { body, .. } => first_chars(body)?,
        Node::Scan { .. } => (Vec::new(), true),
        Node::Repeat { body, min, .. } => {
            let (set, empty) = first_chars(body)?;
            (set, empty || *min == 0)
        }
        _ => return None,
    })
}

/// Two first characters that pass the same characters: under (?r) k and U+212A do not (Excel:
/// REGEXTEST(UNICHAR(8490)&"x","(?ir)(?:k|\x{212a})x") is TRUE).
fn same_single(a: &Single, b: &Single) -> bool {
    match (a, b) {
        (Single::Char(x), Single::Char(y)) => x == y,
        (Single::Caseless { ch: x, caseless: p }, Single::Caseless { ch: y, caseless: q }) => {
            p == q && super::unicode::caseless_equal(*x, *y, *p) && super::unicode::caseless_set(*x, p.turkish).all(|ch| {
                super::unicode::caseless_equal(ch, *x, *p) == super::unicode::caseless_equal(ch, *y, *q)
            })
        }
        _ => false,
    }
}

fn has_accept(node: &Node) -> bool {
    any_node(node, &|node| matches!(node, Node::Verb { verb: Verb::Accept(_), .. }))
}

/// A first or last code unit as PCRE2's compiler keeps it (its firstcu and reqcu): not yet set,
/// known to be none, or a unit, with whether it is matched caselessly and whether a repeat of
/// varying length comes before it (REQ_VARY).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Unset,
    None,
    Set { unit: u16, caseless: bool, vary: bool },
}

impl Unit {
    fn known(self) -> bool {
        matches!(self, Unit::Set { .. })
    }

    /// The same unit and case flag, the vary flag aside.
    fn same(self, other: Unit) -> bool {
        match (self, other) {
            (Unit::Set { unit: a, caseless: x, .. }, Unit::Set { unit: b, caseless: y, .. }) => a == b && x == y,
            (a, b) => a == b,
        }
    }

    fn or_vary(self, vary: bool) -> Unit {
        match self {
            Unit::Set { unit, caseless, vary: was } => Unit::Set { unit, caseless, vary: was || vary },
            other => other,
        }
    }
}

/// One branch's first and last units while it is read, with the values a following repeat of
/// minimum 0 goes back to (PCRE2's zerofirstcu and zeroreqcu).
#[derive(Clone, Copy)]
struct Branch {
    first: Unit,
    required: Unit,
    zero_first: Unit,
    zero_required: Unit,
}

/// The code unit PCRE2 requires in the text after the start of a match (pcre2_compile.c: the
/// reqcu that compile_branch keeps and compile_regex merges), with its other case: the last
/// literal unit read through the pattern, as PCRE2 reads it. Each literal character sets it (the
/// first one of a branch sets the first unit instead); a repeat of minimum 0 restores the units
/// before its item, one of minimum 2 or more makes a single character the last unit; a group gives
/// its own last unit, or its first one when the branch had a first unit before it; a positive
/// lookahead gives its last unit when it also has a first one; branches of another last unit leave
/// none. A caseless character with more than one other case (k, s, under the Turkish rules i) is a
/// property test, no literal. For an anchored pattern the unit counts only after a repeat of
/// varying length. Excel 16.0.20625 (r14 s15): `(*LIMIT_MATCH=75)^a+a+bc` against 180 a's and a c
/// runs past its limit (#VALUE!), the c being in the text though the b is not; sweep280 text/r5
/// reqcu.txt: `(*LIMIT_MATCH=100)^a+a+c` is FALSE on 1,500 a's and a b.
///
/// With it, whether every match also starts with one known literal unit: only then is the required one another unit
/// after it. `a*a` starts with no such unit, so the one a of "a" will do: `=XMATCH("a*a",B1,3)` is 1 over it (Excel
/// 16.0.20729, 2 January 2027).
fn required_unit(root: &Node, anchored: bool) -> Option<([u16; 2], bool)> {
    let mut vary = false;
    let (first, required) = alternatives(std::slice::from_ref(root), &mut vary);
    match required {
        Unit::Set { unit, caseless, vary } if !anchored || vary => {
            let other = if !caseless {
                unit
            } else if unit < 0x80 {
                u16::from((unit as u8).to_ascii_uppercase()) ^ u16::from((unit as u8).to_ascii_lowercase()) ^ unit
            } else {
                char::from_u32(u32::from(unit))
                    .and_then(|ch| super::unicode::caseless_set(ch, false).find(|&other| other != ch))
                    .and_then(|other| u16::try_from(u32::from(other)).ok())
                    .unwrap_or(unit)
            };
            Some(([unit, other], first.known()))
        }
        _ => None,
    }
}

/// compile_regex: the branches' first and last units merged.
fn alternatives(branches: &[Node], vary: &mut bool) -> (Unit, Unit) {
    let mut merged: Option<(Unit, Unit)> = None;
    for node in branches {
        let items: &[Node] = match node {
            Node::Alt(inner) => {
                let (first, required) = alternatives(inner, vary);
                merged = Some(merge(merged, first, required));
                continue;
            }
            Node::Seq(items) => items,
            other => std::slice::from_ref(other),
        };
        let mut branch = Branch { first: Unit::Unset, required: Unit::Unset, zero_first: Unit::Unset, zero_required: Unit::Unset };
        for item in items {
            branch_item(&mut branch, item, vary);
        }
        merged = Some(merge(merged, branch.first, branch.required));
    }
    merged.unwrap_or((Unit::Unset, Unit::Unset))
}

/// A further branch merged in: a first unit that differs leaves none (and becomes the last unit
/// when there is none), a branch's first unit is its last when the merged first is none, and the
/// last units must agree.
fn merge(merged: Option<(Unit, Unit)>, first: Unit, required: Unit) -> (Unit, Unit) {
    let Some((mut merged_first, mut merged_required)) = merged else {
        return (first, required);
    };
    let mut required = required;
    if !merged_first.same(first) {
        if merged_first.known() && !merged_required.known() {
            merged_required = merged_first;
        }
        merged_first = Unit::None;
    }
    if !merged_first.known() && first.known() && !required.known() {
        required = first;
    }
    if merged_required.same(required) {
        let both = matches!(required, Unit::Set { vary: true, .. });
        (merged_first, merged_required.or_vary(both))
    } else {
        (merged_first, Unit::None)
    }
}

/// compile_branch for one item of a branch.
fn branch_item(branch: &mut Branch, node: &Node, vary: &mut bool) {
    let not_first = |branch: &mut Branch| {
        if branch.first == Unit::Unset {
            branch.first = Unit::None;
        }
        branch.zero_first = branch.first;
        branch.zero_required = branch.required;
    };
    match node {
        Node::Char { ch, caseless } => literal(branch, *ch, *caseless, *vary),
        Node::Set(_) | Node::AnyChar | Node::NotNewline | Node::Linebreak { .. } | Node::Grapheme | Node::Backref { .. } | Node::Call(_) => {
            not_first(branch);
        }
        Node::Assert(super::parse::Assertion::StartLine) => {
            if branch.first == Unit::Unset {
                branch.first = Unit::None;
                branch.zero_first = Unit::None;
            }
        }
        Node::Empty | Node::Assert(_) | Node::Keep | Node::Verb { .. } | Node::Scan { .. } => {}
        Node::Look { behind, negate, body, .. } => {
            branch.zero_first = branch.first;
            branch.zero_required = branch.required;
            let (first, required) = alternatives(std::slice::from_ref(body), vary);
            if !behind && !negate && first.known() && required.known() {
                branch.required = required;
            }
        }
        Node::Repeat { body, min, max, .. } => {
            let unset = branch.first == Unit::Unset;
            branch_item(branch, body, vary);
            // A group repeated at least twice that gave the branch its first unit gives it as the
            // last one too, when it gave none.
            if *min > 1 && unset && branch.first.known() && !branch.required.known() && !matches!(body.as_ref(), Node::Char { .. }) {
                branch.required = branch.first;
            }
            if *min == 0 {
                branch.first = branch.zero_first;
                branch.required = branch.zero_required;
            }
            if *min > 1
                && let Node::Char { ch, caseless } = body.as_ref()
                && ch.len_utf16() == 1
                && !multicase(*ch, *caseless)
            {
                branch.required = Unit::Set { unit: *ch as u16, caseless: caseless.on, vary: *vary };
            }
            *vary |= *max != Some(*min);
        }
        Node::Seq(_) | Node::Alt(_) | Node::Capture { .. } | Node::Atomic(_) | Node::ScriptRun { .. } | Node::Cond { .. } => {
            branch.zero_first = branch.first;
            branch.zero_required = branch.required;
            let before = *vary;
            let (first, mut required) = match node {
                Node::Capture { body, .. } | Node::Atomic(body) | Node::ScriptRun { body, .. } => {
                    alternatives(std::slice::from_ref(body), vary)
                }
                Node::Cond { cond: super::parse::Cond::Define, .. } => (Unit::None, Unit::None),
                Node::Cond { yes, no, .. } => alternatives(&[(**yes).clone(), (**no).clone()], vary),
                other => alternatives(std::slice::from_ref(other), vary),
            };
            if branch.first == Unit::Unset && first != Unit::Unset {
                branch.first = if first.known() { first } else { Unit::None };
                branch.zero_first = Unit::None;
            } else if first.known() && !required.known() {
                required = first.or_vary(before);
            }
            if required.known() {
                branch.required = required;
            }
        }
    }
}

/// A caseless character PCRE2 matches as a property, not a literal: one of more than two cases
/// (none under (?r) for a set holding an ASCII letter), or one under the Turkish rules.
fn multicase(ch: char, caseless: Caseless) -> bool {
    if !caseless.on {
        return false;
    }
    if caseless.turkish && matches!(ch, 'i' | 'I' | '\u{130}' | '\u{131}') {
        return true;
    }
    let set: Vec<char> = super::unicode::caseless_set(ch, false).collect();
    set.len() > 2 && !(caseless.restrict && set.iter().any(char::is_ascii))
}

/// A literal character: the branch's first unit when it has none yet, else its last unit; a
/// character of two units sets them only when matched with its case.
fn literal(branch: &mut Branch, ch: char, caseless: Caseless, vary: bool) {
    if multicase(ch, caseless) {
        if branch.first == Unit::Unset {
            branch.first = Unit::None;
            branch.zero_first = Unit::None;
        }
        return;
    }
    let mut units = [0u16; 2];
    let units = ch.encode_utf16(&mut units);
    let single = units.len() == 1 || !caseless.on;
    let last = Unit::Set { unit: units[units.len() - 1], caseless: caseless.on, vary };
    if branch.first == Unit::Unset {
        branch.zero_first = Unit::None;
        branch.zero_required = branch.required;
        if single {
            branch.first = Unit::Set { unit: units[0], caseless: caseless.on, vary: false };
            if units.len() > 1 {
                branch.required = last;
            }
        } else {
            branch.first = Unit::None;
            branch.required = Unit::None;
        }
    } else {
        branch.zero_first = branch.first;
        branch.zero_required = branch.required;
        if single {
            branch.required = last;
        }
    }
}
