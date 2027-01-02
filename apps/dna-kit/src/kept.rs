//! What a view keeps in the workbook, and several of a kind. A workbook can hold more than one What-if model, board or
//! map. Each is a document of its view with a name of its own, and the view shows the one that is open. Excel keeps the
//! documents and doesn't show them.

use calc_skin::query::{ViewDocumentFacts, ViewPartFacts};
use calc_skin::{AnchorId, Answer, Batch, Change, Coverage, DocId, PresentationChange, SourceRef, ViewId, WorkbookId};
use leptos::prelude::*;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::num::NonZeroU128;

use crate::changes::told;
use crate::{Live, Session};

/// The member of a document with its name. The rest of the document is the view's own.
const NAME: &str = "name";

/// The documents of one view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    pub view: &'static str,
    pub schema: u32,
    /// What one of them is called: a document without a name is called this too.
    pub noun: &'static str,
    /// Another one can begin as a copy. Not for a view whose document owns cells: a copy would own the same ones.
    pub copies: bool,
}

/// One of them, as a person sees it in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub doc: DocId,
    pub name: String,
}

/// Which document of each view is open. It belongs to the window: another window can show another one.
#[derive(Clone, Copy)]
struct Open(RwSignal<BTreeMap<(WorkbookId, &'static str), DocId>>);

impl Default for Open {
    fn default() -> Self {
        Self(RwSignal::default())
    }
}

/// The numbers that new documents and anchors get.
pub struct Free(u128);

impl Free {
    fn of(part: &ViewPartFacts) -> Self {
        let used = part.documents.iter().map(|doc| doc.id.0.get()).chain(part.anchors.iter().map(|anchor| anchor.id.0.get()));
        Self(used.max().unwrap_or(0))
    }

    pub fn next(&mut self) -> Result<NonZeroU128, String> {
        self.0 = self.0.checked_add(1).ok_or("The workbook has no free number for this.")?;
        NonZeroU128::new(self.0).ok_or_else(|| "The workbook has no free number for this.".into())
    }
}

fn holds(body: &Value, id: &Value) -> bool {
    match body {
        Value::Array(items) => items.iter().any(|item| holds(item, id)),
        Value::Object(members) => members.values().any(|item| holds(item, id)),
        item => item == id,
    }
}

fn own_name(body: &Value) -> Option<&str> {
    body.get(NAME)?.as_str().map(str::trim).filter(|name| !name.is_empty())
}

fn with_name(body: Value, name: Option<&str>) -> Value {
    let mut members = match body { Value::Object(members) => members, _ => Map::new() };
    match name {
        Some(name) => { members.insert(NAME.into(), name.into()); }
        None => { members.remove(NAME); }
    }
    Value::Object(members)
}

/// `name` when nothing has it, otherwise `name 2` and so on.
fn free_name(name: &str, taken: &[Named]) -> String {
    let free = |name: &str| !taken.iter().any(|own| own.name.eq_ignore_ascii_case(name));
    if free(name) {
        return name.into();
    }
    (2_u32..).map(|number| format!("{name} {number}")).find(|name| free(name)).expect("a free name")
}

impl Kept {
    fn of(self, part: &ViewPartFacts) -> impl Iterator<Item = &ViewDocumentFacts> {
        part.documents.iter().filter(move |doc| doc.view.0 == self.view && doc.sheet.is_none() && doc.schema == self.schema)
    }

    fn names(self, part: &ViewPartFacts) -> Vec<Named> {
        let mut names: Vec<Named> = Vec::new();
        for doc in self.of(part) {
            let name = own_name(&doc.body).map_or_else(|| free_name(self.noun, &names), str::to_owned);
            names.push(Named { doc: doc.id, name });
        }
        names
    }

    fn part(self, session: Session) -> Option<Answer<ViewPartFacts>> {
        match session.view_part() { Live::Ready(part) => Some(part), _ => None }
    }

    /// All of them, in the order in which they were made.
    pub fn all(self, session: Session) -> Vec<Named> {
        self.part(session).map(|part| self.names(&part.body)).unwrap_or_default()
    }

    /// The documents themselves, in the same order.
    pub fn documents(self, session: Session) -> Vec<ViewDocumentFacts> {
        self.part(session).map(|part| self.of(&part.body).cloned().collect()).unwrap_or_default()
    }

    /// The one that the view shows: the one that was chosen, or the first. `None` when the workbook has none, or only
    /// some of a later version.
    pub fn open(self, session: Session) -> Option<ViewDocumentFacts> {
        self.open_in(session, &self.part(session)?).cloned()
    }

    /// The same, in an answer that the view has already.
    pub fn open_in(self, session: Session, part: &Answer<ViewPartFacts>) -> Option<&ViewDocumentFacts> {
        let chosen = session.local::<Open>().0.with(|open| open.get(&(part.stamp.workbook, self.view)).copied());
        chosen.and_then(|chosen| self.of(&part.body).find(|doc| doc.id == chosen)).or_else(|| self.of(&part.body).next())
    }

    /// A document other than the first one, which is what the view shows in a workbook without documents.
    pub fn is_added(self, session: Session, doc: DocId) -> bool {
        self.part(session).is_some_and(|part| self.of(&part.body).next().is_none_or(|first| first.id != doc))
    }

    /// Shows another one.
    pub fn go(self, session: Session, doc: DocId) {
        if let Some(part) = untrack(|| self.part(session)) {
            session.local::<Open>().0.update(|open| { open.insert((part.stamp.workbook, self.view), doc); });
        }
    }

    fn writable_part(self, session: Session) -> Result<Answer<ViewPartFacts>, String> {
        let part = untrack(|| self.part(session)).ok_or("The workbook is still being read.")?;
        if part.coverage != Coverage::Complete || part.body.opaque {
            return Err("This workbook's views were written by a later version, so what you choose here is not kept.".into());
        }
        Ok(part)
    }

    fn submit(self, session: Session, part: &Answer<ViewPartFacts>, label: String, changes: Vec<Change>) {
        session.submit(Batch {
            id: String::new(),
            workbook: Some(part.stamp.workbook),
            base: Some(part.stamp.model),
            expects: vec![],
            selection_seq: None,
            label: Some(label),
            changes,
        });
    }

    fn create(self, part: &Answer<ViewPartFacts>, doc: DocId, body: Value) -> Change {
        Change::Presentation(PresentationChange::CreateDoc {
            doc, expect_view_rev: Some(part.stamp.view), view: ViewId(self.view.into()), sheet: None, schema: self.schema, body,
        })
    }

    /// An anchor for these cells. One of another view is not used, because that view may remove it.
    pub fn anchor(self, part: &ViewPartFacts, free: &mut Free, source: SourceRef, changes: &mut Vec<Change>) -> Result<AnchorId, String> {
        let elsewhere = |id: AnchorId| serde_json::to_value(id).is_ok_and(|id| {
            part.documents.iter().any(|doc| doc.view.0 != self.view && holds(&doc.body, &id))
        });
        if let Some(held) = part.anchors.iter().find(|anchor| anchor.source.as_ref() == Some(&source) && !elsewhere(anchor.id)) {
            return Ok(held.id);
        }
        let id = AnchorId(free.next()?);
        changes.push(Change::Presentation(PresentationChange::Bind { anchor: id, source }));
        Ok(id)
    }

    /// Writes the document that is open, or the first one of a workbook that has none. `body` gives what it holds, and
    /// the changes that must come before it. The name stays.
    pub fn keep(self, session: Session, label: &str, body: impl FnOnce(&ViewPartFacts, &mut Free) -> Result<(Vec<Change>, Value), String>) -> Result<(), String> {
        let (part, changes) = self.written(session, body)?;
        self.submit(session, &part, label.into(), changes);
        Ok(())
    }

    /// The changes that [`Self::keep`] sends, for a view that makes them part of another step.
    pub fn written(self, session: Session, body: impl FnOnce(&ViewPartFacts, &mut Free) -> Result<(Vec<Change>, Value), String>) -> Result<(Answer<ViewPartFacts>, Vec<Change>), String> {
        let part = self.writable_part(session)?;
        let mut free = Free::of(&part.body);
        let (mut changes, body) = body(&part.body, &mut free)?;
        changes.push(match untrack(|| self.open(session)) {
            Some(held) => Change::Presentation(PresentationChange::PatchDoc {
                doc: held.id, expect_view_rev: part.stamp.view, body: with_name(body, own_name(&held.body)),
            }),
            None => self.create(&part, DocId(free.next()?), body),
        });
        Ok((part, changes))
    }

    /// Makes another one and shows it: a copy of `from`, or an empty one. The view shows something in a workbook without
    /// a document too, so that one is written first and stays in the list.
    pub fn add(self, session: Session, from: Option<DocId>) -> Result<(), String> {
        let part = self.writable_part(session)?;
        let mut free = Free::of(&part.body);
        let mut names = self.names(&part.body);
        let mut changes = Vec::new();
        if names.is_empty() {
            let first = DocId(free.next()?);
            changes.push(self.create(&part, first, Value::Object(Map::new())));
            names.push(Named { doc: first, name: self.noun.into() });
        }
        let source = from.and_then(|from| self.of(&part.body).find(|doc| doc.id == from));
        let name = match source.and_then(|source| names.iter().find(|own| own.doc == source.id)) {
            Some(own) => free_name(&format!("{} copy", own.name), &names),
            None => free_name(self.noun, &names),
        };
        let doc = DocId(free.next()?);
        let body = source.map_or(Value::Null, |source| source.body.clone());
        changes.push(self.create(&part, doc, with_name(body, Some(&name))));
        self.submit(session, &part, format!("New {}", self.noun), changes);
        self.go(session, doc);
        Ok(())
    }

    /// Names the one that is open.
    pub fn rename(self, session: Session, name: &str) -> Result<(), String> {
        let name = name.trim();
        let part = self.writable_part(session)?;
        let open = untrack(|| self.open(session));
        let here = open.as_ref().map(|open| open.id);
        if name.is_empty() {
            return Err("Type a name.".into());
        }
        if self.names(&part.body).iter().any(|own| Some(own.doc) != here && own.name.eq_ignore_ascii_case(name)) {
            return Err(format!("There is already one called {name}."));
        }
        let change = match open {
            Some(held) if own_name(&held.body) == Some(name) => return Ok(()),
            Some(held) => Change::Presentation(PresentationChange::PatchDoc { doc: held.id, expect_view_rev: part.stamp.view, body: with_name(held.body, Some(name)) }),
            None => self.create(&part, DocId(Free::of(&part.body).next()?), with_name(Value::Null, Some(name))),
        };
        self.submit(session, &part, format!("Rename to {name}"), vec![change]);
        Ok(())
    }

    /// Deletes the one that is open. The cells of the workbook stay as they are, and Undo brings it back.
    pub fn delete(self, session: Session) -> Result<(), String> {
        let part = self.writable_part(session)?;
        let open = untrack(|| self.open(session)).ok_or("There is nothing to delete.")?;
        self.submit(session, &part, format!("Delete {}", self.noun), vec![Change::Presentation(PresentationChange::RemoveDoc { doc: open.id })]);
        Ok(())
    }
}

/// The name of what is open. It opens the list of the others, with what can be done with this one.
pub fn switcher(session: Session, kept: Kept) -> impl IntoView {
    switcher_with(session, kept, move || kept.delete(session))
}

/// The same for a view that has more to delete than its document, or asks first.
pub fn switcher_with(session: Session, kept: Kept, delete: impl Fn() -> Result<(), String> + Copy + Send + Sync + 'static) -> impl IntoView {
    let all = Memo::new(move |_| kept.all(session));
    let open = Memo::new(move |_| kept.open(session).map(|doc| doc.id));
    let name = Memo::new(move |_| all.with(|all| all.iter().find(|own| Some(own.doc) == open.get()).map(|own| own.name.clone())).unwrap_or_else(|| kept.noun.into()));
    let writable = move || !session.summary().is_some_and(|summary| summary.capabilities.read_only);
    let shown = RwSignal::new(false);
    let root = NodeRef::<leptos::html::Div>::new();
    let act = move |done: Result<(), String>| {
        shown.set(false);
        told(session, done);
    };
    let left = move |event: leptos::web_sys::FocusEvent| {
        use leptos::wasm_bindgen::JsCast;
        let to = event.related_target().and_then(|to| to.dyn_into::<leptos::web_sys::Node>().ok());
        // Without a next element the press was on something that takes no focus, inside or outside.
        if to.is_some() && !root.get_untracked().is_some_and(|root| root.contains(to.as_ref())) {
            shown.set(false);
        }
    };
    view! {
        <div class="dna-kept" data-kept=kept.view node_ref=root on:focusout=left
            on:keydown=move |event| if event.key() == "Escape" && shown.get_untracked() { event.stop_propagation(); shown.set(false); }>
            <button type="button" class="dna-kept-name" data-kept-act="list" aria-haspopup="true" aria-expanded=move || shown.get().to_string()
                title="A workbook can hold several of these. Each has a name and choices of its own." on:click=move |_| shown.update(|shown| *shown = !*shown)>
                {name}<span aria-hidden="true">"▾"</span>
            </button>
            {move || shown.get().then(|| view! {
                <div class="dna-kept-list">
                    {move || writable().then(|| view! {
                        <label>"Name" <input type="text" data-kept-act="name" prop:value=name
                            on:keydown=move |event| { if event.key() != "Escape" { event.stop_propagation(); } if event.key() == "Enter" { act(kept.rename(session, &event_target_value(&event))); } }
                            on:change=move |event| if shown.get_untracked() { told(session, kept.rename(session, &event_target_value(&event))) } /></label>
                    })}
                    {move || (all.with(Vec::len) > 1).then(|| view! {
                        <div role="group" aria-label="In this workbook">{all.get().into_iter().map(|own| view! {
                            <button type="button" data-kept-go=own.name.clone() aria-pressed=move || (open.get() == Some(own.doc)).to_string()
                                on:click=move |_| { shown.set(false); kept.go(session, own.doc); }>{own.name.clone()}</button>
                        }).collect_view()}</div>
                    })}
                    {move || writable().then(|| view! {
                        <div role="group" aria-label="Change the list">
                            <button type="button" data-kept-act="new" on:click=move |_| act(kept.add(session, None))>{format!("New {}", kept.noun)}</button>
                            {move || open.get().map(|own| view! {
                                {kept.copies.then(|| view! { <button type="button" data-kept-act="copy" on:click=move |_| act(kept.add(session, Some(own)))>"Make a copy"</button> })}
                                <button type="button" data-kept-act="delete" title="The cells of the workbook stay as they are. Undo brings it back." on:click=move |_| act(delete())>"Delete"</button>
                            })}
                        </div>
                    })}
                </div>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BOARD: Kept = Kept { view: "board", schema: 1, noun: "Board", copies: true };

    fn doc(id: u128, view: &str, body: Value) -> ViewDocumentFacts {
        ViewDocumentFacts { id: DocId(NonZeroU128::new(id).unwrap()), view: ViewId(view.into()), sheet: None, schema: 1, body }
    }

    #[test]
    fn each_document_of_a_view_has_a_name_that_no_other_has() {
        let documents = vec![doc(3, "board", json!({})), doc(4, "map", json!({ "name": "Costs" })), doc(5, "board", json!({ "name": "Hiring" })), doc(9, "board", json!({ "boards": {} }))];
        let part: ViewPartFacts = serde_json::from_value(json!({ "opaque": false, "anchors": [], "documents": documents })).unwrap();
        let names = BOARD.names(&part);
        assert_eq!(names.iter().map(|own| own.name.as_str()).collect::<Vec<_>>(), ["Board", "Hiring", "Board 2"]);
        assert_eq!(free_name("Hiring", &names), "Hiring 2");
        assert_eq!(Free::of(&part).next().unwrap().get(), 10);
    }

    #[test]
    fn a_view_that_writes_its_document_keeps_the_name() {
        let held = json!({ "name": "Hiring", "boards": { "a": 1 } });
        assert_eq!(with_name(json!({ "boards": {} }), own_name(&held)), json!({ "name": "Hiring", "boards": {} }));
        assert_eq!(with_name(json!({ "boards": {} }), own_name(&json!({ "name": " " }))), json!({ "boards": {} }));
    }
}
