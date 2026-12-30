//! One visit of one function: what Excel agreed on before is judged again with today's code, new cases are
//! looked for and asked, and each new kind of difference is asked again alone, made simple and recorded.

use super::case::{Case, rows};
use super::excel::{Excel, MOST, Verdict, invocation, judge, ours, ours_alone};
use super::explore::{Candidate, Explorer, look};
use super::make::{Maker, Taught};
use super::shrink::Simpler;
use super::store::{Kept, Record, Store, Visit, shape, sort_of};
use crate::cell_never::never;
use crate::cell_service::{Failure, Reading};
use crate::fuzz::domain::DomainSpec;
use crate::fuzz::known::{WeekStart, week_start};
use serde_json::{Value, json};
use smart_fuzz::{Arms, Finding, Observation, Shrinker, hash64};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

/// The cells one sheet may hold; the service takes 10,000.
const CELLS: usize = 9_000;

/// The cases of a sheet once a deadline has been missed within the hour: a sheet has five seconds, which a PC with
/// other work can use up on a full one.
const FEWER: usize = 32;

/// The cases of a sheet after a second miss, and in the search for the one that kept Excel busy.
const FEW: usize = 16;

/// How much one visit may do.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Calls looked at on our side before each round of questions.
    pub looks: usize,
    /// Questions in a round.
    pub round: usize,
    pub rounds: usize,
    pub excel_seconds: f64,
    /// The kinds of difference that are confirmed and made simple.
    pub findings: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { looks: 4000, round: MOST, rounds: 6, excel_seconds: 60.0, findings: 6 }
    }
}

pub struct Setting<'a> {
    pub spec: &'a DomainSpec,
    pub source: &'a str,
    pub designed: &'a [calc_verdict::generator::Batch],
    pub taught: &'a Taught,
    pub store: &'a Store,
    pub engine: &'a str,
    pub seed: u64,
    pub limits: Limits,
}

/// The calls our own code gives up on that are recorded in one visit.
const FAULTS: usize = 4;

/// So many single questions refused in a row mean that something is wrong with all of them.
const REFUSED: usize = 8;

/// Why a visit, and with it the run, ends early.
#[derive(Debug)]
pub enum Stop {
    /// The service has trouble of its own.
    Service(Failure),
    /// A question kept Excel busy past its deadline or ended it. It is recorded.
    Costly,
    Store(String),
}

/// An answered case: what Excel said, or why it was not read, and what we say.
struct Answered {
    candidate: Candidate,
    excel: Result<Value, String>,
    ours: Value,
}

struct Visitor<'a, 'e> {
    setting: &'a Setting<'a>,
    excel: &'e mut dyn Excel,
    explorer: Explorer<'a>,
    visit: Visit,
    kept: Vec<Kept>,
    /// Differences whose sort and route through our code are in the list already.
    known: BTreeSet<(String, u64)>,
    signatures: BTreeSet<String>,
    /// The patterns of the cases that kept Excel busy or ended it.
    busy: BTreeSet<u64>,
    /// The questions refused one after another.
    refused: usize,
    records: Vec<Record>,
    stop: Option<Stop>,
}

/// A short name for the settings an answer was given under, whatever the time and the Excel build.
fn name_of(settings: &Value) -> String {
    let mut rules = settings["calculation_settings"].clone();
    if let Some(rules) = rules.as_object_mut() {
        rules.retain(|key, _| !key.starts_with("calculation_clock"));
    }
    let culture = rules["user_culture"].as_str().unwrap_or_default().to_owned();
    format!("{culture} {:016x}", hash64(rules.to_string().as_bytes()))
}

/// Why a case is not sent, or None.
pub fn held_back(case: &Case) -> Option<String> {
    if case.asks_for_large_array() {
        return Some("the requested array exceeds the spill limit".to_owned());
    }
    if crate::fuzz::known::excel_hang_risk(&case.function, &case.args) {
        return Some("a pattern that has kept Excel busy".to_owned());
    }
    if week_start(&case.function, &case.args) == WeekStart::Mixed {
        return Some("an answer that depends on the order Excel calculates in".to_owned());
    }
    match case.alone() {
        Ok((cells, formula)) => never(&cells, &formula),
        Err(why) => Some(why),
    }
}

/// The route of a case through our code, whatever the number of turns of its loops.
fn route(case: &Case, context: &calc_verdict::WitnessInvocation) -> u64 {
    let mut places: Vec<u64> = look(case, context).behaviours.into_iter().filter(|b| b >> 63 == 0).map(smart_fuzz::cover::place).collect();
    places.dedup();
    let bytes: Vec<u8> = places.iter().flat_map(|place| place.to_le_bytes()).collect();
    hash64(&bytes)
}

/// The way a case goes through our code with the kinds and sizes of its arguments: numbers by power of ten,
/// texts and ranges by power of two. REPT("a", 3) and REPT("a", 1E9) go the same way and differ in size.
fn pattern(case: &Case, context: &calc_verdict::WitnessInvocation) -> u64 {
    let power = |x: f64| if x == 0.0 { i32::MIN } else { x.abs().log10().floor() as i32 };
    let one = |arg: &Value| {
        let number = crate::fuzz::rng::parse_hex_bits(arg).map(|bits| power(f64::from_bits(bits)));
        (number.unwrap_or(0), if number.is_none() { arg.as_str().map_or(0, str::len).checked_ilog2() } else { None })
    };
    let sizes: Vec<_> = case.args.iter().map(|arg| match rows(arg) {
        Some(rows) => (rows.len().checked_ilog2(), rows.iter().flatten().map(one).max()),
        None => (None, Some(one(arg))),
    }).collect();
    hash64(format!("{} {} {sizes:?}", route(case, context), shape(case)).as_bytes())
}

impl Visitor<'_, '_> {
    /// Whether the case is much like one that kept Excel busy or ended it.
    fn costly(&self, case: &Case) -> bool {
        !self.busy.is_empty() && self.busy.contains(&pattern(case, self.explorer.context))
    }

    /// Asks Excel the cases on sheets of up to [`MOST`]. Answers that could not be got are left out.
    fn ask(&mut self, candidates: Vec<Candidate>) -> Vec<Answered> {
        let mut out = Vec::with_capacity(candidates.len());
        let sendable: Vec<Candidate> = candidates.into_iter().filter(|c| held_back(&c.case).is_none() && !self.costly(&c.case)).collect();
        // Cases that take what an earlier WEEKNUM leaves stand on sheets with none that leaves anything.
        let takes = |c: &Candidate| week_start(&c.case.function, &c.case.args) == WeekStart::Takes;
        let (takers, free): (Vec<_>, Vec<_>) = sendable.into_iter().partition(takes);
        self.ask_sheets(&free, &mut out);
        self.ask_sheets(&takers, &mut out);
        out
    }

    fn ask_sheets(&mut self, mut left: &[Candidate], out: &mut Vec<Answered>) {
        while !left.is_empty() {
            let mut cells = 0;
            let most = match self.excel.misses(None) {
                0 => MOST,
                1 => FEWER,
                _ => FEW,
            };
            let room = left.iter().take(most).take_while(|c| {
                cells += c.case.size();
                cells <= CELLS
            });
            let (part, rest) = left.split_at(room.count().max(1));
            self.ask_part(part, out);
            left = rest;
        }
    }

    fn charge(&mut self, arm: &str, seconds: f64) {
        let way = self.visit.way(arm);
        way.attempts += 1;
        way.excel_seconds += seconds;
    }

    fn alone(&mut self, arm: &str, cells: &serde_json::Map<String, Value>, formula: &str) -> Result<Reading, Failure> {
        let before = self.excel.spent();
        let answer = self.excel.alone(cells, formula);
        self.charge(arm, self.excel.spent() - before);
        answer
    }

    fn ask_part(&mut self, part: &[Candidate], out: &mut Vec<Answered>) {
        if self.stop.is_some() || part.is_empty() {
            return;
        }
        let cases: Vec<Case> = part.iter().map(|c| c.case.clone()).collect();
        let before = self.excel.spent();
        let reply = self.excel.sheet(&cases);
        let share = (self.excel.spent() - before) / part.len() as f64;
        for candidate in part {
            self.charge(&candidate.arm, share);
        }
        match reply {
            Ok(answers) => {
                let ours = ours(&cases, self.excel.settings());
                self.visit.asked += part.len();
                self.refused = 0;
                out.extend(part.iter().zip(answers).zip(ours).map(|((candidate, excel), ours)| Answered {
                    candidate: candidate.clone(),
                    excel,
                    ours,
                }));
            }
            Err(Failure::Deadline(_) | Failure::ExcelEnded(_)) => self.find_costly(part, out),
            Err(why) if why.of_the_service() || self.refused >= REFUSED => {
                self.stop = Some(Stop::Service(why));
            }
            // A question the service bars or cannot take is left out.
            Err(why) if part.len() == 1 => {
                self.visit.unread += 1;
                self.refused += usize::from(!matches!(why, Failure::Unread(_)));
            }
            // One case the service cannot take spoils the sheet: halve it.
            Err(_) => {
                let (first, second) = part.split_at(part.len() / 2);
                self.ask_part(first, out);
                self.ask_part(second, out);
            }
        }
    }

    /// Whether the hour has room for the misses it takes to find which of `cases` cases keeps Excel busy: the question
    /// alone, twice, and before that a small sheet with it.
    fn room_to_search(&self, cases: usize) -> bool {
        self.excel.room(&self.setting.spec.function, if cases > FEW { 3 } else { 2 })
    }

    /// One of these kept Excel busy or ended it, or the machine was slow and none did. An easy question shows whether
    /// it still is. The cases are asked again on small sheets, those our own code was slowest on first, and those of
    /// a small sheet that misses its deadline too are asked alone. A case is recorded when it misses the deadline
    /// twice with an easy question answered in between. The answers of the others count as any do.
    fn find_costly(&mut self, part: &[Candidate], out: &mut Vec<Answered>) {
        if !self.room_to_search(part.len()) {
            self.visit.note = "a sheet kept Excel busy; which case did is for a later visit".to_owned();
            let cases: Vec<Case> = part.iter().map(|c| c.case.clone()).collect();
            let stored = self.setting.store.suspect(&self.setting.spec.function, &cases);
            self.stop = Some(stored.map_or_else(Stop::Store, |()| Stop::Costly));
            return;
        }
        if !self.excel.quick() {
            self.stop = Some(Stop::Service(Failure::Timeout));
            return;
        }
        let mut order = part.to_vec();
        order.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
        if order.len() > FEW {
            for few in order.chunks(FEW) {
                self.ask_part(few, out);
            }
        } else {
            self.ask_alone(order, out);
        }
        if self.stop.is_none() {
            self.visit.note = "a sheet missed its deadline, its cases did not in smaller ones".to_owned();
        }
    }

    fn ask_alone(&mut self, cases: Vec<Candidate>, out: &mut Vec<Answered>) {
        for candidate in cases {
            let Ok((cells, formula)) = candidate.case.alone() else { continue };
            let property = match self.alone(&candidate.arm, &cells, &formula) {
                Ok(reading) => {
                    let ours = ours_alone(&cells, &formula, self.excel.settings());
                    self.visit.asked += 1;
                    out.push(Answered { candidate, excel: Ok(reading.answer), ours });
                    continue;
                }
                Err(Failure::Deadline(_)) => {
                    let again = candidate.case.alone_at(7);
                    if !self.excel.quick() || !again.is_ok_and(|(cells, formula)| matches!(self.alone(&candidate.arm, &cells, &formula), Err(Failure::Deadline(_)))) {
                        self.stop = Some(Stop::Service(Failure::Timeout));
                        return;
                    }
                    "Excel answers in time"
                }
                Err(Failure::ExcelEnded(_)) => "Excel stays alive",
                Err(why) if why.of_the_service() => {
                    self.stop = Some(Stop::Service(why));
                    return;
                }
                Err(_) => {
                    self.visit.unread += 1;
                    continue;
                }
            };
            let ours = ours_alone(&cells, &formula, self.excel.settings());
            self.record(&candidate, &candidate.case, property, json!({"value": "none", "spill": null}), ours, Verdict::Fault);
            self.stop = Some(Stop::Costly);
            return;
        }
    }

    /// Asks again the cases of an earlier sheet that kept Excel busy, if the hour has room for the search.
    fn look_into_suspects(&mut self) -> Vec<Answered> {
        let (store, function) = (self.setting.store, &self.setting.spec.function);
        let suspects = store.suspects(function).into_iter().filter(|case| held_back(case).is_none());
        let part: Vec<Candidate> = suspects.map(|case| Candidate { case, arm: "suspect".to_owned(), new: 0, marks: 0, seconds: 0.0 }).collect();
        let mut out = Vec::new();
        if !self.room_to_search(part.len()) {
            return out;
        }
        // A search that runs out of room writes down the few that are left.
        store.clear_suspects(function);
        if !part.is_empty() {
            self.find_costly(&part, &mut out);
        }
        if matches!(self.stop, Some(Stop::Service(_))) {
            let cases: Vec<Case> = part.into_iter().map(|c| c.case).collect();
            if let Err(why) = store.suspect(function, &cases) {
                self.stop = Some(Stop::Store(why));
            }
        }
        out
    }

    fn record(&mut self, from: &Candidate, case: &Case, property: &str, excel: Value, ours: Value, verdict: Verdict) {
        let (cells, formula) = case.alone().unwrap_or_default();
        let sort = if verdict == Verdict::Fault && property != "same answer as Excel" {
            property.to_owned()
        } else {
            sort_of(&excel, &ours, verdict)
        };
        let signature = format!("{}: {sort} ({})", case.function, shape(case));
        if !self.signatures.insert(signature.clone()) {
            return;
        }
        let settings = self.excel.settings().clone();
        let text = |key: &str| settings["calculation_settings"][key].as_str().map(str::to_owned);
        let separators = ["international_decimal_separator", "international_thousands_separator"].map(|key| text(key).unwrap_or_default());
        self.records.push(Record {
            finding: Finding {
                format: smart_fuzz::finding::FORMAT.to_owned(),
                fuzzer: "functions".to_owned(),
                property: property.to_owned(),
                signature,
                case: case.shown(),
                detail: format!("Excel: {}; ours: {}", crate::cell_ask::shown(&excel), crate::cell_ask::shown(&ours)),
                engine: self.setting.engine.to_owned(),
                seed: self.setting.seed,
                arm: from.arm.clone(),
                bead: None,
                excel_build: settings["excel_build"].as_str().filter(|build| !build.is_empty()).map(str::to_owned),
                locale: text("user_culture"),
                separators: Some(separators.join(" and ")),
            },
            function: case.function.clone(),
            call: case.clone(),
            cells,
            formula,
            excel,
            ours,
            settings,
            ordinary: case.ordinary(),
            found: crate::accept::utc_now(),
        });
    }

    /// Judges the kept answers with today's code. Those that still agree settle what they show.
    fn recall(&mut self) -> Vec<Answered> {
        let settings = name_of(self.excel.settings());
        let kept = std::mem::take(&mut self.kept);
        let mut changed = Vec::new();
        // An answer given under other settings says nothing about these.
        let (same, other): (Vec<Kept>, Vec<Kept>) = kept.into_iter().partition(|k| k.settings == settings);
        self.kept = other;
        for part in same.chunks(MOST) {
            let cases: Vec<Case> = part.iter().map(|k| k.case.clone()).collect();
            for (kept, ours) in part.iter().zip(ours(&cases, self.excel.settings())) {
                if judge(&kept.excel, &ours) == Verdict::Same {
                    if self.explorer.settle(&kept.case) > 0 {
                        self.kept.push(kept.clone());
                    }
                } else {
                    let arm = format!("kept/answer/{}", kept.case.function);
                    let candidate = Candidate { case: kept.case.clone(), arm, new: 0, marks: 0, seconds: 0.0 };
                    changed.push(Answered { candidate, excel: Ok(kept.excel.clone()), ours });
                }
            }
        }
        changed
    }

    /// Sorts answered cases; those that differ in a way not known come back, with their sort and route.
    fn sort(&mut self, answered: Vec<Answered>, arms: &mut Arms, seconds: f64) -> Vec<(Answered, Verdict, (String, u64))> {
        let mut new = Vec::new();
        let mut worth: BTreeMap<String, Observation> = BTreeMap::new();
        let share = seconds / answered.len().max(1) as f64;
        for answer in answered {
            let arm = &answer.candidate.arm;
            if !arm.starts_with("kept/") {
                self.visit.way(arm).asked += 1;
            }
            let entry = worth.entry(arm.clone()).or_default();
            entry.cases += 1;
            entry.seconds += share;
            let Ok(excel) = &answer.excel else {
                self.visit.unread += 1;
                continue;
            };
            let verdict = judge(excel, &answer.ours);
            match verdict {
                Verdict::Same => {
                    self.visit.agreed += 1;
                    let case = &answer.candidate.case;
                    let gained = self.explorer.settle(case);
                    if gained > 0 {
                        // Suspects precede the visit's baseline, like recalled answers.
                        if arm != "suspect" {
                            self.visit.way(arm).gained += gained;
                        }
                        let settings = name_of(self.excel.settings());
                        self.kept.push(Kept { case: case.clone(), excel: excel.clone(), settings });
                    }
                    continue;
                }
                Verdict::LastBits => self.visit.last_bits += 1,
                _ => self.visit.differed += 1,
            }
            let key = (sort_of(excel, &answer.ours, verdict), route(&answer.candidate.case, self.explorer.context));
            if self.known.insert(key.clone()) {
                // What people meet counts most, last bits least.
                entry.findings += match (verdict, answer.candidate.case.ordinary()) {
                    (Verdict::LastBits | Verdict::Close, _) => 1,
                    (_, false) => 2,
                    (_, true) => 8,
                };
                new.push((answer, verdict, key));
            }
        }
        for (arm, observed) in worth {
            if arms_know(&arm) {
                arms.observe(&arm, observed);
            }
        }
        new
    }

    /// Asks the case alone, and when Excel still says otherwise makes it as simple as it gets and records it.
    fn confirm(&mut self, answered: &Answered, verdict: Verdict, sort: &str) {
        let fails = |excel: &Value, ours: &Value| sort_of(excel, ours, judge(excel, ours)) == sort;
        let mut shrinker = Shrinker::new(Simpler { spec: &self.setting.spec.merged }, answered.candidate.case.clone());
        let started = self.excel.spent();
        for _ in 0..40 {
            if self.excel.spent() - started > self.setting.limits.excel_seconds / 3.0 {
                break;
            }
            let proposed = shrinker.propose(64);
            if proposed.is_empty() {
                break;
            }
            let candidates = proposed.iter().map(|(_, case)| Candidate { case: case.clone(), ..answered.candidate.clone() });
            let before = self.visit.asked;
            let answers = self.ask(candidates.collect());
            self.visit.cuts += self.visit.asked - before;
            self.visit.asked = before;
            let verdicts: Vec<(u64, smart_fuzz::Verdict)> = proposed
                .iter()
                .map(|(ticket, case)| {
                    let answer = answers.iter().find(|a| a.candidate.case == *case);
                    let fails = answer.is_some_and(|a| a.excel.as_ref().is_ok_and(|excel| fails(excel, &a.ours)));
                    (*ticket, if fails { smart_fuzz::Verdict::Fails } else { smart_fuzz::Verdict::Passes })
                })
                .collect();
            shrinker.answer(&verdicts);
            if self.stop.is_some() {
                break;
            }
        }
        // The simple case alone, and the case it came from when the simple one agrees after all.
        for case in [shrinker.into_best(), answered.candidate.case.clone()] {
            let Ok((cells, formula)) = case.alone() else { continue };
            let reading = match self.alone(&answered.candidate.arm, &cells, &formula) {
                Ok(reading) => reading,
                Err(why) if why.of_the_service() => {
                    self.stop.get_or_insert(Stop::Service(why));
                    return;
                }
                Err(_) => continue,
            };
            let ours = ours_alone(&cells, &formula, self.excel.settings());
            let now = judge(&reading.answer, &ours);
            if now != Verdict::Same {
                self.record(&answered.candidate, &case, "same answer as Excel", reading.answer, ours, now.max(verdict.min(now)));
                return;
            }
        }
        self.visit.note = format!("{sort}: agreed when asked alone");
    }
}

/// Only the arms that make cases are rated.
fn arms_know(arm: &str) -> bool {
    arm != "suspect" && !arm.starts_with("kept/") && !arm.starts_with("change/difference/")
}

/// Visits one function. What it found is stored; the counts come back, with the reason when the run is to end.
pub fn visit(setting: &Setting, excel: &mut dyn Excel, arms: &mut Arms) -> (Visit, Option<Stop>) {
    let (started, spent) = (Instant::now(), excel.spent());
    let function = setting.spec.function.clone();
    let context = invocation(excel.settings());
    let maker = Maker { spec: setting.spec, designed: setting.designed, constants: super::make::constants(setting.source), taught: setting.taught };
    let records: Vec<Record> = setting.store.findings().into_iter().filter(|r| r.function == function).collect();
    // The finding's own sort and route, so that a visit does not take it up again.
    let known = records.iter().map(|r| {
        let verdict = judge(&r.excel, &r.ours);
        (sort_of(&r.excel, &r.ours, verdict), route(&r.call, &context))
    });
    let busy = records.iter().filter(|r| r.finding.property.starts_with("Excel ")).map(|r| pattern(&r.call, &context));
    let mut visitor = Visitor {
        busy: busy.collect(),
        refused: 0,
        known: known.collect(),
        signatures: records.iter().map(|r| r.finding.signature.clone()).collect(),
        explorer: Explorer::new(maker, &context, setting.seed),
        setting,
        excel,
        visit: Visit {
            function: function.clone(),
            at: crate::accept::utc_now(),
            code: format!("{:016x}", hash64(setting.source.as_bytes())),
            engine: setting.engine.to_owned(),
            ..Visit::default()
        },
        kept: setting.store.kept(&function),
        records: Vec::new(),
        stop: None,
    };
    let suspects = visitor.look_into_suspects();
    let recalled = visitor.recall();
    let mut differences = visitor.sort(recalled, arms, 0.0);
    differences.extend(visitor.sort(suspects, arms, 0.0));
    let agreed_before = visitor.explorer.behaviours().0;
    let mut quiet = 0;
    for _ in 0..setting.limits.rounds {
        if visitor.stop.is_some() || visitor.excel.spent() - spent > setting.limits.excel_seconds {
            break;
        }
        visitor.explorer.explore(setting.limits.looks, arms);
        visitor.visit.looked += setting.limits.looks;
        let mut chosen = visitor.explorer.choose(setting.limits.round);
        // A quarter of a round goes to the neighbours of what differed last.
        for (answer, _, _) in differences.iter().rev().take(4) {
            chosen.truncate(setting.limits.round.saturating_sub(setting.limits.round / 16));
            chosen.extend(visitor.explorer.near(&answer.candidate.case, setting.limits.round / 16));
        }
        if chosen.is_empty() {
            break;
        }
        let before = (visitor.explorer.behaviours().0, visitor.excel.spent());
        let answered = visitor.ask(chosen);
        let seconds = visitor.excel.spent() - before.1;
        let new = visitor.sort(answered, arms, seconds);
        quiet = if new.is_empty() && visitor.explorer.behaviours().0 <= before.0 + 2 { quiet + 1 } else { 0 };
        differences.extend(new);
        if quiet == 2 {
            break;
        }
    }
    // Everyday cases first, then the worst. One of each sort before a second of any.
    differences.sort_by_key(|(a, verdict, _)| (*verdict <= Verdict::Close, !a.candidate.case.ordinary(), std::cmp::Reverse(*verdict)));
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    let mut order: Vec<_> = differences
        .iter()
        .map(|(answer, verdict, (sort, _))| {
            let turn = taken.entry(sort.clone()).or_default();
            *turn += 1;
            (*turn, answer, *verdict, sort)
        })
        .collect();
    order.sort_by_key(|(turn, ..)| *turn);
    for (_, answer, verdict, sort) in order.into_iter().take(setting.limits.findings) {
        if visitor.stop.is_some() {
            break;
        }
        visitor.confirm(answer, verdict, sort);
    }
    let faults = std::mem::take(&mut visitor.explorer.faults);
    let mut told = 0;
    for (candidate, answer) in faults {
        if told == FAULTS {
            break;
        }
        let ours = json!({"value": answer, "spill": null});
        // The direct route gives up on some forms that a sheet never hands a function.
        if let Ok((cells, formula)) = candidate.case.alone()
            && judge(&Value::Null, &ours_alone(&cells, &formula, visitor.excel.settings())) == Verdict::Fault
        {
            told += 1;
            // What Excel says is worth knowing, unless the question or the service forbids asking.
            let free = visitor.stop.is_none() && held_back(&candidate.case).is_none();
            let reading = if free { visitor.alone(&candidate.arm, &cells, &formula).ok() } else { None };
            let (property, answer) = match reading {
                Some(reading) => ("same answer as Excel", reading.answer),
                None => ("our code gives an answer", json!({"value": "none", "spill": null})),
            };
            visitor.record(&candidate, &candidate.case.clone(), property, answer, ours, Verdict::Fault);
        }
    }
    let Visitor { mut visit, kept, records, mut stop, explorer, excel, .. } = visitor;
    (visit.settled, visit.seen) = explorer.behaviours();
    visit.gained = Some(visit.settled - agreed_before);
    visit.traits = explorer.traits.names();
    visit.findings = records.len();
    visit.excel_seconds = excel.spent() - spent;
    visit.seconds = started.elapsed().as_secs_f64();
    let stored = setting
        .store
        .add_findings(&records)
        .and_then(|()| setting.store.keep(&function, &kept))
        .and_then(|()| setting.store.save_arms(arms))
        .and_then(|()| setting.store.add_visit(&visit));
    if let Err(why) = stored {
        stop = Some(Stop::Store(why));
    }
    (visit, stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell_service::Reading;
    use crate::fuzz::rng::parse_hex_bits;
    use crate::fuzz::smart::excel::usual_settings;
    use serde_json::Map;

    /// An Excel that answers as our own code does, but for the cases `differs` names, whose number is one more,
    /// and those `hangs` names, which keep it busy.
    struct Pretend {
        settings: Value,
        differs: fn(&[f64]) -> bool,
        hangs: fn(&[f64]) -> bool,
        spent: f64,
        alone: usize,
        /// Whether it misses every deadline now.
        loaded: bool,
        /// The most cases a sheet may have to be answered in time.
        room: usize,
        misses: usize,
    }

    fn numbers(cells: &Map<String, Value>, row: usize) -> Vec<f64> {
        let at = |column: &str| cells.get(&format!("{column}{row}")).and_then(parse_hex_bits).map(f64::from_bits);
        ["B", "C"].iter().filter_map(|column| at(column)).collect()
    }

    fn altered(answer: Value) -> Value {
        match parse_hex_bits(&answer["value"]) {
            Some(bits) => json!({"value": crate::fuzz::rng::hex_f64(f64::from_bits(bits) + 1.0), "spill": null}),
            None => answer,
        }
    }

    impl Pretend {
        fn new(differs: fn(&[f64]) -> bool, hangs: fn(&[f64]) -> bool) -> Self {
            Self { settings: usual_settings(), differs, hangs, spent: 0.0, alone: 0, loaded: false, room: MOST, misses: 0 }
        }

        /// The numbers of a case, whether they stand in cells or in the formula.
        fn of(case: &Case) -> Vec<f64> {
            case.args.iter().filter_map(parse_hex_bits).map(f64::from_bits).collect()
        }
    }

    impl Excel for Pretend {
        fn sheet(&mut self, cases: &[Case]) -> Result<Vec<Result<Value, String>>, Failure> {
            self.spent += 0.1;
            if self.loaded || cases.len() > self.room || cases.iter().any(|case| (self.hangs)(&Self::of(case))) {
                self.misses += 1;
                return Err(Failure::Deadline("excel-deadline".to_owned()));
            }
            let answers = ours(cases, &self.settings).into_iter().zip(cases);
            Ok(answers.map(|(a, case)| Ok(if (self.differs)(&Self::of(case)) { altered(a) } else { a })).collect())
        }

        fn alone(&mut self, cells: &Map<String, Value>, formula: &str) -> Result<Reading, Failure> {
            self.alone += 1;
            let mut given = numbers(cells, 1);
            given.extend(numbers(cells, 7));
            let inside = formula.trim_end_matches(')').split(['(', ',']).filter_map(|word| word.parse().ok());
            given.extend(inside.collect::<Vec<f64>>());
            if (self.hangs)(&given) {
                self.misses += 1;
                return Err(Failure::Deadline("excel-deadline".to_owned()));
            }
            let answer = ours_alone(cells, formula, &self.settings);
            let answer = if (self.differs)(&given) { altered(answer) } else { answer };
            let reading = json!({"answer": answer, "book": "", "marked": true, "excel_build": "16.0.1",
                "worker": "w1", "threading": "off", "answered_at": ""});
            Ok(serde_json::from_value(reading).unwrap())
        }

        fn quick(&mut self) -> bool {
            !self.loaded
        }

        fn misses(&self, _: Option<&str>) -> usize {
            self.misses
        }

        fn settings(&self) -> &Value {
            &self.settings
        }

        fn spent(&self) -> f64 {
            self.spent
        }
    }

    fn a_store(name: &str) -> Store {
        let folder = std::env::temp_dir().join(format!("smart-fuzz-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Store::open(folder).unwrap()
    }

    fn go(function: &str, store: &Store, excel: &mut Pretend, seed: u64) -> (Visit, Option<Stop>) {
        let spec = DomainSpec::for_function(function).unwrap();
        let taught = Taught::new();
        let limits = Limits { looks: 300, round: 48, rounds: 4, ..Limits::default() };
        let setting = Setting { spec: &spec, source: "x > 1000.0", designed: &[], taught: &taught, store, engine: "test", seed, limits };
        visit(&setting, excel, &mut store.arms())
    }

    #[test]
    fn the_requested_spill_is_bounded_even_without_a_result() {
        use crate::fuzz::rng::hex_f64;
        for function in ["SEQUENCE", "EXPAND"] {
            let case = |rows, cols: Option<f64>| {
                let mut args = if function == "EXPAND" { vec![hex_f64(5.0)] } else { vec![] };
                args.push(rows);
                args.extend(cols.map(hex_f64));
                Case { function: function.into(), args, typed: 0, edge: false }
            };
            let held = |r, c| held_back(&case(hex_f64(r), c)).is_some();
            assert!(held_back(&case(json!("2.5"), Some(65.0))).is_some());
            assert!(!held(64.0, None));
            assert!(!held(40.0, Some(50.0)));
            assert!(held(41.0, Some(50.0)));
            assert!(held(65.0, None));
            assert!(held(2.0, Some(65.0)));
            assert!(held(4.0, Some(1_048_576.0)));
            assert!(!held(0.0, Some(66.0)));
            assert!(!held(1_048_577.0, None));
        }
    }

    #[test]
    fn a_visit_counts_questions_and_gains_by_way_without_charging_replay() {
        let store = a_store("ways");
        let mut excel = Pretend::new(|n| n.first().is_some_and(|x| *x > 1000.0), |_| false);
        for seed in [1, 2] {
            let before = excel.alone;
            let (visit, stop) = go("ROUND", &store, &mut excel, seed);
            assert!(stop.is_none());
            let ways = || visit.ways.values();
            assert!(visit.ways.contains_key("ordinary"));
            assert!(!visit.ways.contains_key("kept"));
            assert_eq!(ways().map(|w| w.asked).sum::<usize>(), visit.asked);
            assert_eq!(ways().map(|w| w.gained).sum::<usize>(), visit.gained.unwrap());
            assert_eq!(ways().map(|w| w.attempts).sum::<usize>(), visit.asked + visit.cuts + excel.alone - before);
            assert!((ways().map(|w| w.excel_seconds).sum::<f64>() - visit.excel_seconds).abs() < 1e-9);
        }
        let mut old = serde_json::to_value(&store.visits()[0]).unwrap();
        old.as_object_mut().unwrap().remove("ways");
        assert!(serde_json::from_value::<Visit>(old).unwrap().ways.is_empty());
        std::fs::remove_dir_all(&store.folder).unwrap();
    }

    #[test]
    fn a_difference_is_found_made_simple_recorded_once_and_what_agrees_is_settled() {
        let store = a_store("difference");
        let mut excel = Pretend::new(|n| n.first().is_some_and(|x| *x > 1000.0), |_| false);
        let (visit, stop) = go("ROUND", &store, &mut excel, 1);
        assert!(stop.is_none());
        assert!(visit.agreed > 0 && visit.differed > 0 && visit.settled > 0, "{visit:?}");
        let findings = store.findings();
        assert!(!findings.is_empty(), "{visit:?}");
        let simplest = findings.iter().map(|r| r.finding.case.len()).min().unwrap();
        assert!(simplest <= "=ROUND(3000,0)".len() + 8, "{:?}", findings[0].finding.case);
        assert_eq!(findings[0].finding.excel_build, None, "the pretend settings name no build");
        assert!(!store.kept("ROUND").is_empty());

        // Kept as a test, it is the same question.
        let (questions, answers) = crate::fuzz::smart::store::as_set("fuzz-x-1", &[&findings[0]]);
        let case = crate::cell_context::resolved(&answers, &answers["cases"][0]);
        assert_eq!(case["layout_sha"], crate::cell_ask::book_sha(&findings[0].cells, &findings[0].formula));
        let settings = &answers["capture_provenance"];
        assert_eq!(ours_alone(case["sheets"][0]["cells"].as_object().unwrap(), &findings[0].formula, settings), findings[0].ours);
        assert_eq!(questions["cases"][0]["answer"], Value::Null);

        // The same difference is not taken up again, and what was settled is so from the start.
        let (again, _) = go("ROUND", &store, &mut excel, 2);
        let signatures: BTreeSet<_> = store.findings().into_iter().map(|r| r.finding.signature).collect();
        assert_eq!(signatures.len(), store.findings().len());
        assert!(again.settled >= visit.settled, "{visit:?} {again:?}");
        std::fs::remove_dir_all(&store.folder).unwrap();
    }

    #[test]
    fn an_answer_that_no_longer_agrees_is_a_difference_though_nothing_new_is_asked() {
        let store = a_store("changed");
        let mut excel = Pretend::new(|_| false, |_| false);
        assert_eq!(go("ABS", &store, &mut excel, 1).0.findings, 0);
        let mut kept = store.kept("ABS");
        let number = kept.iter().position(|k| parse_hex_bits(&k.excel["value"]).is_some()).unwrap();
        kept[number].excel = altered(kept[number].excel.clone());
        store.keep("ABS", &kept[number..=number]).unwrap();
        let (visit, _) = go("ABS", &store, &mut excel, 1);
        assert_eq!(visit.differed, 1, "{visit:?}");
        std::fs::remove_dir_all(&store.folder).unwrap();
    }

    #[test]
    fn a_costly_pattern_holds_the_size_of_the_arguments() {
        let context = Pretend::new(|_| false, |_| false).settings().clone();
        let context = invocation(&context);
        let of = |x: f64| pattern(&Case { function: "SQRT".into(), args: vec![crate::fuzz::rng::hex_f64(x)], typed: 0, edge: false }, &context);
        assert_eq!(of(200.0), of(300.0));
        assert_ne!(of(200.0), of(4.0));
        assert_ne!(of(200.0), of(2e9));
    }

    #[test]
    fn no_question_is_blamed_while_the_machine_is_under_load() {
        let store = a_store("load");
        let mut excel = Pretend::new(|_| false, |_| false);
        excel.loaded = true;
        let (visit, stop) = go("SQRT", &store, &mut excel, 1);
        assert!(matches!(stop, Some(Stop::Service(Failure::Timeout))), "{visit:?}");
        assert!(store.findings().is_empty() && excel.misses == 1);
        assert!(visit.ways.values().any(|way| way.attempts > 0 && way.excel_seconds > 0.0));
        assert!(visit.ways.values().all(|way| way.asked == 0 && way.gained == 0));
        std::fs::remove_dir_all(&store.folder).unwrap();
    }

    #[test]
    fn on_a_slow_machine_the_cases_of_a_late_sheet_count_and_the_next_sheets_are_smaller() {
        let store = a_store("slow");
        let mut excel = Pretend::new(|_| false, |_| false);
        excel.room = FEWER;
        let (visit, stop) = go("ROUND", &store, &mut excel, 1);
        assert!(stop.is_none(), "{visit:?}");
        assert!(visit.asked > 48 && visit.agreed == visit.asked && visit.settled > 0, "{visit:?}");
        assert_eq!((excel.misses, excel.alone), (1, 0));
        assert!(visit.ways.values().map(|way| way.attempts).sum::<usize>() > visit.asked);
        assert_eq!(visit.ways.values().map(|way| way.asked).sum::<usize>(), visit.asked);

        // The cases of an earlier run's late sheet are asked as others are.
        let cases: Vec<Case> = store.kept("ROUND").into_iter().map(|kept| kept.case).cycle().take(40).collect();
        store.suspect("ROUND", &cases).unwrap();
        let (visit, stop) = go("ROUND", &store, &mut excel, 2);
        assert!(stop.is_none() && visit.asked >= 40 && excel.misses == 1, "{visit:?}");
        assert_eq!(visit.ways["suspect"].asked, 40);
        assert_eq!(visit.ways["suspect"].gained, 0);
        assert_eq!(visit.ways.values().map(|way| way.gained).sum::<usize>(), visit.gained.unwrap());
        assert!(store.suspected().is_empty() && store.findings().is_empty());
        std::fs::remove_dir_all(&store.folder).unwrap();
    }

    #[test]
    fn a_question_that_keeps_excel_busy_is_found_recorded_and_ends_the_visit() {
        let store = a_store("busy");
        let mut excel = Pretend::new(|_| false, |n| n.first().is_some_and(|x| *x > 100.0));
        let (visit, stop) = go("SQRT", &store, &mut excel, 1);
        assert!(matches!(stop, Some(Stop::Costly)), "{visit:?}");
        let findings = store.findings();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].finding.property, "Excel answers in time");
        // The sheet, a small one, the question alone, and once more.
        assert_eq!(excel.misses, 4);

        // With a miss in the hour already a hang costs one more: it is left for a later run.
        excel.misses = 1;
        excel.hangs = |n| n.first().is_some_and(|x| *x > 0.0);
        let (visit, stop) = go("EXP", &store, &mut excel, 1);
        assert!(matches!(stop, Some(Stop::Costly)) && visit.note.contains("later visit"), "{visit:?}");
        assert_eq!((excel.misses, store.findings().len()), (2, 1));
        assert_eq!(store.suspected(), ["EXP"]);

        // Once the hour is over the next visit begins with that sheet.
        excel.misses = 0;
        let (visit, stop) = go("EXP", &store, &mut excel, 2);
        assert!(matches!(stop, Some(Stop::Costly)), "{visit:?}");
        assert_eq!((excel.misses, store.findings().len()), (3, 2));
        assert!(store.suspected().is_empty());
        std::fs::remove_dir_all(&store.folder).unwrap();
    }
}
