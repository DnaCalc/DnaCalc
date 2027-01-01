//! An in-process RTD clock driven by elapsed time supplied by the workbook owner. It counts with calc-clock, as the
//! add-in that serves the same name to Excel does, and it is asked before any server that is registered.

use crate::{
    FormulaResult, HostState, RtdConnection, RtdConnector, RtdLease, TopicKey,
    value::{CalcValue, CellKey},
};
use calc_clock::{Controls, PROG_ID, Ticker};
use calc_doc_model::CellInput;
use calc_fml::reference::column_letters;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, time::Duration};

#[derive(Debug)]
struct Model {
    /// The cell that controls it; None once that is deleted.
    caller: Option<CellKey>,
    topic: TopicKey,
    ticker: Ticker,
    lease: RtdLease,
    sequence: u64,
    /// How long no formula has read it while the workbook was idle.
    unread: Duration,
}

/// A model that no formula reads keeps its tick this long, as in Excel (calc-clock's server): its formula may be on its way
/// back with other arguments.
const HANDOVER: Duration = Duration::from_secs(1);

impl Model {
    fn value(&self) -> CalcValue {
        CalcValue::number(self.ticker.tick() as f64)
    }

    fn connection(&self) -> RtdConnection {
        RtdConnection {
            lease: self.lease,
            provisional: (self.sequence == 1).then(|| (self.sequence, self.value())),
        }
    }
}

#[derive(Debug, Default)]
struct State {
    last_lease: u64,
    models: BTreeMap<String, Model>,
    /// The connections that a changed formula left for a new one.
    left: Vec<(TopicKey, RtdLease)>,
}

/// A sequenced value ready for admission through the workbook RTD session.
pub struct ModelClockTick {
    /// The subscribed RTD topic.
    pub topic: TopicKey,
    /// The connection that owns this value.
    pub lease: RtdLease,
    /// The next sequence number on this lease.
    pub sequence: u64,
    /// The tick value reported by the source.
    pub value: CalcValue,
}

/// Worksheet cells used by the guarded clock balance.
///
/// The scalar state carries the reset count, tick, current balance and previous balance.
/// Keeping them together makes the old balance available without relying on the order in
/// which Excel evaluates several cells in a circular component.
pub struct ClockBalance {
    /// The self-referencing state formula.
    pub state: CellKey,
    /// The RTD clock formula.
    pub tick: CellKey,
    /// The control that starts a new sequence at tick zero.
    pub reset: CellKey,
    /// The balance at the start of a sequence.
    pub opening: CellKey,
    /// The amount to debit on the next tick, with a lower balance limit of zero.
    pub debit: CellKey,
}

impl ClockBalance {
    /// Ordinary A1 formulas for state, current balance, and previous balance, on one sheet.
    pub fn formulas(&self) -> Option<[String; 3]> {
        let [state, tick, reset, opening, debit] =
            [self.state, self.tick, self.reset, self.opening, self.debit];
        if [tick, reset, opening, debit]
            .iter()
            .any(|at| at.sheet() != state.sheet())
        {
            return None;
        }
        let [state, tick, reset, opening, debit] = [state, tick, reset, opening, debit]
            .map(|at| format!("{}{}", column_letters(at.column()), at.row()));
        let first = format!(r#"FIND("|",{state})"#);
        let second = format!(r#"FIND("|",{state},{first}+1)"#);
        let prior_stamp = format!(r#"IFERROR(LEFT({state},{first}-1),"")"#);
        let current = format!("--MID({state},{first}+1,{second}-{first}-1)");
        let previous = format!("--MID({state},{second}+1,32767)");
        let stamp = format!(r#"{reset}&":"&{tick}"#);
        let initial = format!(r#"{reset}&":0|"&{opening}&"|"&{opening}"#);
        let next = format!(r#"{stamp}&"|"&MAX(0,{current}-{debit})&"|"&{current}"#);
        let previous_stamp = format!(r#"{reset}&":"&({tick}-1)"#);
        let state_formula = format!(
            "IF({prior_stamp}={stamp},{state},IF({tick}=0,{initial},IF({prior_stamp}={previous_stamp},{next},{state})))"
        );
        Some([state_formula, current, previous])
    }
}

/// The in-process provider for the `DnaCalc.Clock` RTD topic.
#[derive(Debug, Default)]
pub struct ModelClock {
    state: RefCell<State>,
    fallback: RefCell<Option<Rc<dyn RtdConnector>>>,
    /// The ticks at which the clocks of an opened workbook were saved.
    saved: RefCell<BTreeMap<CellKey, u64>>,
}

impl ModelClock {
    /// Retain the carrier's provider for topics outside the local clock.
    pub fn set_fallback(&self, fallback: Rc<dyn RtdConnector>) {
        *self.fallback.borrow_mut() = Some(fallback);
    }

    /// Lets the clocks of an opened workbook go on from the ticks they were saved at, as everything that the model
    /// remembers does. Starting at 0 would calculate the model anew, with other results, just by opening it.
    pub(crate) fn resume(&self, host: &HostState) {
        self.saved.borrow_mut().clear();
        // A model that remembers something calculates circles.
        if !host.model().definitions().iteration().enabled() {
            return;
        }
        let clock = |at: &CellKey| {
            let Some(CellInput::Formula(formula)) = host.model().cell(*at) else { return false };
            formula.rendered().to_string_lossy().to_ascii_uppercase().contains("\"DNACALC.CLOCK\"")
        };
        let saved = host.model().sheets().iter().flat_map(|sheet| host.formula_cells(sheet.id())).filter(clock).filter_map(|at| {
            let tick = crate::conditional::cell_value(host, at)?.as_number()?;
            (tick >= 1.0 && tick.fract() == 0.0).then_some((at, tick as u64))
        }).collect();
        *self.saved.borrow_mut() = saved;
    }

    /// Drop the models from a workbook that was replaced.
    pub fn reset(&self) {
        let mut state = self.state.borrow_mut();
        state.models.clear();
        state.left.clear();
    }

    /// The clock cell and tick backing a just-calculated, guarded balance.
    ///
    /// The caller checks iteration evidence for a prior-pass self-read. Require the exact
    /// guard, a current local lease, and agreement between the state, clock cell and ledger.
    pub fn observed_balance(&self, host: &HostState, at: CellKey) -> Option<(CellKey, u64)> {
        let CellInput::Formula(formula) = host.model().cell(at)? else {
            return None;
        };
        let formula = formula.rendered();
        let formula = String::from_utf16(formula.utf16_code_units()).ok()?;
        if !formula.starts_with("IF(IFERROR(LEFT(") {
            return None;
        }
        let mut sites = Vec::new();
        for (_, target) in host.scalar_reference_sites(at, &format!("={formula}")) {
            if !sites.contains(&target) {
                sites.push(target);
            }
        }
        let [state, reset, tick, opening, debit] = sites.as_slice() else {
            return None;
        };
        if *state != at {
            return None;
        }
        let [guard, ..] = (ClockBalance {
            state: *state,
            tick: *tick,
            reset: *reset,
            opening: *opening,
            debit: *debit,
        })
        .formulas()?;
        if formula != guard {
            return None;
        }
        let state = self.state.borrow();
        let model = state.models.values().find(|model| model.caller == Some(*tick))?;
        let entry = host.rtd_inputs.entry(&model.topic)?;
        let clock = model.value();
        if entry.lease != model.lease || entry.sequence != model.sequence || entry.value != clock {
            return None;
        }
        let clock_result = host.engine.result(*tick)?;
        let FormulaResult::Calculated { value, calculation } = clock_result else {
            return None;
        };
        if *value != clock
            || calculation.held_by_circular_rule()
            || calculation.reads_external_links()
            || !clock_result.rtd_reads().iter().any(|read| {
                read.topic == model.topic
                    && read.lease == model.lease
                    && read.sequence == model.sequence
            })
        {
            return None;
        }
        let Some(FormulaResult::Calculated { value, calculation }) = host.engine.result(at) else {
            return None;
        };
        if calculation.held_by_circular_rule() || calculation.reads_external_links() {
            return None;
        }
        let content = value.as_text()?.to_string_lossy();
        let (stamp, _) = content.split_once('|')?;
        (stamp == format!("{}:{}", model.ticker.resets(), model.ticker.tick())).then_some((*tick, model.ticker.tick()))
    }

    /// Ends the models that no formula reads any more, which would tick on for as long as the workbook is open, and gives
    /// every connection that is over, to be retired. For a workbook that is not calculating.
    pub fn release(&self, elapsed: Duration, read: &dyn Fn(&TopicKey, RtdLease) -> bool) -> Vec<(TopicKey, RtdLease)> {
        let mut state = self.state.borrow_mut();
        let State { models, left, .. } = &mut *state;
        let (kept, mut over): (Vec<_>, Vec<_>) = std::mem::take(left).into_iter().partition(|(topic, lease)| read(topic, *lease));
        *left = kept;
        models.retain(|_, model| {
            if read(&model.topic, model.lease) {
                model.unread = Duration::ZERO;
                return true;
            }
            model.unread = model.unread.saturating_add(elapsed);
            let stays = model.unread < HANDOVER;
            if !stays {
                over.push((model.topic.clone(), model.lease));
            }
            stays
        });
        over
    }

    /// Hold elapsed time while the workbook is busy. Publish one due tick per model at a time.
    pub fn advance(&self, elapsed: Duration, workbook_idle: bool) -> Vec<ModelClockTick> {
        let mut state = self.state.borrow_mut();
        state
            .models
            .values_mut()
            .filter_map(|model| {
                if !model.ticker.advance(elapsed, workbook_idle) {
                    return None;
                }
                model.sequence += 1;
                Some(ModelClockTick {
                    topic: model.topic.clone(),
                    lease: model.lease,
                    sequence: model.sequence,
                    value: model.value(),
                })
            })
            .collect()
    }
}

impl RtdConnector for ModelClock {
    fn connect(
        &self,
        topic: &TopicKey,
        caller: CellKey,
        declared: bool,
    ) -> Result<RtdConnection, String> {
        if !topic.progid.eq_ignore_ascii_case(PROG_ID) || !topic.server.is_empty() {
            return self
                .fallback
                .borrow()
                .clone()
                .ok_or_else(|| "RTD server unavailable".to_owned())?
                .connect(topic, caller, declared);
        }
        let (name, controls) = Controls::read(&topic.strings).ok_or("Invalid DnaCalc.Clock topic")?;
        let mut state = self.state.borrow_mut();
        let ticker = match state.models.get(name) {
            Some(model) if model.topic == *topic => return Ok(model.connection()),
            Some(model) if model.caller.is_some_and(|held| held != caller) => {
                return Err("DnaCalc.Clock model already has a controlling cell".into());
            }
            Some(model) => {
                let mut ticker = model.ticker.clone();
                ticker.change(controls);
                ticker
            }
            None => Ticker::resume(controls, self.saved.borrow_mut().remove(&caller).unwrap_or(0)),
        };
        state.last_lease = state
            .last_lease
            .checked_add(1)
            .ok_or("DnaCalc.Clock leases exhausted")?;
        let model = Model {
            caller: Some(caller),
            topic: topic.clone(),
            ticker,
            lease: RtdLease(state.last_lease),
            sequence: 1,
            unread: Duration::ZERO,
        };
        let connection = model.connection();
        if let Some(before) = state.models.insert(name.to_owned(), model) {
            state.left.push((before.topic, before.lease));
        }
        Ok(connection)
    }

    fn cells_moved(&self, to: &dyn Fn(CellKey) -> Option<CellKey>) {
        for model in self.state.borrow_mut().models.values_mut() {
            model.caller = model.caller.and_then(to);
        }
        if let Some(fallback) = &*self.fallback.borrow() {
            fallback.cells_moved(to);
        }
    }
}
