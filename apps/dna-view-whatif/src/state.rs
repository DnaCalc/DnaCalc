//! What a person chose in the What-if view, and how it is kept: in the workbook as this view's own document. Each cell
//! it names is an anchor of the workbook, so it is still the same cell after a row was put above it. The cases are
//! not in it, because they are the workbook's own scenarios.

use crate::ID;
use crate::answers::Question;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{AnchorId, Batch, Change, Coverage, DocId, PresentationChange, SourceRef, ViewId};
use dna_kit::{Live, Session, changes};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroU128;

const SCHEMA: u32 = 1;

/// The choices. What is not given is for the view to choose.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Setting {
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
    #[serde(skip_serializing_if = "Option::is_none")]
    inputs: Option<Vec<AnchorId>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    results: Option<Vec<AnchorId>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ranges: Vec<(AnchorId, f64, f64)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    targets: Vec<(AnchorId, f64)>,
}

#[derive(Clone, Copy)]
pub(crate) struct State {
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
    /// The one part that the person wants to see. None is both, or the picture where only one has room.
    pub only: RwSignal<Option<Part>>,
}

/// The two ways the view shows one what-if model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part { Table, Picture }

impl Default for State {
    fn default() -> Self {
        Self {
            setting: RwSignal::default(),
            case: RwSignal::new(None),
            trial: RwSignal::default(),
            future: RwSignal::default(),
            dragging: RwSignal::new(false),
            every: RwSignal::new(false),
            pair: RwSignal::default(),
            naming: RwSignal::new(false),
            question: RwSignal::new(None),
            only: RwSignal::new(None),
        }
    }
}

impl State {
    pub(crate) fn set(self, session: Session, change: impl FnOnce(&mut Setting)) {
        self.setting.update(change);
        changes::after(session, || true, move || keep(session, self));
    }

    /// Goes to a case, or back to what the worksheet holds.
    pub(crate) fn go(self, case: Option<String>) {
        self.naming.set(false);
        self.trial.update(BTreeMap::clear);
        self.case.set(case);
    }

    pub(crate) fn try_value(self, at: Key, value: f64) {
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

/// The document and the choices in it. `None` when the workbook has none, or one of a later version. A cell that was
/// deleted is left out.
fn kept(session: Session) -> Option<(DocId, Setting)> {
    let Live::Ready(part) = session.view_part() else { return None };
    let doc = part.body.documents.iter().find(|doc| doc.view.0 == ID && doc.schema == SCHEMA)?;
    let kept: Kept = serde_json::from_value(doc.body.clone()).ok()?;
    let at = |id: &AnchorId| part.body.anchors.iter().find(|anchor| anchor.id == *id)?.area.map(|area| area.0);
    let all = |list: Vec<AnchorId>| list.iter().filter_map(at).collect();
    Some((doc.id, Setting {
        inputs: kept.inputs.map(all),
        results: kept.results.map(all),
        ranges: kept.ranges.iter().filter_map(|(id, low, high)| Some((at(id)?, (*low, *high)))).collect(),
        targets: kept.targets.iter().filter_map(|(id, target)| Some((at(id)?, *target))).collect(),
    }))
}

/// Shows the choices of the workbook that is open, also after Undo.
pub(crate) fn follow(session: Session, state: State) {
    let kept = Memo::new(move |_| kept(session).map(|(_, setting)| setting));
    Effect::new(move |before: Option<bool>| {
        let setting = kept.get();
        let had = setting.is_some();
        if (had || before == Some(true)) && let setting = setting.unwrap_or_default() && state.setting.with_untracked(|own| *own != setting) {
            state.setting.set(setting);
        }
        had
    });
}

fn keep(session: Session, state: State) -> Result<(), String> {
    let setting = state.setting.get_untracked();
    let Live::Ready(part) = session.view_part() else { return Ok(()) };
    if part.coverage != Coverage::Complete || part.body.opaque {
        return Err("This workbook's views were written by a later version, so the choices made here are not kept.".into());
    }
    let held = kept(session);
    if held.as_ref().map_or(setting == Setting::default(), |(_, held)| *held == setting) {
        return Ok(());
    }
    let ids = part.body.documents.iter().map(|doc| doc.id.0.get()).chain(part.body.anchors.iter().map(|anchor| anchor.id.0.get()));
    let mut last = ids.max().unwrap_or(0);
    let mut free = || {
        last = last.checked_add(1).ok_or("The workbook has no free number for these choices.")?;
        NonZeroU128::new(last).ok_or("The workbook has no free number for these choices.")
    };
    let mut batch = Vec::new();
    let mut known: BTreeMap<Key, AnchorId> = BTreeMap::new();
    let mut anchor = |at: Key| -> Result<AnchorId, String> {
        if let Some(id) = known.get(&at) {
            return Ok(*id);
        }
        let source = cell(at);
        let id = match part.body.anchors.iter().find(|anchor| anchor.source.as_ref() == Some(&source)) {
            Some(anchor) => anchor.id,
            None => {
                let id = AnchorId(free()?);
                batch.push(Change::Presentation(PresentationChange::Bind { anchor: id, source }));
                id
            }
        };
        known.insert(at, id);
        Ok(id)
    };
    let mut all = |list: &Option<Vec<Key>>| list.as_ref().map(|list| list.iter().map(|at| anchor(*at)).collect::<Result<Vec<_>, _>>()).transpose();
    let (inputs, results) = (all(&setting.inputs)?, all(&setting.results)?);
    let kept = Kept {
        inputs,
        results,
        ranges: setting.ranges.iter().map(|(at, (low, high))| Ok((anchor(*at)?, *low, *high))).collect::<Result<_, String>>()?,
        targets: setting.targets.iter().map(|(at, target)| Ok((anchor(*at)?, *target))).collect::<Result<_, String>>()?,
    };
    let body = serde_json::to_value(kept).map_err(|error| error.to_string())?;
    let expect = part.stamp.view;
    batch.push(Change::Presentation(match held {
        Some((doc, _)) => PresentationChange::PatchDoc { doc, expect_view_rev: expect, body },
        None => PresentationChange::CreateDoc {
            doc: DocId(free()?), expect_view_rev: Some(expect), view: ViewId(ID.into()), sheet: None, schema: SCHEMA, body,
        },
    }));
    session.submit(Batch {
        id: String::new(),
        workbook: Some(part.stamp.workbook),
        base: Some(part.stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some("Change the What-if view".into()),
        changes: batch,
    });
    Ok(())
}
