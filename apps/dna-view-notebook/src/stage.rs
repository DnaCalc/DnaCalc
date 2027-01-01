use super::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use leptos::web_sys::EventTarget;
use web_sys::{Element, MutationObserver, MutationObserverInit};
use calc_skin::{Interest, Provenance, RowWindow, SpillExtent, TablePart, WorkbookCell};
use commands::invoke;
use dna_formula_ui::formula_field::{FormulaAssist, TextBinding};

pub(super) fn mount(state: State) -> impl IntoView {
    let readings = FormulaReadings::new(state);
    state.follow_shown();
    state.follow_queue();
    state.author.follow_refusals();
    super::panel::offer(state.session);
    let declaration = Memo::new(move |_| state.snapshot().map(|snapshot| snapshot.doc));
    let chain = Memo::new(move |_| state.snapshot().ok().map(|snapshot| snapshot.chain));
    let items = move || {
        chain
            .get()
            .into_iter()
            .flat_map(|chain| chain.cells.into_iter().map(|item| item.id))
            .collect::<Vec<_>>()
    };
    // A Notebook without cells is ready to be typed in. Looking at it writes nothing.
    let empty = Memo::new(move |_| chain.with(|chain| chain.as_ref().is_some_and(|chain| chain.cells.is_empty())));
    Effect::new(move |was: Option<Option<(Option<DocId>, bool)>>| {
        let (was, empty) = (was.flatten(), empty.get());
        let Ok(doc) = declaration.get() else { return was };
        // The first cell of a workbook makes the document. That is no other Notebook.
        let other = was.is_some_and(|(open, _)| open != doc && (open.is_some() || doc.is_some_and(|doc| NOTEBOOKS.is_added(state.session, doc))));
        if other {
            state.turn();
        }
        if empty && (other || was.is_none_or(|(_, empty)| !empty)) {
            state.author.offer_first(state, other || was.is_none());
        }
        Some((doc, empty))
    });
    let field = StoredValue::new_local(None::<EventTarget>);
    let typing = move |event: leptos::ev::FocusEvent, there: bool| {
        if is_field(event.target()) {
            state.typing.set(there);
            field.set_value(event.target().filter(|_| there));
        }
    };
    // A field that is taken away with the keyboard in it: only Chrome says that it lost the keyboard.
    let gone = Closure::<dyn FnMut()>::new(move || {
        let taken = |field: &Option<EventTarget>| field.as_ref().and_then(|field| field.dyn_ref::<Element>()).is_some_and(|field| !field.is_connected());
        if field.try_with_value(taken) == Some(true) {
            field.set_value(None);
            state.typing.try_set(false);
        }
    });
    let watch = MutationObserver::new(gone.as_ref().unchecked_ref()).ok();
    let section = NodeRef::<leptos::html::Section>::new();
    let watching = watch.clone();
    section.on_load(move |section| if let Some(watch) = &watching {
        let what = MutationObserverInit::new();
        what.set_child_list(true);
        what.set_subtree(true);
        let _ = watch.observe_with_options(&section, &what);
    });
    let watch = StoredValue::new_local((watch, gone));
    on_cleanup(move || {
        watch.try_with_value(|(watch, _)| if let Some(watch) = watch { watch.disconnect(); });
        state.typing.try_set(false);
    });
    view! {
        <section node_ref=section class="dna-notebook" data-dnacalc="notebook" aria-label="Notebook" tabindex="0" on:keydown=keep_page_unmarked
            on:focusin=move |event| typing(event, true) on:focusout=move |event| typing(event, false)>
            {home::question(state)}
            {super::blocks::inserter(state)}
            {super::names::lambda_form(state)}
            {move || match declaration.get() {
                Err(message) => view! { <p role="status">{message}</p> }.into_any(),
                Ok(_) => view! {
                    <header class="dna-notebook-title" on:focusin=move |_| dna_kit::changes::told(state.session, state.author.put_away(state))>
                        {dna_kit::kept::switcher_with(state.session, NOTEBOOKS, move || home::leave(state))}
                    </header>
                    <Show when=move || { state.session.held_edits() > 0 }>
                        <div class="dna-notebook-tools">
                            {button(state.session, "notebook.run-all", "Run all edited cells")}
                        </div>
                    </Show>
                    {move || state.linked.get()
                        .filter(|(book, _)| state.session.stamp().is_some_and(|stamp| stamp.workbook == *book))
                        .map(|(_, said)| notes(said))}
                    <div role="list" class="dna-notebook-chain"
                        class:dna-notebook-pipeline=move || chain.get().is_some_and(|chain| chain.layout == Layout::Pipeline)>
                        <Show when=move || !empty.get()>{inserts(state, None)}</Show>
                        {super::author::form(state, super::author::Place::Top)}
                        <For each=items
                            key=|id| *id
                            children=move |id| item_card(state, readings, id) />
                    </div>
                    <Show when=move || empty.get()>{first_visit(state)}</Show>
                }.into_any(),
            }}
        </section>
    }
}

/// Adds a cell between two others, or at the end.
fn inserts(state: State, after: Option<AnchorId>) -> impl IntoView {
    let session = state.session;
    let add = move |command: &'static str, label: &'static str, title: &'static str| view! {
        <button type="button" data-command=command title=title on:click=move |_| {
            invoke(session, command, serde_json::json!({ "after": after }));
        }>{label}</button>
    };
    view! {
        <div class="dna-notebook-insert" class:dna-notebook-insert-top=after.is_none()>
            {add("notebook.new-formula", "+ Formula", "Add a formula here")}
            {add("notebook.prose-below", "+ Text", "Add text here")}
        </div>
    }
}

fn first_visit(state: State) -> impl IntoView {
    let session = state.session;
    view! {
        <div class="dna-notebook-start">
            <p>"Type a formula and press "<kbd>"Shift+Enter"</kbd>". A name in front, as in "<code>"Flights = 4 * 850"</code>
                ", lets other cells use it."</p>
            <p class="dna-notebook-hint">"Or begin with what this workbook has already:"</p>
            <div class="dna-notebook-tools">
                {button(session, "notebook.link", "Start with selected cells")}
                {button(session, "notebook.draft", "Draft from workbook structure")}
            </div>
            {move || drafted(state)}
        </div>
    }
}

fn drafted(state: State) -> AnyView {
    let Some(drafting) = state.draft.get()
        .filter(|(book, _)| state.session.stamp().is_some_and(|stamp| stamp.workbook == *book))
        .map(|(_, drafting)| drafting)
    else {
        return ().into_any();
    };
    let draft = match drafting {
        Drafting::Reading => {
            return view! { <p role="status">"Reading the workbook’s formulas…"</p> }.into_any();
        }
        Drafting::Refused(reason) => {
            return view! { <p role="status">{format!("The workbook’s formulas could not be read. {reason}")}</p> }
                .into_any();
        }
        Drafting::Read(_, draft) => draft,
    };
    if draft.rows.is_empty() {
        return view! {
            <p role="status">"This workbook has no formulas or tables yet. Start with a new formula above."</p>
        }.into_any();
    }
    let session = state.session;
    view! {
        <h2>"Drafted from workbook structure"</h2>
        <p>"Inputs come before the formulas that read them. Nothing is saved until you keep it."</p>
        {notes(draft.notes)}
        <ol class="dna-notebook-draft-list">{draft.rows.into_iter().map(|row| {
            let place = place(session, row.area);
            let (name, detail) = match row.kind {
                Kind::Table { name: Some(name) } => (name, place),
                Kind::Table { name: None } => (place, "Range".to_owned()),
                _ => (place, if row.input { "Input" } else { "Formula" }.to_owned()),
            };
            view! {
                <li>{name}" "<small>{detail}</small>
                    {row.circular.then(|| view! { " "<small class="dna-notebook-error">"Circular"</small> })}
                </li>
            }
        }).collect_view()}</ol>
        {button(session, "notebook.keep", "Keep")}
    }.into_any()
}

fn notes(notes: Vec<String>) -> impl IntoView {
    (!notes.is_empty()).then(|| view! {
        <ul class="dna-notebook-notes" role="status">
            {notes.into_iter().map(|note| view! { <li>{note}</li> }).collect_view()}
        </ul>
    })
}

pub(super) fn place(session: Session, area: Area) -> String {
    let first = address(session, Some(area.0));
    if area.0 == area.1 {
        first
    } else {
        format!("{first}:{}{}", calc_skin::address::column_letters(area.1.3), area.1.2)
    }
}

#[derive(Clone, Copy)]
struct FormulaReadings {
    /// The cells of the cards, and the cell to the left of each.
    cells: Memo<Option<BTreeMap<Key, WorkbookCell>>>,
    names: Memo<BTreeMap<Key, query::FormulaNamesOf>>,
}

impl FormulaReadings {
    fn new(state: State) -> Self {
        let keys = Memo::new(move |_| {
            let Ok(snapshot) = state.snapshot() else { return Vec::new() };
            let mut keys = std::collections::BTreeSet::new();
            for item in &snapshot.chain.cells {
                let id = match item.kind {
                    Kind::Formula => item.id,
                    Kind::Chart { requires: Some(id), .. } => id,
                    _ => continue,
                };
                if let Some(at) = snapshot.source(id).and_then(first_cell) {
                    keys.insert(at);
                }
            }
            keys.into_iter().collect::<Vec<_>>()
        });
        let labels = Memo::new(move |_| {
            let Ok(snapshot) = state.snapshot() else { return Vec::new() };
            snapshot.chain.cells.iter()
                .filter(|item| matches!(item.kind, Kind::Formula | Kind::Table { name: None }))
                .filter_map(|item| left_of(snapshot.source(item.id).and_then(first_cell)?))
                .collect::<Vec<_>>()
        });
        let cell_watch = state.session.following::<query::Cells>();
        let name_watch = state.session.following::<query::FormulaNames>();
        let cells = Memo::new(move |_| {
            let wanted: std::collections::BTreeSet<Key> = keys.get().into_iter().chain(labels.get()).collect();
            let request = (!wanted.is_empty()).then(|| query::Cells {
                interest: Interest::Areas(wanted.iter().map(|at| Area(*at, *at)).collect()),
            });
            match cell_watch.at(request) {
                Live::Ready(answer) => Some(answer.body.cells.into_iter().map(|cell| (cell.at, cell)).collect()),
                _ => None,
            }
        });
        let names = Memo::new(move |_| {
            let cells = keys.get();
            match name_watch.at((!cells.is_empty()).then_some(query::FormulaNames { cells })) {
                Live::Ready(answer) => answer.body.into_iter().map(|formula| (formula.at, formula)).collect(),
                _ => BTreeMap::new(),
            }
        });
        Self { cells, names }
    }

    /// The words in the cell to the left, as a worksheet labels its rows.
    fn label(self, at: Key) -> Option<String> {
        let left = left_of(at)?;
        self.cells.with(|cells| {
            let cell = cells.as_ref()?.get(&left)?;
            let text = matches!(cell.shown.value, calc_skin::RawValue::Text(_)) && !cell.input.starts_with('=');
            (text && !cell.text.trim().is_empty()).then(|| cell.text.clone())
        })
    }
}

fn left_of(at: Key) -> Option<Key> {
    (at.3 > 1).then_some(Key(at.0, at.1, at.2, at.3 - 1))
}

fn item_card(state: State, readings: FormulaReadings, id: AnchorId) -> impl IntoView {
    let item = Memo::new(move |_| {
        state
            .snapshot()
            .ok()
            .and_then(|snapshot| snapshot.chain.cells.into_iter().find(|item| item.id == id))
    });
    let markdown = Memo::new(move |_| match item.get().map(|item| item.kind) {
        Some(Kind::Prose { markdown, links }) => (markdown, links),
        _ => Default::default(),
    });
    // Saved text is drawn in place: only another kind of cell is built anew.
    let shape = Memo::new(move |_| item.get().map(|mut item| {
        if let Kind::Prose { markdown, links } = &mut item.kind {
            markdown.clear();
            links.clear();
        }
        item
    }));
    let source = Memo::new(move |_| {
        state
            .snapshot()
            .ok()
            .and_then(|snapshot| snapshot.source(id).cloned())
    });
    let broken = Memo::new(move |_| {
        item.with(|item| item.as_ref().is_some_and(|item| state.snapshot().is_ok_and(|snapshot| snapshot.is_broken(item))))
    });
    let constant = move || {
        let at = source.get().as_ref().and_then(first_cell);
        readings.cells.with(|cells| {
            at.zip(cells.as_ref()).and_then(|(at, cells)| cells.get(&at))
                .is_some_and(|cell| !cell.input.is_empty() && !cell.input.starts_with('='))
        })
    };
    let selected = move || {
        state.snapshot().ok().is_some_and(|snapshot| {
            state
                .selected(&snapshot)
                .is_some_and(|index| snapshot.chain.cells[index].id == id)
        })
    };
    let serial = id.to_string();
    let session = state.session;
    let own = move || item.with(|item| item.as_ref().is_some_and(|item| item.owns_cell() && matches!(item.kind, Kind::Formula)));
    let at = Memo::new(move |_| source.with(|source| source.as_ref().and_then(first_cell)));
    let held = move || at.get().is_some_and(|at| session.held_edit(at).is_some());
    let slot = Memo::new(move |_| match item.with(|item| item.as_ref().map(|item| item.kind.clone())) {
        Some(Kind::CodeSlot { text }) => Some(text),
        _ => None,
    });
    let opened = move || state.author.place(state) == Some(super::author::Place::Slot(id));
    let editing = move || at.get().is_some_and(|at| session.edit().is_some_and(|edit| edit.at == at)) && selected();
    let to_run = move || editing() || held() || slot.with(|slot| slot.as_ref().is_some_and(|text| !text.trim().is_empty()));
    // What the chosen cell reads, and what reads it.
    let relation = Memo::new(move |_| {
        let snapshot = state.snapshot().ok()?;
        let chosen = snapshot.chain.cells[state.selected(&snapshot)?].id;
        state.links.with(|links| if links.reads(chosen).contains(&id) {
            Some("read")
        } else {
            links.readers(chosen).contains(&id).then_some("reader")
        })
    });
    let kind = move || match item.get().map(|item| item.kind) {
        Some(Kind::Prose { .. }) => "Text",
        Some(Kind::Control { .. }) => "Input",
        Some(Kind::Chart { .. }) => "Chart",
        Some(Kind::Table { .. }) => "Table",
        Some(Kind::Function { .. }) => "Function",
        Some(Kind::Formula) if constant() => "Value",
        _ => "Formula",
    };
    let tool = move |command: &'static str, sign: &'static str, title: &'static str, id_too: bool| view! {
        <button type="button" data-command=command title=title aria-label=title on:click=move |_| {
            invoke(session, "notebook.focus", id);
            if id_too { invoke(session, command, id) } else { let _ = session.command(command); }
        }>{sign}</button>
    };
    // The press wrote this cell's name into the open formula, so its click must not leave the formula.
    let pointed = StoredValue::new(false);
    view! {
        <article class="dna-notebook-cell" class:dna-notebook-selected=selected
            class:dna-notebook-editing=editing class:dna-notebook-plain=constant
            role="listitem" aria-current=move || selected().to_string() data-notebook-cell=serial
            data-notebook-relation=move || relation.get()
            data-notebook-output-name=move || item.get().and_then(|item| item.output_name)
            hidden=opened
            on:mousedown=move |event| pointed.set_value(point(state, id, &event))
            on:click=move |event| if on_plain_part(&event) && !untrack(selected) && !pointed.get_value() {
                invoke(state.session, "notebook.focus", id);
            }>
            <div class="dna-notebook-gutter">
                <button type="button" class="dna-notebook-run" class:dna-notebook-unseen=move || !to_run()
                    data-command="notebook.run" title="Run this cell (Shift+Enter)" aria-label="Run this cell"
                    on:mousedown=|event| event.prevent_default()
                    on:click=move |_| if editing() { let _ = session.command("notebook.run"); } else { invoke(session, "notebook.run", id); }>"▶"</button>
                <span class="dna-notebook-relation">{move || match relation.get() {
                    Some("read") => "read here",
                    Some(_) => "reads this",
                    None => "",
                }}</span>
            </div>
            <header>
                {move || {
                    let item = item.get()?;
                    let label = match item.kind {
                        Kind::Formula | Kind::Table { name: None } if !item.owns_cell() =>
                            item.output_name.or_else(|| readings.label(at.get()?)),
                        Kind::Table { name } => name,
                        _ => None,
                    }?;
                    Some(view! { <strong class="dna-notebook-label">{label}</strong> })
                }}
                {move || own().then(|| super::names::output_name(
                    state, id, Signal::derive(move || item.with(|item| item.as_ref().and_then(|item| item.output_name.clone()))),
                ))}
            </header>
            <div class="dna-notebook-meta">
                <Show when=move || source.with(Option::is_some) && !item.with(|item| item.as_ref().is_some_and(Item::owns_cell))>
                    <button type="button" data-command="notebook.reveal" title="Show this cell in the grid"
                        on:click=move |_| invoke(session, "notebook.reveal", id)>
                        {move || address(session, at.get())}
                    </button>
                </Show>
                <button type="button" class="dna-notebook-kind" data-command="notebook.focus"
                    on:click=move |_| invoke(session, "notebook.focus", id)>{kind}</button>
            </div>
            <div class="dna-notebook-toolbar" role="toolbar" aria-label="Cell">
                {move || (matches!(item.with(|item| item.as_ref().map(|item| item.kind == Kind::Formula)), Some(true)) && !constant())
                    .then(|| tool("notebook.tree", "Parts", "Show each part of the formula with its value", true))}
                {tool("notebook.move-up", "↑", "Move up (Alt+↑)", false)}
                {tool("notebook.move-down", "↓", "Move down (Alt+↓)", false)}
                {move || match item.with(|item| item.as_ref().map(|item| item.kind.clone())) {
                    Some(Kind::Prose { .. }) => Some(tool("notebook.code", "Formula", "Make it a formula (Y)", false)),
                    Some(Kind::Formula | Kind::CodeSlot { .. }) => Some(tool("notebook.markdown", "Text", "Make it text (M)", false)),
                    _ => None,
                }}
                {tool("notebook.delete", "✕", "Delete (D twice)", false)}
            </div>
            {inserts(state, Some(id))}
            {move || match shape.get() {
                Some(item) if broken.get() => broken_entry(state, id, item).into_any(),
                Some(Item { kind: Kind::Prose { .. }, .. }) => prose(state, id, markdown).into_any(),
                Some(Item { kind: Kind::Function { name, .. }, .. }) =>
                    super::names::live_function(state.session, name).into_any(),
                Some(Item { kind: Kind::Control { label, address, control }, .. }) =>
                    super::blocks::input(state.session, id, label, address, control).into_any(),
                Some(Item { kind: Kind::Chart { address, requires }, .. }) =>
                    super::blocks::chart(state, id, address, requires, readings.cells).into_any(),
                Some(Item { kind: Kind::CodeSlot { .. }, line_numbers, .. }) => view! {
                    <button type="button" class="dna-notebook-empty" data-command="notebook.edit" on:click=move |_| {
                        invoke(state.session, "notebook.focus", id);
                        let _ = state.session.command("notebook.edit");
                    }>
                        {move || match slot.get().filter(|text| !text.trim().is_empty()) {
                            Some(text) => view! {
                                <pre data-notebook-formula><code>{formula_text(session, &text, &[], line_numbers)}</code></pre>
                                <span class="dna-notebook-draft">"Not run yet"</span>
                            }.into_any(),
                            None => view! { <span class="dna-notebook-hint">"Type a formula"</span> }.into_any(),
                        }}
                    </button>
                }.into_any(),
                Some(Item { kind: Kind::Formula, folded, line_numbers, .. }) => match source.get() {
                    Some(source) => formula(state, readings, id, source, folded, line_numbers).into_any(),
                    None => ().into_any(),
                },
                Some(Item { kind: Kind::Table { name }, folded, .. }) => {
                    if folded { return view! { <p>"Output folded"</p> }.into_any(); }
                    let table = source.get().map(|source| name.map_or(source, |name| SourceRef::Table { name, part: TablePart::All }));
                    table.map(|source| rows(state, id, source)).into_any()
                }
                None => ().into_any(),
            }}
        </article>
        {super::author::form(state, super::author::Place::Slot(id))}
        {super::author::form(state, super::author::Place::After(id))}
    }
}

/// While a formula is open where a reference can stand, a press on another cell writes its name into the formula.
/// The answer: it did.
fn point(state: State, id: AnchorId, event: &leptos::ev::MouseEvent) -> bool {
    use leptos::wasm_bindgen::JsCast;
    let on_result = event.target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .is_some_and(|target| matches!(target.closest("[data-notebook-output], [data-notebook-rows]"), Ok(Some(_))));
    let Some(editor) = state.open_editor().filter(|editor| on_result && event.button() == 0 && editor.has_focus()) else { return false };
    let text = editor.text.get_untracked();
    let caret = editor.selection().1;
    // Without the equals sign at its start the field has text that will be a formula all the same.
    let (text, caret) = if text.starts_with('=') { (text, caret) } else { (format!("={text}"), caret + 1) };
    let expected = dna_formula_ui::editor::expects_reference(&text, caret, caret);
    if expected {
        event.prevent_default();
        event.stop_propagation();
        invoke(state.session, "notebook.insert-reference", id);
    }
    expected
}

fn is_field(target: Option<leptos::web_sys::EventTarget>) -> bool {
    use leptos::wasm_bindgen::JsCast;
    target.and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .is_some_and(|target| matches!(target.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"))
}

/// An entry whose cells were deleted shows what a formula that read them shows. It stays until the person deletes it.
fn broken_entry(state: State, id: AnchorId, item: Item) -> impl IntoView {
    let formula = item.owns_cell() && matches!(item.kind, Kind::Formula);
    let open = move |_| if formula {
        invoke(state.session, "notebook.focus", id);
        let _ = state.session.command("notebook.edit");
    };
    view! {
        <div class="dna-notebook-output" aria-label="Output" on:dblclick=open>
            <div class="dna-notebook-value dna-notebook-error" data-notebook-output data-notebook-broken>"#REF!"</div>
        </div>
        <p class="dna-notebook-hint" role="status">{if formula {
            "The cell that held this formula was deleted. Press Enter to type it again, or D twice to delete the entry."
        } else {
            "The cells this entry showed were deleted. Press D twice to delete the entry."
        }}</p>
    }
}

/// A press on the card itself chooses it. Its buttons, links and fields do their own work.
fn on_plain_part(event: &leptos::ev::MouseEvent) -> bool {
    use leptos::wasm_bindgen::JsCast;
    event.target().and_then(|target| target.dyn_into::<leptos::web_sys::Element>().ok())
        .is_some_and(|target| matches!(target.closest("a, button, input, label, select, summary, textarea, [data-dna-editor]"), Ok(None)))
}

/// Ctrl+A on a cell would mark the words of the whole window. In a field it marks the field's text.
fn keep_page_unmarked(event: leptos::ev::KeyboardEvent) {
    if !is_field(event.target()) && (event.ctrl_key() || event.meta_key()) && event.key().eq_ignore_ascii_case("a") {
        event.prevent_default();
    }
}

fn formula(
    state: State,
    readings: FormulaReadings,
    id: AnchorId,
    source: SourceRef,
    folded: bool,
    line_numbers: bool,
) -> impl IntoView {
    let session = state.session;
    let at = first_cell(&source);
    let cell = Memo::new(move |_| {
        let at = at?;
        readings.cells.with(|cells| cells.as_ref()?.get(&at).cloned())
    });
    let input = move || {
        let snapshot = state.snapshot().ok()?;
        let selected = state.selected(&snapshot)?;
        session
            .edit()
            .filter(|edit| Some(edit.at) == at && snapshot.chain.cells[selected].id == id)
    };
    let editing = Memo::new(move |_| input().is_some());
    let held = move || at.and_then(|at| session.held_edit(at));
    // A typed value is its own result, so it is shown once.
    let plain = Memo::new(move |_| {
        held().is_none() && cell.with(|cell| cell.as_ref().is_some_and(|cell| !cell.input.is_empty() && !cell.input.starts_with('=')))
    });
    let fresh = changed(Signal::derive(move || cell.with(|cell| cell.as_ref().map(|cell| cell.text.clone()))));
    let structure = Memo::new(move |_| {
        state.tree.get().is_some_and(|(workbook, item)| {
            item == id && session.stamp().is_some_and(|stamp| stamp.workbook == workbook)
        })
    });
    let open = move |_| if !editing.get_untracked() {
        invoke(session, "notebook.focus", id);
        let _ = session.command("notebook.edit");
    };
    view! {
        <div class="dna-notebook-input" on:dblclick=open>
            <Show when=move || editing.get() fallback=move || view! {
                <pre data-notebook-formula hidden=move || plain.get()><code>{move || {
                    if let Some(edit) = held() {
                        return formula_text(session, &edit.text, &[], line_numbers);
                    }
                    let entry = cell.get().map(|cell| cell.input).unwrap_or_default();
                    readings.names.with(|names| {
                        let links = at.and_then(|at| names.get(&at)).filter(|formula| formula.text == entry)
                            .map_or(&[][..], |formula| formula.links.as_slice());
                        formula_text(session, &entry, links, line_numbers)
                    })
                }}</code></pre>
            }>
                {move || formula_editor(state, id)}
            </Show>
            <Show when=move || held().is_some()>
                <p class="dna-notebook-draft">"Edited · not run "
                    <button type="button" data-command="notebook.revert"
                        on:click=move |_| invoke(session, "notebook.revert", id)>
                        "Revert cell"
                    </button>
                </p>
            </Show>
        </div>
        <div class="dna-notebook-output" aria-label="Output" class:dna-notebook-fresh=move || fresh.get() on:dblclick=open>
            {move || {
                if folded { return view! { <p>"Output folded"</p> }.into_any(); }
                let Some(cell) = cell.get() else {
                    return view! { <p role="status">"Loading worksheet value…"</p> }.into_any();
                };
                let prior = held().is_some();
                let at = cell.at;
                let blocked = matches!(cell.spill, Some(SpillExtent::Blocked(_)));
                let several = match &cell.spill {
                    Some(SpillExtent::Filled(area) | SpillExtent::Blocked(area)) => area.0 != area.1,
                    _ => false,
                };
                let output = match cell.spill {
                    Some(SpillExtent::Filled(area)) if area.0 != area.1 =>
                        rows(state, id, SourceRef::Spill { anchor: at }).into_any(),
                    _ => value(cell).into_any(),
                };
                view! {
                    {prior.then(|| view! { <p>"Previous result"</p> })}
                    {output}
                    {several.then(|| {
                        let short = names::for_one(state, id, at);
                        view! {
                            <Show when=move || short.get()>
                                <p role="status" class="dna-notebook-error">"The name of this result stands for its first value only. "
                                    <button type="button" data-command="notebook.name-whole"
                                        on:click=move |_| invoke(session, "notebook.name-whole", id)>"Use the whole list"</button>
                                </p>
                            </Show>
                        }
                    })}
                    {blocked.then(|| super::spill::controls(state, at))}
                }.into_any()
            }}
        </div>
        <Show when=move || structure.get()>
            {at.map(|at| dna_kit::live_tree::live_tree(session, at))}
        </Show>
    }
}

/// Holds for a moment after a shown result becomes another one, so the eye finds what a change reached.
fn changed(text: Signal<Option<String>>) -> RwSignal<bool> {
    let fresh = RwSignal::new(false);
    Effect::new(move |before: Option<Option<String>>| {
        let now = text.get();
        // Leaving out a moment in which nothing is known keeps a reload quiet.
        let Some(now) = now else { return before.flatten() };
        if before.flatten().is_some_and(|before| before != now) {
            fresh.set(true);
            set_timeout(move || { fresh.try_set(false); }, std::time::Duration::from_millis(900));
        }
        Some(now)
    });
    fresh
}

fn formula_text(
    session: Session, text: &str, links: &[query::FormulaNameLink], line_numbers: bool,
) -> Vec<AnyView> {
    let runs = dna_formula_ui::formula_field::shown_runs(text);
    let mut offset = 0;
    let mut content = Vec::new();
    let mut links = links.iter().peekable();
    for (number, line) in text.split_inclusive('\n').enumerate() {
        if line_numbers {
            content.push(view! { <span class="dna-notebook-line">{format!("{}  ", number + 1)}</span> }.into_any());
        }
        let units = line.encode_utf16().collect::<Vec<_>>();
        // The text from `start` to `end` of this line, each part in its colour.
        let coloured = |content: &mut Vec<AnyView>, start: usize, end: usize| {
            let mut at = start;
            for run in runs.iter().filter(|run| run.end > offset + start && run.start < offset + end) {
                let (from, to) = (run.start.max(offset + start) - offset, run.end.min(offset + end) - offset);
                if at < from {
                    content.push(String::from_utf16_lossy(&units[at..from]).into_any());
                }
                let class = run.class.clone();
                content.push(view! { <span class=class>{String::from_utf16_lossy(&units[from..to])}</span> }.into_any());
                at = to;
            }
            if at < end {
                content.push(String::from_utf16_lossy(&units[at..end]).into_any());
            }
        };
        let mut cursor = 0;
        while let Some(link) = links.next_if(|link| link.start < offset + units.len()) {
            if link.start < offset + cursor || link.end <= link.start || link.end > offset + units.len() {
                continue;
            }
            let (start, end) = (link.start - offset, link.end - offset);
            coloured(&mut content, cursor, start);
            let label = String::from_utf16_lossy(&units[start..end]);
            let source = link.source.clone();
            content.push(view! {
                <button type="button" class="dna-notebook-chip" data-command="notebook.follow-source"
                    on:click=move |_| invoke(session, "notebook.follow-source", source.clone())>{label}</button>
            }.into_any());
            cursor = end;
        }
        coloured(&mut content, cursor, units.len());
        offset += units.len();
    }
    content
}

/// The field over a cell that is in the workbook already. A worksheet's cell can be pointed at with the arrow keys; in
/// the Notebook's own cells those keys move the caret, as no worksheet is in view.
fn formula_editor(state: State, id: AnchorId) -> impl IntoView {
    let session = state.session;
    let text = TextBinding::new(Signal::derive(move || session.entry()), move |text| {
        session.edit_text(text)
    });
    let assist = FormulaAssist::new(text);
    let own = untrack(|| state.snapshot()).is_ok_and(|snapshot| {
        snapshot.chain.cells.iter().any(|item| item.id == id && item.owns_cell())
    });
    if !own {
        assist.enable_worksheet_pointing(move || session.edit().map_or((1, 1), |edit| (edit.at.2, edit.at.3)));
    }
    assist.use_part_keymap();
    evaluate_parts(session, assist, move || session.edit().map(|edit| (edit.at, edit.text)));
    let functions = dna_kit::functions::known_functions(session, || true);
    dna_formula_ui::function_card::attach_functions(assist, functions);
    state.formula_editor.set_value(Some(assist));
    on_cleanup(move || {
        state.formula_editor.try_set_value(None);
    });
    let diagnostics = Signal::derive(Vec::new);
    let text_now = Signal::derive(move || session.entry());
    view! {
        <div class="dna-notebook-editor" data-dna-editor="true" data-notebook-editor>
            {assist.anchored_field(diagnostics, None, 1, "Type a formula")}
            <Show when=move || !assist.part_status().get().is_empty()>
                <p class="dna-notebook-hint" role="status">{move || assist.part_status().get()}</p>
            </Show>
        </div>
        {super::preview::line(state, text_now, Signal::derive(move || session.edit().map(|edit| edit.at)))}
    }
}

type PartReply = Box<dyn FnOnce(Result<String, String>)>;

/// F9 on a part of the text in the field. `draft`: the cell it is for, and its text.
pub(super) fn evaluate_parts(session: Session, assist: FormulaAssist, draft: impl Fn() -> Option<(Key, String)> + Copy + 'static) {
    let request = RwSignal::new(None::<query::EvaluateDraftPart>);
    let pending = StoredValue::new_local(None::<PartReply>);
    let work = session.following_with_budget::<query::EvaluateDraftPart>(dna_kit::live_tree::EXPRESSION_BUDGET);
    assist.enable_part_evaluation(move |start, len, reply| {
        let Some((at, formula)) = untrack(draft) else {
            reply(Err("Open a Notebook formula.".into()));
            return;
        };
        pending.set_value(Some(reply));
        request.set(Some(query::EvaluateDraftPart { at, formula, start, len, calls: false }));
    });
    Effect::new(move |_| {
        let asked = request.get();
        let result = match work.at(asked.clone()) {
            Live::Ready(answer) => Ok(answer.body.literal),
            Live::Refused(reason) => Err(dna_kit::refusal_text(reason)),
            _ => return,
        };
        let Some(asked) = asked else { return };
        request.set(None);
        let reply = pending.try_update_value(Option::take).flatten();
        if untrack(draft).is_some_and(|(at, formula)| at == asked.at && formula == asked.formula)
            && let Some(reply) = reply
        {
            reply(result);
        }
    });
}

fn value(cell: WorkbookCell) -> impl IntoView {
    let provenance = match &cell.shown.provenance {
        Provenance::Calculated { .. } | Provenance::Literal | Provenance::Empty => None,
        Provenance::AsSaved => Some("Saved value"),
        Provenance::Stale { .. } => Some("Previous result"),
        Provenance::External { .. } => Some("External value"),
        Provenance::Refused { .. } => Some("Unavailable"),
    };
    let is_error = matches!(cell.shown.value, calc_skin::RawValue::Error(_));
    view! {
        <div class="dna-notebook-value" class:dna-notebook-error=is_error data-notebook-output>
            {cell.text}
            {provenance.map(|label| view! { <small>{label}</small> })}
        </div>
    }
}

fn rows(state: State, id: AnchorId, source: SourceRef) -> impl IntoView {
    let watch = state.session.following::<query::Rows>();
    move || {
        let options = state.row_controls(id);
        let query = query::Rows {
            source: source.clone(),
            sort: options.sort.into_iter().collect(),
            filter: Vec::new(),
            window: RowWindow {
                offset: options.offset,
                limit: options.limit,
            },
        };
        let page = match watch.at(Some(query)) {
            Live::Ready(answer) => answer.body,
            Live::Refused(reason) => {
                return view! { <p role="status">{format!("Rows unavailable: {reason:?}")}</p> }
                    .into_any();
            }
            _ => return view! { <p role="status">"Loading rows…"</p> }.into_any(),
        };
        let end = page.offset.saturating_add(page.rows.len() as u32);
        let status = if page.rows.is_empty() {
            format!("{} rows", page.matched_rows)
        } else {
            format!(
                "Showing {}–{end} of {} rows",
                page.offset + 1,
                page.matched_rows
            )
        };
        // The Notebook's own results count from 1: where they are kept says nothing to their reader.
        let own = untrack(|| state.snapshot()).is_ok_and(|snapshot| {
            snapshot.chain.cells.iter().any(|item| item.id == id && item.owns_cell())
        });
        let first = page.bounds.0.2;
        let headers = page.headers.unwrap_or_else(|| {
            if own {
                return (1..=page.columns).map(|column| column.to_string()).collect();
            }
            (0..page.columns)
                .map(|column| calc_skin::address::column_letters(page.bounds.0.3 + column))
                .collect()
        });
        let session = state.session;
        view! {
            <div class="dna-notebook-frame" data-notebook-rows=page.matched_rows>
                <div class="dna-notebook-tools" class:dna-notebook-hidden={page.matched_rows <= 20}>
                    <span>{status}</span>
                    <span>"View only"</span>
                    <button type="button" data-command="notebook.rows-page" disabled={page.offset == 0}
                        on:click=move |_| invoke(session, "notebook.rows-page", (id, page.offset.saturating_sub(options.limit)))>
                        "Previous"
                    </button>
                    <button type="button" data-command="notebook.rows-page" disabled={end >= page.matched_rows}
                        on:click=move |_| invoke(session, "notebook.rows-page", (id, end))>
                        "Next"
                    </button>
                    <button type="button" data-command="notebook.rows-limit"
                        on:click=move |_| invoke(session, "notebook.rows-limit", id)>
                        {if options.limit == 20 { "200 per page" } else { "20 per page" }}
                    </button>
                </div>
                <div class="dna-notebook-table-scroll">
                    <table aria-label="Workbook results" aria-rowcount=page.matched_rows + 1>
                        <thead hidden={own && page.columns == 1}><tr>
                            <th scope="col"><span class="dna-notebook-away">"Row"</span></th>
                            {headers.into_iter().enumerate().map(|(col, label)| view! {
                                <th scope="col"><button type="button" data-command="notebook.rows-sort"
                                    on:click=move |_| invoke(session, "notebook.rows-sort", (id, col as u32))>
                                    {label}
                                </button></th>
                            }).collect_view()}
                        </tr></thead>
                        <tbody>{page.rows.into_iter().enumerate().map(|(index, row)| view! {
                            <tr aria-rowindex=page.offset as usize + index + 2>
                                <th scope="row">{if own { row.row.saturating_sub(first) + 1 } else { row.row }}</th>
                                {row.cells.into_iter().map(|cell| {
                                    let words = matches!(cell.shown.value, calc_skin::RawValue::Text(_));
                                    view! { <td class:dna-notebook-words=words>{value(cell)}</td> }
                                }).collect_view()}
                            </tr>
                        }).collect_view()}</tbody>
                        {page.totals.map(|totals| view! {
                            <tfoot><tr><th scope="row">"Totals"</th>
                                {totals.into_iter().map(|cell| view! { <td>{value(cell)}</td> }).collect_view()}
                            </tr></tfoot>
                        })}
                    </table>
                </div>
            </div>
        }.into_any()
    }
}

/// What a key does in an open Markdown cell, as in Jupyter.
fn prose_key(event: &leptos::ev::KeyboardEvent) -> Option<commands::AfterText> {
    use commands::AfterText;
    if event.is_composing() {
        return None;
    }
    match (event.key().as_str(), event.shift_key(), event.ctrl_key() || event.meta_key(), event.alt_key()) {
        ("Enter", true, false, false) => Some(AfterText::Next),
        ("Enter", false, true, false) => Some(AfterText::Stay),
        ("Enter", false, false, true) => Some(AfterText::Insert),
        // Escape leaves the text as written: a paragraph is never lost to a key. Cancel drops it.
        ("Escape", false, false, false) => Some(AfterText::Stay),
        _ => None,
    }
}

fn prose(state: State, id: AnchorId, markdown: Memo<(String, Vec<prose_links::Link>)>) -> impl IntoView {
    let session = state.session;
    let editing = Memo::new(move |_| {
        state.prose_editor.get().is_some_and(|(book, item)| {
            item == id && session.stamp().is_some_and(|stamp| stamp.workbook == book)
        })
    });
    view! {
        <section class="dna-notebook-prose">
            <Show when=move || editing.get() fallback=move || view! {
                <div data-notebook-prose on:dblclick=move |_| {
                    invoke(session, "notebook.focus", id);
                    let _ = session.command("notebook.edit");
                }>
                    {move || markdown.with(|(text, links)| if text.trim().is_empty() {
                        view! {
                            <button type="button" class="dna-notebook-empty" data-command="notebook.edit" on:click=move |_| {
                                invoke(session, "notebook.focus", id);
                                let _ = session.command("notebook.edit");
                            }>"Write some text…"</button>
                        }.into_any()
                    } else {
                        super::markdown::rendered(state, links, text).into_any()
                    })}
                </div>
            }>
                {move || prose_editor(state, id)}
            </Show>
        </section>
    }
}

fn prose_editor(state: State, id: AnchorId) -> impl IntoView {
    let session = state.session;
    let text = state.prose_text;
    let field = NodeRef::<leptos::html::Textarea>::new();
    let saved = move || untrack(|| {
        let snapshot = state.snapshot().ok()?;
        let item = snapshot.chain.cells.iter().find(|item| item.id == id)?;
        prose_links::words(session, &snapshot, &item.kind)
    });
    let save = move |after: commands::AfterText| {
        invoke(session, "notebook.save-prose", (id, text.get_untracked(), after));
    };
    Effect::new(move |_| {
        if let Some(field) = field.get() {
            let _ = field.focus();
            let end = field.value().encode_utf16().count() as u32;
            let _ = field.set_selection_range(end, end);
        }
    });
    view! {
        <form on:submit=move |event| {
            event.prevent_default();
            save(commands::AfterText::Stay);
        } on:mousedown=dna_kit::mac::pressed_button_takes_focus on:focusout=move |event| {
            // Pressing elsewhere keeps the words. The cell stays open, so nothing moves under the pointer.
            use leptos::wasm_bindgen::JsCast;
            let within = event.related_target()
                .and_then(|next| next.dyn_into::<leptos::web_sys::Element>().ok())
                .is_some_and(|next| next.closest("form").ok().flatten().is_some_and(|form| {
                    form.query_selector("[data-notebook-markdown]").ok().flatten().is_some()
                }));
            // A save by key closes the field itself.
            let open = state.prose_editor.get_untracked().is_some_and(|(_, open)| open == id)
                && matches!(untrack(|| session.seam()), dna_kit::Seam::Idle);
            if open && !within && saved() != Some(text.get_untracked()) {
                save(commands::AfterText::Open);
            }
        }>
            <textarea aria-label="Markdown" data-notebook-markdown node_ref=field prop:value=move || text.get()
                rows=move || text.with(|text| text.split('\n').count().max(3)).to_string()
                on:input=move |event| text.set(event_target_value(&event))
                on:keydown=move |event| if let Some(after) = prose_key(&event) {
                    event.prevent_default();
                    event.stop_propagation();
                    save(after);
                }/>
            <p class="dna-notebook-hint">
                "# Heading · **bold** · *italic* · - list · {=Sheet1!B3} shows a cell’s value"
            </p>
            <div class="dna-notebook-tools">
                <button type="submit" data-command="notebook.save-prose" title="Ctrl+Enter or Escape, or Shift+Enter for the next cell">"Done"</button>
                {button(session, "notebook.cancel-prose", "Cancel")}
            </div>
        </form>
    }
}

pub(super) fn chips(state: State, links: &[prose_links::Link], text: &str) -> Vec<AnyView> {
    dna_kit::page::live_values(text, |address| chip(state, links.to_vec(), address).into_any())
}

fn chip(state: State, links: Vec<prose_links::Link>, address: String) -> impl IntoView {
    let session = state.session;
    let resolving = session.following::<query::Resolve>();
    let names = session.following::<query::DefinedName>();
    let cells = session.following::<query::Cells>();
    let address_text = address.clone();
    let destination = address.clone();
    let written = address.clone();
    let bound = Memo::new(move |before: Option<&Option<Option<SourceRef>>>| match state.snapshot() {
        Ok(snapshot) => prose_links::linked(&snapshot, &links, &written),
        Err(_) => before.cloned().flatten(),
    });
    let source = Memo::new(move |_| {
        if let Some(bound) = bound.get() {
            return bound;
        }
        let Live::Ready(answer) = resolving.at(Some(query::Resolve { address: address.clone() })) else {
            return None;
        };
        match answer.body {
            SourceRef::Name { scope, name } => match names.at(Some(query::DefinedName { scope, name })) {
                Live::Ready(answer) => answer.body.source,
                _ => None,
            },
            source => Some(source),
        }
    });
    let label = destination.clone();
    view! {
        <button type="button" class="dna-notebook-chip" title=move || {
                // What the cells are called now.
                bound.get().flatten().and_then(|source| reference(session, &source)).unwrap_or_else(|| address_text.clone())
            }
            class:dna-notebook-error=move || bound.get() == Some(None)
            data-command="notebook.follow-source" on:click=move |_| {
                if let Some(source) = source.get_untracked() {
                    invoke(session, "notebook.follow-source", source);
                } else {
                    invoke(session, "notebook.jump", destination.clone());
                }
            }>
            {move || {
                if bound.get() == Some(None) {
                    return prose_links::BROKEN.to_owned();
                }
                let Some(at) = source.get().as_ref().and_then(first_cell) else { return label.clone(); };
                match cells.at(Some(query::Cells { interest: Interest::Area(Area(at, at)) })) {
                    Live::Ready(answer) => answer.body.cells.into_iter().find(|cell| cell.at == at)
                        .map(|cell| match cell.shown.provenance {
                            Provenance::Refused { .. } => "Unavailable".into(),
                            Provenance::Stale { .. } => format!("{} · previous result", cell.text),
                            Provenance::AsSaved => format!("{} · saved value", cell.text),
                            _ => cell.text,
                        }).unwrap_or_else(|| label.clone()),
                    _ => label.clone(),
                }
            }}
        </button>
    }
}

pub(super) fn button(session: Session, id: &'static str, label: &'static str) -> impl IntoView {
    view! {
        <button type="button" data-command=id hidden=move || !session.offers_command(id)
            on:click=move |_| { let _ = session.command(id); }>
            {label}
        </button>
    }
}

pub(super) fn address(session: Session, at: Option<Key>) -> String {
    let Some(at) = at else {
        return String::new();
    };
    let cell = format!("{}{}", calc_skin::address::column_letters(at.3), at.2);
    session
        .summary()
        .and_then(|workbook| {
            workbook
                .sheets
                .into_iter()
                .find(|sheet| sheet.sheet == Sheet(at.0, at.1))
        })
        .map_or(cell.clone(), |sheet| format!("{}!{cell}", sheet.name))
}

pub(super) fn reveal(id: AnchorId) {
    #[cfg(target_arch = "wasm32")]
    if let Ok(Some(element)) =
        leptos::prelude::document().query_selector(&format!("[data-notebook-cell='{id}']"))
    {
        let options = web_sys::ScrollIntoViewOptions::new();
        options.set_block(web_sys::ScrollLogicalPosition::Nearest);
        element.scroll_into_view_with_scroll_into_view_options(&options);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

/// How a formula in the Notebook writes these cells: with their worksheet, and `#` for all that a formula fills.
pub(super) fn reference(session: Session, source: &SourceRef) -> Option<String> {
    let spill = matches!(source, SourceRef::Spill { .. });
    let at = first_cell(source)?;
    let last = match source {
        SourceRef::Cells { areas, .. } => areas.first()?.1,
        _ => at,
    };
    let sheet = super::author::sheet_name(session, Sheet(at.0, at.1)).ok()?;
    let cell = |at: Key| format!("{}{}", calc_skin::address::column_letters(at.3), at.2);
    let area = if last == at { cell(at) } else { format!("{}:{}", cell(at), cell(last)) };
    Some(format!("{}!{area}{}", calc_skin::address::quoted_sheet(&sheet), if spill { "#" } else { "" }))
}

/// Nothing has the keyboard, or only the Notebook itself.
pub(super) fn keyboard_is_free() -> bool {
    document().active_element().is_none_or(|now| {
        now.tag_name() == "BODY" || now.get_attribute("data-dnacalc").as_deref() == Some("notebook")
    })
}

/// Gives the keyboard back to the Notebook, so its keys move between cells again.
pub(super) fn focus_chain() {
    #[cfg(target_arch = "wasm32")]
    if let Ok(Some(element)) = leptos::prelude::document().query_selector("[data-dnacalc='notebook']") {
        use leptos::wasm_bindgen::JsCast;
        if let Ok(element) = element.dyn_into::<leptos::web_sys::HtmlElement>() {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = element.focus_with_options(&options);
        }
    }
}
