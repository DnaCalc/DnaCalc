//! The ordered computation chain over the workbook session.

mod author;
mod commands;
mod names;
mod blocks;
mod draft;
mod home;
mod links;
mod markdown;
mod panel;
mod preview;
mod prose_links;
mod spill;
mod stage;

use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::query::{self, ViewDocumentFacts};
use calc_skin::{AnchorId, Answer, DocId, Selection, SourceRef, Stamp, Target, ViewId};
use dna_kit::page::blocks::{BlockFocus, BlockSpec, Region};
use dna_kit::{
    Composition, Live, Located, Registry, Seam, Session, StripContents, ViewCommand, Watch,
    view::{Contribution, ViewLayout},
};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::num::NonZeroU128;

pub const ID: &str = "notebook";
const SCHEMA: u32 = 1;

/// The work area as a block: a view document places it like any other.
pub const BLOCK: &str = "notebook";

/// The view's own commands on the toolbar of the window.
const TOOLS: &[Contribution] = &[
    Contribution { command: "notebook.new-formula", label: "Formula" },
    Contribution { command: "notebook.prose-below", label: "Text" },
    Contribution { command: "notebook.inserter", label: "Insert" },
    Contribution { command: "notebook.layout", label: "Vertical / Pipeline" },
    Contribution { command: panel::TOGGLE, label: "Keys and help" },
];

/// The view is its work area and a toolbar, with no code of its own.
const COMPOSITION: Composition = Composition {
    id: ID,
    title: "Notebook",
    profile: "jupyter",
    layout: ViewLayout { stage: &[BLOCK], strip: StripContents::General, contributions: TOOLS, ribbon: false, own_entry: true },
    key_tips: None,
    panel: None,
};

/// The Notebook's state for the window, made with its commands.
#[derive(Clone, Copy)]
struct Held(StoredValue<Option<State>, LocalStorage>);

impl Default for Held {
    fn default() -> Self {
        Self(StoredValue::new_local(None))
    }
}

/// The Notebooks of a workbook. Each keeps its own formulas on a worksheet of its own.
pub const NOTEBOOKS: dna_kit::kept::Kept = dna_kit::kept::Kept { view: ID, schema: SCHEMA, noun: "Notebook", copies: false };

fn state(session: Session) -> State {
    let held = session.local::<Held>();
    held.0.get_value().unwrap_or_else(|| {
        let state = State::new(session);
        held.0.set_value(Some(state));
        state
    })
}

pub fn install(registry: &mut Registry) {
    let spec = BlockSpec::new(BLOCK, "Notebook", &[Region::Stage])
        .states(&["reading", "refused"])
        .focus(BlockFocus::Tab)
        .example(serde_json::json!({}), serde_json::json!({}));
    registry.block(spec, |part| stage::mount(state(part.session)).into_any());
    registry.block_commands(BLOCK, |scope, session| {
        session.enable_notebook_keys(BLOCK);
        let state = state(session);
        home::tell_uses(state);
        commands::install(scope, state)
    });
    registry.block_locate(BLOCK, |part, selection| state(part.session).locate(selection));
    registry.block_reveal(BLOCK, |session, target| {
        let state = state(session);
        if let Target::Anchor(id) = target {
            stage::reveal(*id);
        }
        if let Target::Source(source) = target
            && let Ok(snapshot) = state.snapshot()
            && let Some(anchor) = snapshot.part.body.anchors.iter().find(|anchor| anchor.source.as_ref() == Some(source))
        {
            stage::reveal(anchor.id);
        }
    });
    registry.block_dock(panel::spec());
    registry.compose(COMPOSITION);
}

#[derive(Clone, Copy)]
struct State {
    session: Session,
    part: Watch<query::ViewPartOf>,
    item: RwSignal<Option<(calc_skin::WorkbookId, AnchorId)>>,
    workspace: StoredValue<Workspace, LocalStorage>,
    draft: RwSignal<Option<(calc_skin::WorkbookId, Drafting)>>,
    /// What the last link left out, for the workbook it was made in.
    linked: RwSignal<Option<(calc_skin::WorkbookId, Vec<String>)>>,
    author: author::Authoring,
    prose_editor: RwSignal<Option<(calc_skin::WorkbookId, AnchorId)>>,
    /// What is typed in the open Markdown cell. It stays when another view takes the window.
    prose_text: RwSignal<String>,
    /// What to do once the page shows a change: its receipt comes before the text it made.
    waiting: StoredValue<Option<Waiting>, LocalStorage>,
    waits: RwSignal<u64>,
    formula_editor: StoredValue<Option<dna_formula_ui::formula_field::FormulaAssist>, LocalStorage>,
    function_form: RwSignal<Option<calc_skin::WorkbookId>>,
    inserter: RwSignal<Option<(calc_skin::WorkbookId, blocks::Choice)>>,
    chart_sheet: RwSignal<Option<(calc_skin::WorkbookId, Sheet)>>,
    tree: RwSignal<Option<(calc_skin::WorkbookId, AnchorId)>>,
    rows: RwSignal<BTreeMap<(calc_skin::WorkbookId, AnchorId), RowControls>>,
    /// The last change the workbook took. The page may not show it yet.
    accepted: RwSignal<Option<Stamp>>,
    /// Commands given while a change was on its way, such as keys typed fast. They run in order after it.
    queue: StoredValue<std::collections::VecDeque<Box<dyn FnOnce() -> Result<(), String>>>, LocalStorage>,
    links: Memo<links::Links>,
    /// What the names of its results are in the workbook now.
    names: Memo<names::Current>,
    /// The Notebook that is to be deleted, while the person is asked about its worksheet.
    leaving: RwSignal<Option<home::Leaving>>,
    /// Text is being typed somewhere in the Notebook.
    typing: RwSignal<bool>,
}

struct Waiting {
    at: Stamp,
    run: Box<dyn FnOnce()>,
}

#[derive(Clone, PartialEq)]
enum Drafting {
    /// The workbook is being read.
    Reading,
    /// A draft of the workbook as it was at this revision.
    Read(calc_skin::Revision, draft::Draft),
    Refused(String),
}

#[derive(Default)]
struct Workspace {
    /// Which question about the workbook's formulas is the latest; an older answer is dropped.
    asked: u64,
    owner: Option<calc_skin::WorkbookId>,
    copied: Option<CopiedCell>,
    delete_armed: Option<(calc_skin::WorkbookId, AnchorId)>,
}

#[derive(Clone)]
struct CopiedCell {
    item: Item,
    binding: Option<SourceRef>,
    cut: bool,
    /// It was a formula of the Notebook's own.
    own: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Chain {
    /// Which Notebook it is, in a workbook with several. `dna_kit::kept` gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default)]
    layout: Layout,
    #[serde(default)]
    cells: Vec<Item>,
    /// An anchor on the worksheet that holds the Notebook's own formulas. The sheet is known by this,
    /// not by its name: a person may rename it, and may have a sheet with the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    home: Option<AnchorId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Layout {
    #[default]
    Vertical,
    Pipeline,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Item {
    id: AnchorId,
    #[serde(flatten)]
    kind: Kind,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    owned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    output_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lane_columns: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    folded: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    line_numbers: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum Kind {
    Control {
        label: String,
        address: String,
        control: blocks::InputControl,
    },
    Chart { address: String, #[serde(default)] requires: Option<AnchorId> },
    /// A new cell that has not been run. Its text stays with the workbook until it is.
    CodeSlot {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
    },
    Formula,
    Function {
        name: String,
        #[serde(default)]
        owns_name: bool,
        /// What the Notebook defined under this name. Older ones don't say.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        formula: Option<String>,
    },
    Table { name: Option<String> },
    Prose { markdown: String, #[serde(default, skip_serializing_if = "Vec::is_empty")] links: Vec<prose_links::Link> },
}

#[derive(Clone, Copy)]
struct RowControls {
    offset: u32,
    limit: u32,
    sort: Option<calc_skin::RowSort>,
}

impl Default for RowControls {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: 20,
            sort: None,
        }
    }
}

impl Item {
    fn new(id: AnchorId, kind: Kind) -> Self {
        Self {
            id,
            kind,
            owned: false,
            output_name: None,
            lane_columns: None,
            folded: false,
            line_numbers: false,
        }
    }

    fn owns_cell(&self) -> bool {
        self.owned || self.lane_columns.is_some()
    }
}

struct Snapshot {
    part: Answer<query::ViewPartFacts>,
    doc: Option<DocId>,
    chain: Chain,
}

impl State {
    fn new(session: Session) -> Self {
        let part = session.watch(query::ViewPartOf);
        Self {
            session,
            part,
            item: RwSignal::new(None),
            workspace: StoredValue::new_local(Workspace::default()),
            draft: RwSignal::new(None),
            linked: RwSignal::new(None),
            author: author::Authoring::new(session),
            prose_editor: RwSignal::new(None),
            prose_text: RwSignal::new(String::new()),
            waiting: StoredValue::new_local(None),
            waits: RwSignal::new(0),
            formula_editor: StoredValue::new_local(None),
            function_form: RwSignal::new(None),
            inserter: RwSignal::new(None),
            chart_sheet: RwSignal::new(None),
            tree: RwSignal::new(None),
            rows: RwSignal::new(BTreeMap::new()),
            accepted: RwSignal::new(None),
            queue: StoredValue::new_local(Default::default()),
            links: links::follow(session, part),
            names: names::follow(session, part),
            leaving: RwSignal::new(None),
            typing: session.local::<dna_kit::view::FieldEntry>().0,
        }
    }

    fn snapshot(self) -> Result<Snapshot, String> {
        let mut snapshot = snapshot(self.session, self.part)?;
        self.names.with(|names| names.correct(&mut snapshot.chain));
        Ok(snapshot)
    }

    /// Sends a change and notes when the workbook has taken it.
    fn send(self, batch: calc_skin::Batch, after: impl FnOnce(Stamp) + 'static) {
        self.session.submit_then_with_stamp(batch, move |at| {
            self.accepted.set(Some(at));
            after(at);
        });
    }

    /// A change is on its way, or taken and not on the page yet: what is asked now would act on the old Notebook.
    fn unsettled(self) -> bool {
        if self.author.asking.get() || matches!(self.session.seam(), Seam::Queued | Seam::Previewing | Seam::Committing) {
            return true;
        }
        if self.names.with(|names| *names == names::Current::Reading) {
            return true;
        }
        let Some(at) = self.accepted.get() else { return false };
        let behind = |shown: Stamp| shown.workbook == at.workbook && (shown.model < at.model || shown.view < at.view);
        self.session.stamp().is_some_and(behind)
            || self.snapshot().is_ok_and(|snapshot| {
                let shown = snapshot.part.stamp;
                shown.workbook == at.workbook && shown.view < at.view
            })
    }

    /// Runs `act` now, or after the change that is on its way.
    fn in_turn(self, act: impl FnOnce() -> Result<(), String> + 'static) -> Result<(), String> {
        if !self.queue.with_value(|queue| queue.is_empty()) || untrack(|| self.unsettled()) {
            self.queue.update_value(|queue| queue.push_back(Box::new(act)));
            self.waits.update(|count| *count += 1);
            return Ok(());
        }
        act()
    }

    fn follow_queue(self) {
        Effect::new(move |_| {
            self.waits.track();
            if self.unsettled() || self.queue.with_value(|queue| queue.is_empty()) {
                return;
            }
            // A change that waits for the person's word ends what was typed after it.
            if matches!(self.session.seam(), Seam::Review(_)) {
                self.queue.update_value(|queue| queue.clear());
                return;
            }
            let next = self.queue.try_update_value(|queue| queue.pop_front()).flatten();
            if let Some(Err(reason)) = next.map(untrack) {
                self.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
            self.waits.update(|count| *count += 1);
        });
    }

    /// Submits the change, and runs `after` when the page shows the Notebook it made.
    fn submit_shown(self, batch: calc_skin::Batch, after: impl FnOnce() + 'static) {
        self.send(batch, move |at| {
            if untrack(|| self.snapshot()).is_ok_and(|snapshot| snapshot.part.stamp.view >= at.view) {
                return after();
            }
            self.waiting.set_value(Some(Waiting { at, run: Box::new(after) }));
            self.waits.update(|count| *count += 1);
        });
    }

    fn follow_shown(self) {
        Effect::new(move |_| {
            self.waits.track();
            let Ok(shown) = self.snapshot().map(|snapshot| snapshot.part.stamp) else { return };
            let ready = self.waiting.with_value(|waiting| waiting.as_ref().is_some_and(|waiting| {
                shown.workbook != waiting.at.workbook || shown.view >= waiting.at.view
            }));
            if ready
                && let Some(waiting) = self.waiting.try_update_value(Option::take).flatten()
                && shown.workbook == waiting.at.workbook
            {
                untrack(waiting.run);
            }
        });
    }

    fn row_controls(self, id: AnchorId) -> RowControls {
        self.session
            .stamp()
            .and_then(|stamp| {
                self.rows
                    .with(|rows| rows.get(&(stamp.workbook, id)).copied())
            })
            .unwrap_or_default()
    }

    fn change_rows(
        self,
        id: AnchorId,
        change: impl FnOnce(&mut RowControls),
    ) -> Result<(), String> {
        let stamp = self.session.stamp().ok_or("Open a workbook first.")?;
        self.rows.update(|rows| {
            rows.retain(|(book, _), _| *book == stamp.workbook);
            change(rows.entry((stamp.workbook, id)).or_default());
        });
        Ok(())
    }

    fn locate(self, selection: &Selection) -> Located {
        let Ok(snapshot) = self.snapshot() else {
            return Located::Absent;
        };
        // An empty Notebook has no cells for the selection to be missing from.
        if snapshot.chain.cells.is_empty() {
            return Located::Exact;
        }
        if selection.active.is_some_and(|at| {
            snapshot.chain.cells.iter().any(|item| {
                snapshot
                    .anchor(item.id)
                    .and_then(|anchor| anchor.area)
                    .and_then(|area| area.area())
                    .is_some_and(|area| at.cell().is_some_and(|at| area.contains(at)))
            })
        }) {
            Located::Exact
        } else {
            Located::Absent
        }
    }

    fn select(self, stamp: Stamp, id: AnchorId, source: Option<&SourceRef>) {
        self.item.set(Some((stamp.workbook, id)));
        self.leave_prose(id);
        self.workspace
            .update_value(|state| state.delete_armed = None);
        if let Some(at) = source.and_then(first_cell) {
            if self.session.active() != Some(at) {
                self.session.select_cell(at);
            }
        }
    }

    /// Another Notebook is open: what was chosen and begun in the one before it is done.
    fn turn(self) {
        self.item.set(None);
        self.draft.set(None);
        self.linked.set(None);
        self.prose_editor.set(None);
        self.inserter.set(None);
        self.function_form.set(None);
        self.tree.set(None);
        self.author.close();
    }

    /// Moving to another cell closes an open Markdown cell, unless its words are still to be saved.
    fn leave_prose(self, to: AnchorId) {
        let Some((_, open)) = self.prose_editor.get_untracked().filter(|(_, open)| *open != to) else {
            return;
        };
        let saved = untrack(|| self.snapshot()).is_ok_and(|snapshot| {
            snapshot.chain.cells.iter().find(|item| item.id == open).is_none_or(|item| {
                untrack(|| prose_links::words(self.session, &snapshot, &item.kind))
                    .is_some_and(|words| self.prose_text.with_untracked(|text| *text == words))
            })
        });
        if saved {
            self.prose_editor.set(None);
        }
    }

    fn selected(self, snapshot: &Snapshot) -> Option<usize> {
        self.item
            .get()
            .and_then(|(workbook, id)| {
                (workbook == snapshot.part.stamp.workbook)
                    .then(|| snapshot.chain.cells.iter().position(|item| item.id == id))
                    .flatten()
            })
            .or_else(|| {
                let active = self.session.active();
                snapshot.chain.cells.iter().position(|item| {
                    active.is_some() && snapshot.source(item.id).and_then(first_cell) == active
                })
            })
            .or_else(|| (!snapshot.chain.cells.is_empty()).then_some(0))
    }
}

/// The Notebook of the workbook as the page has it.
fn snapshot(session: Session, watch: Watch<query::ViewPartOf>) -> Result<Snapshot, String> {
    let part = match session.read(watch) {
        Live::Ready(part) => part,
        Live::Refused(reason) => {
            return Err(format!("Could not read the Notebook: {reason:?}"));
        }
        _ => return Err("Loading Notebook…".into()),
    };
    if part.body.opaque {
        return Err("This version of DNA Calc cannot read the workbook’s views.".into());
    }
    let document = NOTEBOOKS.open_in(session, &part)
        .or_else(|| part.body.documents.iter().find(|doc| doc.view.0 == ID && doc.sheet.is_none()));
    let (doc, chain) = match document {
        Some(ViewDocumentFacts {
            id,
            schema: SCHEMA,
            body,
            ..
        }) => {
            let chain: Chain = serde_json::from_value(body.clone())
                .map_err(|error| format!("Could not read the Notebook: {error}"))?;
            (Some(*id), chain)
        }
        Some(_) => return Err("This Notebook was written in a different format.".into()),
        None => (None, Chain::default()),
    };
    Ok(Snapshot { part, doc, chain })
}

impl Snapshot {
    fn anchor(&self, id: AnchorId) -> Option<&query::AnchorFacts> {
        self.part.body.anchors.iter().find(|anchor| anchor.id == id)
    }

    fn source(&self, id: AnchorId) -> Option<&SourceRef> {
        self.anchor(id)?.source.as_ref()
    }

    fn next_id(&self) -> Result<NonZeroU128, String> {
        self.chain
            .cells
            .iter()
            .map(|item| item.id.0.get())
            .chain(self.chain.home.map(|id| id.0.get()))
            .chain(
                self.part
                    .body
                    .anchors
                    .iter()
                    .map(|anchor| anchor.id.0.get()),
            )
            .chain(self.part.body.documents.iter().map(|doc| doc.id.0.get()))
            .max()
            .unwrap_or_default()
            .checked_add(1)
            .and_then(NonZeroU128::new)
            .ok_or_else(|| "The workbook has no available Notebook item ID.".into())
    }
}

fn first_cell(source: &SourceRef) -> Option<Key> {
    match source {
        SourceRef::Cells { areas, .. } => areas.first().map(|area| area.0),
        SourceRef::Spill { anchor } => Some(*anchor),
        _ => None,
    }
}

fn source_area(area: Area) -> SourceRef {
    SourceRef::Cells {
        sheet: Sheet(area.0.0, area.0.1),
        areas: vec![area],
    }
}
