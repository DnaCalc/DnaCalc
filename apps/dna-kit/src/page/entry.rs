//! A form that adds a row to a table of the workbook: a field for each column, and Submit. A column that calculates its
//! new rows has no field. What a field is comes from the last row of the table: a list of allowed values gives a list to
//! choose from, and what must be filled in is data validation without "Ignore blank".
//!
//! The row goes to the workbook as one change of ordinary cells. Only [`send`] knows that.

use super::{PagePart, missing, resolve_bound};
use crate::changes::submit;
use crate::{Live, Session, refusal_text};
use calc_skin::grid::{Area, Key};
use calc_skin::query::{self, InputChoice, InputEditor};
use calc_skin::{
    Budget, Change, Interest, InventoryItem, InventoryKind, ModelChange, Refusal, SourceRef, TableEdit, TableInfo, TableShift,
    WorkbookCell, WorkbookId,
};
use leptos::prelude::*;
use std::collections::BTreeMap;

const BUDGET: Budget = Budget { cells: 16_384, nodes: 4096, edges: 16_384, bytes: 1024 * 1024, millis: 1000 };

/// What is typed and not submitted, by the part with the table it fills, and by column. A table and a column are known by
/// their numbers in the file, so a new name keeps what was typed, and a form for another table never gets it. It stays while
/// the person looks at another page.
#[derive(Clone, Copy, Default)]
struct Drafts(RwSignal<(Option<WorkbookId>, BTreeMap<(String, u32), BTreeMap<u32, String>>)>);

/// Whether a form of this workbook holds something that was typed and not submitted.
pub fn pending(session: Session) -> bool {
    let workbook = session.stamp().map(|stamp| stamp.workbook);
    session.local::<Drafts>().0.with(|(own, parts)| *own == workbook && parts.values().flat_map(BTreeMap::values).any(|text| !text.trim().is_empty()))
}

#[derive(Clone, Copy)]
struct Draft {
    session: Session,
    part: StoredValue<String>,
    table: Memo<Option<Table>>,
}

impl Draft {
    fn workbook(self) -> Option<WorkbookId> {
        self.session.stamp().map(|stamp| stamp.workbook)
    }

    /// `None` while the form has no table.
    fn key(self) -> Option<(String, u32)> {
        Some((self.part.get_value(), self.table.with(|table| table.as_ref().map(|table| table.info.id))?))
    }

    fn get(self, column: u32) -> String {
        let (workbook, key) = (self.workbook(), self.key());
        self.session.local::<Drafts>().0.with(|(own, parts)| {
            (*own == workbook).then(|| parts.get(&key?)?.get(&column).cloned()).flatten().unwrap_or_default()
        })
    }

    fn change(self, change: impl FnOnce(&mut BTreeMap<u32, String>)) {
        let (workbook, key) = untrack(|| (self.workbook(), self.key()));
        let Some(key) = key else { return };
        self.session.local::<Drafts>().0.update(|(own, parts)| {
            if *own != workbook {
                *own = workbook;
                parts.clear();
            }
            change(parts.entry(key).or_default());
        });
    }
}

/// The table with what its last row, and the row under the table, hold.
#[derive(Clone, PartialEq)]
struct Table {
    info: TableInfo,
    cells: Vec<WorkbookCell>,
}

/// A column that a person fills in.
#[derive(Clone, PartialEq)]
struct Column {
    offset: u32,
    id: u32,
    name: String,
    checkbox: bool,
}

impl Table {
    fn last(&self) -> u32 {
        self.info.area.1.2 - self.info.totals
    }

    fn at(&self, row: u32, offset: u32) -> Key {
        let first = self.info.area.0;
        Key(first.0, first.1, row, first.3 + offset)
    }

    fn cell(&self, row: u32, offset: u32) -> Option<&WorkbookCell> {
        let at = self.at(row, offset);
        self.cells.iter().find(|cell| cell.at == at)
    }

    fn columns(&self) -> Vec<Column> {
        (0..).zip(&self.info.columns).filter_map(|(offset, name)| {
            let cell = self.cell(self.last(), offset);
            let calculated = self.info.calculated.get(offset as usize) == Some(&true) || cell.is_some_and(|cell| cell.spill.is_some());
            (!calculated).then(|| Column {
                offset,
                id: self.info.column_ids.get(offset as usize).copied().unwrap_or(offset),
                name: name.clone(),
                checkbox: cell.and_then(|cell| cell.mark.as_ref()?.checkbox).is_some(),
            })
        }).collect()
    }

    /// Where the next row goes, and what makes room for it. An empty last row is used first. A ticked box is an entry; a box
    /// that is not ticked says nothing.
    fn next(&self) -> (u32, Option<ModelChange>) {
        let last = self.last();
        let blank = |cell: Option<&WorkbookCell>| cell.is_none_or(|cell| cell.input.is_empty());
        let unticked = |cell: Option<&WorkbookCell>| cell.is_none_or(|cell| cell.input.is_empty() || cell.input.eq_ignore_ascii_case("FALSE"));
        let vacant = |column: &Column| {
            let cell = self.cell(last, column.offset);
            if column.checkbox { unticked(cell) } else { blank(cell) }
        };
        if self.info.empty || self.columns().iter().all(vacant) {
            return (last, None);
        }
        let Area(top, end) = self.info.area;
        let free = self.info.totals == 0 && (0..=end.3 - top.3).all(|offset| blank(self.cell(end.2 + 1, offset)));
        let at = self.at(last, 0);
        // The table takes in the row under it, as when its corner is dragged, so nothing else on the sheet moves.
        (last + 1, Some(if free {
            ModelChange::ChangeTable { at, change: TableEdit::Resize(Area(top, Key(end.0, end.1, end.2 + 1, end.3))) }
        } else {
            ModelChange::ShiftTable { selected: Area(at, at), shift: TableShift::RowBelow }
        }))
    }

    /// How many rows of data the table has down to `row`.
    fn number(&self, row: u32) -> u32 {
        row + 1 - self.info.area.0.2 - self.info.headers
    }
}

/// The table a source stands for: its name, or a range that begins where the table does.
fn find(session: Session, source: Memo<Live<SourceRef>>) -> Memo<Option<Table>> {
    let tables = session.watch(query::Inventory { kinds: vec![InventoryKind::Tables] });
    let cells = session.following_with_budget::<query::Cells>(BUDGET);
    let info = Memo::new(move |before: Option<&Option<TableInfo>>| {
        let (Live::Ready(source), Live::Ready(answer)) = (source.get(), session.read(tables)) else {
            return before.cloned().flatten();
        };
        answer.body.into_iter().find_map(|item| match (item, &source) {
            (InventoryItem::Table(table), SourceRef::Table { name, .. }) if table.name.eq_ignore_ascii_case(name) => Some(table),
            (InventoryItem::Table(table), SourceRef::Cells { areas, .. }) if areas.first().is_some_and(|area| area.0 == table.area.0) => Some(table),
            _ => None,
        })
    });
    Memo::new(move |before: Option<&Option<Table>>| {
        let info = info.get()?;
        let Area(top, end) = info.area;
        let rows = Area(Key(end.0, end.1, end.2 - info.totals, top.3), Key(end.0, end.1, end.2 + 1, end.3));
        match cells.at(Some(query::Cells { interest: Interest::Area(rows) })) {
            Live::Ready(answer) => Some(Table { info, cells: answer.body.cells }),
            _ => before.cloned().flatten(),
        }
    })
}

/// Puts the row in the workbook, as one step that Undo takes back.
fn send(session: Session, table: &Table, row: u32, room: Option<ModelChange>, entries: Vec<(u32, String)>, then: impl FnOnce() + 'static) -> Result<(), String> {
    let mut changes: Vec<Change> = room.into_iter().map(Change::Model).collect();
    changes.extend(entries.into_iter().map(|(offset, text)| {
        // As typed over the cell: 7 in a column of percentages is 7%.
        Change::Model(ModelChange::Enter { at: table.at(row, offset), text, over: true })
    }));
    submit(session, &format!("Add row to {}", table.info.name), changes, then)
}

pub(super) fn form(mut part: PagePart) -> AnyView {
    // A form is for the screen: a report shows the list.
    if part.mode.report.is_some() || part.mode.snapshot.is_some() {
        return ().into_any();
    }
    let session = part.session;
    let Some(bound) = part.bind.remove("rows") else { return missing() };
    let writes = part.mode.input.is_some();
    let source = resolve_bound(session, bound);
    let table = find(session, source);
    let columns = Memo::new(move |_| table.with(|table| table.as_ref().map(Table::columns)));
    let draft = Draft { session, part: StoredValue::new(part.id.clone()), table };
    let form = NodeRef::<leptos::html::Form>::new();
    // The row that was sent, until it is in the workbook.
    let sent = RwSignal::new(None::<u32>);
    // What became of the last row, with its number: when Undo takes the row back, nothing is said of it.
    let note = RwSignal::new(None::<Result<(u32, String), String>>);
    let told = Memo::new(move |_| match note.get()? {
        Ok((number, text)) => table.with(|table| table.as_ref().is_some_and(|table| table.number(table.last()) >= number)).then_some(Ok(text)),
        Err(text) => Some(Err(text)),
    });
    let refusal = Memo::new(move |_| sent.get().and_then(|row| Some((row, session.last_refusal()?))));
    // A refusal of the data validation stands under its field.
    let refused = move |offset: u32| refusal.with(|refusal| match refusal {
        Some((row, Refusal::Validation { target: SourceRef::Cells { areas, .. }, reason }))
            if areas.first().map(|area| area.0) == table.with(|table| table.as_ref().map(|table| table.at(*row, offset))) => {
            // Excel's own heading, for a rule without one, says nothing here.
            Some(reason.strip_prefix("Microsoft Excel: ").unwrap_or(reason).to_owned())
        }
        _ => None,
    });
    let submit = move || {
        let Some(table) = table.get_untracked() else { return };
        let columns = table.columns();
        let mut entries: Vec<_> = columns.iter().filter_map(|column| {
            let text = untrack(|| draft.get(column.id));
            (!text.trim().is_empty()).then_some((column.offset, text))
        }).collect();
        if entries.is_empty() {
            note.set(Some(Err("Fill in a field first.".into())));
            return;
        }
        // A box that was left alone is a No.
        for column in columns.iter().filter(|column| column.checkbox) {
            if entries.iter().all(|(offset, _)| *offset != column.offset) {
                entries.push((column.offset, "FALSE".into()));
            }
        }
        let (row, room) = table.next();
        let number = table.number(row);
        let done = format!("Added to {} as row {number}.", table.info.name);
        note.set(None);
        sent.set(Some(row));
        let sending = send(session, &table, row, room, entries, move || {
            sent.set(None);
            note.set(Some(Ok((number, done))));
            draft.change(BTreeMap::clear);
            let first = form.get_untracked().and_then(|form| form.query_selector("input, select").ok().flatten());
            if let Some(first) = first.and_then(|first| leptos::wasm_bindgen::JsCast::dyn_into::<leptos::web_sys::HtmlElement>(first).ok()) {
                let _ = first.focus();
            }
        });
        if let Err(reason) = sending {
            sent.set(None);
            note.set(Some(Err(reason)));
        }
    };
    let locked = move || !writes || session.summary().is_none_or(|summary| summary.capabilities.read_only);
    let label = part.label;
    let fields = move || match (columns.get(), source.with(|source| matches!(source, Live::Refused(_)))) {
        (_, true) => missing(),
        (None, _) => view! { <p aria-busy="true">"Reading the table…"</p> }.into_any(),
        (Some(columns), _) if columns.is_empty() => view! { <p>"Every column of this table has a formula, so there is nothing to fill in."</p> }.into_any(),
        (Some(columns), _) => view! {
            <fieldset disabled=locked>
                {columns.into_iter().map(|column| {
                    let offset = column.offset;
                    field(session, table, draft, column, Signal::derive(move || refused(offset)))
                }).collect_view()}
                <button type="submit">"Submit"</button>
            </fieldset>
        }.into_any(),
    };
    view! {
        <section class="dna-page-card dna-page-entry" data-page-part=part.id>
            <h2>{label}</h2>
            <form node_ref=form on:submit=move |event: leptos::ev::SubmitEvent| {
                event.prevent_default();
                submit();
            }>
                {fields}
                <p role="status" class:dna-page-error=move || told.with(|told| matches!(told, Some(Err(_)))) data-page-entry-note="">
                    {move || told.get().map(|(Ok(text) | Err(text))| text).or_else(|| match refusal.get() {
                        Some((_, Refusal::Validation { target: SourceRef::Cells { .. }, .. })) | None => None,
                        Some((_, reason)) => Some(refusal_text(reason)),
                    })}
                </p>
            </form>
        </section>
    }.into_any()
}

fn field(session: Session, table: Memo<Option<Table>>, draft: Draft, column: Column, refused: Signal<Option<String>>) -> impl IntoView {
    let Column { offset, id, name, checkbox } = column;
    let like = Memo::new(move |_| table.with(|table| table.as_ref().map(|table| table.at(table.last(), offset))));
    let rules = session.following::<query::Rules>();
    let answer = Memo::new(move |_| rules.at(like.get().map(|at| query::Rules { at })));
    // The last answer stays while the next row is asked about, so that the field under the keyboard is not made anew.
    let choices = Memo::new(move |before: Option<&Vec<InputChoice>>| match answer.get() {
        Live::Ready(answer) => match answer.body.input_editor {
            // The form has an empty choice of its own.
            InputEditor::Choices(choices) => choices.into_iter().filter(|choice| !choice.entry.is_empty()).collect(),
            _ => Vec::new(),
        },
        _ => before.cloned().unwrap_or_default(),
    });
    let facts = Memo::new(move |before: Option<&(bool, Option<String>)>| match answer.get() {
        Live::Ready(answer) => (answer.body.required, answer.body.hint),
        _ => before.cloned().unwrap_or_default(),
    });
    let required = move || facts.with(|facts| facts.0);
    let text = Memo::new(move |_| draft.get(id));
    let write = move |text: String| draft.change(|fields| { fields.insert(id, text); });
    let control = move || if checkbox {
        view! {
            <input type="checkbox" prop:checked=move || text.get() == "TRUE"
                on:change=move |event| write(if event_target_checked(&event) { "TRUE" } else { "" }.into())/>
        }.into_any()
    } else if choices.with(Vec::is_empty) {
        view! {
            <input type="text" required=required prop:value=move || text.get() on:input=move |event| write(event_target_value(&event))/>
        }.into_any()
    } else {
        view! {
            <select required=required prop:value=move || text.get() on:change=move |event| write(event_target_value(&event))>
                <option value="">"Choose…"</option>
                {choices.get().into_iter().map(|choice| {
                    let own = choice.entry.clone();
                    view! { <option value=choice.entry selected=move || text.get() == own>{choice.label}</option> }
                }).collect_view()}
            </select>
        }.into_any()
    };
    let entry = name.clone();
    view! {
        <label class="dna-page-entry-field" data-page-entry=entry>
            <strong>{name}{move || required().then_some(" (required)")}</strong>
            {control}
            {move || facts.with(|facts| facts.1.clone()).map(|hint| view! { <small>{hint}</small> })}
            {move || refused.get().map(|reason| view! { <small class="dna-page-error" role="alert">{reason}</small> })}
        </label>
    }
}
