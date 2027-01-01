//! What a person chose in the What-if view, and how it is kept: in the workbook as this view's own document. Each cell
//! it names is an anchor of the workbook, so it is still the same cell after a row was put above it. The cases are
//! not in it, because they are the workbook's own scenarios.

use crate::ID;
use crate::answers::Question;
use crate::calls::Calling;
use crate::edits;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::ViewPartFacts;
use calc_skin::{AnchorId, Change, DocId, SourceRef, WorkbookId};
use dna_kit::kept::{Free, Kept as Documents};
use dna_kit::{Live, Session, changes};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A workbook can hold several what-if models. Each has inputs, results, ranges and targets of its own.
pub(crate) const MODELS: Documents = Documents { view: ID, schema: 1, noun: "What-if", copies: true };

/// The choices. What is not given is for the view to choose.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Setting {
    /// The person has said what to look at, so the view shows it.
    pub begun: bool,
    pub inputs: Option<Vec<Key>>,
    pub results: Option<Vec<Key>>,
    /// How far an input goes.
    pub ranges: BTreeMap<Key, (f64, f64)>,
    /// What a result should come to.
    pub targets: BTreeMap<Key, f64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    begun: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    inputs: Option<Vec<AnchorId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    results: Option<Vec<AnchorId>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ranges: Vec<(AnchorId, f64, f64)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    targets: Vec<(AnchorId, f64)>,
}

/// What is ticked on the page where a model is set up. What is not given is what the view proposes.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Draft {
    pub inputs: Option<Vec<Key>>,
    pub results: Option<Vec<Key>>,
}

#[derive(Clone, Copy)]
pub(crate) struct State {
    /// The page where the model is set up is open, also when it was set up before.
    pub planning: RwSignal<bool>,
    pub draft: RwSignal<Draft>,
    pub setting: RwSignal<Setting>,
    /// The case the picture is drawn around. None is what the worksheet holds.
    pub case: RwSignal<Option<String>>,
    /// Values that a person tries on top of the case.
    pub trial: RwSignal<BTreeMap<Key, f64>>,
    /// The values of the run that was chosen last.
    pub future: RwSignal<Vec<(Key, f64)>>,
    /// A mark is being dragged.
    pub dragging: RwSignal<bool>,
    /// All inputs, also those that move nothing much.
    pub every: RwSignal<bool>,
    /// The inputs whose map is drawn: two make one.
    pub pair: RwSignal<Vec<Key>>,
    /// The name for a new case is being typed.
    pub naming: RwSignal<bool>,
    /// The question whose answer the picture brings forward.
    pub question: RwSignal<Option<Question>>,
    /// The question that a person has scrolled to.
    pub seen: RwSignal<Option<Question>>,
    /// The one part that the person wants to see. None is both, or the picture where only one has room.
    pub only: RwSignal<Option<Part>>,
    /// The macros and add-in functions that a trial calls, and whether they are called.
    pub calls: RwSignal<Vec<String>>,
    pub calling: RwSignal<Calling>,
    /// What is said of a function that gives something else here than in its cell.
    pub unlike: RwSignal<Option<String>>,
    /// The person wants such functions calculated as in a search, where they don't hear that somebody explores.
    pub anyway: RwSignal<bool>,
    /// While values are tried: how many states have an answer, of how many.
    pub trying: RwSignal<Option<(usize, usize)>>,
    /// Slow functions have been called for some of the values, and the rest would take this long: done, all, and the time
    /// in thousandths of a second. It waits for the person.
    pub rest: RwSignal<Option<(usize, usize, f64)>>,
    /// The person wants all values of this model, however long it takes.
    pub patient: RwSignal<bool>,
    /// Which workbook and which of its models all this belongs to. It is kept here, because the view goes and comes
    /// back while another workbook is opened.
    owner: StoredValue<Option<(WorkbookId, Option<DocId>)>>,
    /// What each cell with a tried value was called then.
    pub called: StoredValue<BTreeMap<Key, String>>,
}

/// The two ways the view shows one what-if model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part { Table, Picture }

impl Default for State {
    fn default() -> Self {
        Self {
            planning: RwSignal::new(false),
            draft: RwSignal::default(),
            setting: RwSignal::default(),
            case: RwSignal::new(None),
            trial: RwSignal::default(),
            future: RwSignal::default(),
            dragging: RwSignal::new(false),
            every: RwSignal::new(false),
            pair: RwSignal::default(),
            naming: RwSignal::new(false),
            question: RwSignal::new(None),
            seen: RwSignal::new(Some(Question::Act)),
            only: RwSignal::new(None),
            calls: RwSignal::default(),
            calling: RwSignal::default(),
            unlike: RwSignal::new(None),
            anyway: RwSignal::new(false),
            trying: RwSignal::default(),
            rest: RwSignal::new(None),
            patient: RwSignal::new(false),
            owner: StoredValue::new(None),
            called: StoredValue::default(),
        }
    }
}

impl State {
    /// The person does something with the model, so its functions may be called.
    pub(crate) fn begin(self) {
        if self.calling.with_untracked(|calling| *calling == Calling::Waiting) {
            self.calling.set(Calling::On);
        }
    }

    /// Some results are unknown, because functions wait for the person to begin.
    pub(crate) fn calls_wait(self) -> bool {
        self.calling.get() == Calling::Waiting && self.calls.with(|calls| !calls.is_empty())
    }

    pub(crate) fn set(self, session: Session, change: impl FnOnce(&mut Setting)) {
        self.begin();
        self.setting.update(change);
        if !edits::writable(session) {
            return;
        }
        changes::soon(session, move || keep(session, self));
    }

    /// Forgets what was done with another model.
    fn clear(self) {
        self.planning.set(false);
        self.calling.set(Calling::Waiting);
        self.unlike.set(None);
        self.anyway.set(false);
        self.rest.set(None);
        self.patient.set(false);
        self.draft.set(Draft::default());
        self.setting.set(Setting::default());
        self.go(None);
        self.future.update(Vec::clear);
        self.every.set(false);
        self.pair.update(Vec::clear);
        self.question.set(None);
        self.seen.set(Some(Question::Act));
    }

    /// Goes to a case, or back to what the worksheet holds.
    pub(crate) fn go(self, case: Option<String>) {
        self.naming.set(false);
        self.trial.update(BTreeMap::clear);
        self.called.update_value(BTreeMap::clear);
        self.case.set(case);
    }

    /// Goes to a question, also again to the one that was asked last.
    pub(crate) fn ask(self, question: Question) {
        self.question.set(Some(question));
        self.seen.set(Some(question));
    }

    pub(crate) fn try_value(self, at: Key, value: f64) {
        self.begin();
        if self.trial.with_untracked(|trial| trial.get(&at) != Some(&value)) {
            self.trial.update(|trial| { trial.insert(at, value); });
        }
    }

    pub(crate) fn pair_with(self, at: Key) {
        self.pair.update(|pair| match pair.iter().position(|own| *own == at) {
            Some(own) => { pair.remove(own); }
            None => {
                if pair.len() == 2 {
                    pair.remove(0);
                }
                pair.push(at);
            }
        });
    }
}

fn cell(at: Key) -> SourceRef {
    SourceRef::Cells { sheet: Sheet(at.0, at.1), areas: vec![Area(at, at)] }
}

/// The document that is open and the choices in it. `None` when the workbook has none, or one of a later version. A cell
/// that was deleted is left out.
fn kept(session: Session) -> Option<(DocId, Setting)> {
    let doc = MODELS.open(session)?;
    let Live::Ready(part) = session.view_part() else { return None };
    let kept: Kept = serde_json::from_value(doc.body).ok()?;
    let at = |id: &AnchorId| part.body.anchors.iter().find(|anchor| anchor.id == *id)?.area.map(|area| area.0);
    let all = |list: Vec<AnchorId>| list.iter().filter_map(at).collect();
    Some((doc.id, Setting {
        // One that was made before there was a page to set it up has choices and no mark.
        begun: kept.begun || kept.inputs.is_some() || kept.results.is_some() || !kept.ranges.is_empty() || !kept.targets.is_empty(),
        inputs: kept.inputs.map(all),
        results: kept.results.map(all),
        ranges: kept.ranges.iter().filter_map(|(id, low, high)| Some((at(id)?, (*low, *high)))).collect(),
        targets: kept.targets.iter().filter_map(|(id, target)| Some((at(id)?, *target))).collect(),
    }))
}

/// Shows the choices of the model that is open, also after Undo and after another one was chosen.
pub(crate) fn follow(session: Session, state: State) {
    let kept = Memo::new(move |_| (session.stamp().map(|stamp| stamp.workbook), kept(session)));
    Effect::new(move |_| {
        let (workbook, kept) = kept.get();
        // Between two workbooks there is none.
        let Some(workbook) = workbook else { return };
        let doc = kept.as_ref().map(|(doc, _)| *doc);
        // The first choice in a workbook makes the document. That is no other model.
        let other = state.owner.get_value().is_some_and(|(own, open)| own != workbook || open.is_some() && open != doc);
        if other {
            state.clear();
        }
        if let Some((_, setting)) = kept && state.setting.with_untracked(|own| *own != setting) {
            state.setting.set(setting);
        }
        state.owner.set_value(Some((workbook, doc)));
    });
}

fn keep(session: Session, state: State) -> Result<(), String> {
    let setting = state.setting.get_untracked();
    if untrack(|| kept(session)).map_or(setting == Setting::default(), |(_, held)| held == setting) {
        return Ok(());
    }
    MODELS.keep(session, "Change the What-if view", |part, free| body(&setting, part, free))
}

/// The changes that keep the choices of a model as part of the step that makes its worksheet.
pub(crate) fn written(session: Session, state: State) -> Result<Vec<Change>, String> {
    let setting = state.setting.get_untracked();
    MODELS.written(session, |part, free| body(&setting, part, free)).map(|(_, changes)| changes)
}

fn body(setting: &Setting, part: &ViewPartFacts, free: &mut Free) -> Result<(Vec<Change>, serde_json::Value), String> {
    let mut batch = Vec::new();
    let mut known: BTreeMap<Key, AnchorId> = BTreeMap::new();
    let mut anchor = |at: Key| -> Result<AnchorId, String> {
        if let Some(id) = known.get(&at) {
            return Ok(*id);
        }
        let id = MODELS.anchor(part, free, cell(at), &mut batch)?;
        known.insert(at, id);
        Ok(id)
    };
    let mut all = |list: &Option<Vec<Key>>| list.as_ref().map(|list| list.iter().map(|at| anchor(*at)).collect::<Result<Vec<_>, _>>()).transpose();
    let (inputs, results) = (all(&setting.inputs)?, all(&setting.results)?);
    let kept = Kept {
        begun: setting.begun,
        inputs,
        results,
        ranges: setting.ranges.iter().map(|(at, (low, high))| Ok((anchor(*at)?, *low, *high))).collect::<Result<_, String>>()?,
        targets: setting.targets.iter().map(|(at, target)| Ok((anchor(*at)?, *target))).collect::<Result<_, String>>()?,
    };
    Ok((batch, serde_json::to_value(kept).map_err(|error| error.to_string())?))
}
