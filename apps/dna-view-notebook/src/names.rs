use super::*;
use std::collections::BTreeSet;
use calc_skin::{Batch, Change, InventoryItem, InventoryKind, ModelChange, NameChange, NameScope};

/// The names that the results of the Notebook have in the workbook. A name can be renamed, deleted or given to
/// something else outside the Notebook, which keeps only the name it gave.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Current {
    /// There are too many names to read: the Notebook goes by the names it gave.
    Unknown,
    Reading,
    /// The results whose name is another one now, or none, and the functions whose name is no longer theirs.
    Changed(BTreeMap<AnchorId, Option<String>>, BTreeSet<AnchorId>),
}

impl Current {
    pub(super) fn correct(&self, chain: &mut Chain) {
        let Self::Changed(names, lost) = self else { return };
        for item in &mut chain.cells {
            if let Some(name) = names.get(&item.id) {
                item.output_name = name.clone();
            }
            if let Kind::Function { owns_name, .. } = &mut item.kind && lost.contains(&item.id) {
                *owns_name = false;
            }
        }
    }
}

pub(super) fn follow(session: Session, part: Watch<query::ViewPartOf>) -> Memo<Current> {
    let watch = session.watch_with_budget(query::Inventory { kinds: vec![InventoryKind::Names] }, super::commands::SURVEY);
    Memo::new(move |_| {
        let snapshot = snapshot(session, part).ok();
        let named: Vec<_> = snapshot.iter().flat_map(|snapshot| {
            snapshot.chain.cells.iter()
                .filter(|item| item.owns_cell())
                .filter_map(|item| Some((item.id, item.output_name.clone()?, snapshot.source(item.id).and_then(first_cell))))
        }).collect();
        let functions: Vec<_> = snapshot.iter().flat_map(|snapshot| &snapshot.chain.cells).filter_map(|item| match &item.kind {
            Kind::Function { name, owns_name: true, formula } => Some((item.id, name.to_lowercase(), formula.clone())),
            _ => None,
        }).collect();
        if named.is_empty() && functions.is_empty() {
            return Current::Changed(BTreeMap::new(), BTreeSet::new());
        }
        let answer = match session.read(watch) {
            Live::Ready(answer) => answer,
            Live::Idle | Live::Loading | Live::Outdated => return Current::Reading,
            Live::Refused(_) => return Current::Unknown,
        };
        let defined: Vec<(String, String)> = answer.body.into_iter().filter_map(|item| match item {
            InventoryItem::Name { scope: NameScope::Workbook, name, formula, .. } => Some((name, formula)),
            _ => None,
        }).collect();
        let lost = functions.into_iter().filter(|(_, given, formula)| {
            !defined.iter().any(|(name, now)| calc_skin::names::defined_names_equal(name, given) && still_defines(now, formula.as_deref()))
        }).map(|(id, ..)| id).collect();
        let names: Vec<(String, String)> = defined.into_iter().map(|(name, formula)| (name, place(&formula))).collect();
        Current::Changed(named.into_iter().filter_map(|(id, given, at)| {
            let own = names.iter().find(|(name, _)| calc_skin::names::defined_names_equal(name, &given));
            let name = match at {
                Some(at) => {
                    let sheet = author::sheet_name(session, Sheet(at.0, at.1)).ok()?;
                    let cell = place(&format!("={sheet}!${}${}", calc_skin::address::column_letters(at.3), at.2));
                    own.filter(|(_, to)| *to == cell).or_else(|| names.iter().find(|(_, to)| *to == cell))
                }
                // The cell was deleted. Its name is kept for the formulas that read it.
                None => own.filter(|(_, to)| to.contains("#ref!")),
            }.map(|(name, _)| name.clone());
            (name.as_ref() != Some(&given)).then_some((id, name))
        }).collect(), lost)
    })
}

/// Whether a name is still the function that the Notebook defined. Where that was not written down, any function is.
fn still_defines(now: &str, given: Option<&str>) -> bool {
    // Capitals and spaces outside a text make no other formula.
    fn plain(formula: &str) -> String {
        let mut text = false;
        formula.trim_start().trim_start_matches('=').chars().filter_map(|letter| {
            text ^= letter == '"';
            (text || !letter.is_whitespace()).then(|| if text { letter } else { letter.to_ascii_lowercase() })
        }).collect()
    }
    let now = plain(now);
    given.map_or_else(|| now.starts_with("lambda("), |given| now == plain(given))
}

/// The cell a definition stands for, or whose spill it stands for, without the quotes of the worksheet's name.
fn place(formula: &str) -> String {
    let formula = formula.trim_end_matches('#').to_lowercase();
    match formula.strip_prefix("='").and_then(|rest| rest.rsplit_once("'!")) {
        Some((sheet, cell)) => format!("={}!{cell}", sheet.replace("''", "'")),
        None => formula,
    }
}

pub(super) fn change(change: NameChange) -> Change {
    Change::Model(ModelChange::Name {
        scope: NameScope::Workbook,
        change,
    })
}

pub(super) fn pin_workbook_revision(
    session: Session,
    snapshot: &Snapshot,
    batch: &mut Batch,
) -> Result<(), String> {
    let saved = snapshot.part.stamp;
    let current = session
        .stamp()
        .filter(|stamp| stamp.workbook == saved.workbook && stamp.view == saved.view)
        .ok_or("The Notebook changed. Review the cell again.")?;
    batch.base = Some(current.model);
    batch.expects.push(SourceRef::Workbook);
    Ok(())
}

pub(super) fn name_output(state: State, name: String) -> Result<(), String> {
    let snapshot = state.snapshot()?;
    let index = state
        .selected(&snapshot)
        .ok_or("Choose a Notebook formula first.")?;
    let mut chain = snapshot.chain.clone();
    let item = &mut chain.cells[index];
    if !item.owns_cell() || !matches!(item.kind, Kind::Formula) {
        return Err("Choose a formula owned by this Notebook.".into());
    }
    let name = name.trim().split_whitespace().collect::<Vec<_>>().join("_");
    if name.is_empty() && item.output_name.is_none() {
        return Ok(());
    }
    let action = if name.is_empty() {
        NameChange::Remove { name: item.output_name.clone().unwrap_or_default() }
    } else if let Some(previous) = &item.output_name {
        if *previous == name {
            return Ok(());
        }
        NameChange::Rename {
            name: previous.clone(),
            to: name.clone(),
        }
    } else {
        let source = snapshot
            .source(item.id)
            .ok_or("The worksheet source is unavailable.")?;
        let at = first_cell(source).ok_or("Choose a worksheet formula.")?;
        let summary = state.session.summary().ok_or("Loading worksheets…")?;
        let worksheet = summary
            .sheets
            .iter()
            .find(|s| s.sheet == Sheet(at.0, at.1))
            .ok_or("The worksheet is unavailable.")?;
        let sheet = calc_skin::address::quoted_sheet(&worksheet.name);
        let column = calc_skin::address::column_letters(at.3);
        let spill = if matches!(source, SourceRef::Spill { .. }) {
            "#"
        } else {
            ""
        };
        let formula = format!("={sheet}!${column}${}{spill}", at.2);
        NameChange::Define {
            comment: None,
            name: name.clone(),
            formula,
        }
    };
    let renamed = match &action {
        NameChange::Rename { name, to } => Some((name.clone(), to.clone())),
        _ => None,
    };
    let before = item.clone();
    item.output_name = (!name.is_empty()).then_some(name);
    let send = move |snapshot: &Snapshot, chain: &Chain, changes| {
        let mut batch = state.prepare_batch(snapshot, chain, changes, "Name Notebook output")?;
        pin_workbook_revision(state.session, snapshot, &mut batch)?;
        state.send(batch, |_| {});
        Ok::<_, String>(())
    };
    let Some(((from, to), at)) = renamed.zip(snapshot.source(before.id).and_then(first_cell)) else {
        return send(&snapshot, &chain, vec![change(action)]);
    };
    super::prose_links::rename(&mut chain, &from, &to);
    // The label beside the formula says the same as the name.
    state.label_of(&before, at, move |label| {
        let label = label.map(|at| Change::Model(ModelChange::Enter { at, text: format!("'{}", to.replace('_', " ")), over: false }));
        let changes = [change(action)].into_iter().chain(label).collect();
        dna_kit::changes::told(state.session, send(&snapshot, &chain, changes));
    });
    Ok(())
}

/// A name that stands for the first value of a result alone, when the result has become a list.
pub(super) fn for_one(state: State, id: AnchorId, at: Key) -> Memo<bool> {
    let names = state.session.following::<query::DefinedName>();
    Memo::new(move |_| {
        let Some(name) = own_name(state, id) else { return false };
        matches!(names.at(Some(query::DefinedName { scope: NameScope::Workbook, name })),
            Live::Ready(answer) if matches!(&answer.body.source, Some(SourceRef::Cells { areas, .. }) if *areas == [Area(at, at)]))
    })
}

fn own_name(state: State, id: AnchorId) -> Option<String> {
    let snapshot = state.snapshot().ok()?;
    snapshot.chain.cells.iter().find(|item| item.id == id && item.owns_cell())?.output_name.clone()
}

/// Lets the name of a result stand for the whole list that the result has become.
pub(super) fn name_whole(state: State, id: AnchorId) -> Result<(), String> {
    let snapshot = state.snapshot()?;
    let name = untrack(|| own_name(state, id)).ok_or("This result has no name.")?;
    let at = snapshot.source(id).and_then(first_cell).ok_or("The worksheet source is unavailable.")?;
    let sheet = author::sheet_name(state.session, Sheet(at.0, at.1))?;
    let mut batch = state.prepare_batch(&snapshot, &snapshot.chain, vec![author::define(&name, &sheet, at, 1, true)], "Name the whole Notebook result")?;
    pin_workbook_revision(state.session, &snapshot, &mut batch)?;
    state.send(batch, |_| {});
    Ok(())
}

/// Defines a function of the workbook and adds its cell: in `place`, or below the chosen one.
pub(super) fn define_lambda(
    state: State, name: String, formula: String, place: Option<author::Place>, after: impl FnOnce() + 'static,
) -> Result<(), String> {
    let snapshot = state.snapshot()?;
    let mut chain = snapshot.chain.clone();
    let name = name.trim().to_owned();
    let place = place.unwrap_or_else(|| {
        state.selected(&snapshot).map_or(author::Place::Top, |index| author::Place::After(chain.cells[index].id))
    });
    let kind = Kind::Function { name: name.clone(), owns_name: true, formula: Some(formula.clone()) };
    let id = author::put(&snapshot, &mut chain.cells, place, |item| *item = Item::new(item.id, kind))?;
    let definition = change(NameChange::DefineFunction { name, formula });
    let mut batch = state.prepare_batch(
        &snapshot,
        &chain,
        vec![definition],
        "Define Notebook function",
    )?;
    pin_workbook_revision(state.session, &snapshot, &mut batch)?;
    state.send(batch, move |_| {
        state.function_form.set(None);
        if state.session.view().0 == ID {
            state.select(snapshot.part.stamp, id, None);
            after();
        }
    });
    Ok(())
}

pub(super) fn live_function(session: Session, name: String) -> impl IntoView {
    let observed = session.following::<query::DefinedName>();
    let read = Memo::new(move |_| {
        observed.at(Some(query::DefinedName {
            scope: NameScope::Workbook,
            name: name.clone(),
        }))
    });
    view! {
        <strong>{move || match read.get() {
            Live::Ready(answer) => answer.body.parameters
                .map(|parameters| format!("{}({})", answer.body.definition.name, parameters.join(", ")))
                .unwrap_or_else(|| "Name no longer defines a function".into()),
            Live::Refused(_) => "Workbook function is unavailable".into(),
            _ => "Loading workbook function…".into(),
        }}</strong>
        <pre data-notebook-function><code>{move || {
            if let Live::Ready(answer) = read.get() {
                answer.body.definition.formula
            } else {
                String::new()
            }
        }}</code></pre>
    }
}

/// The name in front of the Notebook's own formula, typed in place.
pub(super) fn output_name(state: State, id: AnchorId, current: Signal<Option<String>>) -> impl IntoView {
    let name = move || current.get().unwrap_or_default();
    let keep = move |event: &leptos::ev::Event| {
        let typed = event_target_value(event);
        if typed.trim() != current.get_untracked().unwrap_or_default() {
            super::commands::invoke(state.session, "notebook.focus", id);
            super::commands::invoke(state.session, "notebook.name-output", typed);
        }
    };
    view! {
        <input type="text" class="dna-notebook-name" aria-label="Name" placeholder="name" data-notebook-name
            title="The name other cells use for this result"
            spellcheck="false" autocomplete="off" prop:value=name
            size=move || name().chars().count().clamp(4, 40).to_string()
            on:change=move |event| keep(&event)
            on:keydown=move |event| {
                if event.is_composing() || !matches!(event.key().as_str(), "Enter" | "Escape") {
                    return;
                }
                event.prevent_default();
                event.stop_propagation();
                if event.key() == "Escape"
                    && let Some(field) = event.target().and_then(|target| {
                        use leptos::wasm_bindgen::JsCast;
                        target.dyn_into::<leptos::web_sys::HtmlInputElement>().ok()
                    })
                {
                    field.set_value(&current.get_untracked().unwrap_or_default());
                }
                // The change is told when the field loses the keyboard.
                stage::focus_chain();
            }/>
    }
}

pub(super) fn lambda_form(state: State) -> impl IntoView {
    let name = NodeRef::<leptos::html::Input>::new();
    let formula = NodeRef::<leptos::html::Textarea>::new();
    view! {
        <Show when=move || state.function_form.get().is_some_and(|book|
            state.session.stamp().is_some_and(|stamp| stamp.workbook == book)
        )>
            <form class="dna-notebook-tools" aria-label="Define function" on:submit=move |event| {
                event.prevent_default();
                if let (Some(name), Some(formula)) = (name.get_untracked(), formula.get_untracked()) {
                    super::commands::invoke(state.session, "notebook.author-lambda", (name.value(), formula.value()));
                }
            }>
                <label>"Workbook name" <input type="text" node_ref=name /></label>
                <label>"LAMBDA formula" <textarea node_ref=formula></textarea></label>
                <button type="submit" data-command="notebook.author-lambda">"Define function"</button>
                {stage::button(state.session, "notebook.cancel-function", "Cancel")}
            </form>
        </Show>
    }
}
