//! New cells of the Notebook's own. They are typed where they will stand, and get their place on the Notebook's
//! worksheet when they run. A person sees names, not addresses.

use super::{home, preview, Area, Item, Key, Kind, Sheet, Snapshot, State, first_cell, source_area, stage};
use calc_skin::{
    AnchorId, Answer, Change, ModelChange, NameChange, Placement, PlacementKind, PlacementShape,
    PresentationChange, Refusal, SourceRef, WorkbookId, query,
};
use dna_formula_ui::formula_field::FormulaAssist;
use dna_kit::named_line::{self, Line};
use dna_kit::{Seam, Session};
use leptos::prelude::*;

/// What a person typed into a cell, as it goes into the workbook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    /// The name before the equals sign: the words as typed, and the workbook name.
    pub(super) name: Option<(String, String)>,
    /// A value as typed, or a formula with its equals sign.
    pub(super) text: String,
}

impl Entry {
    /// `=SUM(Costs)`, `SUM(Costs)`, `120`, `"West"` and `Total = SUM(Costs)` are all entries.
    pub(super) fn read(typed: &str) -> Result<Self, String> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Err("Type a formula or a value first.".into());
        }
        if typed.starts_with(['=', '\'']) || named_line::is_value(typed) {
            return Ok(Self { name: None, text: typed.into() });
        }
        let name = typed.split_once('=').map(|(name, _)| name.trim()).filter(|name| is_name(name));
        let line = match name {
            Some(_) => Line::read(typed)?,
            None => Line { label: String::new(), name: String::new(), entry: named_line::entry(typed) },
        };
        if line.entry.is_empty() {
            return Err("Type a value or a formula after the equals sign.".into());
        }
        Ok(Self { name: name.map(|_| (line.label, line.name)), text: line.entry })
    }

    /// `LAMBDA(…)` and nothing after it: a function, which has a name and no cell.
    fn is_function(&self) -> bool {
        let text = self.text.trim_start_matches('=').trim();
        let Some(rest) = text.get(..7).filter(|start| start.eq_ignore_ascii_case("LAMBDA(")).map(|_| &text[6..]) else {
            return false;
        };
        let (mut depth, mut quoted) = (0_u32, false);
        for (at, c) in rest.char_indices() {
            match c {
                '"' => quoted = !quoted,
                '(' if !quoted => depth += 1,
                ')' if !quoted => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return at + 1 == rest.len();
                    }
                }
                _ => {}
            }
        }
        false
    }
}

/// Words that can stand before the equals sign as a name. `A1*2 = 4` and `IF(x) = 1` compare; they name nothing.
fn is_name(text: &str) -> bool {
    text.chars().next().is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '\\'))
        && text.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\' | '?' | ' '))
}

/// Where the open new cell is drawn: where it will stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    Top,
    After(AnchorId),
    Slot(AnchorId),
}

/// What follows when the new cell has run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Then {
    Stay,
    /// The next cell, or a new one after the last, as in Jupyter.
    Next,
    /// A new cell right below.
    Insert,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Request {
    workbook: WorkbookId,
    /// Columns to keep free for the result; 0 leaves it to the result.
    columns: u32,
    place: Place,
}

#[derive(Clone, Copy)]
pub(super) struct Authoring {
    session: Session,
    request: RwSignal<Option<Request>>,
    pub(super) text: RwSignal<String>,
    /// The workbook is being asked where the cell can stand.
    pub(super) asking: RwSignal<bool>,
    /// The text on its way into the workbook, to give back when it is refused.
    sent: RwSignal<Option<(Request, String)>>,
    /// The field of the open cell, with the number of the cell it was opened for.
    pub(super) editor: StoredValue<Option<(u64, FormulaAssist)>, LocalStorage>,
    /// Counts the times the field wants the keyboard.
    wants_keys: RwSignal<u64>,
}

impl Authoring {
    pub(super) fn new(session: Session) -> Self {
        Self {
            session,
            request: RwSignal::new(None),
            text: RwSignal::new(String::new()),
            asking: RwSignal::new(false),
            sent: RwSignal::new(None),
            editor: StoredValue::new_local(None),
            wants_keys: RwSignal::new(0),
        }
    }

    /// Opens a new cell after the chosen one, or the one that is open already.
    pub(super) fn open(self, state: State) -> Result<(), String> {
        let snapshot = state.snapshot()?;
        if self.text.with_untracked(|text| !text.trim().is_empty()) && self.place(state).is_some() {
            self.take_keys();
            return Ok(());
        }
        // The chosen cell may have been made just now, and not be on the page yet.
        let workbook = snapshot.part.stamp.workbook;
        let after = state.item.get_untracked().filter(|(book, _)| *book == workbook).map(|(_, id)| id)
            .or_else(|| state.selected(&snapshot).map(|index| snapshot.chain.cells[index].id));
        self.open_at(state, after.map_or(Place::Top, Place::After))
    }

    /// Opens a new cell in this place. Text that waits in another one is kept there first.
    pub(super) fn open_at(self, state: State, place: Place) -> Result<(), String> {
        let workbook = self.session.stamp().ok_or("Open a workbook first.")?.workbook;
        let now = untrack(|| self.place(state));
        if now == Some(place) {
            self.take_keys();
            return Ok(());
        }
        if now.is_some() && self.unsaved(state) {
            return self.park(state, move || {
                if let Err(reason) = self.open_at(state, place) {
                    self.session.refuse(Refusal::Invalid { reason });
                }
            });
        }
        let snapshot = state.snapshot()?;
        let kept = match place {
            Place::Slot(id) => snapshot.chain.cells.iter().find(|item| item.id == id),
            _ => None,
        };
        self.text.set(match kept.map(|item| &item.kind) {
            Some(Kind::CodeSlot { text }) => text.clone(),
            _ => String::new(),
        });
        // A formula that is typed again after its cell was deleted keeps its columns.
        let columns = kept.and_then(|item| item.lane_columns).unwrap_or(0);
        self.request.set(Some(Request { workbook, columns, place }));
        self.take_keys();
        Ok(())
    }

    /// Shows the first cell of an empty Notebook, with the keyboard when nothing else has it.
    pub(super) fn offer_first(self, state: State, keys: bool) {
        let Some(stamp) = untrack(|| self.session.stamp()) else { return };
        if untrack(|| self.place(state)).is_none() {
            self.text.set(String::new());
            self.request.set(Some(Request { workbook: stamp.workbook, columns: 0, place: Place::Top }));
        }
        if keys && stage::keyboard_is_free() {
            self.take_keys();
        }
    }

    pub(super) fn take_keys(self) {
        self.wants_keys.update(|count| *count += 1);
    }

    pub(super) fn columns(self, state: State, columns: u32) -> Result<(), String> {
        let mut request = untrack(|| self.current(state)).ok_or("Add a formula first.")?;
        if columns >= 16_384 {
            return Err("Leave space for an array lane and its spacer column.".into());
        }
        request.columns = columns;
        self.request.set(Some(request));
        Ok(())
    }

    pub(super) fn close(self) {
        self.request.set(None);
        self.text.set(String::new());
    }

    fn current(self, _: State) -> Option<Request> {
        self.request.get().filter(|request| {
            self.session.stamp().is_some_and(|stamp| stamp.workbook == request.workbook)
        })
    }

    pub(super) fn place(self, state: State) -> Option<Place> {
        let request = self.current(state)?;
        let snapshot = state.snapshot().ok()?;
        let held = |id: AnchorId| snapshot.chain.cells.iter().any(|item| item.id == id);
        Some(match request.place {
            Place::Slot(id) | Place::After(id) if !held(id) => {
                snapshot.chain.cells.last().map_or(Place::Top, |last| Place::After(last.id))
            }
            place => place,
        })
    }

    /// The open cell has text that is only here.
    fn unsaved(self, state: State) -> bool {
        let text = self.text.get_untracked();
        match untrack(|| self.place(state)) {
            Some(Place::Slot(id)) => {
                let saved = untrack(|| state.snapshot()).ok().and_then(|snapshot| {
                    snapshot.chain.cells.into_iter().find(|item| item.id == id).map(|item| item.kind)
                });
                match saved {
                    Some(Kind::CodeSlot { text: saved }) => saved != text,
                    _ => false,
                }
            }
            Some(_) => !text.trim().is_empty(),
            None => false,
        }
    }

    /// Escape: back to the keys between cells. Text that has not run stays in the Notebook, marked as such.
    pub(super) fn leave(self, state: State) -> Result<(), String> {
        stage::focus_chain();
        if self.unsaved(state) {
            return self.park(state, || {});
        }
        let empty = state.snapshot().is_ok_and(|snapshot| snapshot.chain.cells.is_empty());
        if let (Some(Place::Slot(id)), Ok(snapshot)) = (untrack(|| self.place(state)), state.snapshot()) {
            state.select(snapshot.part.stamp, id, None);
        }
        if !empty {
            self.close();
        }
        Ok(())
    }

    /// Text that has not run stays in this Notebook when the person goes to the list of Notebooks.
    pub(super) fn put_away(self, state: State) -> Result<(), String> {
        if self.unsaved(state) { self.park(state, || {}) } else { Ok(()) }
    }

    /// Keeps the open cell's text in the Notebook without running it.
    fn park(self, state: State, then: impl FnOnce() + 'static) -> Result<(), String> {
        let snapshot = state.snapshot()?;
        let place = untrack(|| self.place(state)).ok_or("Add a formula first.")?;
        let mut chain = snapshot.chain.clone();
        let kind = Kind::CodeSlot { text: self.text.get_untracked() };
        let id = put(&snapshot, &mut chain.cells, place, |item| item.kind = kind)?;
        let batch = state.prepare_batch(&snapshot, &chain, vec![], "Keep Notebook text")?;
        let stamp = snapshot.part.stamp;
        state.submit_shown(batch, move || {
            self.close();
            state.select(stamp, id, None);
            then();
        });
        Ok(())
    }

    /// Runs the open cell: its result decides where it stands.
    pub(super) fn submit(self, state: State, text: String, then: Then) -> Result<(), String> {
        let request = Request {
            place: untrack(|| self.place(state)).ok_or("Add a formula first.")?,
            ..untrack(|| self.current(state)).ok_or("Add a formula first.")?
        };
        self.submit_at(state, request, text, then)
    }

    /// Runs the kept text of a cell that is not open.
    pub(super) fn submit_slot(self, state: State, id: AnchorId, then: Then) -> Result<(), String> {
        let snapshot = state.snapshot()?;
        if untrack(|| self.place(state)) == Some(Place::Slot(id)) {
            return self.submit(state, self.text.get_untracked(), then);
        }
        let Some(Kind::CodeSlot { text }) = snapshot.chain.cells.iter().find(|item| item.id == id).map(|item| &item.kind) else {
            return Err("That formula slot was removed.".into());
        };
        let request = Request { workbook: snapshot.part.stamp.workbook, columns: 0, place: Place::Slot(id) };
        self.submit_at(state, request, text.clone(), then)
    }

    /// Whether the open cell's text reads as words rather than as a formula.
    pub(super) fn plain_words(self) -> bool {
        self.text.with_untracked(|text| !text.trim_start().starts_with('=') && !text.contains(" = "))
    }

    /// Adds a cell with this text below or above the chosen one.
    pub(super) fn submit_below(self, state: State, text: String, below: bool) -> Result<(), String> {
        let snapshot = state.snapshot()?;
        let index = state.selected(&snapshot).map(|index| index + usize::from(below)).unwrap_or(0);
        let place = index.checked_sub(1).map_or(Place::Top, |index| Place::After(snapshot.chain.cells[index].id));
        self.submit_at(state, Request { workbook: snapshot.part.stamp.workbook, columns: 0, place }, text, Then::Stay)
    }

    fn submit_at(self, state: State, request: Request, text: String, then: Then) -> Result<(), String> {
        if !matches!(self.session.seam(), Seam::Idle) || self.asking.get_untracked() {
            return Err("Finish the change in progress first.".into());
        }
        let entry = Entry::read(&text)?;
        if let Some((_, name)) = entry.name.as_ref().filter(|_| entry.is_function()) {
            return super::names::define_lambda(state, name.clone(), entry.text.clone(), Some(request.place), move || {
                self.close();
                self.go_on(state, then);
            });
        }
        self.asking.set(true);
        measure(state, entry.text.clone(), None, move |columns| {
            let columns = columns.max(request.columns);
            locate(state, columns, move |placement| {
                self.asking.set(false);
                let done = placement.and_then(|placement| self.enter(state, request, text, entry, columns, placement, then));
                if let Err(reason) = done {
                    self.take_keys();
                    self.session.refuse(Refusal::Invalid { reason });
                }
            });
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn enter(
        self, state: State, request: Request, typed: String, entry: Entry, columns: u32,
        placement: Answer<Placement>, then: Then,
    ) -> Result<(), String> {
        let snapshot = state.snapshot()?;
        if placement.stamp.workbook != request.workbook || snapshot.part.stamp.workbook != request.workbook {
            return Err("The workbook changed. Run the cell again.".into());
        }
        let slot = placement.body.at;
        let source = target(slot, columns);
        let mut chain = snapshot.chain.clone();
        // The name of a formula whose cell was deleted is kept, for the formulas that read it.
        let kept = match request.place {
            Place::Slot(id) => chain.cells.iter().find(|item| item.id == id).and_then(|item| item.output_name.clone()),
            _ => None,
        };
        let name = entry.name.as_ref().map(|(_, name)| name.clone()).or_else(|| kept.clone());
        let id = put(&snapshot, &mut chain.cells, request.place, |item| {
            *item = Item::new(item.id, Kind::Formula);
            item.owned = true;
            item.output_name = name.clone();
            item.lane_columns = (columns > 0).then_some(columns);
        })?;
        let own = snapshot.home();
        let sheet = Sheet(slot.0, slot.1);
        let sheet_name = match own {
            Some(_) => sheet_name(self.session, sheet)?,
            None => home::free_name(self.session),
        };
        let mut changes = Vec::new();
        if own.is_none() {
            changes.push(Change::Model(ModelChange::InsertWorksheet { name: sheet_name.clone(), sheet, hidden: true }));
        }
        changes.extend([
            Change::Model(ModelChange::Enter { at: slot, text: entry.text, over: false }),
            Change::Presentation(PresentationChange::Bind { anchor: id, source: source.clone() }),
        ]);
        if own.is_none() {
            let home = match chain.home {
                Some(home) => home,
                None => AnchorId(snapshot.next_id()?.max(id.0).checked_add(1).ok_or("The workbook has no available Notebook item ID.")?),
            };
            chain.home = Some(home);
            // All of the sheet, so the mark outlives the deletion of any row or column.
            let all = Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 1_048_576, 16_384));
            changes.push(Change::Presentation(PresentationChange::Bind { anchor: home, source: source_area(all) }));
        }
        if let (Some((label, _)), Some(at)) = (&entry.name, placement.body.label) {
            changes.push(Change::Model(ModelChange::Enter { at, text: format!("'{label}"), over: false }));
        }
        if let Some(name) = &name {
            let same = kept.as_ref().is_some_and(|kept| kept.eq_ignore_ascii_case(name));
            changes.push(define(name, &sheet_name, slot, columns, same));
            if let Some(kept) = kept.filter(|_| !same) {
                changes.push(super::names::change(NameChange::Remove { name: kept }));
            }
        }
        let mut batch = state.prepare_batch(&snapshot, &chain, changes, "Add Notebook formula")?;
        batch.expects.push(if own.is_some() {
            batch.base = Some(placement.stamp.model);
            source_area(placement.body.footprint)
        } else {
            let saved = snapshot.part.stamp;
            let current = self.session.stamp().filter(|stamp| {
                stamp.workbook == saved.workbook && stamp.view == saved.view
            }).ok_or("The Notebook changed. Run the cell again.")?;
            batch.base = Some(current.model);
            SourceRef::Workbook
        });
        // The next cell is typed while this one is on its way: the field is free for it at once.
        let last = snapshot.chain.cells.last().map(|item| item.id);
        let at_end = match request.place {
            Place::Top => last.is_none(),
            Place::After(id) | Place::Slot(id) => last == Some(id),
        };
        let another = then == Then::Insert || then == Then::Next && at_end;
        let open = self.request.get_untracked().is_some();
        self.sent.set(open.then(|| (request, typed)));
        if another {
            self.text.set(String::new());
        } else {
            stage::focus_chain();
        }
        let stamp = snapshot.part.stamp;
        state.send(batch, move |_| {
            self.sent.set(None);
            if self.session.view().0 != super::ID {
                self.close();
                return;
            }
            state.select(stamp, id, Some(&source));
            if another {
                self.request.set(Some(Request { workbook: stamp.workbook, columns: 0, place: Place::After(id) }));
                self.take_keys();
            } else {
                self.close();
                if then == Then::Next {
                    state.step_shown(1);
                }
            }
        });
        Ok(())
    }

    /// Where the keys go after a cell that is no worksheet formula has run.
    fn go_on(self, state: State, then: Then) {
        if then == Then::Stay {
            return stage::focus_chain();
        }
        if let Err(reason) = self.open(state) {
            self.session.refuse(Refusal::Invalid { reason });
        }
    }

    /// Text the workbook refused is back in its field.
    pub(super) fn follow_refusals(self) {
        Effect::new(move |_| {
            if self.sent.with(Option::is_none) || !matches!(self.session.seam(), Seam::Idle) {
                return;
            }
            if let Some((request, typed)) = self.sent.try_update(Option::take).flatten() {
                let more = self.text.get_untracked();
                let more = if more == typed { String::new() } else { more };
                self.text.set(if more.is_empty() { typed } else { format!("{typed}\n{more}") });
                self.request.set(Some(request));
                self.take_keys();
            }
        });
    }
}

/// Puts a cell in this place of the chain, and returns its ID.
pub(super) fn put(snapshot: &Snapshot, cells: &mut Vec<Item>, place: Place, change: impl FnOnce(&mut Item)) -> Result<AnchorId, String> {
    let index = match place {
        Place::Slot(id) => {
            let index = cells.iter()
                .position(|item| item.id == id && (matches!(item.kind, Kind::CodeSlot { .. }) || snapshot.is_broken(item)))
                .ok_or("That formula slot was removed.")?;
            change(&mut cells[index]);
            return Ok(id);
        }
        Place::Top => 0,
        Place::After(id) => cells.iter().position(|item| item.id == id).map_or(cells.len(), |index| index + 1),
    };
    let id = AnchorId(snapshot.next_id()?);
    let mut item = Item::new(id, Kind::CodeSlot { text: String::new() });
    change(&mut item);
    cells.insert(index, item);
    Ok(id)
}

/// What a cell stands for: one value, or whatever its formula fills.
pub(super) fn target(at: Key, columns: u32) -> SourceRef {
    if columns == 0 { source_area(Area(at, at)) } else { SourceRef::Spill { anchor: at } }
}

pub(super) fn sheet_name(session: Session, sheet: Sheet) -> Result<String, String> {
    Ok(session.summary().and_then(|summary| summary.sheets.into_iter().find(|entry| entry.sheet == sheet))
        .ok_or("Loading worksheets…")?.name)
}

/// The change that makes a name stand for a cell, or for all that its formula fills.
pub(super) fn define(name: &str, sheet: &str, at: Key, columns: u32, again: bool) -> Change {
    match named_line::definition(name, sheet, at) {
        Change::Model(ModelChange::Name { scope, change: NameChange::Define { name, formula, comment } }) => {
            let formula = if columns > 0 { format!("{formula}#") } else { formula };
            Change::Model(ModelChange::Name { scope, change: if again {
                NameChange::SetFormula { name, formula, comment }
            } else {
                NameChange::Define { name, formula, comment }
            } })
        }
        change => change,
    }
}

/// How many columns the result of an entry fills, 0 for one value. A formula that cannot be worked out counts as one.
pub(super) fn measure(state: State, text: String, at: Option<Key>, done: impl FnOnce(u32) + 'static) {
    let session = state.session;
    let at = at.or_else(|| {
        let own = state.snapshot().ok().and_then(|snapshot| snapshot.home());
        let sheet = own.or_else(|| session.summary()?.sheets.into_iter().find(|sheet| sheet.worksheet).map(|sheet| sheet.sheet))?;
        Some(Key(sheet.0, sheet.1, 1, 1))
    });
    match at.and_then(|at| preview::formula(&text, at)) {
        Some(question) => session.ask_once_with_budget(question, dna_kit::live_tree::EXPRESSION_BUDGET, move |answer| {
            done(answer.ok().and_then(|answer| preview::shape(&answer.body.shown)).map_or(0, |(_, columns)| columns));
        }),
        None => done(0),
    }
}

/// Asks for a free place on the Notebook's worksheet, or on the one it will get.
pub(super) fn locate(state: State, columns: u32, done: impl FnOnce(Result<Answer<Placement>, String>) + 'static) {
    let session = state.session;
    let snapshot = match state.snapshot() {
        Ok(snapshot) => snapshot,
        Err(reason) => return done(Err(reason)),
    };
    let kind = if columns == 0 { PlacementKind::Scalar } else { PlacementKind::Array };
    let shape = (columns > 0).then_some(PlacementShape { rows: 1, columns });
    let told = move |answer: Result<Answer<Placement>, Refusal>| {
        done(answer.map_err(|reason| format!("There is no place for this formula. {}", dna_kit::refusal_text(reason))));
    };
    match snapshot.home() {
        Some(sheet) => {
            let reserved = if columns > 0 { snapshot.reserved_lanes(sheet) } else { Vec::new() };
            session.ask_once(query::Placement { sheet, kind, shape, reserved }, told);
        }
        None => session.ask_once(query::NewSheetPlacement { name: home::free_name(session), kind, shape }, told),
    }
}

impl Snapshot {
    pub(super) fn reserved_lanes(&self, sheet: Sheet) -> Vec<Area> {
        self.chain.cells.iter().filter_map(|item| {
            let at = self.source(item.id).and_then(first_cell)?;
            if Sheet(at.0, at.1) != sheet { return None; }
            let right = at.3.checked_add(item.lane_columns?.checked_sub(1)?)?;
            let bounds = Area(Key(at.0, at.1, 10, at.3), Key(at.0, at.1, 1_048_576, right));
            bounds.area().map(|_| bounds)
        }).collect()
    }
}

/// The new cell, drawn only where it will stand.
pub(super) fn form(state: State, place: Place) -> impl IntoView {
    let here = Memo::new(move |_| state.author.place(state) == Some(place));
    view! { <Show when=move || here.get()>{open_form(state)}</Show> }
}

fn open_form(state: State) -> impl IntoView {
    let author = state.author;
    let session = author.session;
    let first = untrack(|| author.place(state)) == Some(Place::Top);
    let assist = FormulaAssist::new(author.text);
    assist.start_edit(author.text.get_untracked());
    let at = Signal::derive(move || {
        let own = state.snapshot().ok().and_then(|snapshot| snapshot.home());
        own.map(|sheet| Key(sheet.0, sheet.1, 1, 1)).or_else(|| session.active())
    });
    stage::evaluate_parts(session, assist, move || Some((at.get_untracked()?, author.text.get_untracked())));
    dna_formula_ui::function_card::attach_functions(assist, dna_kit::functions::known_functions(session, || true));
    // The next cell's field can be there before this one is taken away, and stays then.
    let turn = author.editor.with_value(|open| open.map_or(0, |(turn, _)| turn + 1));
    author.editor.set_value(Some((turn, assist)));
    on_cleanup(move || {
        author.editor.try_update_value(|open| if open.is_some_and(|(now, _)| now == turn) { *open = None; });
    });
    let field = assist.field;
    let seen = StoredValue::new_local(0_u64);
    Effect::new(move |_| {
        let wanted = author.wants_keys.get();
        let Some(field) = field.get() else { return };
        if seen.get_value() == wanted || wanted == 0 {
            return;
        }
        seen.set_value(wanted);
        let _ = field.focus();
        let end = field.value().encode_utf16().count() as u32;
        let _ = field.set_selection_range(end, end);
    });
    let run = move |then: Then| {
        let command = match then {
            Then::Stay => "notebook.author",
            Then::Next => "notebook.author-next",
            Then::Insert => "notebook.author-insert",
        };
        super::commands::invoke(session, command, author.text.get_untracked());
    };
    let on_key = Callback::new(move |event: leptos::ev::KeyboardEvent| {
        let ctrl = event.ctrl_key() || event.meta_key();
        match event.key().as_str() {
            "Enter" if ctrl => run(Then::Stay),
            "Enter" if event.shift_key() => run(Then::Next),
            "Enter" if event.alt_key() => run(Then::Insert),
            "Escape" => { let _ = session.command("notebook.cancel-formula"); }
            "F4" if !ctrl && !event.alt_key() => {
                let (start, end) = assist.selection();
                if let Some((text, start, end)) = dna_formula_ui::editor::cycle_anchors(&author.text.get_untracked(), start, end) {
                    assist.place(text, end);
                    if let Some(field) = field.get_untracked() {
                        let _ = field.set_selection_range(start as u32, end as u32);
                    }
                }
            }
            " " if ctrl => assist.open_completion(),
            _ => return,
        }
        event.prevent_default();
        event.stop_propagation();
    });
    view! {
        <div class="dna-notebook-cell dna-notebook-new" role="group" aria-label="New cell" data-notebook-new>
            <div class="dna-notebook-gutter">
                <button type="button" class="dna-notebook-run" data-command="notebook.author" title="Run this cell (Shift+Enter)"
                    aria-label="Run this cell" on:click=move |_| run(Then::Stay)>"▶"</button>
            </div>
            <div class="dna-notebook-code">
                <div class="dna-notebook-editor" data-notebook-editor>
                    {assist.anchored_field(Signal::derive(Vec::new), Some(on_key), 1, if first { "Flights = 4 * 850" } else { "Type a formula" })}
                </div>
                <span class="dna-notebook-kind">"Formula"</span>
            </div>
            {super::preview::line(state, author.text.into(), at)}
            <Show when=move || !assist.part_status().get().is_empty()>
                <p class="dna-notebook-hint" role="status">{move || assist.part_status().get()}</p>
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_cell_takes_a_formula_with_or_without_its_equals_sign_and_a_name_before_it() {
        for (typed, name, text) in [
            ("=SEQUENCE(10)", None, "=SEQUENCE(10)"),
            ("SEQUENCE(10)", None, "=SEQUENCE(10)"),
            ("Flights = 4 * 850", Some("Flights"), "=4 * 850"),
            ("Unit price = 12", Some("Unit_price"), "12"),
            ("Region = \"West\"", Some("Region"), "'West"),
            ("120", None, "120"),
            ("\"West\"", None, "'West"),
            ("'007", None, "'007"),
            ("IF(A1=2, 1, 0)", None, "=IF(A1=2, 1, 0)"),
            ("A1*2 = 4", None, "=A1*2 = 4"),
            ("  Total =\n  SUM(Costs) ", Some("Total"), "=SUM(Costs)"),
        ] {
            let entry = Entry::read(typed).unwrap();
            assert_eq!((entry.name.map(|(_, name)| name).as_deref(), entry.text.as_str()), (name, text), "{typed}");
        }
        assert!(Entry::read("  ").is_err());
        assert!(Entry::read("Later = ").is_err());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_lambda_is_a_function_unless_it_is_called() {
        for (typed, function) in [
            ("Margin = LAMBDA(r, c, IF(r=0, 0, (r-c)/r))", true),
            ("Quoted = LAMBDA(r, r & \")\")", true),
            ("Six = LAMBDA(x, x*2)(3)", false),
            ("Sum = SUM(1, 2)", false),
        ] {
            assert_eq!(Entry::read(typed).unwrap().is_function(), function, "{typed}");
        }
    }
}
