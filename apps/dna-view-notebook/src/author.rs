use super::{home, Area, Item, Key, Kind, Sheet, State, first_cell, source_area, stage};
use calc_skin::{
    AnchorId, Answer, Change, ModelChange, NameChange, Placement, PlacementKind, PlacementShape,
    PresentationChange, SourceRef, WorkbookId, query,
};
use dna_kit::named_line::{self, Line};
use dna_kit::{Following, Live, Seam, Session};
use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Request {
    workbook: WorkbookId,
    sheet: Option<Sheet>,
    columns: u32,
    slot: Option<AnchorId>,
    /// The cell the new one follows.
    after: Option<AnchorId>,
}

/// Where the open formula field is drawn: where its cell will be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    Top,
    After(AnchorId),
    Slot(AnchorId),
}

#[derive(Clone, Copy)]
pub(super) struct Authoring {
    request: RwSignal<Option<Request>>,
    watch: Following<query::Placement>,
    new_sheet: Following<query::NewSheetPlacement>,
}

impl Authoring {
    pub(super) fn new(session: Session) -> Self {
        Self {
            request: RwSignal::new(None),
            watch: session.following(),
            new_sheet: session.following(),
        }
    }

    pub(super) fn open(self, state: State) -> Result<(), String> {
        self.open_at(state, None)
    }

    pub(super) fn open_at(self, state: State, slot: Option<AnchorId>) -> Result<(), String> {
        if !matches!(state.session.seam(), Seam::Idle) {
            return Err("Finish the change in progress first.".into());
        }
        let workbook = state
            .session
            .stamp()
            .ok_or("Open a workbook first.")?
            .workbook;
        let snapshot = state.snapshot()?;
        // The chosen cell may have been made just now, and not be on the page yet.
        let after = state.item.get_untracked().filter(|(book, _)| *book == workbook).map(|(_, id)| id).or_else(|| {
            state.selected(&snapshot).map(|index| snapshot.chain.cells[index].id)
        });
        self.request.set(Some(Request {
            workbook,
            sheet: snapshot.home(),
            // A formula that is typed again after its cell was deleted keeps its columns.
            columns: slot.and_then(|slot| snapshot.chain.cells.iter().find(|item| item.id == slot))
                .and_then(|item| item.lane_columns).unwrap_or(0),
            slot,
            after,
        }));
        let _ = self.placement(state);
        Ok(())
    }

    pub(super) fn columns(self, state: State, columns: u32) -> Result<(), String> {
        let mut request = self.current(state).ok_or("Add a formula first.")?;
        if columns >= 16_384 {
            return Err("Leave space for an array lane and its spacer column.".into());
        }
        request.columns = columns;
        self.request.set(Some(request));
        let _ = self.placement(state);
        Ok(())
    }

    pub(super) fn close(self) {
        self.request.set(None);
        self.watch.at(None);
        self.new_sheet.at(None);
    }

    fn current(self, state: State) -> Option<Request> {
        let mut request = self.request.get().filter(|request| {
            state.session
                .stamp()
                .is_some_and(|stamp| stamp.workbook == request.workbook)
        })?;
        // The first formula makes the worksheet, and the page learns of it a moment later.
        if request.sheet.is_none() {
            request.sheet = state.snapshot().ok().and_then(|snapshot| snapshot.home());
        }
        Some(request)
    }

    pub(super) fn place(self, state: State) -> Option<Place> {
        let request = self.current(state)?;
        let snapshot = state.snapshot().ok()?;
        let held = |id: &AnchorId| snapshot.chain.cells.iter().any(|item| item.id == *id);
        Some(match (request.slot.filter(held), request.after.filter(held)) {
            (Some(slot), _) => Place::Slot(slot),
            (None, Some(after)) => Place::After(after),
            (None, None) => Place::Top,
        })
    }

    fn placement(self, state: State) -> Live<Answer<Placement>> {
        if let Some(Request { sheet: None, columns, .. }) = self.current(state) {
            self.watch.at(None);
            return self.new_sheet.at(Some(query::NewSheetPlacement {
                name: home::free_name(state.session),
                kind: if columns == 0 { PlacementKind::Scalar } else { PlacementKind::Array },
                shape: (columns > 0).then_some(PlacementShape { rows: 1, columns }),
            }));
        }
        self.new_sheet.at(None);
        let query = self.current(state).and_then(|request| {
            let sheet = request.sheet?;
            let snapshot = state.snapshot().ok()?;
            let shape = (request.columns > 0).then_some(PlacementShape {
                rows: 1,
                columns: request.columns,
            });
            let reserved = if shape.is_some() {
                snapshot.reserved_lanes(sheet)
            } else {
                Vec::new()
            };
            Some(query::Placement {
                sheet,
                kind: if shape.is_some() {
                    PlacementKind::Array
                } else {
                    PlacementKind::Scalar
                },
                shape,
                reserved,
            })
        });
        self.watch.at(query)
    }

    pub(super) fn submit(self, state: State, text: String, another: bool) -> Result<(), String> {
        let typed = text.trim();
        let (named, text) = if typed.starts_with('=') || named_line::is_value(typed) {
            (None, typed.to_owned())
        } else {
            let line = Line::read(typed).map_err(|_| "Type a formula that begins with =, or a name with it, such as Cost = 4 * 850.")?;
            (Some(line.clone()), line.entry)
        };
        if text.is_empty() {
            return Err("Type a value or a formula after the equals sign.".into());
        }
        let request = self.current(state).ok_or("Add a formula first.")?;
        let placement = match self.placement(state) {
            Live::Ready(answer) => answer,
            Live::Refused(reason) => return Err(format!("Placement is unavailable · {reason:?}")),
            _ => return Err("Wait for the formula location.".into()),
        };
        let snapshot = state.snapshot()?;
        if placement.stamp.workbook != request.workbook
            || snapshot.part.stamp.workbook != request.workbook
        {
            return Err("The workbook changed. Open the formula form again.".into());
        }
        let slot = placement.body.at;
        let source = if request.columns == 0 {
            source_area(Area(slot, slot))
        } else {
            SourceRef::Spill { anchor: slot }
        };
        let mut chain = snapshot.chain.clone();
        let id = request.slot.map_or_else(|| snapshot.next_id().map(AnchorId), Ok)?;
        let index = if request.slot.is_some() {
            chain.cells.iter().position(|item| item.id == id && (matches!(item.kind, Kind::CodeSlot) || snapshot.is_broken(item)))
                .ok_or("That formula slot was removed.")?
        } else {
            request.after.and_then(|after| chain.cells.iter().position(|item| item.id == after))
                .map_or(0, |index| index + 1)
        };
        let mut item = Item::new(id, Kind::Formula);
        item.owned = true;
        // The name of a formula whose cell was deleted is kept, for the formulas that read it.
        let kept = request.slot.and_then(|_| chain.cells[index].output_name.clone());
        item.output_name = named.as_ref().map(|line| line.name.clone()).or_else(|| kept.clone());
        item.lane_columns = (request.columns > 0).then_some(request.columns);
        if request.slot.is_some() {
            chain.cells[index] = item;
        } else {
            chain.cells.insert(index, item);
        }
        let mut changes = Vec::new();
        let sheet = Sheet(slot.0, slot.1);
        let sheet_name = match request.sheet {
            Some(_) => state.session.summary()
                .and_then(|summary| summary.sheets.into_iter().find(|entry| entry.sheet == sheet))
                .ok_or("Loading worksheets…")?.name,
            None => home::free_name(state.session),
        };
        if request.sheet.is_none() {
            changes.push(Change::Model(ModelChange::InsertWorksheet {
                name: sheet_name.clone(),
                sheet,
                hidden: true,
            }));
        }
        changes.extend([
            Change::Model(ModelChange::Enter { at: slot, text, over: false }),
            Change::Presentation(PresentationChange::Bind {
                anchor: id,
                source: source.clone(),
            }),
        ]);
        if request.sheet.is_none() {
            let home = match chain.home {
                Some(home) => home,
                None => AnchorId(snapshot.next_id()?.max(id.0).checked_add(1).ok_or("The workbook has no available Notebook item ID.")?),
            };
            chain.home = Some(home);
            // All of the sheet, so the mark outlives the deletion of any row or column.
            let all = Area(Key(sheet.0, sheet.1, 1, 1), Key(sheet.0, sheet.1, 1_048_576, 16_384));
            changes.push(Change::Presentation(PresentationChange::Bind { anchor: home, source: source_area(all) }));
        }
        if let Some(line) = &named {
            if let Some(label) = placement.body.label {
                changes.push(Change::Model(ModelChange::Enter { at: label, text: format!("'{}", line.label), over: false }));
            }
        }
        if let Some(name) = &chain.cells[index].output_name {
            let same = kept.as_ref().is_some_and(|kept| kept.eq_ignore_ascii_case(name));
            changes.push(match named_line::definition(name, &sheet_name, slot) {
                Change::Model(ModelChange::Name { scope, change: NameChange::Define { name, formula, comment } }) => {
                    let formula = if request.columns > 0 { format!("{formula}#") } else { formula };
                    Change::Model(ModelChange::Name { scope, change: if same {
                        NameChange::SetFormula { name, formula, comment }
                    } else {
                        NameChange::Define { name, formula, comment }
                    } })
                }
                change => change,
            });
            if let Some(kept) = kept.filter(|_| !same) {
                changes.push(super::names::change(NameChange::Remove { name: kept }));
            }
        }
        let mut batch = state.prepare_batch(&snapshot, &chain, changes, "Add Notebook formula")?;
        batch.expects.push(if request.sheet.is_some() {
            batch.base = Some(placement.stamp.model);
            source_area(placement.body.footprint)
        } else {
            let saved = snapshot.part.stamp;
            let current = state.session.stamp().filter(|stamp| {
                stamp.workbook == saved.workbook && stamp.view == saved.view
            }).ok_or("The Notebook changed. Open the formula form again.")?;
            batch.base = Some(current.model);
            SourceRef::Workbook
        });
        let stamp = snapshot.part.stamp;
        state.session.submit_then(batch, move || {
            self.close();
            if state.session.view().0 != super::ID {
                return;
            }
            state.select(stamp, id, Some(&source));
            stage::focus_chain();
            if another && let Err(reason) = self.open_at(state, None) {
                state.session.refuse(calc_skin::Refusal::Invalid { reason });
            }
        });
        Ok(())
    }
}

impl super::Snapshot {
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

/// The field for a new formula, drawn only where the new cell will be.
pub(super) fn form(state: State, place: Place) -> impl IntoView {
    let here = Memo::new(move |_| state.author.place(state) == Some(place));
    view! { <Show when=move || here.get()>{open_form(state)}</Show> }
}

fn open_form(state: State) -> impl IntoView {
    let author = state.author;
    let entry = NodeRef::<leptos::html::Input>::new();
    let placement = Memo::new(move |_| author.placement(state));
    let enter = move |command: &'static str| {
        if let Some(entry) = entry.get_untracked() {
            super::commands::invoke(state.session, command, entry.value());
        }
    };
    Effect::new(move |_| {
        if let Some(entry) = entry.get() {
            let _ = entry.focus();
        }
    });
    view! {
        <form class="dna-notebook-author" aria-label="Add formula" on:submit=move |event| {
            event.prevent_default();
            enter("notebook.author");
        } on:keydown=move |event| {
            let command = match (event.key().as_str(), event.shift_key(), event.alt_key()) {
                _ if event.is_composing() => return,
                ("Enter", true, false) | ("Enter", false, true) => Some("notebook.author-next"),
                ("Escape", ..) => None,
                _ => return,
            };
            event.prevent_default();
            event.stop_propagation();
            match command {
                Some(command) => enter(command),
                None => { let _ = state.session.command("notebook.cancel-formula"); }
            }
        }>
            <input type="text" node_ref=entry aria-label="Formula" placeholder="Cost = 4 * 850"
                autocomplete="off" spellcheck="false"/>
            <button type="submit" data-command="notebook.author"
                disabled=move || !matches!(placement.get(), Live::Ready(_)) || state.session.seam() != Seam::Idle>
                "Add formula"
            </button>
            {stage::button(state.session, "notebook.cancel-formula", "Cancel")}
            <p class="dna-notebook-hint" role="status" data-notebook-placement>
                {move || match placement.get() {
                    Live::Ready(answer) => {
                        let address = stage::address(state.session, Some(answer.body.at));
                        if author.current(state).is_some_and(|request| request.sheet.is_none()) {
                            format!("Goes to {address} on a new hidden worksheet, {}", home::free_name(state.session))
                        } else {
                            format!("Goes to {address}")
                        }
                    },
                    Live::Refused(reason) => format!("Placement is unavailable · {reason:?}"),
                    _ => "Finding a worksheet location…".into(),
                }}
            </p>
            <details class="dna-notebook-hint">
                <summary>"Array of several columns"</summary>
                <label>"Columns to keep free (0 for one value) "
                    <input type="number" min="0" max="16383"
                        prop:value=move || author.current(state).map_or(0, |request| request.columns).to_string()
                        on:change=move |event| {
                            if let Ok(columns) = event_target_value(&event).parse::<u32>() {
                                super::commands::invoke(state.session, "notebook.author-columns", columns);
                            }
                        } />
                </label>
            </details>
        </form>
    }
}
