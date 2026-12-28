//! The panel beside the Notebook: what can be put in, what the chosen cell is and how it hangs together with the
//! others, and the keys.

use super::{BLOCK, Kind, State, commands::invoke, stage, state};
use calc_skin::AnchorId;
use dna_kit::commands::{CommandId, Invocation};
use dna_kit::view::{DockSide, DockSpec};
use dna_kit::{Session, dock};
use leptos::prelude::*;

pub(super) const TOGGLE: &str = "notebook.help";
const PANEL: &str = "notebook-help";
/// In a window at least this wide the panel is open until a person closes it.
const ROOMY: f64 = 1200.;

/// The panel was offered once in this window. Closed after that, it stays closed.
#[derive(Clone, Copy, Default)]
struct Offered(RwSignal<bool>);

pub(super) fn spec() -> DockSpec {
    DockSpec {
        id: PANEL.into(),
        command: TOGGLE.into(),
        label: "Notebook keys and help".into(),
        mount: std::rc::Rc::new(mount),
        panel: None,
        movable: true,
    }
}

pub(super) fn toggle(session: Session) {
    session.local::<Offered>().0.set(true);
    dock::toggle(session, PANEL);
}

/// Opens the panel the first time the Notebook is shown, where it leaves room for the cells.
pub(super) fn offer(session: Session) {
    let offered = session.local::<Offered>().0;
    let wide = window().inner_width().ok().and_then(|wide| wide.as_f64()).unwrap_or_default();
    if !offered.get_untracked() && wide >= ROOMY {
        offered.set(true);
        dock::place(session, PANEL, Some(DockSide::Right));
    }
}

fn mount(session: Session, side: DockSide) -> AnyView {
    let here = Memo::new(move |_| {
        session.layout().places(BLOCK) && dock::placed(session, PANEL).is_some_and(|placed| placed.side == side)
    });
    view! {
        <Show when=move || here.get()>
            <aside class="dna-page-panel dna-notebook-panel" data-dnacalc="notebook-panel" data-panel-side=side.label()
                aria-label="Notebook keys and help">
                {dock::controls(session, PANEL, side)}
                {inserts(session)}
                {chosen(state(session))}
                {keys(state(session))}
            </aside>
        </Show>
    }.into_any()
}

const INSERTS: [(&str, &str, Option<&str>); 7] = [
    ("Formula", "notebook.new-formula", None),
    ("Text", "notebook.prose-below", None),
    ("Function", "notebook.new-function", None),
    ("Slider", "notebook.inserter", Some("slider")),
    ("Dropdown", "notebook.inserter", Some("dropdown")),
    ("Chart", "notebook.inserter", Some("chart")),
    ("Worksheet cells", "notebook.link", None),
];

fn inserts(session: Session) -> impl IntoView {
    view! {
        <section aria-label="Insert">
            <h2>"Insert"</h2>
            <div class="dna-notebook-panel-buttons">
                {INSERTS.map(|(label, command, kind)| view! {
                    <button type="button" data-command=command data-notebook-insert=label
                        on:click=move |_| match kind {
                            Some(kind) => invoke(session, command, kind),
                            None => { let _ = session.command(command); }
                        }>{label}</button>
                }).collect_view()}
            </div>
        </section>
    }
}

/// How a cell is called: its name, else what it is and where.
fn called(state: State, id: AnchorId) -> Option<String> {
    let snapshot = state.snapshot().ok()?;
    let item = snapshot.chain.cells.iter().find(|item| item.id == id)?;
    item.output_name.clone().or_else(|| match &item.kind {
        Kind::Table { name: Some(name) } | Kind::Function { name, .. } => Some(name.clone()),
        Kind::Control { label, .. } => Some(label.clone()),
        _ => Some(stage::address(state.session, snapshot.source(id).and_then(super::first_cell))),
    })
}

fn chosen(state: State) -> impl IntoView {
    let session = state.session;
    let id = Memo::new(move |_| {
        let snapshot = state.snapshot().ok()?;
        state.selected(&snapshot).map(|index| snapshot.chain.cells[index].id)
    });
    let to = move |ids: Vec<AnchorId>, none: &'static str| if ids.is_empty() {
        view! { <span class="dna-notebook-hint">{none}</span> }.into_any()
    } else {
        ids.into_iter().map(|id| view! {
            <button type="button" class="dna-notebook-chip" data-command="notebook.focus" on:click=move |_| {
                invoke(session, "notebook.focus", id);
                stage::reveal(id);
            }>{called(state, id)}</button>
        }).collect_view().into_any()
    };
    let facts = move || {
        let id = id.get()?;
        let snapshot = state.snapshot().ok()?;
        let item = snapshot.chain.cells.iter().find(|item| item.id == id)?.clone();
        let source = snapshot.source(id).cloned();
        let at = source.as_ref().and_then(super::first_cell);
        let outside: Vec<String> = state.links.with(|links| links.outside(id).iter().map(|area| stage::place(session, *area)).collect());
        let (reads, readers) = state.links.with(|links| (links.reads(id), links.readers(id)));
        let nothing_read = reads.is_empty() && outside.is_empty();
        Some(view! {
            <p><strong>{match &item.kind {
                Kind::Prose { .. } => "Text".to_owned(),
                Kind::CodeSlot { .. } => "Not run yet".to_owned(),
                Kind::Formula if item.owns_cell() && item.output_name.is_none() => "Formula without a name".to_owned(),
                _ => called(state, id).unwrap_or_default(),
            }}</strong></p>
            {at.map(|at| view! {
                <dl>
                    <dt>"Reads"</dt>
                    <dd data-notebook-reads>
                        {(!reads.is_empty() || nothing_read).then(|| to(reads, "nothing else"))}
                        {(!outside.is_empty()).then(|| view! { <span>{outside.join(", ")}</span> })}
                    </dd>
                    <dt>"Read by"</dt>
                    <dd data-notebook-readers>{to(readers, "no other cell here")}</dd>
                    <dt>{if item.owns_cell() { "Kept in" } else { "Linked to" }}</dt>
                    <dd>
                        <span>{stage::address(session, Some(at))}</span>
                        <button type="button" data-command="notebook.reveal" on:click=move |_| invoke(session, "notebook.reveal", id)>
                            "Show in the grid"
                        </button>
                    </dd>
                </dl>
            })}
        })
    };
    view! {
        <section aria-label="This cell">
            <h2>"This cell"</h2>
            {move || facts().map(|facts| facts.into_any()).unwrap_or_else(|| view! {
                <p class="dna-notebook-hint">"Type a formula in the first cell. Give it a name, as in Flights = 4 * 850, and other cells can use it."</p>
            }.into_any())}
            {super::home::flag(state)}
        </section>
    }
}

/// The keys between cells, as Jupyter has them.
const COMMAND_KEYS: [(&str, &str); 19] = [
    ("notebook.edit", "Edit the cell"),
    ("notebook.run-next", "Run, go to the next"),
    ("notebook.run", "Run"),
    ("notebook.run-insert", "Run, new cell below"),
    ("notebook.insert-above", "New cell above"),
    ("notebook.insert-below", "New cell below"),
    ("notebook.markdown", "Make it text"),
    ("notebook.code", "Make it a formula"),
    ("notebook.previous", "Cell above"),
    ("notebook.next", "Cell below"),
    ("notebook.move-up", "Move up"),
    ("notebook.move-down", "Move down"),
    ("notebook.copy", "Copy"),
    ("notebook.cut", "Cut"),
    ("notebook.paste", "Paste below"),
    ("notebook.undo", "Undo"),
    ("notebook.fold", "Fold the result"),
    ("notebook.inserter", "Insert a block"),
    (TOGGLE, "This panel"),
];

/// The keys in an open cell. They are the field's own, so no command table lists them all.
const EDIT_KEYS: [(&str, &str); 8] = [
    ("Shift+Enter", "Run, go to the next"),
    ("Ctrl+Enter", "Run"),
    ("Alt+Enter", "Run, new cell below"),
    ("Enter", "New line"),
    ("Esc", "Leave the cell, keep the text"),
    ("Ctrl+Space", "Suggestions"),
    ("F4", "$ in a reference"),
    ("F9", "Work out the marked part"),
];

fn keys(state: State) -> impl IntoView {
    let session = state.session;
    let chords = move |command: &'static str| {
        let mut chords: Vec<String> = session.chords_for(&CommandId::new(command)).into_iter().map(|chord| shown(&chord.to_string())).collect();
        chords.dedup();
        chords.join(" or ")
    };
    let row = |keys: AnyView, does: &'static str| view! { <li><kbd>{keys}</kbd><span>{does}</span></li> };
    view! {
        <section aria-label="Keys" data-notebook-typing=move || state.typing.get().to_string()>
            <h2>"Keys in an open cell"</h2>
            <ul class="dna-notebook-keys" data-notebook-keys="edit">
                {EDIT_KEYS.map(|(keys, does)| row(keys.into_any(), does)).collect_view()}
            </ul>
            <h2>"Keys between cells"</h2>
            <ul class="dna-notebook-keys" data-notebook-keys="command">
                {COMMAND_KEYS.map(|(command, does)| view! {
                    <li><button type="button" data-command=command on:mousedown=|event| event.prevent_default() on:click=move |_| {
                        let _ = session.run(&Invocation::of(CommandId::new(command)));
                    }><kbd>{move || chords(command)}</kbd><span>{does}</span></button></li>
                }).collect_view()}
                <li><kbd>"D D"</kbd><span>"Delete"</span></li>
            </ul>
            <p class="dna-notebook-hint">"Results follow at once when a cell they read changes, in any order. So there is no Run all and no kernel to restart."</p>
        </section>
    }
}

/// `ArrowUp` as people see it on the key.
fn shown(chord: &str) -> String {
    chord.replace("ArrowUp", "↑").replace("ArrowDown", "↓")
}

