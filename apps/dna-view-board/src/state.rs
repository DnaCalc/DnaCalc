//! What a person chose on the board, and how it is kept: in the workbook as this view's own document, under the
//! name of each list. It says how the list is drawn, never what it calculates; Excel keeps it and doesn't show it.

use crate::ID;
use crate::model::{Axis, Only, Source};
use calc_skin::{Batch, Change, Coverage, DocId, PresentationChange, ViewId};
use dna_kit::{Live, Session, changes};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroU128;

const SCHEMA: u32 = 1;

/// A column by its name, so that it is found again after another was put before it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Named {
    pub column: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub month: bool,
}

impl Named {
    pub(crate) fn axis(&self, source: &Source) -> Option<Axis> {
        Some(Axis { column: source.column(&self.column)?, month: self.month })
    }
}

/// How one list is drawn. What is not given is for the board to choose.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Setting {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lanes: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bands: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<String>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_empty: bool,
    /// Lanes that the person added, for a column that has no list of allowed values.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub added: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Boards {
    #[serde(default)]
    boards: BTreeMap<String, Setting>,
}

/// A lane and a band by what they are called.
pub(crate) type Spot = (String, String);

#[derive(Clone, Copy)]
pub(crate) struct State {
    /// The board has its settings from the page that places it, and doesn't keep others in the workbook.
    pub own: bool,
    /// The chosen list. `Some("")` asks for a new one.
    pub source: RwSignal<Option<String>>,
    pub boards: RwSignal<BTreeMap<String, Setting>>,
    pub only: RwSignal<Only>,
    /// The overview of the columns is shown in place of the lanes.
    pub overview: RwSignal<bool>,
    /// All lanes of a column with many values.
    pub every: RwSignal<bool>,
    /// How many cards a lane shows, once more were asked for.
    pub more: RwSignal<BTreeMap<String, u32>>,
    /// Where a new card is being typed, and its text.
    pub adding: RwSignal<Option<Spot>>,
    pub draft: RwSignal<String>,
    pub naming_lane: RwSignal<bool>,
    /// The lane of the card that last had the keyboard.
    pub here: RwSignal<Option<Spot>>,
    pub dragging: RwSignal<Option<u32>>,
    /// The row whose card has the keyboard, and takes it again when it is drawn anew.
    pub follow: RwSignal<Option<u32>>,
    /// The search field takes the keyboard.
    pub find: RwSignal<u32>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            own: false,
            source: RwSignal::new(None),
            boards: RwSignal::new(BTreeMap::new()),
            only: RwSignal::new(Only::default()),
            overview: RwSignal::new(false),
            every: RwSignal::new(false),
            more: RwSignal::new(BTreeMap::new()),
            adding: RwSignal::new(None),
            draft: RwSignal::new(String::new()),
            naming_lane: RwSignal::new(false),
            here: RwSignal::new(None),
            dragging: RwSignal::new(None),
            follow: RwSignal::new(None),
            find: RwSignal::new(0),
        }
    }
}

impl State {
    pub(crate) fn setting(self, source: &Source) -> Setting {
        self.boards.with(|boards| boards.get(&source.name).cloned()).unwrap_or_default()
    }

    /// Changes how a list is drawn, and keeps it.
    pub(crate) fn set(self, session: Session, source: &Source, change: impl FnOnce(&mut Setting)) {
        self.boards.update(|boards| change(boards.entry(source.name.clone()).or_default()));
        self.keep(session);
    }

    pub(crate) fn keep(self, session: Session) {
        if !self.own {
            changes::after(session, || true, move || keep(session, self));
        }
    }

    /// Goes to another list. What was typed and chosen for the one before it goes with it.
    pub(crate) fn go(self, name: Option<String>) {
        self.only.set(Only::default());
        self.overview.set(false);
        self.every.set(false);
        self.more.set(BTreeMap::new());
        self.adding.set(None);
        self.naming_lane.set(false);
        self.here.set(None);
        self.source.set(name);
    }
}

/// The document and its boards. `None` when the workbook has none, or one of a later version.
fn kept(session: Session) -> Option<(DocId, BTreeMap<String, Setting>)> {
    let Live::Ready(part) = session.view_part() else { return None };
    let doc = part.body.documents.iter().find(|doc| doc.view.0 == ID && doc.schema == SCHEMA)?;
    Some((doc.id, serde_json::from_value::<Boards>(doc.body.clone()).ok()?.boards))
}

/// Shows the boards of the workbook that is open, also after Undo.
pub(crate) fn follow(session: Session, state: State) {
    let kept = Memo::new(move |_| kept(session).map(|(_, boards)| boards));
    Effect::new(move |before: Option<bool>| {
        let boards = kept.get();
        let had = boards.is_some();
        // A workbook that never kept a board leaves what the window shows.
        if (had || before == Some(true)) && let boards = boards.unwrap_or_default() && state.boards.with_untracked(|own| *own != boards) {
            state.boards.set(boards);
        }
        had
    });
}

fn keep(session: Session, state: State) -> Result<(), String> {
    let boards = state.boards.get_untracked();
    let Live::Ready(part) = session.view_part() else { return Ok(()) };
    if part.coverage != Coverage::Complete || part.body.opaque {
        return Err("This workbook's views were written by a later version, so the board's choices are not kept.".into());
    }
    let held = kept(session);
    if held.as_ref().is_some_and(|(_, held)| *held == boards) {
        return Ok(());
    }
    let expect = part.stamp.view;
    let body = serde_json::to_value(Boards { boards }).map_err(|error| error.to_string())?;
    let change = match held {
        Some((doc, _)) => PresentationChange::PatchDoc { doc, expect_view_rev: expect, body },
        None => {
            let ids = part.body.documents.iter().map(|doc| doc.id.0.get()).chain(part.body.anchors.iter().map(|anchor| anchor.id.0.get()));
            let id = ids.max().unwrap_or(0).checked_add(1).and_then(NonZeroU128::new).ok_or("The workbook has no free number for a layout.")?;
            PresentationChange::CreateDoc { doc: DocId(id), expect_view_rev: Some(expect), view: ViewId(ID.into()), sheet: None, schema: SCHEMA, body }
        }
    };
    session.submit(Batch {
        id: String::new(),
        workbook: Some(part.stamp.workbook),
        base: Some(part.stamp.model),
        expects: vec![],
        selection_seq: None,
        label: Some("Change the board".into()),
        changes: vec![Change::Presentation(change)],
    });
    Ok(())
}
