//! The backtracking matcher. It runs the compiled instructions with an explicit stack of choices
//! and changes to undo, so the text's length never deepens the call stack. Assertions and
//! subroutine calls are contexts on a second stack; the backtracking verbs act on the innermost
//! one as pcre2pattern describes ("Backtracking verbs in assertions" and "in subroutines").

use super::PatternError::{self, Unsupported};
use super::class;
use super::compile::{Inst, Program, Single};
use super::parse::Assertion;
use super::unicode::{self, Gcb};

/// How one match attempt at one start position ended.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Match { start: usize, end: usize },
    NoMatch,
    /// `(*COMMIT)`: no match, and no later start either.
    Commit,
    /// `(*PRUNE)`: no match here; the search goes on at the next position.
    Prune,
    /// `(*SKIP)`: no match here; the search goes on at this position.
    Skip(usize),
}

type Capture = Option<(usize, usize)>;

struct CallContext {
    group: usize,
    ret: usize,
    at: usize,
    caps: Vec<Capture>,
    regs: Vec<usize>,
}

enum Context {
    Call(Box<CallContext>),
    /// An assertion running; its frame is at this stack index.
    Look(usize),
}

#[derive(Clone, Copy)]
enum VerbKind {
    Commit,
    Prune,
    Skip,
    Then(Option<u32>),
}

enum Frame {
    Choice { pc: usize, pos: usize, alternative: Option<u32> },
    AltEnter(u32),
    Greedy { pc: usize, start: usize, min: usize, current: usize },
    Lazy { pc: usize, start: usize, max: Option<usize>, current: usize, single: usize },
    Behind { pc: usize, saved: usize, len: usize, min: usize },
    /// An assertion running; `limit` is the text's length to go back to when it ends (a substring
    /// scan shortens the text while it runs).
    Look { negate: bool, atomic: bool, cond_else: Option<usize>, end: usize, saved: usize, limit: Option<usize> },
    Cap { group: usize, old: Capture },
    Reg { reg: usize, old: usize },
    Keep { old: usize },
    MarkSet { old: Option<usize> },
    CallEnter,
    CallReturn(Box<CallContext>),
    LookLeft(usize),
    Verb { kind: VerbKind, pos: usize },
    SkipTo { name: usize, pos: usize },
    Mark { name: usize, pos: usize },
}

impl Frame {
    /// Frames an atomic cut keeps: the changes backtracking must still undo.
    fn kept_by_cut(&self) -> bool {
        matches!(
            self,
            Frame::Cap { .. }
                | Frame::Reg { .. }
                | Frame::Keep { .. }
                | Frame::MarkSet { .. }
                | Frame::CallEnter
                | Frame::CallReturn(_)
                | Frame::LookLeft(_)
                | Frame::Look { atomic: false, .. }
        )
    }
}

enum Flow {
    Resume(usize, usize),
    Done(Outcome),
    Fail,
}

/// The most calls a match may nest.
const CALL_LIMIT: usize = 100_000;

pub(super) struct Vm<'a> {
    /// The text as matching sees it: the whole text, or the start of it up to a scanned substring's
    /// end.
    text: &'a [char],
    full: &'a [char],
    prog: &'a Program,
    pub(super) caps: Vec<Capture>,
    regs: Vec<usize>,
    keep: usize,
    stack: Vec<Frame>,
    contexts: Vec<Context>,
    names: Vec<String>,
    /// The latest mark name on the matching path, for `${*MARK}`.
    mark: Option<usize>,
    remaining: usize,
    /// Where this search began (`\G`).
    pub(super) search_start: usize,
    /// A match may not be empty at the search start (PCRE2_NOTEMPTY_ATSTART).
    pub(super) not_empty_at_start: bool,
    pub(super) not_empty: bool,
    /// A match must start where the attempt starts.
    singles: Vec<Single>,
}

impl<'a> Vm<'a> {
    pub(super) fn new(text: &'a [char], prog: &'a Program, budget: usize) -> Self {
        Vm {
            text,
            full: text,
            prog,
            caps: vec![None; prog.groups + 1],
            regs: vec![0; prog.registers],
            keep: 0,
            stack: Vec::new(),
            contexts: Vec::new(),
            names: Vec::new(),
            mark: None,
            remaining: budget,
            search_start: 0,
            not_empty_at_start: false,
            not_empty: prog.settings.not_empty,
            singles: Vec::new(),
        }
    }

    /// The mark name of the match just found.
    pub(super) fn mark_name(&self) -> Option<String> {
        self.mark.map(|at| self.names[at].clone())
    }

    fn spend(&mut self, steps: usize) -> Result<(), PatternError> {
        self.remaining = self.remaining.checked_sub(steps).ok_or(Unsupported)?;
        Ok(())
    }

    fn name_index(&mut self, name: &str) -> usize {
        match self.names.iter().position(|known| known == name) {
            Some(at) => at,
            None => {
                self.names.push(name.to_string());
                self.names.len() - 1
            }
        }
    }

    pub(super) fn single_matches(&self, single: &Single, pos: usize) -> bool {
        let Some(&ch) = self.text.get(pos) else { return false };
        match single {
            Single::Char(c) => ch == *c,
            Single::Caseless { ch: c, caseless } => unicode::caseless_equal(ch, *c, *caseless),
            Single::Set(set) => set.matches(ch),
            Single::Any => true,
            Single::NotNewline => self.prog.settings.newline.at(self.text, pos).is_none(),
        }
    }

    fn word_at(&self, pos: usize, ascii: bool) -> bool {
        self.text.get(pos).is_some_and(|&ch| class::is_word(ch, ascii))
    }

    fn assertion(&self, assertion: Assertion, pos: usize) -> bool {
        let text = self.text;
        let len = text.len();
        let newline = self.prog.settings.newline;
        let before = |ascii| pos > 0 && self.word_at(pos - 1, ascii);
        match assertion {
            Assertion::Start => pos == 0,
            Assertion::StartLine => pos == 0 || newline.before(text, pos),
            Assertion::End => pos == len,
            Assertion::EndOrFinalNewline => pos == len || newline.at(text, pos).is_some_and(|n| pos + n == len),
            Assertion::EndLine => pos == len || newline.at(text, pos).is_some(),
            Assertion::WordBoundary { ascii } => before(ascii) != self.word_at(pos, ascii),
            Assertion::NotWordBoundary { ascii } => before(ascii) == self.word_at(pos, ascii),
            Assertion::SearchStart => pos == self.search_start,
            Assertion::WordStart => !before(false) && self.word_at(pos, false),
            Assertion::WordEnd => before(false) && !self.word_at(pos, false),
        }
    }

    fn set_reg(&mut self, reg: usize, value: usize) {
        self.stack.push(Frame::Reg { reg, old: self.regs[reg] });
        self.regs[reg] = value;
    }

    fn set_cap(&mut self, group: usize, value: Capture) {
        self.stack.push(Frame::Cap { group, old: self.caps[group] });
        self.caps[group] = value;
    }

    fn undo(&mut self, frame: Frame) {
        match frame {
            Frame::Cap { group, old } => self.caps[group] = old,
            Frame::Reg { reg, old } => self.regs[reg] = old,
            Frame::Keep { old } => self.keep = old,
            Frame::MarkSet { old } => self.mark = old,
            Frame::CallEnter => {
                self.contexts.pop();
            }
            Frame::Look { limit, .. } => {
                self.contexts.pop();
                self.restore_limit(limit);
            }
            Frame::CallReturn(context) => self.contexts.push(Context::Call(context)),
            Frame::LookLeft(frame) => self.contexts.push(Context::Look(frame)),
            _ => {}
        }
    }

    /// Undo everything above stack height `height`.
    fn unwind_to(&mut self, height: usize) {
        while self.stack.len() > height {
            let frame = self.stack.pop().expect("a frame");
            self.undo(frame);
        }
    }

    /// An atomic cut: drop the choices above `height`, keeping the changes to undo.
    fn cut(&mut self, height: usize) {
        let mut write = height;
        for read in height..self.stack.len() {
            if self.stack[read].kept_by_cut() {
                self.stack.swap(write, read);
                write += 1;
            }
        }
        self.stack.truncate(write);
    }

    fn look_frame(&self, at: usize) -> (bool, bool, Option<usize>, usize, usize) {
        match self.stack[at] {
            Frame::Look { negate, atomic, cond_else, end, saved, .. } => (negate, atomic, cond_else, end, saved),
            _ => unreachable!("an assertion's frame"),
        }
    }

    fn restore_limit(&mut self, limit: Option<usize>) {
        if let Some(length) = limit {
            self.text = &self.full[..length];
        }
    }

    fn innermost_look_saved(&self) -> usize {
        match self.contexts.last() {
            Some(Context::Look(at)) => self.look_frame(*at).4,
            _ => unreachable!("inside a lookbehind"),
        }
    }

    /// Back from a subroutine call: its captures and registers revert, and matching goes on after
    /// the call.
    fn return_from_call(&mut self) -> usize {
        let Some(Context::Call(context)) = self.contexts.pop() else { unreachable!("a call") };
        for group in 0..self.caps.len() {
            if self.caps[group] != context.caps[group] {
                let value = context.caps[group];
                self.set_cap(group, value);
            }
        }
        for reg in 0..self.regs.len() {
            if self.regs[reg] != context.regs[reg] {
                let value = context.regs[reg];
                self.set_reg(reg, value);
            }
        }
        let ret = context.ret;
        self.stack.push(Frame::CallReturn(context));
        ret
    }

    fn match_accepted(&self, end: usize) -> bool {
        let empty = self.keep == end;
        !(empty && (self.not_empty || (self.not_empty_at_start && end == self.search_start)))
    }

    /// An assertion's body matched (or accepted): where matching goes on.
    fn look_succeeded(&mut self, accept: bool) -> Flow {
        let Some(&Context::Look(at)) = self.contexts.last() else { unreachable!("an assertion") };
        let (negate, atomic, cond_else, end, saved) = self.look_frame(at);
        if let Frame::Look { limit, .. } = self.stack[at] {
            self.restore_limit(limit);
        }
        if negate {
            self.unwind_to(at);
            return match cond_else {
                Some(no) => Flow::Resume(no, saved),
                None => Flow::Fail,
            };
        }
        if atomic || accept {
            self.cut(at);
            self.contexts.pop();
        } else {
            self.contexts.pop();
            self.stack.push(Frame::LookLeft(at));
        }
        Flow::Resume(end, saved)
    }

    /// One attempt to match from `start`.
    pub(super) fn run_at(&mut self, start: usize) -> Result<Outcome, PatternError> {
        self.text = self.full;
        self.caps.fill(None);
        self.regs.fill(0);
        self.keep = start;
        self.mark = None;
        self.stack.clear();
        self.contexts.clear();
        let insts = &self.prog.insts;
        let mut pc = 0usize;
        let mut pos = start;
        loop {
            self.spend(1)?;
            let mut failed = false;
            match &insts[pc] {
                Inst::One(single) => {
                    if self.single_matches(single, pos) {
                        pos += 1;
                        pc += 1;
                    } else {
                        failed = true;
                    }
                }
                Inst::Run { single, min, max, greedy, possessive } => {
                    if *greedy {
                        let mut count = 0;
                        while max.is_none_or(|max| count < max) && self.single_matches(single, pos + count) {
                            count += 1;
                        }
                        self.spend(count)?;
                        if count < *min {
                            failed = true;
                        } else {
                            if !possessive && count > *min {
                                self.stack.push(Frame::Greedy { pc: pc + 1, start: pos, min: *min, current: count });
                            }
                            pos += count;
                            pc += 1;
                        }
                    } else {
                        let mut count = 0;
                        while count < *min && self.single_matches(single, pos + count) {
                            count += 1;
                        }
                        self.spend(count)?;
                        if count < *min {
                            failed = true;
                        } else {
                            if max.is_none_or(|max| count < max) {
                                self.stack.push(Frame::Lazy { pc: pc + 1, start: pos, max: *max, current: count, single: pc });
                            }
                            pos += count;
                            pc += 1;
                        }
                    }
                }
                Inst::Linebreak { anycrlf } => match self.text.get(pos) {
                    Some('\r') => {
                        pos += if self.text.get(pos + 1) == Some(&'\n') { 2 } else { 1 };
                        pc += 1;
                    }
                    Some('\n') => {
                        pos += 1;
                        pc += 1;
                    }
                    Some('\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}') if !anycrlf => {
                        pos += 1;
                        pc += 1;
                    }
                    _ => failed = true,
                },
                Inst::Grapheme => match grapheme_end(self.text, pos) {
                    Some(end) => {
                        self.spend(end - pos)?;
                        pos = end;
                        pc += 1;
                    }
                    None => failed = true,
                },
                Inst::Assert(assertion) => {
                    if self.assertion(*assertion, pos) {
                        pc += 1;
                    } else {
                        failed = true;
                    }
                }
                Inst::Split { first, second, alternative } => {
                    self.stack.push(Frame::Choice { pc: *second, pos, alternative: *alternative });
                    pc = *first;
                }
                Inst::AltEnter(id) => {
                    self.stack.push(Frame::AltEnter(*id));
                    pc += 1;
                }
                Inst::Jump(to) => pc = *to,
                Inst::Open(group) => {
                    self.set_reg(*group, pos);
                    pc += 1;
                }
                Inst::Close(group) => {
                    if matches!(self.contexts.last(), Some(Context::Call(call)) if call.group == *group) {
                        pc = self.return_from_call();
                    } else {
                        let start = self.regs[*group];
                        self.set_cap(*group, Some((start, pos)));
                        pc += 1;
                    }
                }
                Inst::LoopInit(reg) => {
                    self.set_reg(*reg, 0);
                    pc += 1;
                }
                Inst::Loop { reg, min, max, greedy, body, exit } => {
                    let count = self.regs[*reg] as u32;
                    if count < *min {
                        pc = *body;
                    } else if *max == Some(count) {
                        pc = *exit;
                    } else if *greedy {
                        self.stack.push(Frame::Choice { pc: *exit, pos, alternative: None });
                        pc = *body;
                    } else {
                        self.stack.push(Frame::Choice { pc: *body, pos, alternative: None });
                        pc = *exit;
                    }
                }
                Inst::LoopBody(reg) => {
                    self.set_reg(reg + 1, pos);
                    pc += 1;
                }
                Inst::LoopEnd { reg, test, min, unbounded } => {
                    let count = self.regs[*reg];
                    if *unbounded && count >= *min as usize && pos == self.regs[reg + 1] {
                        // An iteration that matched nothing ends an unbounded loop.
                        pc += 1;
                    } else {
                        self.set_reg(*reg, count + 1);
                        pc = *test;
                    }
                }
                Inst::AtomicStart(reg) => {
                    self.stack.push(Frame::Reg { reg: *reg, old: self.regs[*reg] });
                    self.regs[*reg] = self.stack.len();
                    pc += 1;
                }
                Inst::AtomicEnd(reg) => {
                    self.cut(self.regs[*reg]);
                    pc += 1;
                }
                Inst::LookStart { negate, atomic, cond_else, end } => {
                    self.stack.push(Frame::Look { negate: *negate, atomic: *atomic, cond_else: *cond_else, end: *end, saved: pos, limit: None });
                    self.contexts.push(Context::Look(self.stack.len() - 1));
                    pc += 1;
                }
                Inst::ScanStart { groups, end } => match groups.iter().find_map(|&group| self.caps[group]) {
                    // The first set group's substring; none set fails the scan.
                    Some((from, to)) => {
                        self.stack.push(Frame::Look {
                            negate: false,
                            atomic: true,
                            cond_else: None,
                            end: *end,
                            saved: pos,
                            limit: Some(self.text.len()),
                        });
                        self.contexts.push(Context::Look(self.stack.len() - 1));
                        self.text = &self.full[..to];
                        pos = from;
                        pc += 1;
                    }
                    None => failed = true,
                },
                Inst::RunStart(reg) => {
                    self.set_reg(*reg, pos);
                    pc += 1;
                }
                Inst::RunEnd(reg) => {
                    let from = self.regs[*reg];
                    self.spend(pos - from)?;
                    if unicode::is_script_run(&self.text[from..pos]) {
                        pc += 1;
                    } else {
                        failed = true;
                    }
                }
                Inst::Behind { min, max } => {
                    let saved = self.innermost_look_saved();
                    let longest = (*max).min(saved);
                    if longest < *min {
                        failed = true;
                    } else {
                        if longest > *min {
                            self.stack.push(Frame::Behind { pc: pc + 1, saved, len: longest, min: *min });
                        }
                        pos = saved - longest;
                        pc += 1;
                    }
                }
                Inst::BehindEnd => {
                    if pos == self.innermost_look_saved() {
                        pc += 1;
                    } else {
                        failed = true;
                    }
                }
                Inst::LookEnd => match self.look_succeeded(false) {
                    Flow::Resume(to, at) => {
                        pc = to;
                        pos = at;
                    }
                    _ => failed = true,
                },
                Inst::Backref { groups, caseless } => {
                    let found = groups.iter().find_map(|&group| self.caps[group]);
                    match found {
                        Some((from, to)) => {
                            let length = to.saturating_sub(from);
                            self.spend(length)?;
                            let same = self.text.get(pos..pos + length).is_some_and(|actual| {
                                actual.iter().zip(&self.text[from..to]).all(|(&a, &b)| {
                                    a == b || (caseless.on && unicode::caseless_equal(a, b, *caseless))
                                })
                            });
                            if same {
                                pos += length;
                                pc += 1;
                            } else {
                                failed = true;
                            }
                        }
                        // A group that has not matched fails its reference.
                        None => failed = true,
                    }
                }
                Inst::Call(group) => {
                    if self.contexts.len() >= CALL_LIMIT {
                        return Err(Unsupported);
                    }
                    // A second call of a group at the place where a call of it is running is PCRE2's
                    // recursion loop error (Excel: REGEXTEST("a","(?R)") and
                    // REGEXTEST("aab","^((?1)?a)b") are #VALUE!).
                    if self.contexts.iter().any(|c| matches!(c, Context::Call(call) if call.group == *group && call.at == pos)) {
                        return Err(PatternError::Invalid);
                    }
                    let context = CallContext { group: *group, ret: pc + 1, at: pos, caps: self.caps.clone(), regs: self.regs.clone() };
                    self.stack.push(Frame::CallEnter);
                    self.contexts.push(Context::Call(Box::new(context)));
                    pc = self.prog.group_start[*group];
                }
                Inst::IfGroup { groups, no } => {
                    pc = if groups.iter().any(|&group| self.caps[group].is_some()) { pc + 1 } else { *no };
                }
                Inst::IfRecursion { groups, no } => {
                    let call = self.contexts.iter().rev().find_map(|c| match c {
                        Context::Call(call) => Some(call.group),
                        Context::Look(_) => None,
                    });
                    let holds = match (groups, call) {
                        (_, None) => false,
                        (None, Some(_)) => true,
                        (Some(groups), Some(group)) => groups.contains(&group),
                    };
                    pc = if holds { pc + 1 } else { *no };
                }
                Inst::Accept(groups) => {
                    for &group in groups {
                        let start = self.regs[group];
                        self.set_cap(group, Some((start, pos)));
                    }
                    match self.contexts.last() {
                        None => {
                            if self.match_accepted(pos) {
                                return Ok(Outcome::Match { start: self.keep, end: pos });
                            }
                            failed = true;
                        }
                        Some(Context::Call(_)) => pc = self.return_from_call(),
                        Some(&Context::Look(at)) => {
                            let (negate, _, cond_else, _, saved) = self.look_frame(at);
                            if negate {
                                // A negative assertion that accepts is false; as a condition its
                                // captures stay.
                                match cond_else {
                                    Some(no) => {
                                        self.cut(at);
                                        self.contexts.pop();
                                        pc = no;
                                        pos = saved;
                                    }
                                    None => {
                                        self.unwind_to(at);
                                        failed = true;
                                    }
                                }
                            } else {
                                match self.look_succeeded(true) {
                                    Flow::Resume(to, at) => {
                                        pc = to;
                                        pos = at;
                                    }
                                    _ => failed = true,
                                }
                            }
                        }
                    }
                }
                Inst::Fail => failed = true,
                Inst::Commit | Inst::Prune | Inst::Skip | Inst::Then(_) => {
                    let kind = match &insts[pc] {
                        Inst::Commit => VerbKind::Commit,
                        Inst::Prune => VerbKind::Prune,
                        Inst::Skip => VerbKind::Skip,
                        Inst::Then(alternative) => VerbKind::Then(*alternative),
                        _ => unreachable!(),
                    };
                    self.stack.push(Frame::Verb { kind, pos });
                    pc += 1;
                }
                Inst::SkipTo(name) => {
                    let name = self.name_index(name);
                    self.stack.push(Frame::SkipTo { name, pos });
                    pc += 1;
                }
                Inst::Mark(name) => {
                    let name = self.name_index(name);
                    self.stack.push(Frame::MarkSet { old: self.mark });
                    self.mark = Some(name);
                    self.stack.push(Frame::Mark { name, pos });
                    pc += 1;
                }
                Inst::SetMark(name) => {
                    let name = self.name_index(name);
                    self.stack.push(Frame::MarkSet { old: self.mark });
                    self.mark = Some(name);
                    pc += 1;
                }
                Inst::Keep => {
                    self.stack.push(Frame::Keep { old: self.keep });
                    self.keep = pos;
                    pc += 1;
                }
                Inst::Match => {
                    if matches!(self.contexts.last(), Some(Context::Call(call)) if call.group == 0) {
                        pc = self.return_from_call();
                    } else if self.match_accepted(pos) {
                        return Ok(Outcome::Match { start: self.keep, end: pos });
                    } else {
                        failed = true;
                    }
                }
            }
            if failed {
                match self.backtrack()? {
                    Flow::Resume(to, at) => {
                        pc = to;
                        pos = at;
                    }
                    Flow::Done(outcome) => return Ok(outcome),
                    Flow::Fail => unreachable!("backtrack resolves"),
                }
            }
        }
    }

    /// Undo back to the latest choice and take it.
    fn backtrack(&mut self) -> Result<Flow, PatternError> {
        loop {
            let Some(frame) = self.stack.pop() else { return Ok(Flow::Done(Outcome::NoMatch)) };
            match frame {
                Frame::Choice { pc, pos, .. } => return Ok(Flow::Resume(pc, pos)),
                Frame::Greedy { pc, start, min, current } => {
                    let current = current - 1;
                    if current > min {
                        self.stack.push(Frame::Greedy { pc, start, min, current });
                    }
                    return Ok(Flow::Resume(pc, start + current));
                }
                Frame::Lazy { pc, start, max, current, single } => {
                    let Inst::Run { single: test, .. } = &self.prog.insts[single] else { unreachable!() };
                    self.spend(1)?;
                    if self.single_matches(test, start + current) {
                        let current = current + 1;
                        if max.is_none_or(|max| current < max) {
                            self.stack.push(Frame::Lazy { pc, start, max, current, single });
                        }
                        return Ok(Flow::Resume(pc, start + current));
                    }
                }
                Frame::Behind { pc, saved, len, min } => {
                    let len = len - 1;
                    if len > min {
                        self.stack.push(Frame::Behind { pc, saved, len, min });
                    }
                    return Ok(Flow::Resume(pc, saved - len));
                }
                Frame::Look { negate, cond_else, end, saved, limit, .. } => {
                    // The assertion's body found no match.
                    self.contexts.pop();
                    self.restore_limit(limit);
                    if negate {
                        return Ok(Flow::Resume(end, saved));
                    }
                    if let Some(no) = cond_else {
                        return Ok(Flow::Resume(no, saved));
                    }
                }
                Frame::Verb { kind, pos } => match self.verb(kind, Some(pos)) {
                    Flow::Fail => {}
                    flow => return Ok(flow),
                },
                Frame::SkipTo { name, .. } => {
                    // To the latest (*MARK) of that name still on the way back, if there is one.
                    let mark = self.stack.iter().rev().find_map(|frame| match frame {
                        Frame::Mark { name: known, pos } if *known == name => Some(*pos),
                        _ => None,
                    });
                    if let Some(at) = mark {
                        match self.verb(VerbKind::Skip, Some(at)) {
                            Flow::Fail => {}
                            flow => return Ok(flow),
                        }
                    }
                }
                frame => self.undo(frame),
            }
        }
    }

    /// A backtracking verb reached on the way back.
    fn verb(&mut self, kind: VerbKind, pos: Option<usize>) -> Flow {
        if let VerbKind::Then(alternative) = kind {
            return self.then(alternative);
        }
        for depth in (0..self.contexts.len()).rev() {
            match self.contexts[depth] {
                Context::Look(at) => {
                    let (negate, _, cond_else, end, saved) = self.look_frame(at);
                    if negate {
                        // A negative assertion is true when these verbs are backtracked onto.
                        self.unwind_to(at);
                        return Flow::Resume(end, saved);
                    }
                    if let Some(no) = cond_else {
                        self.unwind_to(at);
                        return Flow::Resume(no, saved);
                    }
                }
                Context::Call(_) => {
                    // The subroutine call fails.
                    while self.contexts.len() > depth {
                        let frame = self.stack.pop().expect("the call's frame");
                        self.undo(frame);
                    }
                    return Flow::Fail;
                }
            }
        }
        Flow::Done(match kind {
            VerbKind::Commit => Outcome::Commit,
            VerbKind::Prune => Outcome::Prune,
            VerbKind::Skip => Outcome::Skip(pos.expect("a position")),
            VerbKind::Then(_) => unreachable!(),
        })
    }

    /// `(*THEN)`: on to the next branch of the innermost alternation around it, within its
    /// assertion or subroutine call.
    fn then(&mut self, alternative: Option<u32>) -> Flow {
        let depth = self.contexts.len();
        loop {
            let Some(frame) = self.stack.pop() else { return Flow::Done(Outcome::Prune) };
            let here = self.contexts.len() == depth;
            match frame {
                Frame::Choice { pc, pos, alternative: Some(id) } if here && Some(id) == alternative => {
                    return Flow::Resume(pc, pos);
                }
                Frame::AltEnter(id) if here && Some(id) == alternative => return Flow::Fail,
                Frame::Look { negate, cond_else, end, saved, limit, .. } if here => {
                    self.contexts.pop();
                    self.restore_limit(limit);
                    if negate {
                        return Flow::Resume(end, saved);
                    }
                    return match cond_else {
                        Some(no) => Flow::Resume(no, saved),
                        None => Flow::Fail,
                    };
                }
                Frame::CallEnter if here => {
                    self.contexts.pop();
                    return Flow::Fail;
                }
                frame => self.undo(frame),
            }
        }
    }
}

/// The end of the extended grapheme cluster that starts at `pos` (Unicode 16.0, UAX #29).
pub(super) fn grapheme_end(text: &[char], pos: usize) -> Option<usize> {
    let first = *text.get(pos)?;
    let mut prev = unicode::grapheme_break(first);
    let mut regional = usize::from(prev == Gcb::RegionalIndicator);
    // An Extended_Pictographic character and Extend characters after it, so far; and a ZWJ
    // straight after such a run (GB11: Excel keeps U+1F600 ZWJ U+1F600 together, not U+1F600 ZWJ
    // ZWJ U+1F600).
    let mut pictographic = unicode::is_extended_pictographic(first);
    let mut joiner = false;
    let mut end = pos + 1;
    while let Some(&ch) = text.get(end) {
        let next = unicode::grapheme_break(ch);
        let join = match (prev, next) {
            (Gcb::Cr, Gcb::Lf) => true,
            (Gcb::Cr | Gcb::Lf | Gcb::Control, _) | (_, Gcb::Cr | Gcb::Lf | Gcb::Control) => false,
            (Gcb::L, Gcb::L | Gcb::V | Gcb::Lv | Gcb::Lvt) | (Gcb::Lv | Gcb::V, Gcb::V | Gcb::T) | (Gcb::Lvt | Gcb::T, Gcb::T) => true,
            (_, Gcb::Extend | Gcb::Zwj | Gcb::SpacingMark) | (Gcb::Prepend, _) => true,
            (Gcb::Zwj, _) => joiner && unicode::is_extended_pictographic(ch),
            (Gcb::RegionalIndicator, Gcb::RegionalIndicator) => regional % 2 == 1,
            _ => false,
        };
        if !join {
            break;
        }
        joiner = next == Gcb::Zwj && pictographic;
        pictographic = match next {
            Gcb::Extend => pictographic,
            Gcb::Zwj => false,
            _ => unicode::is_extended_pictographic(ch),
        };
        regional = if next == Gcb::RegionalIndicator { regional + 1 } else { 0 };
        prev = next;
        end += 1;
    }
    Some(end)
}
