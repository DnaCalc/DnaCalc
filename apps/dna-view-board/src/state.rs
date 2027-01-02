//! What a person chose on the board, and how it is kept: in the workbook as a document of this view, with the list it
//! shows and how each list is drawn. A workbook can hold several boards. It says how the list is drawn, never what it calculates; Excel keeps it and doesn't show it.

use crate::ID;
use crate::figures::{Figures, Piece};
use crate::model::{Axis, Only, Source};
use crate::sources::Known;
use calc_skin::grid::Key;
use calc_skin::{AnchorId, DocId, SourceRef, WorkbookId};
use dna_kit::kept::Kept;
use dna_kit::{Live, Session, changes};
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
    /// What the board shows of the rest of the workbook.
    #[serde(skip_serializing_if = "Figures::is_empty")]
    pub figures: Figures,
    /// What a person may not change on this board, although the workbook would take it.
    #[serde(skip_serializing_if = "Fixed::none")]
    pub fixed: Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Fixed {
    /// Cards stay in their lanes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cards: bool,
    /// No new cards and lanes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub new: bool,
    /// The values above the lanes are only shown.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub values: bool,
}

impl Fixed {
    fn none(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Board {
    /// The list that was chosen for it. Without one it shows the list in front.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    list: Option<String>,
    #[serde(default)]
    boards: BTreeMap<String, Setting>,
    /// Where the lists above stand, so that the board stays with a list whose table or worksheet gets another name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    stands: BTreeMap<String, AnchorId>,
    /// The headers of lists that a person pointed out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    heads: Vec<Piece>,
}

impl Board {
    /// With each list under the name that it has `now`.
    fn renamed(mut self, now: impl Fn(&str, AnchorId) -> Option<String>) -> Self {
        let names: Vec<_> = self.stands.iter()
            .filter_map(|(old, id)| {
                let new = now(old, *id)?;
                (new != *old).then(|| (old.clone(), new))
            })
            .collect();
        if let Some((_, new)) = names.iter().find(|(old, _)| self.list.as_ref() == Some(old)) {
            self.list = Some(new.clone());
        }
        // All are taken out before one is put back, since two lists can have changed names with each other.
        let taken: Vec<_> = names.into_iter()
            .map(|(old, new)| (new, self.boards.remove(&old), self.stands.remove(&old)))
            .collect();
        for (new, setting, stand) in taken {
            if let Some(setting) = setting { self.boards.insert(new.clone(), setting); }
            if let Some(stand) = stand { self.stands.insert(new, stand); }
        }
        self
    }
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
    /// The workbook has no board yet, and the person is asked whether they want one.
    pub asks: RwSignal<bool>,
    pub boards: RwSignal<BTreeMap<String, Setting>>,
    /// The workbook whose settings these are. The window can go to another workbook while the Board isn't shown.
    pub of: RwSignal<Option<WorkbookId>>,
    /// The table or the first cell of each list of the workbook.
    pub places: RwSignal<BTreeMap<String, SourceRef>>,
    /// The first row's first cell of each list, and what a formula can name.
    pub firsts: RwSignal<BTreeMap<String, Key>>,
    pub known: RwSignal<Known>,
    /// The headers of lists that a person pointed out.
    pub heads: RwSignal<Vec<Piece>>,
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
    /// The column that made the lanes of each list when nobody had chosen one.
    pub settled: RwSignal<BTreeMap<String, Named>>,
    /// While a filter is on: the list and the rows whose cards are there.
    pub filtered: RwSignal<Option<(String, Vec<u32>)>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            own: false,
            source: RwSignal::new(None),
            list: RwSignal::new(None),
            unset: RwSignal::new(false),
            asks: RwSignal::new(false),
            boards: RwSignal::new(BTreeMap::new()),
            of: RwSignal::new(None),
            places: RwSignal::new(BTreeMap::new()),
            firsts: RwSignal::new(BTreeMap::new()),
            known: RwSignal::new(Known::default()),
            heads: RwSignal::new(Vec::new()),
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
            settled: RwSignal::new(BTreeMap::new()),
            filtered: RwSignal::new(None),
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
        if !self.own && crate::edits::writable(session) {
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

    /// Whether the workbook has no board yet, so that a person decides first if they want one. `None` until it is read.
    pub(crate) fn fresh(self, session: Session) -> Option<bool> {
        if self.own || self.list.with(Option::is_some) || self.boards.with(|boards| !boards.is_empty()) {
            return Some(false);
        }
        matches!(session.view_part(), Live::Ready(_)).then(|| BOARDS.open(session).is_none())
    }

    /// Leaves the page that makes a new list.
    pub(crate) fn back(self) {
        self.go(self.list.get_untracked());
    }
}

/// The board that is open. `None` when the workbook has none, or only some of a later version.
fn kept(session: Session, state: State) -> Option<(DocId, Board)> {
    read(session, state, BOARDS.open(session)?)
}

/// How a board of the workbook draws this list: the open one, or else the first that knows it. A board on a page of an App has it from there.
pub(crate) fn drawn(session: Session, state: State, list: &str) -> Option<Setting> {
    BOARDS.open(session).into_iter().chain(BOARDS.documents(session)).find_map(|doc| read(session, state, doc)?.1.boards.remove(list))
}

/// How the open board draws this list, as this answer about the workbook's views has it.
pub(crate) fn held(session: Session, part: &calc_skin::Answer<calc_skin::query::ViewPartFacts>, list: &str) -> Option<Setting> {
    let board: Board = serde_json::from_value(untrack(|| BOARDS.open_in(session, part))?.body.clone()).ok()?;
    board.boards.get(list).cloned()
}

fn read(session: Session, state: State, doc: calc_skin::query::ViewDocumentFacts) -> Option<(DocId, Board)> {
    let board: Board = serde_json::from_value(doc.body).ok()?;
    if board.stands.is_empty() && board.heads.is_empty() && board.boards.values().all(|setting| setting.figures.is_empty()) {
        return Some((doc.id, board));
    }
    let Live::Ready(part) = session.view_part() else { return None };
    let now = |old: &str, id: AnchorId| {
        let source = part.body.anchors.iter().find(|anchor| anchor.id == id)?.source.as_ref()?;
        // The list that begins there. Two names can stand for the same cells.
        let known = state.places.with(|places| (places.get(old) != Some(source)).then(|| places.iter().find(|(_, place)| *place == source).map(|(name, _)| name.clone())));
        match known {
            None => return Some(old.to_owned()),
            Some(Some(name)) => return Some(name),
            Some(None) => {}
        }
        // Until the lists are read again only a table says its own name.
        if let SourceRef::Table { name, .. } = source { Some(name.clone()) } else { None }
    };
    let mut board = board.renamed(now);
    let gone = |id| !part.body.anchors.iter().any(|anchor| anchor.id == id && anchor.source.is_some());
    for setting in board.boards.values_mut() {
        setting.figures.lose(gone);
    }
    board.heads.iter_mut().for_each(|piece| piece.lose(&gone));
    Some((doc.id, board))
}

/// Shows the board that is open, also after Undo.
pub(crate) fn follow(session: Session, state: State) {
    let kept = Memo::new(move |_| (session.stamp().map(|stamp| stamp.workbook), kept(session, state)));
    let added = Memo::new(move |_| BOARDS.open(session).is_some_and(|doc| BOARDS.is_added(session, doc.id)));
    Effect::new(move |before: Option<(Option<WorkbookId>, Option<DocId>)>| {
        let (workbook, kept) = kept.get();
        let doc = kept.as_ref().map(|(doc, _)| *doc);
        // The first choice in a workbook makes the document. That is no other board.
        let other = before.is_some_and(|(own, open)| own != workbook || open != doc && (open.is_some() || added.get()));
        let held = state.of.get_untracked();
        let other = other || held.is_some() && held != workbook;
        state.of.set(workbook);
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
        if state.heads.with_untracked(|own| *own != board.heads) {
            state.heads.set(board.heads);
        }
        if state.boards.with_untracked(|own| *own != board.boards) {
            state.boards.set(board.boards);
        }
        (workbook, doc)
    });
}

fn keep(session: Session, state: State) -> Result<(), String> {
    let mut board = Board { list: state.list.get_untracked(), boards: state.boards.get_untracked(), stands: BTreeMap::new(), heads: state.heads.get_untracked() };
    if let Some((_, held)) = untrack(|| kept(session, state)) {
        if (&held.list, &held.boards, &held.heads) == (&board.list, &board.boards, &board.heads) {
            return Ok(());
        }
        board.stands = held.stands;
    }
    let places = state.places.get_untracked();
    BOARDS.keep(session, "Change the board", |part, free| {
        let mut changes = Vec::new();
        for name in board.boards.keys().chain(&board.list) {
            if let Some(place) = places.get(name) {
                board.stands.insert(name.clone(), BOARDS.anchor(part, free, place.clone(), &mut changes)?);
            }
        }
        let sheets = untrack(|| crate::figures::sheets(session));
        for (name, setting) in &mut board.boards {
            if let Some(at) = state.firsts.with_untracked(|firsts| firsts.get(name).copied()) {
                state.known.with_untracked(|known| setting.figures.part(|text| crate::figures::pieces(text, at, &sheets, known)));
            }
            setting.figures.bind(|source| BOARDS.anchor(part, free, source, &mut changes))?;
        }
        for piece in &mut board.heads {
            piece.bind(&mut |source| BOARDS.anchor(part, free, source, &mut changes))?;
        }
        board.stands.retain(|name, _| board.boards.contains_key(name) || board.list.as_ref() == Some(name));
        Ok((changes, serde_json::to_value(&board).map_err(|error| error.to_string())?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_stays_with_lists_whose_names_change() {
        let id = |number| AnchorId(std::num::NonZeroU128::new(number).unwrap());
        let setting = |title: &str| Setting { title: Some(title.into()), ..Setting::default() };
        let board = |list: &str, first: &str, second: &str| Board {
            list: Some(list.into()),
            boards: [(first.into(), setting("one")), (second.into(), setting("two")), ("Named".into(), setting("three"))].into(),
            stands: [(first.into(), id(1)), (second.into(), id(2))].into(), heads: Vec::new(),
        };
        let now = |names: [&'static str; 2]| move |_: &str, at: AnchorId| Some(names[at.0.get() as usize - 1].to_owned());
        assert_eq!(board("Jobs", "Jobs", "Trips").renamed(now(["Work", "Trips"])), board("Work", "Work", "Trips"));
        assert_eq!(board("Jobs", "Jobs", "Trips").renamed(now(["Trips", "Jobs"])), board("Trips", "Trips", "Jobs"));
        assert_eq!(board("Jobs (worksheet)", "Jobs (worksheet)", "Jobs").renamed(now(["Work (worksheet)", "Jobs"])), board("Work (worksheet)", "Work (worksheet)", "Jobs"));
        // A list that is gone keeps its settings, which Undo needs.
        assert_eq!(board("Jobs", "Jobs", "Trips").renamed(|_, _| None), board("Jobs", "Jobs", "Trips"));
    }
}
