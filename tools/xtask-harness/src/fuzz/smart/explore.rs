//! Finding the cases worth Excel's time, on our side alone. Thousands of calls are made and each is known by
//! what it reached in our code and what kind of answer it gave. A behaviour is settled only when Excel has
//! agreed on a case that shows it. The cases that show something unsettled are the ones to ask.

use super::case::Case;
use super::make::{Maker, a_number, at_mut, halfway};
use super::traits::{Traits, move_to_life, two_kinds};
use crate::fuzz::rng::{Rng, hex_f64, parse_hex_bits};
use crate::fuzz::spec_gen::validate_generated_args;
use crate::fuzz::steer::{classify_outcome, evaluate_traced};
use calc_verdict::WitnessInvocation;
use smart_fuzz::{Arms, Corpus, Observation, cover, hash64};
use std::collections::{BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// What one call did in our code.
pub struct Seen {
    pub answer: String,
    pub behaviours: Vec<u64>,
    pub seconds: f64,
}

/// The call our own code is at, for [`watch`].
static AT: Mutex<Option<(Instant, Case)>> = Mutex::new(None);

fn at(now: Option<(Instant, Case)>) {
    *AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = now;
}

/// Ends the program with the call shown when our own code is at one call for longer than `limit`: a loop
/// without an end would otherwise hold a run for ever, and nothing would say where.
pub fn watch(limit: Duration) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(limit / 4);
            let now = AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
            if let Some((_, case)) = now.filter(|(since, _)| since.elapsed() > limit) {
                eprintln!("our own code did not end this call within {} s: {}", limit.as_secs(), case.shown());
                std::process::exit(3);
            }
        }
    });
}

/// A named aggregate or a branch selecting a range requires the actual formula on a sheet.
pub fn look(case: &Case, context: &WitnessInvocation) -> Seen {
    let started = Instant::now();
    at(Some((started, case.clone())));
    cover::clear();
    let answer = catch_unwind(AssertUnwindSafe(|| match case.function.as_str() {
        function if super::named::position(function).is_some() || super::named::sheet_reader(function) || case.has_branch() || case.has_total() => {
            super::named::look(case, context)
        }
        _ => evaluate_traced(&case.function, &case.args, context).0,
    }))
        .unwrap_or_else(|panic| {
            let text = panic.downcast_ref::<String>().map(String::as_str);
            format!("fault:PANIC {}", text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or(""))
        });
    let seconds = started.elapsed().as_secs_f64();
    let mut behaviours = cover::reached();
    at(None);
    let mut mark = |what: &str| behaviours.push(1 << 63 | hash64(what.as_bytes()) >> 1);
    mark(classify_outcome(&answer).as_ref());
    // Two things our own code sees only on a sheet: that nothing stands between two commas, and where a range ends.
    for (i, _) in case.args.iter().enumerate().filter(|(i, arg)| arg.is_null() && case.typed >> i & 1 == 1) {
        mark(&format!("argument {i} is left out"));
    }
    if case.edge {
        let shape = |arg: &serde_json::Value| super::case::rows(arg).map(|rows| (rows.len() > 1, rows.first().is_some_and(|row| row.len() > 1)));
        mark(&format!("at the edge {:?}", case.args.iter().map(shape).collect::<Vec<_>>()));
    }
    Seen { answer, behaviours, seconds }
}

/// Whether an answer spills over more cells than are read back from Excel (64 rows or columns) or worth its time.
fn too_large(answer: &str) -> bool {
    let size = |rest: &str| -> Option<(usize, usize)> {
        let (rows, rest) = rest.split_once(",\"columns\":")?;
        Some((rows.parse().ok()?, rest.split_once(',')?.0.parse().ok()?))
    };
    let shape = answer.strip_prefix("array:{\"array\":{\"rows\":").and_then(size);
    shape.is_some_and(|(rows, columns)| super::case::too_many_cells(rows, columns))
}

/// A case to ask, with the arm that made it.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub case: Case,
    pub arm: String,
    /// The unsettled places in our code and kinds of answer it showed first.
    pub new: usize,
    /// The same for what the function's traits add.
    pub marks: usize,
    pub seconds: f64,
}

pub struct Explorer<'a> {
    pub maker: Maker<'a>,
    pub context: &'a WitnessInvocation,
    /// What makes the function hard.
    pub traits: Traits,
    /// What Excel has agreed on.
    settled: Corpus<Case>,
    /// The same and everything seen since, asked or not.
    seen: Corpus<Case>,
    /// What the traits add, apart: it is so much more that it would push out what the code shows.
    marks_settled: Corpus<()>,
    marks_seen: Corpus<()>,
    waiting: VecDeque<Candidate>,
    asked: BTreeSet<u64>,
    rng: Rng,
    picks: smart_fuzz::Rng,
    /// Calls our own code failed on: a panic or a fault, with the answer. They need no Excel.
    pub faults: Vec<(Candidate, String)>,
    /// The call that kept our own code busy longest.
    pub slowest: Option<Candidate>,
}

/// How long one round of making and running cases may take. BESSELJ with an order in the thousands takes our
/// code seconds; four thousand such calls would take the hour of a whole run.
const ROUND: Duration = Duration::from_secs(15);

impl<'a> Explorer<'a> {
    pub fn new(maker: Maker<'a>, context: &'a WitnessInvocation, seed: u64) -> Self {
        let function = maker.spec.function.clone();
        Self {
            traits: Traits::of(&maker.spec.merged, context),
            maker,
            context,
            settled: Corpus::default(),
            seen: Corpus::default(),
            marks_settled: Corpus::default(),
            marks_seen: Corpus::default(),
            waiting: VecDeque::new(),
            asked: BTreeSet::new(),
            rng: Rng::from_seed_and_tag(seed, &function),
            picks: smart_fuzz::Rng::tagged(seed, &function),
            faults: Vec::new(),
            slowest: None,
        }
    }

    /// Settles what `case` shows: Excel agrees on it. How many of its behaviours were not settled before.
    pub fn settle(&mut self, case: &Case) -> usize {
        let seen = look(case, self.context);
        let marks = self.traits.marks(&self.maker.spec.merged, case, &seen.answer);
        self.asked.insert(case.key());
        self.seen.offer(case.clone(), seen.behaviours.clone());
        self.marks_seen.offer((), marks.clone());
        self.settled.offer(case.clone(), seen.behaviours) + self.marks_settled.offer((), marks)
    }

    /// The ways to make a case: the maker's, and those of the function's traits.
    fn arms(&self) -> BTreeSet<String> {
        let (mut out, function) = (BTreeSet::from_iter(self.maker.arms()), &self.maker.spec.function);
        if self.traits.numerics && self.maker.spec.merged.args.iter().any(super::traits::takes_figures) {
            out.insert(format!("alive/plain/{function}"));
        }
        if self.traits.combinations {
            out.insert(format!("pair/kinds/{function}"));
        }
        out
    }

    /// The behaviours settled and those seen.
    pub fn behaviours(&self) -> (usize, usize) {
        (self.settled.behaviours() + self.marks_settled.behaviours(), self.seen.behaviours() + self.marks_seen.behaviours())
    }

    fn sound(&self, case: &Case) -> bool {
        let spec = &self.maker.spec.merged;
        // A call that is never sent is not looked at either: VDB over 1E+16 periods keeps our own code busy too.
        !case.asks_for_large_array()
            && !crate::fuzz::known::excel_hang_risk(&case.function, &case.args)
            && !crate::fuzz::known::asked_as_sets(&case.function, &case.args)
            && super::named::operand(case).is_ok()
            && (!(case.has_branch() || super::named::sheet_reader(&case.function)) || case.alone().is_ok())
            && validate_generated_args(&case.args, spec.min_arity, spec.max_arity, spec.groups).is_ok()
            && case.args.iter().zip(&spec.args).enumerate().all(|(i, (value, arg))| {
                let left_out = value.is_null() && case.typed >> i & 1 == 1;
                left_out || !arg.is_reference_only() || value.get("range").is_some() || value.is_null() && arg.optional
            })
    }

    // The everyday sample, neighbours of differences and both sides of
    // a border can be chosen even if they never entered the waiting list.
    fn fits(&self, case: &Case) -> bool {
        self.sound(case) && !too_large(&look(case, self.context).answer)
    }

    /// Runs a case and queues it when it shows something new; how much it showed.
    fn run(&mut self, case: Case, arm: &str) -> usize {
        if !self.sound(&case) || self.asked.contains(&case.key()) {
            return 0;
        }
        let seen = look(&case, self.context);
        let candidate = Candidate { case: case.clone(), arm: arm.to_owned(), new: 0, marks: 0, seconds: seen.seconds };
        if self.slowest.as_ref().is_none_or(|slowest| slowest.seconds < candidate.seconds) {
            self.slowest = Some(candidate.clone());
        }
        if too_large(&seen.answer) {
            // A smaller case may show the same and can be asked, so this one takes nothing from it.
            return 0;
        }
        if seen.answer.starts_with("fault:") {
            let new = self.seen.offer(case, seen.behaviours);
            if new > 0 {
                self.faults.push((candidate, seen.answer));
            }
            return 0;
        }
        let marks = self.marks_seen.offer((), self.traits.marks(&self.maker.spec.merged, &case, &seen.answer));
        let new = self.seen.offer(case, seen.behaviours);
        if new + marks > 0 {
            self.waiting.push_back(Candidate { new, marks, ..candidate });
        }
        new + marks.div_ceil(8)
    }

    /// A case made the way `arm` says. Of the everyday ones that only answer with an error few are taken: people
    /// have those in their workbooks too, but not often.
    fn made(&mut self, arm: &str, kept: Option<&Case>) -> Option<Case> {
        let way = arm.split('/').next().unwrap_or_default();
        if way == "alive" || way == "pair" {
            let everyday = arm.replacen(&arm[..arm.rfind('/')?], "ordinary/plain", 1);
            let mut case = match kept {
                Some(kept) if self.rng.chance(0.3) => kept.clone(),
                _ => self.made(&everyday, None)?,
            };
            if way == "pair" {
                two_kinds(&self.maker.spec.merged, &mut case, &mut self.rng);
            } else {
                move_to_life(&self.maker.spec.merged, &mut case, self.context, &mut self.rng);
            }
            return Some(case);
        }
        let mut case = self.maker.make(arm, kept, &mut self.rng)?;
        for _ in 0..5 {
            if !arm.starts_with("ordinary/") || self.rng.chance(0.15) || !look(&case, self.context).answer.starts_with("error:") {
                break;
            }
            case = self.maker.make(arm, kept, &mut self.rng)?;
        }
        Some(case)
    }

    /// Makes and runs up to `count` cases within [`ROUND`], shared among the arms by what they have been worth.
    pub fn explore(&mut self, count: usize, arms: &mut Arms) {
        let declared = self.arms();
        for arm in &declared {
            arms.declare(arm);
        }
        let (began, mut done) = (Instant::now(), 0);
        for (arm, share) in arms.next(count) {
            let (started, mut new) = (Instant::now(), 0);
            // Each arm has its part of the time, so that slow cases of one leave the others theirs.
            let until = began + ROUND.mul_f64((done + share) as f64 / count.max(1) as f64);
            done += share;
            if arm.starts_with("border/") {
                // A border takes some sixty calls to close in on.
                for _ in 0..share.div_ceil(60) {
                    if Instant::now() > until {
                        break;
                    }
                    new += self.border(&arm);
                }
            } else {
                let mut kept = None;
                // A number takes some twenty calls to be moved to where the answer moves.
                for i in 0..if arm.starts_with("alive/") { share.div_ceil(20) } else { share } {
                    if Instant::now() > until {
                        break;
                    }
                    if i % 8 == 0 {
                        kept = self.seen.pick(&mut self.picks).cloned();
                    }
                    if let Some(case) = self.made(&arm, kept.as_ref()) {
                        new += self.run(case, &arm);
                    }
                }
            }
            let seconds = started.elapsed().as_secs_f64();
            arms.observe(&arm, Observation { cases: share as u64, findings: 0, behaviours: new as u64, seconds });
        }
    }

    /// Takes a kept case and a number far from one of its numbers that leads our code another way, and halves
    /// the gap until the two are neighbours. Both sides are worth asking: if Excel's border lies elsewhere,
    /// one of them differs.
    fn border(&mut self, arm: &str) -> usize {
        let Some(kept) = self.seen.pick(&mut self.picks).cloned() else { return 0 };
        let mut args = kept.args.clone();
        let Some(place) = a_number(&args, &mut self.rng) else { return 0 };
        let from = f64::from_bits(parse_hex_bits(at_mut(&mut args, place)).unwrap_or(0));
        let far = match self.rng.gen_range(5) {
            0 => -from,
            1 => from * *self.rng.pick(&[2.0, 10.0, 1e3, 1e6, 0.5, 0.1, 1e-3]),
            2 => from + *self.rng.pick(&[1.0, -1.0, 0.5, -0.5, 10.0, -10.0]),
            3 => 0.0,
            _ => self.rng.log_uniform(-30, 60, true),
        };
        let with = |value: f64| {
            let mut case = kept.clone();
            *at_mut(&mut case.args, place) = hex_f64(value);
            case
        };
        // Which places were reached, not how often: a loop that runs once more is no border.
        let route = |explorer: &Self, value: f64| {
            let case = with(value);
            let places = explorer.sound(&case).then(|| look(&case, explorer.context).behaviours);
            places.map(|b| b.into_iter().map(|b| if b >> 63 == 1 { b } else { cover::place(b) }).collect::<Vec<_>>())
        };
        let (Some(here), Some(there)) = (route(self, from), route(self, far)) else { return 0 };
        if here == there {
            return 0;
        }
        let (mut near, mut past) = (from, far);
        while let Some(middle) = halfway(near, past) {
            match route(self, middle) {
                Some(found) if found == here => near = middle,
                Some(_) => past = middle,
                None => break,
            }
        }
        let mut new = 0;
        for value in [near, past] {
            let case = with(value);
            if self.asked.contains(&case.key()) {
                continue;
            }
            new += self.run(case.clone(), arm);
            // The two sides are asked even when their routes are known: the border itself is what is new.
            if self.waiting.back().is_none_or(|last| last.case != case) && self.fits(&case) {
                self.waiting.push_back(Candidate { case, arm: arm.to_owned(), new: 1, marks: 0, seconds: 0.0 });
            }
        }
        new
    }

    /// A missing switch and an empty cell can mean different things. Spend
    /// two questions on the same inputs only where TRUE and FALSE matter.
    fn switch_pair(&mut self, case: &Case) -> Option<[Case; 2]> {
        use crate::fuzz::hints::HintArgKind;
        let flags: Vec<_> = self.maker.spec.merged.args.iter().take(case.args.len().min(32)).enumerate()
            .filter(|(_, arg)| arg.kind == HintArgKind::Logical)
            .map(|(i, _)| i)
            .collect();
        if case.args.len() < 2 || flags.is_empty() {
            return None;
        }
        let at = *self.rng.pick(&flags);
        let answer = |flag: bool| {
            let mut control = case.clone();
            control.args[at] = flag.into();
            control.typed |= 1 << at;
            self.sound(&control).then(|| look(&control, self.context).answer)
                .filter(|s| !s.starts_with("fault:") && !s.starts_with("error:") && !too_large(s))
        };
        if answer(true)? == answer(false)? {
            return None;
        }
        let mut omitted = case.clone();
        omitted.args[at] = serde_json::Value::Null;
        omitted.typed |= 1 << at;
        let mut blank = omitted.clone();
        blank.typed &= !(1 << at);
        let pair = [omitted, blank];
        pair.iter().all(|c| !self.asked.contains(&c.key()) && self.fits(c)).then_some(pair)
    }

    /// Up to `count` cases to ask: half of them everyday ones, whatever they reach, because a wrong number
    /// can come from code that has been reached a thousand times; the others by what they showed. Where digits
    /// matter, every third everyday case has its numbers where the answer moves with them. What only the traits
    /// call new gets a third of the other half.
    pub fn choose(&mut self, count: usize) -> Vec<Candidate> {
        let mut out: Vec<Candidate> = Vec::with_capacity(count);
        let (mut waiting, mut by_marks): (Vec<Candidate>, Vec<Candidate>) = self.waiting.drain(..).partition(|c| c.new > 0);
        // The everyday among them first, then those that show most.
        waiting.sort_by_key(|c| (!c.case.ordinary(), std::cmp::Reverse(c.new)));
        let function = self.maker.spec.function.clone();
        let everyday = format!("ordinary/plain/{function}");
        let ways = if self.arms().contains(&format!("alive/plain/{function}")) { vec![everyday.clone(), format!("alive/plain/{function}"), everyday] } else { vec![everyday] };
        // Compare some selected ranges with those very cells read directly.
        // Both questions count towards the fresh sample.
        let branch = format!("branch/range/{function}");
        let pairs = super::blocks::reads_selected(&function);
        let mut fresh = Vec::new();
        for attempt in 0..count * 4 {
            if fresh.len() >= count / 2 {
                break;
            }
            let pair = pairs && attempt % 8 == 0 && fresh.len() + 1 < count / 2;
            let arm = if pair { &branch } else { &ways[fresh.len() % ways.len()] };
            if let Some(case) = self.made(arm, None)
                && !self.asked.contains(&case.key())
                && self.fits(&case)
            {
                if attempt % 8 == 1 && fresh.len() + 1 < count / 2 && let Some(variants) = self.switch_pair(&case) {
                    let arm = format!("left-out/switch/{function}");
                    fresh.extend(variants.map(|case| Candidate { case, arm: arm.clone(), new: 0, marks: 0, seconds: 0.0 }));
                    continue;
                }
                if pair {
                    let mut direct = case.clone();
                    for arg in &mut direct.args {
                        if let Some(value) = arg.as_object_mut() {
                            value.remove("via");
                        }
                    }
                    if !self.asked.contains(&direct.key()) && self.fits(&direct) {
                        fresh.push(Candidate { case: direct, arm: branch.clone(), new: 0, marks: 0, seconds: 0.0 });
                    }
                }
                fresh.push(Candidate { case, arm: arm.clone(), new: 0, marks: 0, seconds: 0.0 });
            }
        }
        by_marks.sort_by_key(|c| std::cmp::Reverse(c.marks));
        let room = count - fresh.len();
        let marked = by_marks.len().min((room / 3).max(room.saturating_sub(waiting.len())));
        let later = by_marks.split_off(marked);
        let room = room - marked;
        let mut rest = waiting.into_iter();
        // One in four places goes to the odd ones, so that everyday cases do not hold them back for ever.
        let first: Vec<Candidate> = rest.by_ref().take(room - room / 4).collect();
        let mut rest: Vec<Candidate> = rest.collect();
        let odd = rest.split_off(rest.len().saturating_sub(room / 4));
        for candidate in first.into_iter().chain(odd).chain(by_marks).chain(fresh) {
            if out.len() < count && self.asked.insert(candidate.case.key()) {
                out.push(candidate);
            }
        }
        rest.truncate(2000);
        rest.extend(later.into_iter().take(2000));
        self.waiting = rest.into();
        out
    }

    /// Cases near one that Excel answers differently, to learn how far the difference reaches.
    pub fn near(&mut self, case: &Case, count: usize) -> Vec<Candidate> {
        let arm = format!("change/difference/{}", self.maker.spec.function);
        let mut out = Vec::new();
        for _ in 0..count * 4 {
            if out.len() == count {
                break;
            }
            if let Some(made) = self.maker.make(&arm, Some(case), &mut self.rng)
                && self.fits(&made)
                && self.asked.insert(made.key())
            {
                out.push(Candidate { case: made, arm: arm.clone(), new: 0, marks: 0, seconds: 0.0 });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::too_large;

    #[test]
    fn a_gap_between_labels_makes_both_forms_of_the_switch_worth_asking() {
        use super::*;
        use crate::fuzz::domain::DomainSpec;
        use crate::fuzz::smart::{excel, make::Taught};
        use serde_json::json;

        let context = excel::invocation(&excel::usual_settings());
        let spec = DomainSpec::for_function("TEXTJOIN").unwrap();
        let taught = Taught::new();
        let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
        let mut explorer = Explorer::new(maker, &context, 73);
        let mut case = Case {
            function: "TEXTJOIN".into(),
            args: vec![json!("-"), json!(true), json!({"range":[["North"], [null], ["Box"]]})],
            typed: 1, edge: false,
        };
        let [missing, blank] = explorer.switch_pair(&case).unwrap();
        assert_eq!(missing.alone().unwrap().1, r#"=TEXTJOIN("-",,B1:B3)"#);
        assert_eq!(blank.alone().unwrap().1, r#"=TEXTJOIN("-",B1,C1:C3)"#);
        assert_ne!(missing.key(), blank.key());
        explorer.asked.insert(missing.key());
        assert!(explorer.switch_pair(&case).is_none());
        explorer.asked.clear();
        case.args[2]["range"][1][0] = json!("Red");
        assert!(explorer.switch_pair(&case).is_none());

        let fresh = explorer.choose(128);
        assert!(fresh.len() <= 64);
        assert!(fresh.windows(2).any(|two| {
            let (a, b) = (&two[0], &two[1]);
            a.arm == "left-out/switch/TEXTJOIN" && b.arm == a.arm && a.case.args == b.case.args
                && a.case.args[1].is_null() && a.case.typed == b.case.typed + 2
        }));
    }

    #[test]
    fn a_spill_that_is_not_read_back_is_not_asked() {
        let of = |rows: usize, columns: usize| too_large(&format!(r#"array:{{"array":{{"rows":{rows},"columns":{columns},"cells":[]}}}}"#));
        assert!(!of(64, 20));
        assert!(of(65, 1));
        assert!(!of(1, 64));
        assert!(of(1, 65));
        assert!(of(1, 16384));
        assert!(!too_large("0x3ff0000000000000"));
    }

    #[test]
    fn a_row_and_a_column_at_the_readback_limit() {
        use super::*;
        use crate::fuzz::domain::DomainSpec;
        use crate::fuzz::smart::excel;
        use serde_json::json;

        let context = excel::invocation(&excel::usual_settings());
        for function in ["TOROW", "TOCOL"] {
            let spec = DomainSpec::for_function(function).unwrap();
            let taught = super::super::make::Taught::new();
            let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
            let explorer = Explorer::new(maker, &context, 3);
            for (rows, cols) in [(8, 8), (13, 5)] {
                let arg = json!({"range": vec![vec![hex_f64(1.0); cols]; rows]});
                let case = Case { function: function.into(), args: vec![arg], typed: 0, edge: false };
                assert!(explorer.sound(&case));
                assert_eq!(explorer.fits(&case), rows * cols == 64, "{function} {rows}x{cols}");
            }
        }
    }

    #[test]
    fn the_everyday_sample_includes_the_same_table_with_and_without_a_selection() {
        use super::*;
        use crate::fuzz::domain::DomainSpec;
        use crate::fuzz::smart::{excel, make::Taught};
        let context = excel::invocation(&excel::usual_settings());
        let spec = DomainSpec::for_function("AVERAGE").unwrap();
        let taught = Taught::new();
        let maker = Maker { spec: &spec, designed: &[], constants: Vec::new(), taught: &taught };
        let mut explorer = Explorer::new(maker, &context, 53);
        let sample = explorer.choose(128);
        let mut paired = 0;
        for entries in sample.windows(2) {
            let (direct, selected) = (&entries[0], &entries[1]);
            if direct.arm.starts_with("branch/") && !direct.case.has_branch() {
                let (cells, formula) = direct.case.alone().unwrap();
                let (other, wrapped) = selected.case.alone().unwrap();
                assert!(selected.case.has_branch());
                assert_eq!(cells, other);
                assert_ne!(formula, wrapped);
                paired += 1;
            }
        }
        assert!(paired > 0);
        assert!(sample.len() <= 64);
    }
}
