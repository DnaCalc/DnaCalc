//! What a person chose on the board, and how it is kept: in the workbook as a document of this view, with the list it
//! shows and how each list is drawn. A workbook can hold several boards. It says how the list is drawn, never what it calculates; Excel keeps it and doesn't show it.

use crate::ID;
use crate::model::{Axis, Only, Source};
use calc_skin::{DocId, WorkbookId};
use dna_kit::kept::Kept;
use dna_kit::{Session, changes};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The boards of a workbook.
pub(crate) const BOARDS: Kept = Kept { view: ID, schema: 1, noun: "Board", copies: true };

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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Board {
    /// The list that was chosen for it. Without one it shows the list in front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    list: Option<String>,
    #[serde(default)]
    boards: BTreeMap<String, Setting>,
}

/// A lane and a band by what they are called.
pub(crate) type Spot = (String, String);

#[derive(Clone, Copy)]
pub(crate) struct State {
    /// The board has its settings from the page that places it, and doesn't keep others in the workbook.
    pub own: bool,
    /// The list that is shown. `Some("")` asks for a new one.
    pub source: RwSignal<Option<String>>,
    /// The list that a person chose for this board.
    pub list: RwSignal<Option<String>>,
    /// A board that was added and has no list yet.
    pub unset: RwSignal<bool>,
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
            list: RwSignal::new(None),
            unset: RwSignal::new(false),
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
        // A board with choices of its own stays with the list they are for.
        self.list.update(|list| { list.get_or_insert_with(|| source.name.clone()); });
        self.boards.update(|boards| change(boards.entry(source.name.clone()).or_default()));
        self.keep(session);
    }

    pub(crate) fn keep(self, session: Session) {
        if !self.own {
            changes::soon(session, move || keep(session, self));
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

    /// Makes this the board of another list. `keep` writes it in the workbook.
    pub(crate) fn choose(self, name: String) {
        self.list.set(Some(name.clone()));
        self.unset.set(false);
        self.go(Some(name));
    }

    /// Leaves the page that makes a new list.
    pub(crate) fn back(self) {
        self.go(self.list.get_untracked());
    }
}

/// The board that is open. `None` when the workbook has none, or only some of a later version.
fn kept(session: Session) -> Option<(DocId, Board)> {
    let doc = BOARDS.open(session)?;
    Some((doc.id, serde_json::from_value(doc.body).ok()?))
}

/// Shows the board that is open, also after Undo.
pub(crate) fn follow(session: Session, state: State) {
    let kept = Memo::new(move |_| (session.stamp().map(|stamp| stamp.workbook), kept(session)));
    let added = Memo::new(move |_| BOARDS.open(session).is_some_and(|doc| BOARDS.is_added(session, doc.id)));
    Effect::new(move |before: Option<(Option<WorkbookId>, Option<DocId>)>| {
        let (workbook, kept) = kept.get();
        let doc = kept.as_ref().map(|(doc, _)| *doc);
        // The first choice in a workbook makes the document. That is no other board.
        let other = before.is_some_and(|(own, open)| own != workbook || open != doc && (open.is_some() || added.get()));
        let had = kept.is_some();
        let board = kept.map(|(_, board)| board).unwrap_or_default();
        // A workbook that never kept a board leaves what the window shows.
        if !had && !other {
            return (workbook, doc);
        }
        let unset = had && board == Board::default() && added.get();
        let list = state.list.get_untracked();
        if other || list != board.list {
            state.go(if unset { Some(String::new()) } else { board.list.clone() });
            state.list.set(board.list);
        }
        state.unset.set(unset);
        if state.boards.with_untracked(|own| *own != board.boards) {
            state.boards.set(board.boards);
        }
        (workbook, doc)
    });
}

fn keep(session: Session, state: State) -> Result<(), String> {
    let board = Board { list: state.list.get_untracked(), boards: state.boards.get_untracked() };
    if untrack(|| kept(session)).is_some_and(|(_, held)| held == board) {
        return Ok(());
    }
    BOARDS.keep(session, "Change the board", |_, _| Ok((vec![], serde_json::to_value(board).map_err(|error| error.to_string())?)))
}
