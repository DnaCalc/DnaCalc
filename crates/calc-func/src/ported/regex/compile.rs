//! The tree compiled to instructions for the backtracking matcher.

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
    /// A single-character item repeated: matched as a run and given back one at a time.
    Run { single: Single, min: usize, max: Option<usize>, greedy: bool, possessive: bool },
    Linebreak { anycrlf: bool },
    Grapheme,
    Assert(Assertion),
    /// Try `first`; on failure `second`. `alternative` tags the choice of an alternation's next
    /// branch, for `(*THEN)`.
    Split { first: usize, second: usize, alternative: Option<u32> },
    AltEnter(u32),
    Jump(usize),
    Open(usize),
    Close(usize),
    /// A counted loop: `reg` holds the count and `reg + 1` where the iteration began.
    LoopInit(usize),
    Loop { reg: usize, min: u32, max: Option<u32>, greedy: bool, body: usize, exit: usize },
    LoopBody(usize),
    LoopEnd { reg: usize, test: usize, min: u32, unbounded: bool },
    /// `reg` holds the stack height where the atomic group began.
    AtomicStart(usize),
    AtomicEnd(usize),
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
    /// Characters every match holds, each as the set of its accepted forms: where one is missing
    /// from the rest of the text there is no match, and PCRE2 does not search.
    pub(super) required: Vec<Vec<char>>,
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
            Node::Seq(items) => {
                for item in items {
                    self.node(item)?;
                }
            }
            Node::Alt(branches) => self.alternation(branches, |c, branch| c.node(branch))?,
            Node::Capture { index, body } => {
                let open = self.emit(Inst::Open(*index));
                self.group_start[*index].get_or_insert(open);
                self.node(body)?;
                self.emit(Inst::Close(*index));
            }
            Node::Atomic(body) => {
                let reg = self.register(1);
                self.emit(Inst::AtomicStart(reg));
                self.node(body)?;
                self.emit(Inst::AtomicEnd(reg));
            }
            Node::Repeat { body, min, max, greedy, possessive } => {
                self.repeat(body, *min, *max, *greedy, *possessive)?;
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
                let reg = self.register(1);
                self.emit(Inst::RunStart(reg));
                let atomic = atomic.then(|| self.register(1));
                if let Some(reg) = atomic {
                    self.emit(Inst::AtomicStart(reg));
                }
                self.node(body)?;
                if let Some(reg) = atomic {
                    self.emit(Inst::AtomicEnd(reg));
                }
                self.emit(Inst::RunEnd(reg));
            }
            Node::Scan { groups, body } => {
                let start = self.emit(Inst::ScanStart { groups: groups.iter().flat_map(|t| t.groups().to_vec()).collect(), end: 0 });
                self.enclosing.push(None);
                self.node(body)?;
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
            branch(self, item)?;
            jumps.push(self.emit(Inst::Jump(0)));
            let next = self.here();
            self.insts[split] = Inst::Split { first: split + 1, second: next, alternative: Some(id) };
        }
        branch(self, last)?;
        self.enclosing.pop();
        let end = self.here();
        for jump in jumps {
            self.insts[jump] = Inst::Jump(end);
        }
        Ok(())
    }

    fn repeat(&mut self, body: &Node, min: u32, max: Option<u32>, greedy: bool, possessive: bool) -> Result<(), PatternError> {
        if max == Some(0) {
            // Never matched here, but a group inside may still be called.
            let jump = self.emit(Inst::Jump(0));
            self.node(body)?;
            let end = self.here();
            self.insts[jump] = Inst::Jump(end);
            return Ok(());
        }
        if let Some(single) = single(body) {
            self.emit(Inst::Run {
                single,
                min: min as usize,
                max: max.map(|m| m as usize),
                greedy,
                possessive,
            });
            return Ok(());
        }
        let atomic = possessive.then(|| self.register(1));
        if let Some(reg) = atomic {
            self.emit(Inst::AtomicStart(reg));
        }
        if min == 0 && max == Some(1) {
            let split = self.emit(Inst::Split { first: 0, second: 0, alternative: None });
            self.node(body)?;
            let end = self.here();
            self.insts[split] = if greedy {
                Inst::Split { first: split + 1, second: end, alternative: None }
            } else {
                Inst::Split { first: end, second: split + 1, alternative: None }
            };
        } else {
            let reg = self.register(2);
            self.emit(Inst::LoopInit(reg));
            let test = self.emit(Inst::Loop { reg, min, max, greedy, body: 0, exit: 0 });
            let body_pc = self.emit(Inst::LoopBody(reg));
            self.node(body)?;
            self.emit(Inst::LoopEnd { reg, test, min, unbounded: max.is_none() });
            let exit = self.here();
            self.insts[test] = Inst::Loop { reg, min, max, greedy, body: body_pc, exit };
        }
        if let Some(reg) = atomic {
            self.emit(Inst::AtomicEnd(reg));
        }
        Ok(())
    }

    fn look(&mut self, behind: bool, negate: bool, atomic: bool, cond_else: Option<usize>, body: &Node) -> Result<(), PatternError> {
        let start = self.emit(Inst::LookStart { negate, atomic, cond_else, end: 0 });
        self.enclosing.push(None);
        if behind {
            let branches: Vec<&Node> = match body {
                Node::Alt(branches) => branches.iter().collect(),
                body => vec![body],
            };
            let mut widths = Vec::new();
            for branch in &branches {
                let (min, max) = self.width(branch, 0)?;
                let max = max.ok_or(Invalid)?;
                // A branch of one length may be long; one of several lengths is held to 255
                // (Excel: "(?<=a{256})x" compiles, "(?<=a{1,256})x" is #VALUE!).
                if max > if min == max { FIXED_LOOKBEHIND_LIMIT } else { LOOKBEHIND_LIMIT } {
                    return Err(Invalid);
                }
                widths.push((min, max));
            }
            let mut index = 0;
            self.alternation(&branches, |c, branch| {
                let (min, max) = widths[index];
                index += 1;
                c.emit(Inst::Behind { min, max });
                c.node(branch)?;
                c.emit(Inst::BehindEnd);
                Ok(())
            })?;
        } else {
            self.node(body)?;
        }
        self.enclosing.pop();
        self.emit(Inst::LookEnd);
        let end = self.here();
        let Inst::LookStart { end: slot, .. } = &mut self.insts[start] else { unreachable!() };
        *slot = end;
        Ok(())
    }

    fn conditional(&mut self, cond: &Cond, yes: &Node, no: &Node) -> Result<(), PatternError> {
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

    /// The fewest and most characters a node matches (`None` when unbounded), for lookbehinds.
    fn width(&self, node: &Node, depth: usize) -> Result<(usize, Option<usize>), PatternError> {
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
                    total = (total.0 + low, total.1.zip(high).map(|(a, b)| a + b));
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
            Node::Cond { yes, no, .. } => {
                let (a, b) = (self.width(yes, depth + 1)?, self.width(no, depth + 1)?);
                (a.0.min(b.0), a.1.zip(b.1).map(|(x, y)| x.max(y)))
            }
        })
    }

    fn group_width(&self, group: usize, depth: usize) -> Result<(usize, Option<usize>), PatternError> {
        if group == 0 {
            return Err(Invalid);
        }
        let body = find_group(&self.parsed.root, group).ok_or(Invalid)?;
        self.width(body, depth + 1)
    }
}

fn find_group(node: &Node, group: usize) -> Option<&Node> {
    match node {
        Node::Capture { index, body } if *index == group => Some(body),
        Node::Seq(items) | Node::Alt(items) => items.iter().find_map(|item| find_group(item, group)),
        Node::Capture { body, .. }
        | Node::Atomic(body)
        | Node::Repeat { body, .. }
        | Node::Look { body, .. }
        | Node::ScriptRun { body, .. }
        | Node::Scan { body, .. } => find_group(body, group),
        Node::Cond { cond, yes, no } => {
            let in_cond = match cond {
                Cond::Assert { body, .. } => find_group(body, group),
                _ => None,
            };
            in_cond.or_else(|| find_group(yes, group)).or_else(|| find_group(no, group))
        }
        _ => None,
    }
}

/// Whether the pattern itself holds a CR or an LF: a literal, or one listed in a class.
fn names_cr_or_lf(node: &Node) -> bool {
    match node {
        Node::Char { ch, .. } => matches!(ch, '\r' | '\n'),
        Node::Set(set) => set.lists('\r') || set.lists('\n'),
        Node::Seq(items) | Node::Alt(items) => items.iter().any(names_cr_or_lf),
        Node::Capture { body, .. }
        | Node::Atomic(body)
        | Node::Repeat { body, .. }
        | Node::Look { body, .. }
        | Node::ScriptRun { body, .. }
        | Node::Scan { body, .. } => names_cr_or_lf(body),
        Node::Cond { cond, yes, no } => {
            matches!(cond, Cond::Assert { body, .. } if names_cr_or_lf(body)) || names_cr_or_lf(yes) || names_cr_or_lf(no)
        }
        _ => false,
    }
}

pub(super) fn compile(parsed: &Parsed) -> Result<Program, PatternError> {
    let mut compiler = Compiler {
        insts: Vec::new(),
        registers: parsed.groups + 1,
        group_start: vec![None; parsed.groups + 1],
        alternations: 0,
        enclosing: Vec::new(),
        parsed,
    };
    compiler.group_start[0] = Some(0);
    compiler.node(&parsed.root)?;
    compiler.emit(Inst::Match);
    Ok(Program {
        group_start: compiler.group_start.iter().map(|start| start.unwrap_or(0)).collect(),
        registers: compiler.registers,
        insts: compiler.insts,
        groups: parsed.groups,
        settings: parsed.settings,
        names_cr_or_lf: names_cr_or_lf(&parsed.root),
        first: if parsed.settings.no_start_optimize {
            None
        } else {
            match first_chars(&parsed.root) {
                Some((set, false)) => match set.as_slice() {
                    [one @ (Single::Char(_) | Single::Caseless { .. }), rest @ ..] if rest.iter().all(|other| same_single(one, other)) => {
                        Some(one.clone())
                    }
                    _ => None,
                },
                _ => None,
            }
        },
        required: if has_accept(&parsed.root) { Vec::new() } else { required_chars(&parsed.root) },
    })
}

/// The characters a node's match can start with, and whether it can match nothing; `None` when
/// that is not worked out (references, calls, conditions, `(*ACCEPT)`).
fn first_chars(node: &Node) -> Option<(Vec<Single>, bool)> {
    if let Some(single) = single(node) {
        return Some((vec![single], false));
    }
    Some(match node {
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

fn same_single(a: &Single, b: &Single) -> bool {
    match (a, b) {
        (Single::Char(x), Single::Char(y)) => x == y,
        (Single::Caseless { ch: x, caseless: p }, Single::Caseless { ch: y, caseless: q }) => {
            p == q && super::unicode::caseless_key(*x, p.turkish) == super::unicode::caseless_key(*y, q.turkish)
        }
        _ => false,
    }
}

fn has_accept(node: &Node) -> bool {
    match node {
        Node::Verb { verb: Verb::Accept(_), .. } => true,
        Node::Seq(items) | Node::Alt(items) => items.iter().any(has_accept),
        Node::Capture { body, .. }
        | Node::Atomic(body)
        | Node::Repeat { body, .. }
        | Node::Look { body, .. }
        | Node::ScriptRun { body, .. }
        | Node::Scan { body, .. } => has_accept(body),
        Node::Cond { cond, yes, no } => matches!(cond, Cond::Assert { body, .. } if has_accept(body)) || has_accept(yes) || has_accept(no),
        _ => false,
    }
}

/// The literal characters every match of a node holds (each with its caseless forms).
fn required_chars(node: &Node) -> Vec<Vec<char>> {
    match node {
        Node::Char { ch, caseless } => {
            let mut forms: Vec<char> = if caseless.on { super::unicode::caseless_set(*ch, caseless.turkish).collect() } else { vec![*ch] };
            forms.sort_unstable();
            vec![forms]
        }
        Node::Seq(items) => {
            let mut all: Vec<Vec<char>> = Vec::new();
            for item in items {
                for forms in required_chars(item) {
                    if !all.contains(&forms) {
                        all.push(forms);
                    }
                }
            }
            all
        }
        Node::Alt(items) => {
            let mut branches = items.iter().map(required_chars);
            let first = branches.next().unwrap_or_default();
            branches.fold(first, |common, branch| common.into_iter().filter(|forms| branch.contains(forms)).collect())
        }
        Node::Capture { body, .. } | Node::Atomic(body) | Node::ScriptRun { body, .. } => required_chars(body),
        Node::Repeat { body, min, .. } if *min > 0 => required_chars(body),
        _ => Vec::new(),
    }
}
