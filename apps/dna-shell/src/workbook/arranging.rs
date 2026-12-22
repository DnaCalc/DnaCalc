//! Arrange views: the screen in which the person says which views and tools their window offers, in which
//! order, and what it opens on. Everything here changes a draft; Apply saves it and Cancel forgets it.

use calc_skin::{Arrangement, ViewId};
use dna_kit::arrange::editor::{self, Asks, Shown};
use dna_kit::{Session, ViewCommand};
use dna_skin_runtime::draft::{Origin, Row};
use dna_skin_runtime::skin;
use dna_skin_runtime::workspace::Source;
use leptos::prelude::*;

use super::command_button;
use super::studio::Studio;

pub(super) const OPEN: &str = "arrange.open";
const APPLY: &str = "arrange.apply";
/// The choice of another view.
const ASK: &str = "arrange-ask";
const CANCEL: &str = "arrange.cancel";

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(OPEN, "Arrange views…", &[], move |_| editor::open(session)).when("!editing"),
        ViewCommand::global(APPLY, "Apply the arranged views", &[], move |_| editor::apply(session)).when("!editing"),
        ViewCommand::global(CANCEL, "Cancel arranging the views", &[], move |_| {
            editor::cancel(session);
            Ok(())
        }),
    ]
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    editor::shown(session).map_or(serde_json::Value::Null, |shown| serde_json::json!({
        "rows": shown.rows.iter().map(|row| serde_json::json!({
            "id": row.id, "name": row.name, "from": origin(row), "included": row.included, "first": row.first, "problem": row.problem,
        })).collect::<Vec<_>>(),
        "summary": summary(&shown),
        "source": source(&shown),
        "changed": shown.changed,
        "open": shown.open,
        "asks": shown.asks.map(|asks| asks.view),
        "said": shown.said,
    }))
}

fn origin(row: &Row) -> &'static str {
    match row.origin {
        Some(Origin::BuiltIn) => "Built in",
        Some(Origin::Installation) => "From the installation",
        Some(Origin::Personal) => "Yours",
        None => "Missing",
    }
}

/// Whose arrangement this is, and why it cannot be changed where it cannot.
fn source(shown: &Shown) -> &'static str {
    match shown.would.source {
        _ if !shown.open => "The installation holds these views, so they cannot be changed here.",
        Source::Installation => "The installation chose these views. Your own choice takes their place.",
        Source::Personal => "These are the views you chose.",
        Source::Default => "This is Default: every view, with Classic first.",
    }
}

/// What the window would do, in the words of the menu.
fn summary(shown: &Shown) -> String {
    let name = |id: &ViewId| shown.rows.iter().find(|row| row.id == *id).map_or_else(|| id.0.clone(), |row| row.name.clone());
    let resolved = &shown.would.resolved;
    let Some(first) = &resolved.first else { return "No view could open.".into() };
    let others: Vec<String> = resolved.stages().filter(|id| *id != first).map(name).collect();
    if others.is_empty() {
        format!("The window opens on {} and stays there.", name(first))
    } else {
        format!("The window opens on {} and offers {} beside it.", name(first), others.join(", "))
    }
}

/// What a control does. A refusal is shown by the screen itself.
fn act(done: Result<(), String>) {
    let _ = done;
}

pub(super) fn panel(session: Session, studio: Studio) -> impl IntoView {
    let shown = Memo::new(move |_| editor::shown(session));
    // A change draws the screen again, and the keyboard goes on from the same control.
    let at = StoredValue::new(None::<String>);
    Effect::new(move |was_open: Option<bool>| {
        let open = shown.with(Option::is_some);
        if open {
            let id = at.get_value().unwrap_or_default();
            request_animation_frame(move || refocus(&id));
        } else if was_open == Some(true) {
            at.set_value(None);
            if let Some(stage) = session.local::<super::sheet_tabs::StageNode>().0.get_untracked() {
                let _ = stage.focus();
            }
        }
        open
    });
    view! {
        <Show when=move || editor::is_open(session)>
            <section class="dna-book-details dna-arrange" role="dialog" aria-label="Arrange views" data-dnacalc="arrange-views" data-dna-action-field
                on:focusin=move |event| at.set_value(Some(event_target::<web_sys::Element>(&event).id()))>
                <h2>"Arrange views"</h2>
                {move || shown.get().map(|shown| screen(session, studio, shown))}
            </section>
        </Show>
    }
}

/// The keyboard goes to a question first. A control that is not there any more, or cannot be used, gives way to
/// the first of its view.
fn refocus(id: &str) {
    let find = |id: &str| document().get_element_by_id(id).filter(|found| !found.has_attribute("disabled"));
    let now = document().active_element().map(|now| now.id()).unwrap_or_default();
    let asked = find(ASK);
    if asked.is_none() && !id.is_empty() && now == id {
        return;
    }
    let row = id.rsplit_once('-').map(|(view, _)| format!("{view}-offer")).unwrap_or_default();
    let found = asked.or_else(|| find(id)).or_else(|| find(&row)).or_else(|| document().query_selector("[data-dnacalc=arrange-views] button").ok().flatten());
    if let Some(found) = found.and_then(|found| leptos::wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(found).ok()) {
        let _ = found.focus();
    }
}

fn screen(session: Session, studio: Studio, shown: Shown) -> impl IntoView {
    let open = shown.open;
    let tools = shown.tools.clone();
    let asks = shown.asks.clone().map(|asks| question(session, &shown, asks));
    let last = shown.rows.iter().filter(|row| row.included).count();
    let said = shown.said.clone();
    let notes: Vec<String> = shown.would.notes.clone();
    let rows = shown.rows.iter().enumerate().map(|(at, row)| view_row(session, row.clone(), at, last, open)).collect_view();
    view! {
        <p data-arrange="source">{source(&shown)}</p>
        {said.into_iter().map(|line| view! { <p role="alert">{line}</p> }).collect_view()}
        {asks}
        <fieldset disabled=!open>
            <legend>"Start from"</legend>
            {preset(session, "default", "Default", Some(Arrangement::default_preset()))}
            {preset(session, "classic-only", "Classic only", Some(Arrangement::classic_only()))}
            {preset(session, "app-only", "App only", Some(Arrangement::app_only()))}
            {preset(session, "reset", "Reset", None)}
        </fieldset>
        <table>
            <thead><tr><th scope="col">"Offer"</th><th scope="col">"View"</th><th scope="col">"First"</th><th scope="col">"Order"</th><th></th></tr></thead>
            <tbody>{rows}</tbody>
        </table>
        <fieldset disabled=!open>
            <legend>"In the window"</legend>
            {check("switch", "Let me switch between the views", shown.would.arrangement.switch,
                move |on| act(editor::edit(session, |draft, now| draft.let_switch(now, on))))}
            {check("follow", "Offer new Custom views by themselves", shown.would.arrangement.include_installed,
                move |on| act(editor::edit(session, |draft, now| draft.follow_new(now, on))))}
            {tools.into_iter().map(|(command, label, on)| {
                let tool = command.clone();
                check(&command, &format!("Offer the tool {label}"), on,
                    move |on| act(editor::edit(session, |draft, now| draft.offer_tool(now, &tool, on))))
            }).collect_view()}
        </fieldset>
        <fieldset disabled=!open>
            <legend>"From a file"</legend>
            <label>"Import a view, a skin or an arrangement "
                <input type="file" accept=".json,application/json" data-dnacalc="arrange-import" on:change=move |event| read_file(&event, move |text| act(editor::import(session, &text)))/>
            </label>
            {editor::export(session, None).ok().map(|text| download("arrangement.dnaarrangement.json", &text, "Export the arrangement"))}
        </fieldset>
        {studio.cut_skin().map(|skin| view! {
            <p data-arrange="skin">
                {format!("Classic takes only the look of your skin {}. It leaves out {}. ", skin.name, skin::left_out(&skin).join(", "))}
                <button type="button" disabled=!open on:click=move |_| act(editor::add_skin(session, &skin))>"Make a view of it"</button>
            </p>
        })}
        <p role="status" data-arrange="summary">{summary(&shown)}</p>
        {notes.into_iter().map(|line| view! { <p>{line}</p> }).collect_view()}
        <div class="dna-arrange-end">
            {open.then(|| view! {
                <button type="button" data-command=APPLY disabled=!shown.changed || shown.asks.is_some()
                    on:click=move |_| { let _ = session.command(APPLY); }>"Apply"</button>
            })}
            {command_button(session, CANCEL, if open { "Cancel" } else { "Close" })}
        </div>
    }
}

fn preset(session: Session, id: &'static str, label: &'static str, arrangement: Option<Arrangement>) -> impl IntoView {
    view! {
        <button type="button" id=format!("arrange-preset-{id}") data-arrange-preset=id on:click=move |_| act(editor::follow(session, arrangement.clone()))>{label}</button>
    }
}

fn check<F: Fn(bool) + 'static>(id: &str, label: &str, on: bool, change: F) -> impl IntoView + use<F> {
    view! {
        <label><input type="checkbox" id=format!("arrange-option-{id}") data-arrange-option=id.to_owned() prop:checked=on on:change=move |event| change(event_target_checked(&event))/>
            {format!(" {label}")}</label>
    }
}

fn view_row(session: Session, row: Row, at: usize, last: usize, open: bool) -> impl IntoView {
    let from = origin(&row);
    let Row { id, name, origin, included, first, problem } = row;
    let usable = problem.is_none();
    let own = origin == Some(Origin::Personal);
    let copied = own || origin == Some(Origin::Installation);
    let on = |act: fn(Session, &ViewId)| {
        let id = id.clone();
        move |_: leptos::ev::MouseEvent| act(session, &id)
    };
    let (toggled, named, opened) = (id.clone(), id.clone(), id.clone());
    let place = |control: &str| format!("arrange-{}-{control}", id.0);
    let label = if own {
        view! {
            <input id=place("name") aria-label=format!("Name of {name}") data-dna-action-field prop:value=name.clone() disabled=!open
                on:change=move |event| act(editor::rename(session, &named, &event_target_value(&event)))/>
        }.into_any()
    } else {
        view! { <span>{name.clone()}</span> }.into_any()
    };
    view! {
        <tr data-arrange-view=id.0.clone()>
            <td><input type="checkbox" data-arrange="offer" id=place("offer") aria-label=format!("Offer {name}") prop:checked=included disabled=!open || !(included || usable)
                on:change=move |event| {
                    // The draft decides, and the box follows it.
                    event_target::<web_sys::HtmlInputElement>(&event).set_checked(included);
                    act(if included {
                        editor::drop_view(session, &toggled, false)
                    } else {
                        editor::edit(session, |draft, now| draft.include(now, &toggled))
                    });
                }/></td>
            <td>{label}<small>{from}{problem.map(|why| format!(" · {why}"))}</small></td>
            <td><input type="radio" name="dna-arrange-first" data-arrange="first" id=place("first") aria-label=format!("Open {name} first") prop:checked=first disabled=!open || !usable
                
                on:change=move |_| act(editor::edit(session, |draft, now| draft.open_first(now, &opened)))/></td>
            <td>
                <button type="button" data-arrange="up" id=place("up") aria-label=format!("Move {name} up") disabled=!open || !included || (at == 0)
                    on:click=on(|session, id| act(editor::edit(session, |draft, now| draft.shift(now, id, true))))>"↑"</button>
                <button type="button" data-arrange="down" id=place("down") aria-label=format!("Move {name} down") disabled=!open || !included || (at + 1 >= last)
                    on:click=on(|session, id| act(editor::edit(session, |draft, now| draft.shift(now, id, false))))>"↓"</button>
            </td>
            <td>
                {copied.then(|| view! {
                    <button type="button" data-arrange="duplicate" id=place("duplicate") disabled=!open
                        on:click=on(|session, id| act(editor::duplicate(session, id)))>"Duplicate"</button>
                    {editor::export(session, Some(&id)).ok().map(|text| download(&format!("{}.dnaview.json", id.0), &text, "Export"))}
                })}
                {own.then(|| view! {
                    <button type="button" data-arrange="remove" id=place("remove") disabled=!open
                        on:click=on(|session, id| act(editor::drop_view(session, id, true)))>"Remove"</button>
                })}
            </td>
        </tr>
    }
}

/// The view cannot go before the person says what opens instead.
fn question(session: Session, shown: &Shown, asks: Asks) -> impl IntoView + use<> {
    let name = shown.rows.iter().find(|row| row.id == asks.view).map_or_else(|| asks.view.0.clone(), |row| row.name.clone());
    let choice = NodeRef::<leptos::html::Select>::new();
    let place = |control: &str| format!("arrange-{}-{control}", asks.view.0);
    let does = if asks.remove { "Remove it" } else { "Leave it out" };
    view! {
        <div class="dna-recovery" role="alertdialog" aria-label="Choose another view" data-arrange="asks">
            <label>{format!("The window opens on {name}. Open instead ")}
                <select id=ASK node_ref=choice>
                    {asks.instead.into_iter().map(|row| view! { <option value=row.id.0>{row.name}</option> }).collect_view()}
                </select>
            </label>
            <button type="button" data-arrange="replace" id=place("replace") on:click=move |_| {
                if let Some(choice) = choice.get() {
                    act(editor::replace_with(session, &ViewId(choice.value())));
                }
            }>{does}</button>
            <button type="button" data-arrange="keep" id=place("keep") on:click=move |_| editor::keep_view(session)>"Keep it"</button>
        </div>
    }
}

/// A link that saves this text as a file.
pub(super) fn download(name: &str, text: &str, label: &'static str) -> impl IntoView + use<> {
    let mut href = String::from("data:application/json;charset=utf-8,");
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() {
            href.push(byte.into());
        } else {
            href.push_str(&format!("%{byte:02X}"));
        }
    }
    view! { <a data-arrange="export" href=href download=name.to_owned()>{label}</a> }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn read_file(event: &leptos::ev::Event, take: impl FnOnce(String) + 'static) {
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    let input: web_sys::HtmlInputElement = event_target(event);
    let Some(file) = input.files().and_then(|files| files.item(0)) else { return };
    // The same file can be chosen again after a change.
    input.set_value("");
    let Ok(reader) = web_sys::FileReader::new() else { return };
    let done = reader.clone();
    let read = Closure::once_into_js(move || {
        let text = done.result().ok().and_then(|text| text.as_string()).unwrap_or_default();
        take(text);
    });
    reader.set_onloadend(Some(read.unchecked_ref()));
    let _ = reader.read_as_text(&file);
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_file(_: &leptos::ev::Event, _: impl FnOnce(String) + 'static) {}

/// The chosen file's name and bytes, as they are.
#[cfg(target_arch = "wasm32")]
pub(super) fn read_bytes(event: &leptos::ev::Event, take: impl FnOnce(String, Vec<u8>) + 'static) {
    use leptos::wasm_bindgen::{JsCast, closure::Closure};
    let input: web_sys::HtmlInputElement = event_target(event);
    let Some(file) = input.files().and_then(|files| files.item(0)) else { return };
    input.set_value("");
    let Ok(reader) = web_sys::FileReader::new() else { return };
    let (done, name) = (reader.clone(), file.name());
    let read = Closure::once_into_js(move || {
        let Ok(buffer) = done.result() else { return };
        take(name, web_sys::js_sys::Uint8Array::new(&buffer).to_vec());
    });
    reader.set_onloadend(Some(read.unchecked_ref()));
    let _ = reader.read_as_array_buffer(&file);
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_bytes(_: &leptos::ev::Event, _: impl FnOnce(String, Vec<u8>) + 'static) {}
