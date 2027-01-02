//! The backtracking matcher. It runs the compiled instructions with an explicit stack of choices
//! and changes to undo, so the text's length never deepens the call stack. Assertions and
//! subroutine calls are contexts on a second stack; the backtracking verbs act on the innermost
//! one as pcre2pattern describes ("Backtracking verbs in assertions" and "in subroutines").
//!
//! It also keeps PCRE2's own account of a match (pcre2api, "The match context"; pcre2perform):
//! the frames PCRE2 would hold on its heap at each point, and the match calls it would have made
//! from the start position. A frame is 136 bytes and 16 for each capture group, and Excel's heap
//! allowance is 32,000 KiB; Excel's match limit is 1,000,000 calls. Passing either, or a lower
//! `(*LIMIT_HEAP=n)`, `(*LIMIT_MATCH=n)` or `(*LIMIT_DEPTH=n)`, stops the match with an error, and
//! the call is #VALUE! (Excel 16.0.20625, 2026-12-17, text/r4: with 400 groups REPT("a?",4611) and
//! 400 empty groups match 4,611 a's and 4,612 do not; with 150 groups 12,769 and 12,770, with 1,000
//! groups 1,028 and 1,029; "(a)" and 1,424 empty groups match "a", 1,425 do not; "^.*.*=" matches
//! "=" and 1,400 a's, not 1,500). Where PCRE2 takes a frame is marked in the compiled program
//! ([`Inst::Frame`]) and by the frames below that PCRE2 has too ([`Frame::counted`]).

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
    /// Where the call of the same group open before this one began.
    outer_at: Option<usize>,
    /// Which call this is, for [`Vm::cap_owner`] and [`Vm::reg_owner`].
    id: u32,
    /// The captures and registers the call changed, with their values when it began: they go
    /// back to them when it returns.
    saved_caps: Vec<(usize, Capture)>,
    saved_regs: Vec<(usize, usize)>,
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
    /// One of PCRE2's frames, where the compiled program marks one.
    Depth,
    /// Frames an atomic group or a positive assertion took and keeps once it has matched: PCRE2
    /// holds them until backtracking passes it, though it no longer backtracks into them.
    Held(usize),
    CallEnter,
    CallReturn(Box<CallContext>),
    LookLeft(usize),
    Verb { kind: VerbKind, pos: usize },
    SkipTo { name: usize, pos: usize },
    Mark { name: usize, pos: usize },
}

impl Frame {
    /// Whether PCRE2 holds a frame for this one: a marked place, a character repeat that may give
    /// back, and a backtracking verb.
    fn counted(&self) -> bool {
        matches!(self, Frame::Depth | Frame::Greedy { .. } | Frame::Lazy { .. } | Frame::Verb { .. } | Frame::SkipTo { .. } | Frame::Mark { .. })
    }

    /// How many of PCRE2's frames this one stands for.
    fn frames(&self) -> usize {
        match self {
            Frame::Held(frames) => *frames,
            frame => usize::from(frame.counted()),
        }
    }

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

/// PCRE2's account of one match attempt, and its limits.
pub(super) struct Limits {
    /// The most frames the heap allowance holds.
    pub(super) frames: usize,
    pub(super) calls: usize,
    pub(super) depth: usize,
}

/// Excel's heap allowance for PCRE2's frames, in bytes (32,000 KiB).
const HEAP_LIMIT: u64 = 32_000 * 1024;
/// Excel's match limit.
const MATCH_LIMIT: u64 = 1_000_000;
/// PCRE2's depth limit (its default, which the match limit always reaches first).
const DEPTH_LIMIT: u64 = 10_000_000;

impl Limits {
    /// The limits for a pattern with `groups` capture groups and its `(*LIMIT_...)` settings.
    pub(super) fn new(groups: usize, heap_kib: Option<u32>, calls: Option<u32>, depth: Option<u32>) -> Limits {
        let frame = 136 + 16 * groups as u64;
        let heap = heap_kib.map_or(HEAP_LIMIT, |kib| (u64::from(kib) * 1024).min(HEAP_LIMIT));
        let lower = |set: Option<u32>, default: u64| set.map_or(default, |n| u64::from(n).min(default)) as usize;
        Limits { frames: (heap / frame) as usize, calls: lower(calls, MATCH_LIMIT), depth: lower(depth, DEPTH_LIMIT) }
    }
}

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
    /// Where in `contexts` the open calls are, innermost last.
    calls: Vec<usize>,
    /// Where the innermost open call of each group began.
    open_call: Vec<Option<usize>>,
    /// The call that last saved each capture and register, by id (0 none).
    cap_owner: Vec<u32>,
    reg_owner: Vec<u32>,
    next_call: u32,
    /// PCRE2's frames now, and the match calls of this attempt.
    depth: usize,
    match_calls: usize,
    limits: Limits,
    names: Vec<String>,
    /// The latest mark name on the matching path, for `${*MARK}`.
    mark: Option<usize>,
    remaining: usize,
    /// The lengths of the runs a greedy repeat of one character test reads from each place of the
    /// whole text, by instruction, as far as read, its bound aside ([`Vm::run_length`]).
    runs: std::collections::HashMap<usize, Vec<u32>>,
    /// Where this search began (`\G`).
    pub(super) search_start: usize,
    /// A match may not be empty at the search start (PCRE2_NOTEMPTY_ATSTART).
    pub(super) not_empty_at_start: bool,
    pub(super) not_empty: bool,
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
            calls: Vec::new(),
            open_call: vec![None; prog.groups + 1],
            cap_owner: vec![0; prog.groups + 1],
            reg_owner: vec![0; prog.registers],
            next_call: 0,
            depth: 0,
            match_calls: 0,
            limits: Limits::new(prog.groups, prog.settings.heap_limit, prog.settings.match_limit, prog.settings.depth_limit),
            names: Vec::new(),
            mark: None,
            remaining: budget,
            runs: std::collections::HashMap::new(),
            search_start: 0,
            not_empty_at_start: false,
            not_empty: prog.settings.not_empty,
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

    /// How many characters from `pos` pass `single` in turn, up to `max`. The matcher's own work,
    /// not PCRE2's (whose match limit counts its calls, not characters): an unbounded repeat read
    /// again from a later place of the whole text, as `(?=a*$)` is on each step of
    /// `^(?:a(?=a*$))+$`, reads the run once (Excel 16.0.20625, cfr2 regex-r4-fresh4: that pattern
    /// matches 30,000 a's). A bounded repeat takes the same run up to its bound, so `a{0,30000}`
    /// read again is read once too.
    fn run_length(&mut self, pc: usize, single: &Single, pos: usize, max: Option<usize>) -> Result<usize, PatternError> {
        const KEPT_RUNS: usize = 64;
        let whole = self.text.len() == self.full.len();
        if !whole || (self.runs.len() >= KEPT_RUNS && !self.runs.contains_key(&pc)) {
            let mut count = 0;
            while max.is_none_or(|max| count < max) && self.single_matches(single, pos + count) {
                count += 1;
            }
            self.spend(count)?;
            return Ok(count);
        }
        let n = self.full.len();
        let mut lengths = self.runs.remove(&pc).unwrap_or_else(|| vec![u32::MAX; n + 1]);
        let mut end = pos;
        while end < n && lengths[end] == u32::MAX && self.single_in(self.full, single, end) {
            end += 1;
        }
        let tail = match lengths.get(end) {
            Some(&known) if known != u32::MAX => known,
            _ => 0,
        };
        if end <= n && lengths[end] == u32::MAX {
            lengths[end] = 0;
        }
        for at in pos..end {
            lengths[at] = (end - at) as u32 + tail;
        }
        let count = max.map_or(lengths[pos] as usize, |max| (lengths[pos] as usize).min(max));
        self.runs.insert(pc, lengths);
        self.spend(end - pos)?;
        Ok(count)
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
        self.single_in(self.text, single, pos)
    }

    /// Whether the character at `pos` of the whole text passes `single` (the start-of-match search).
    pub(super) fn starts_with(&self, single: &Single, pos: usize) -> bool {
        self.single_in(self.full, single, pos)
    }

    fn single_in(&self, text: &[char], single: &Single, pos: usize) -> bool {
        let Some(&ch) = text.get(pos) else { return false };
        match single {
            Single::Char(c) => ch == *c,
            Single::Caseless { ch: c, caseless } => unicode::caseless_equal(ch, *c, *caseless),
            Single::Set(set) => set.matches(ch),
            Single::Any => true,
            Single::NotNewline => self.prog.settings.newline.at(text, pos).is_none(),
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
            // Also after a newline that ends the text, as with PCRE2_ALT_CIRCUMFLEX, which PCRE2 leaves off by default:
            // REGEXREPLACE("a"&CHAR(10),"(?m)^","-") is "-a", the newline and "-" (Excel 16.0.20729, 2 January 2027).
            Assertion::StartLine => pos == 0 || newline.before(text, pos),
            Assertion::End => pos == len,
            Assertion::EndOrFinalNewline => pos == len || newline.at(text, pos).is_some_and(|n| pos + n == len),
            Assertion::EndLine => pos == len || newline.at(text, pos).is_some(),
            Assertion::WordBoundary { ascii } => before(ascii) != self.word_at(pos, ascii),
            Assertion::NotWordBoundary { ascii } => before(ascii) == self.word_at(pos, ascii),
            Assertion::SearchStart => pos == self.search_start,
            Assertion::WordStart { ascii } => !before(ascii) && self.word_at(pos, ascii),
            Assertion::WordEnd { ascii } => before(ascii) && !self.word_at(pos, ascii),
        }
    }

    /// The innermost open call, if any.
    fn innermost_call(&mut self) -> Option<&mut CallContext> {
        let &at = self.calls.last()?;
        match &mut self.contexts[at] {
            Context::Call(call) => Some(call),
            Context::Look(_) => unreachable!("a call"),
        }
    }

    fn set_reg(&mut self, reg: usize, value: usize) {
        let old = self.regs[reg];
        let owner = self.reg_owner[reg];
        if let Some(call) = self.innermost_call() {
            if owner != call.id {
                let id = call.id;
                call.saved_regs.push((reg, old));
                self.reg_owner[reg] = id;
            }
        }
        self.stack.push(Frame::Reg { reg, old });
        self.regs[reg] = value;
    }

    fn set_cap(&mut self, group: usize, value: Capture) {
        let old = self.caps[group];
        let owner = self.cap_owner[group];
        if let Some(call) = self.innermost_call() {
            if owner != call.id {
                let id = call.id;
                call.saved_caps.push((group, old));
                self.cap_owner[group] = id;
            }
        }
        self.stack.push(Frame::Cap { group, old });
        self.caps[group] = value;
    }

    /// A new PCRE2 frame: one more match call and one more frame held.
    fn enter_frame(&mut self) -> Result<(), PatternError> {
        self.depth += 1;
        self.match_calls += 1;
        if self.depth > self.limits.frames || self.depth > self.limits.depth || self.match_calls > self.limits.calls {
            return Err(PatternError::Invalid);
        }
        Ok(())
    }

    fn push(&mut self, frame: Frame) -> Result<(), PatternError> {
        if frame.counted() {
            self.enter_frame()?;
        }
        self.stack.push(frame);
        Ok(())
    }

    fn pop(&mut self) -> Option<Frame> {
        let frame = self.stack.pop()?;
        self.depth -= frame.frames();
        Some(frame)
    }

    /// Leave the innermost call: the group's earlier open call becomes the innermost of it again.
    fn leave_call(&mut self) -> Box<CallContext> {
        let Some(Context::Call(context)) = self.contexts.pop() else { unreachable!("a call") };
        self.calls.pop();
        self.open_call[context.group] = context.outer_at;
        context
    }

    fn resume_call(&mut self, context: Box<CallContext>) {
        self.open_call[context.group] = Some(context.at);
        self.contexts.push(Context::Call(context));
        self.calls.push(self.contexts.len() - 1);
    }

    fn undo(&mut self, frame: Frame) {
        match frame {
            Frame::Cap { group, old } => self.caps[group] = old,
            Frame::Reg { reg, old } => self.regs[reg] = old,
            Frame::Keep { old } => self.keep = old,
            Frame::MarkSet { old } => self.mark = old,
            Frame::CallEnter => {
                self.leave_call();
            }
            Frame::Look { limit, .. } => {
                self.contexts.pop();
                self.restore_limit(limit);
            }
            Frame::CallReturn(context) => self.resume_call(context),
            Frame::LookLeft(frame) => self.contexts.push(Context::Look(frame)),
            _ => {}
        }
    }

    /// Undo everything above stack height `height`.
    fn unwind_to(&mut self, height: usize) {
        while self.stack.len() > height {
            let frame = self.pop().expect("a frame");
            self.undo(frame);
        }
    }

    /// An atomic cut: drop the choices above `height`, keeping the changes to undo. With `hold`
    /// PCRE2 keeps the frames inside on its heap (an atomic group or a positive assertion that
    /// matched); otherwise it lets go of them.
    fn cut(&mut self, height: usize, hold: bool) {
        let mut write = height;
        let mut frames = 0;
        for read in height..self.stack.len() {
            frames += self.stack[read].frames();
            if self.stack[read].kept_by_cut() {
                self.stack.swap(write, read);
                write += 1;
            }
        }
        self.stack.truncate(write);
        if hold && frames > 0 {
            self.stack.push(Frame::Held(frames));
        } else {
            self.depth -= frames;
        }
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

    /// Back from a subroutine call: the captures and registers it changed go back to their values
    /// when it began (the first saved of each, so the saves are undone last first), and matching
    /// goes on after the call. Each value put back is a step.
    fn return_from_call(&mut self) -> Result<usize, PatternError> {
        let context = self.leave_call();
        self.spend(context.saved_caps.len() + context.saved_regs.len())?;
        for &(group, old) in context.saved_caps.iter().rev() {
            if self.caps[group] != old {
                self.stack.push(Frame::Cap { group, old: self.caps[group] });
                self.caps[group] = old;
            }
        }
        for &(reg, old) in context.saved_regs.iter().rev() {
            if self.regs[reg] != old {
                self.stack.push(Frame::Reg { reg, old: self.regs[reg] });
                self.regs[reg] = old;
            }
        }
        let ret = context.ret;
        self.stack.push(Frame::CallReturn(context));
        Ok(ret)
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
            // A negative assertion whose body matched is false. As a condition it chooses the
            // second branch and keeps what its body captured (Excel: REGEXEXTRACT("ab",
            // "(?(?!(a))x|\1b)") is "ab").
            return match cond_else {
                Some(no) => {
                    self.cut(at, false);
                    self.contexts.pop();
                    Flow::Resume(no, saved)
                }
                None => {
                    self.unwind_to(at);
                    Flow::Fail
                }
            };
        }
        if atomic || accept {
            // A positive assertion that is not a condition keeps its frames (Excel: with 400 empty
            // groups after them, REPT("(?=a?)a",2900) is #VALUE!).
            self.cut(at, !accept && cond_else.is_none());
            self.contexts.pop();
        } else {
            self.contexts.pop();
            self.stack.push(Frame::LookLeft(at));
        }
        Flow::Resume(end, saved)
    }

    /// One attempt to match from `start`. However it ends, the whole text is the text again.
    pub(super) fn run_at(&mut self, start: usize) -> Result<Outcome, PatternError> {
        let outcome = self.attempt(start);
        self.text = self.full;
        outcome
    }

    fn attempt(&mut self, start: usize) -> Result<Outcome, PatternError> {
        self.text = self.full;
        self.caps.fill(None);
        self.regs.fill(0);
        self.keep = start;
        self.mark = None;
        self.stack.clear();
        self.contexts.clear();
        self.calls.clear();
        self.open_call.fill(None);
        // The frame pcre2_match starts with.
        self.depth = 0;
        self.match_calls = 0;
        self.enter_frame()?;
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
                Inst::Run { single, min, max, greedy, possessive, class } => {
                    if *greedy {
                        let count = self.run_length(pc, single, pos, *max)?;
                        if count < *min {
                            failed = true;
                        } else {
                            if !possessive && count > *min {
                                self.push(Frame::Greedy { pc: pc + 1, start: pos, min: *min, current: count })?;
                            } else if !possessive && *class {
                                self.push(Frame::Depth)?;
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
                            if !possessive && max.is_none_or(|max| count < max) {
                                self.push(Frame::Lazy { pc: pc + 1, start: pos, max: *max, current: count, single: pc })?;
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
                Inst::Frame => {
                    self.push(Frame::Depth)?;
                    pc += 1;
                }
                Inst::Open(group) => {
                    self.set_reg(*group, pos);
                    pc += 1;
                }
                Inst::Close(group) => {
                    if matches!(self.contexts.last(), Some(Context::Call(call)) if call.group == *group) {
                        pc = self.return_from_call()?;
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
                Inst::Loop { reg, min, max, greedy, body, exit, frames } => {
                    // An iteration past the minimum is a frame of its own in PCRE2 (the BRAZERO or
                    // KETRMAX that tries it); a lazy loop holds one for the rest of the pattern.
                    let count = self.regs[*reg] as u32;
                    if count < *min {
                        pc = *body;
                    } else if *max == Some(count) {
                        pc = *exit;
                    } else if *greedy {
                        self.stack.push(Frame::Choice { pc: *exit, pos, alternative: None });
                        if *frames {
                            self.push(Frame::Depth)?;
                        }
                        pc = *body;
                    } else {
                        self.stack.push(Frame::Choice { pc: *body, pos, alternative: None });
                        if *frames {
                            self.push(Frame::Depth)?;
                        }
                        pc = *exit;
                    }
                }
                Inst::LoopBody(reg) => {
                    self.set_reg(reg + 1, pos);
                    pc += 1;
                }
                Inst::LoopEnd { reg, test, min, unbounded } => {
                    let count = self.regs[*reg];
                    if *unbounded && count + 1 >= *min as usize && pos == self.regs[reg + 1] {
                        // An iteration that matched nothing ends an unbounded loop once the least number is reached: no
                        // other is tried, though it might match more now that a group is set (PCRE2 10.45: `(\1a|)+`
                        // matches nothing at the start of "a").
                        pc += 1;
                    } else {
                        self.set_reg(*reg, count + 1);
                        pc = *test;
                    }
                }
                Inst::AtomicStart(reg) => {
                    // The stack with the register's own frame on it. A call has registers of its own: a possessive repeat of
                    // one holds all it took (Excel: REGEXTEST("aabbcb","a(\w(?1)?+)b") is FALSE).
                    self.set_reg(*reg, self.stack.len() + 1);
                    pc += 1;
                }
                Inst::AtomicEnd { reg, hold } => {
                    self.cut(self.regs[*reg], *hold);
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
                    let from = self.regs[*reg].min(pos);
                    self.spend(pos - from)?;
                    if unicode::is_script_run(&self.full[from..pos]) {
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
                            // The group's text is read from the whole text: inside a substring
                            // scan it may lie past the scanned part (Excel: REGEXEXTRACT("aa",
                            // "(a)(a)(*scs:(1)\2)") is "aa").
                            let length = to.saturating_sub(from);
                            self.spend(length)?;
                            let same = self.text.get(pos..pos + length).is_some_and(|actual| {
                                actual.iter().zip(&self.full[from..to]).all(|(&a, &b)| {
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
                    // A call of a group at the place where its innermost open call began is
                    // PCRE2's recursion loop error (Excel: REGEXTEST("a","(?R)") and
                    // REGEXTEST("aab","^((?1)?a)b") are #VALUE!). PCRE2's frames bound how deep
                    // calls nest.
                    let group = *group;
                    let outer_at = self.open_call[group];
                    if outer_at == Some(pos) {
                        return Err(PatternError::Invalid);
                    }
                    self.next_call += 1;
                    let context = CallContext {
                        group,
                        ret: pc + 1,
                        at: pos,
                        outer_at,
                        id: self.next_call,
                        saved_caps: Vec::new(),
                        saved_regs: Vec::new(),
                    };
                    self.stack.push(Frame::CallEnter);
                    self.resume_call(Box::new(context));
                    pc = self.prog.group_start[group];
                }
                Inst::IfGroup { groups, no } => {
                    pc = if groups.iter().any(|&group| self.caps[group].is_some()) { pc + 1 } else { *no };
                }
                Inst::IfRecursion { groups, no } => {
                    let call = self.innermost_call().map(|call| call.group);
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
                        Some(Context::Call(_)) => pc = self.return_from_call()?,
                        Some(&Context::Look(at)) => {
                            let (negate, _, cond_else, _, saved) = self.look_frame(at);
                            if negate {
                                // A negative assertion that accepts is false; as a condition its
                                // captures stay.
                                match cond_else {
                                    Some(no) => {
                                        self.cut(at, false);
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
                    self.push(Frame::Verb { kind, pos })?;
                    pc += 1;
                }
                Inst::SkipTo(name) => {
                    let name = self.name_index(name);
                    self.push(Frame::SkipTo { name, pos })?;
                    pc += 1;
                }
                Inst::Mark(name) => {
                    let name = self.name_index(name);
                    self.stack.push(Frame::MarkSet { old: self.mark });
                    self.mark = Some(name);
                    self.push(Frame::Mark { name, pos })?;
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
                        pc = self.return_from_call()?;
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
            let Some(frame) = self.pop() else { return Ok(Flow::Done(Outcome::NoMatch)) };
            match frame {
                Frame::Choice { pc, pos, .. } => return Ok(Flow::Resume(pc, pos)),
                Frame::Greedy { pc, start, min, current } => {
                    let current = current - 1;
                    if current > min {
                        self.push(Frame::Greedy { pc, start, min, current })?;
                    }
                    return Ok(Flow::Resume(pc, start + current));
                }
                Frame::Lazy { pc, start, max, current, single } => {
                    let Inst::Run { single: test, .. } = &self.prog.insts[single] else { unreachable!() };
                    self.spend(1)?;
                    if self.single_matches(test, start + current) {
                        let current = current + 1;
                        if max.is_none_or(|max| current < max) {
                            self.push(Frame::Lazy { pc, start, max, current, single })?;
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
                        let frame = self.pop().expect("the call's frame");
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
            let Some(frame) = self.pop() else { return Flow::Done(Outcome::Prune) };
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
                    self.leave_call();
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
    // Flags pair from the start of their run, also where the cluster begins inside it (GB12 and GB13; Excel
    // 16.0.20729, docs/reviews/smart-fuzzer/flag-pairs.md).
    let mut regional = if prev == Gcb::RegionalIndicator {
        1 + text[..pos].iter().rev().take_while(|ch| unicode::grapheme_break(**ch) == Gcb::RegionalIndicator).count()
    } else {
        0
    };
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
            (_, Gcb::Extend | Gcb::Zwj | Gcb::SpacingMark) => true,
            // A number sign takes the digit or letter after it, but no symbol or emoji: U+0600 and © are two (Excel
            // 16.0.20729, docs/reviews/smart-fuzzer/prepend-symbol.md).
            (Gcb::Prepend, _) => !unicode::is_extended_pictographic(ch),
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
