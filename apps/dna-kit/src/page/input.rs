//! Input drafts of mounted pages.
//!
//! A page that takes input holds a [`PageInput`], and only this module makes one: for a view's own page
//! ([`PageInput::for_view`]), or for a registered page the installation lets write ([`open`]). A page
//! opened to read has no handle, and the commands refuse to write through it however they are called.
//!
//! A draft belongs to the place its page is mounted in, not to the element that draws it. It is still
//! there after the page moves from one side of the window to the other, and goes when that place closes.
//! Each open workbook has its own: those of another workbook wait until that one is shown again.

use crate::commands::{Args, CommandId, Invocation};
use crate::{Seam, Session, ViewCommand};
use calc_skin::grid::Key;
use calc_skin::{
    AnchorId, Batch, Bound, Change, InputPolicy, ModelChange, Page, Refusal, SourceRef, Stamp, WorkbookId,
};
use leptos::prelude::*;
use std::collections::BTreeMap;

pub const DRAFT: &str = "page.draft-input";
pub const COMMIT: &str = "page.commit-input";
pub const APPLY: &str = "page.apply-inputs";
pub const DISCARD: &str = "page.discard-inputs";

/// What the installation lets a mounted page do. A document cannot raise its own access.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageAccess {
    #[default]
    Read,
    Input,
}

/// Permission for a mounted page to draft and apply its inputs.
#[derive(Clone, Copy)]
pub struct PageInput {
    slot: Slot,
    draft: &'static str,
    commit: &'static str,
    /// The commands are shared by every registered page, so they name the place.
    shared: bool,
}

/// A place a page is mounted in, by its position in the session's list of places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Slot(usize);

#[derive(Clone)]
struct Drafts {
    /// The workbook as it was when the first of them was typed.
    stamp: Stamp,
    values: BTreeMap<AnchorId, (Bound, String)>,
}

struct Open {
    page: Page,
    access: PageAccess,
    /// A page that moves is mounted in its new position before the old one is taken down.
    mounts: usize,
}

#[derive(Default)]
struct Places {
    names: Vec<String>,
    drafts: BTreeMap<(Slot, WorkbookId), Drafts>,
    open: BTreeMap<Slot, Open>,
    focused: Option<(Slot, Bound)>,
}

impl Places {
    fn slot(&mut self, name: &str) -> Slot {
        Slot(self.names.iter().position(|known| known == name).unwrap_or_else(|| {
            self.names.push(name.to_owned());
            self.names.len() - 1
        }))
    }

    fn known(&self, name: &str) -> Option<Slot> {
        self.names.iter().position(|known| known == name).map(Slot)
    }

    fn drafts(&self, session: Session, slot: Slot) -> Option<&Drafts> {
        self.drafts.get(&(slot, session.stamp()?.workbook))
    }
}

#[derive(Clone, Copy, Default)]
struct State(RwSignal<Places>);

fn places(session: Session) -> RwSignal<Places> {
    session.local::<State>().0
}

impl PageInput {
    /// The input of a view that shows one page of its own. Its commands take the source, and the text for a
    /// draft; the view finds its page itself.
    pub fn for_view(session: Session, place: &str, draft: &'static str, commit: &'static str) -> Self {
        let slot = places(session).try_update_untracked(|places| places.slot(place)).expect("session state");
        Self { slot, draft, commit, shared: false }
    }

    pub(super) fn draft_text(self, session: Session, bound: &Bound) -> Option<String> {
        places(session).with(|places| {
            let values = &places.drafts(session, self.slot)?.values;
            values.get(&bound.anchor).filter(|(current, _)| current == bound)
                .or_else(|| values.values().find(|(other, _)| other.address == bound.address))
                .map(|(_, text)| text.clone())
        })
    }

    pub(super) fn focus(self, session: Session, bound: Option<Bound>) {
        places(session).update(|places| places.focused = bound.map(|bound| (self.slot, bound)));
    }

    /// The field is gone. The browser may drop an element without saying that it lost focus.
    pub(super) fn leave(self, session: Session, bound: Bound) {
        let field = Some((self.slot, bound));
        let state = places(session);
        if state.try_with_untracked(|places| places.focused == field) == Some(true) {
            state.update(|places| places.focused = None);
        }
    }

    pub(super) fn error(self, session: Session, bound: &Bound, at: Key) -> Option<String> {
        let Refusal::Validation { target: SourceRef::Cells { areas, .. }, reason } = session.last_refusal()? else {
            return None;
        };
        let [area] = areas.as_slice() else { return None };
        (area.0 == at && area.1 == at).then_some(())?;
        self.draft_text(session, bound).map(|_| reason)
    }

    pub(super) fn enter(self, session: Session, bound: Bound, text: String) -> Invocation {
        let args = match self.place(session) {
            Some(place) => serde_json::json!({ "place": place, "source": bound, "text": text }),
            None => serde_json::json!([bound, text]),
        };
        Invocation { command: CommandId::new(self.draft), args }
    }

    pub(super) fn commit(self, session: Session, bound: Bound) -> Invocation {
        let args = match self.place(session) {
            Some(place) => serde_json::json!({ "place": place, "source": bound }),
            None => serde_json::json!(bound),
        };
        Invocation { command: CommandId::new(self.commit), args }
    }

    fn place(self, session: Session) -> Option<String> {
        self.shared.then(|| places(session).with_untracked(|places| places.names[self.slot.0].clone()))
    }
}

/// The cell of the page field that had the keys last, the view it was in, and the active cell at that time.
#[derive(Clone, Copy, Default)]
struct LastField(StoredValue<Option<(calc_skin::ViewId, Key, Option<Key>)>>);

/// A person went into the field of an input that writes the cell `at`.
pub(super) fn worked_in(session: Session, at: Option<Key>) {
    let field = untrack(|| at.map(|at| (session.view(), at, session.active())));
    session.local::<LastField>().0.set_value(field);
}

/// The cell of the page field a person was in last, when that was in `view` and they have selected nothing since.
/// It is told once.
pub fn field_cell(session: Session, view: &calc_skin::ViewId) -> Option<Key> {
    let last = session.local::<LastField>().0;
    let (own, at, active) = last.get_value()?;
    last.set_value(None);
    (own == *view && untrack(|| session.active()) == active).then_some(at)
}

/// Opens a registered page in a named place for as long as the calling component is mounted. Only a page
/// allowed to write is given a handle.
pub fn open(session: Session, place: &str, page: &Page, access: PageAccess) -> Option<PageInput> {
    let state = places(session);
    let slot = state.try_update_untracked(|places| {
        let slot = places.slot(place);
        let mounts = places.open.get(&slot).map_or(0, |open| open.mounts) + 1;
        places.open.insert(slot, Open { page: page.clone(), access, mounts });
        slot
    })?;
    on_cleanup(move || {
        state.try_update(|places| {
            let Some(open) = places.open.get_mut(&slot) else { return };
            open.mounts -= 1;
            if open.mounts == 0 {
                places.open.remove(&slot);
            }
        });
    });
    (access == PageAccess::Input).then_some(PageInput { slot, draft: DRAFT, commit: COMMIT, shared: true })
}

/// Drops what was typed in a place and not applied.
pub fn discard(session: Session, place: &str) {
    let Some(stamp) = untrack(|| session.stamp()) else { return };
    places(session).try_update(|places| {
        if let Some(slot) = places.known(place) {
            places.drafts.remove(&(slot, stamp.workbook));
        }
    });
}

/// Drops what was typed for these inputs of a place, and keeps the rest.
pub fn discard_these(session: Session, place: &str, bounds: &[Bound]) {
    let Some(stamp) = untrack(|| session.stamp()) else { return };
    places(session).try_update(|places| {
        if let Some(slot) = places.known(place) {
            places.take((slot, stamp.workbook), |_, (held, _)| !bounds.iter().any(|bound| bound.address == held.address));
        }
    });
}

/// What the places of an installed view's own pages are called.
pub fn view_place(view: &calc_skin::ViewId, part: &str) -> String {
    format!("view:{}/{part}", view.0)
}

/// Drops what was typed in the pages of a view that is no longer installed.
pub(crate) fn discard_view(session: Session, view: &calc_skin::ViewId) {
    let own = view_place(view, "");
    places(session).try_update(|places| {
        let Places { names, drafts, .. } = places;
        drafts.retain(|(slot, _), _| !names[slot.0].starts_with(&own));
    });
}

/// Whether a place holds input that has not been applied.
pub fn pending(session: Session, place: &str) -> bool {
    places(session).with(|places| {
        places.known(place).and_then(|slot| places.drafts(session, slot))
            .is_some_and(|drafts| !drafts.values.is_empty())
    })
}

/// Whether any place of this workbook holds input that has not been applied.
pub(crate) fn any_pending(session: Session) -> bool {
    places(session).with(|places| places.drafts.keys().any(|(slot, _)| {
        places.drafts(session, *slot).is_some_and(|drafts| !drafts.values.is_empty())
    }))
}

/// How many pages are open and how many places hold drafts.
pub fn held(session: Session) -> (usize, usize) {
    places(session).with(|places| (places.open.len(), places.drafts.len()))
}

/// Takes back what was typed in the focused field. Returns whether there was anything to take back.
pub fn cancel(session: Session) -> bool {
    let state = places(session);
    let Some(stamp) = untrack(|| session.stamp()) else { return false };
    let typed = state.with_untracked(|places| {
        let (slot, bound) = places.focused.as_ref()?;
        let place = (*slot, stamp.workbook);
        places.drafts.get(&place)?.values.contains_key(&bound.anchor).then_some((place, bound.anchor))
    });
    let Some((slot, anchor)) = typed else { return false };
    state.update(|places| places.take(slot, |known, _| *known != anchor));
    true
}

impl Places {
    /// Keeps the drafts that pass, and no empty record.
    fn take(&mut self, slot: (Slot, WorkbookId), keep: impl Fn(&AnchorId, &(Bound, String)) -> bool) {
        if let Some(drafts) = self.drafts.get_mut(&slot) {
            drafts.values.retain(|anchor, held| keep(anchor, held));
            if drafts.values.is_empty() {
                self.drafts.remove(&slot);
            }
        }
    }
}

/// Holds text for an input of the page mounted in this place.
pub fn draft(session: Session, place: &str, page: &Page, bound: Bound, text: String) -> Result<(), String> {
    if !permits(page, &bound) {
        return Err("The source is not a page input".into());
    }
    let stamp = session.stamp().ok_or("Open a workbook first")?;
    places(session).update(|places| {
        let slot = places.slot(place);
        let drafts = places.drafts.entry((slot, stamp.workbook)).or_insert_with(|| Drafts { stamp, values: BTreeMap::new() });
        // Two fields of one cell show one draft: what was typed last.
        drafts.values.retain(|_, (other, _)| other.address != bound.address);
        drafts.values.insert(bound.anchor, (bound, text));
    });
    Ok(())
}

/// Enter in one field: a live page applies it, a batched page waits for its Apply button.
pub fn commit(session: Session, place: &str, page: &Page, bound: &Bound) -> Result<(), String> {
    match page.input {
        InputPolicy::Live => apply(session, place, page, Some(bound)),
        InputPolicy::Batched => Ok(()),
    }
}

/// Applies every drafted input of a batched page as one change.
pub fn apply_all(session: Session, place: &str, page: &Page) -> Result<(), String> {
    match page.input {
        InputPolicy::Batched => apply(session, place, page, None),
        InputPolicy::Live => Err("This page applies inputs live".into()),
    }
}

fn apply(session: Session, place: &str, page: &Page, one: Option<&Bound>) -> Result<(), String> {
    let state = places(session);
    let Some((slot, stamp, entries)) = state.with_untracked(|places| {
        let slot = places.known(place)?;
        let drafts = places.drafts(session, slot)?;
        let entries: Vec<_> = drafts.values.values()
            .filter(|(bound, _)| one.is_none_or(|pick| pick == bound))
            .cloned()
            .collect();
        Some(((slot, drafts.stamp.workbook), drafts.stamp, entries))
    }) else {
        return Ok(());
    };
    if entries.is_empty() {
        return Ok(());
    }
    if entries.iter().any(|(bound, _)| !permits(page, bound)) {
        return Err("The page inputs changed. Discard the draft and try again".into());
    }
    if !matches!(session.seam(), Seam::Idle) {
        return Err("Finish the change in progress first".into());
    }
    let changes = entries.iter()
        .map(|(bound, text)| Change::Model(ModelChange::EnterBound { bound: bound.clone(), text: text.clone() }))
        .collect();
    let batch = Batch {
        id: String::new(),
        workbook: Some(stamp.workbook),
        base: Some(stamp.model),
        expects: Vec::new(),
        selection_seq: None,
        label: Some("Apply page inputs".into()),
        changes,
    };
    session.submit_then(batch, move || {
        // Text typed while the change was on its way stays.
        state.update(|places| places.take(slot, |_, held| !entries.contains(held)));
    });
    Ok(())
}

/// The page takes input at this source.
pub fn permits(page: &Page, bound: &Bound) -> bool {
    inputs(page).contains(bound)
}

/// Every source the page takes input at, in reading order.
pub fn inputs(page: &Page) -> Vec<Bound> {
    let mut inputs = Vec::new();
    page.root.for_each_part(&mut |_, component, bindings| {
        if component == "input" && let Some(bound) = bindings.get("value") {
            inputs.push(bound.clone());
        }
    });
    inputs
}

/// The page open in a place, when it may write.
fn writable(session: Session, place: &str) -> Result<Page, String> {
    places(session).with_untracked(|places| {
        let open = places.known(place).and_then(|slot| places.open.get(&slot))
            .ok_or("That page is not open")?;
        match open.access {
            PageAccess::Input => Ok(open.page.clone()),
            PageAccess::Read => Err("This page is read-only here".into()),
        }
    })
}

/// The commands every registered page with inputs uses. Each names the place the page is mounted in.
pub(crate) fn commands(session: Session) -> Vec<ViewCommand> {
    let command = move |
        id, label, members: &[&str],
        run: fn(Session, &str, &Page, Option<Bound>, Option<String>) -> Result<(), String>,
    | {
        let kinds = members.iter().map(|name| {
            ((*name).to_owned(), serde_json::json!({ "type": if *name == "source" { "object" } else { "string" } }))
        }).collect::<serde_json::Map<_, _>>();
        ViewCommand::global(id, label, &[], move |invocation| {
            let text = |name: &str| invocation.args.get(name).and_then(serde_json::Value::as_str).map(str::to_owned);
            let place = text("place").ok_or("Choose an open page")?;
            let source = invocation.args.get("source").cloned().map(serde_json::from_value).transpose()
                .map_err(|error| format!("Choose a page input ({error})"))?;
            let page = writable(session, &place)?;
            run(session, &place, &page, source, text("text"))
        })
        .args(Args::Schema(serde_json::json!({
            "type": "object", "properties": kinds, "required": members, "additionalProperties": false,
        })))
    };
    vec![
        command(DRAFT, "Draft a page input", &["place", "source", "text"], |session, place, page, source, text| {
            let (source, text) = source.zip(text).ok_or("Choose a page input and enter a value")?;
            draft(session, place, page, source, text)
        }).when("writable"),
        command(COMMIT, "Apply this page input", &["place", "source"], |session, place, page, source, _| {
            commit(session, place, page, &source.ok_or("Choose a page input")?)
        }).when("writable"),
        command(APPLY, "Apply page inputs", &["place"], |session, place, page, _, _| {
            apply_all(session, place, page)
        }).when("writable"),
        command(DISCARD, "Discard page input drafts", &["place"], |session, place, _, _, _| {
            discard(session, place);
            Ok(())
        }),
    ]
}

/// The buttons under a page that applies its inputs together.
pub(crate) fn footer(session: Session, place: String, page: &Page) -> Option<AnyView> {
    if page.input != InputPolicy::Batched || inputs(page).is_empty() {
        return None;
    }
    let button = move |id: &'static str, label: &'static str, place: String| view! {
        <button type="button" data-command=id on:click=move |_| {
            let _ = session.run(&Invocation {
                command: CommandId::new(id),
                args: serde_json::json!({ "place": place }),
            });
        }>{label}</button>
    };
    Some(view! {
        <footer class="dna-page-tools">
            {button(APPLY, "Apply inputs", place.clone())}
            {button(DISCARD, "Discard", place)}
        </footer>
    }.into_any())
}
