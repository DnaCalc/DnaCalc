//! The File page: what can be done with the workbook as a file, over the whole window as in Excel. Esc goes
//! back to the workbook. An item this window cannot carry out stays in the list and says why.

use dna_kit::files::{self, Section};
use dna_kit::Session;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;

use super::{arranging, command_button, studio};

/// The items, in Excel's order, each with the letter Excel's key tips give it.
const ITEMS: [(&str, &str, &str); 7] = [
    (files::NEW, "New", "N"),
    (files::OPEN, "Open", "O"),
    (files::SAVE, "Save", "S"),
    (files::SAVE_AS, "Save As", "A"),
    (files::PRINT, "Print", "P"),
    (files::CLOSE, "Close", "C"),
    (files::OPTIONS, "Options", "T"),
];

/// Runs an item. The key tips that led here end first, because they hold the other commands back.
fn act(session: Session, id: &'static str) {
    session.dismiss_key_tips();
    let _ = session.command(id);
}

/// What the page says of the workbook's changes.
fn condition(session: Session) -> Option<&'static str> {
    session.summary().map(|book| {
        if book.capabilities.read_only {
            "Read-only"
        } else if book.edited || book.layout_edited {
            "It has changes since it was opened or last saved"
        } else {
            "No changes since it was opened or last saved"
        }
    })
}

/// Where the workbook is, and what this window can do about it.
fn place(session: Session) -> &'static str {
    if files::in_program(session) {
        "DNA Calc saves the workbook to its file. Save As writes another file."
    } else {
        "The workbook is open in this page. The page cannot write to a file on your computer: Save As downloads a copy, and the file you opened stays as it was."
    }
}

/// What Options offers here. A locked window has no author's controls.
fn options(session: Session) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut found = Vec::new();
    if session.arrangement().is_none_or(|now| now.can_amend()) {
        found.push((arranging::OPEN, "Arrange views…", "Which views and tools this window offers, and in which order"));
        found.push((studio::OPEN, "Customise", "Colors, fonts and spacing"));
    }
    found.push(("shell.help", "Keyboard shortcuts", "The keys of the view on show"));
    found.retain(|(id, ..)| session.offers_command(id));
    found
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    files::page(session).map_or(serde_json::Value::Null, |section| {
        serde_json::json!({
            "section": match section { Section::Info => "info", Section::Options => "options" },
            "items": ITEMS.iter().map(|(id, label, _)| serde_json::json!({
                "id": id, "label": label, "limit": files::limit(session, id), "detail": files::detail(session, id),
            })).collect::<Vec<_>>(),
            "options": options(session).iter().map(|(id, ..)| *id).collect::<Vec<_>>(),
            "place": place(session),
        })
    })
}

pub(super) fn view(session: Session, stage: NodeRef<leptos::html::Main>) -> impl IntoView {
    let shown = NodeRef::<leptos::html::Dialog>::new();
    dna_kit::dialog::show_modal(shown);
    let open = Memo::new(move |_| files::page(session).is_some());
    Effect::new(move |was: Option<bool>| {
        let open = open.get();
        // What an item opened may already have the keys.
        if was == Some(true) && !open {
            request_animation_frame(move || {
                let free = document().active_element().is_none_or(|now| now.tag_name() == "BODY");
                if let Some(stage) = stage.get_untracked().filter(|_| free) {
                    let _ = stage.focus();
                }
            });
        }
        open
    });
    let leave = move || {
        session.dismiss_key_tips();
        files::show(session, None);
    };
    let keys = move |event: leptos::ev::KeyboardEvent| {
        if event.ctrl_key() || event.meta_key() || event.is_composing() {
            return;
        }
        let key = event.key();
        let item = ITEMS.iter().find(|(.., letter)| key.eq_ignore_ascii_case(letter));
        match key.as_str() {
            "Escape" => leave(),
            "ArrowDown" | "ArrowUp" | "Home" | "End" => step(shown, &key),
            _ => match item {
                Some((id, ..)) => act(session, id),
                None => return,
            },
        }
        event.prevent_default();
        event.stop_propagation();
    };
    view! {
        <Show when=move || open.get()>
            <dialog class="dna-file-page" data-dnacalc="file-page" node_ref=shown data-dna-action-field aria-label="File"
                on:keydown=keys
                on:cancel=move |event: leptos::ev::Event| {
                    event.prevent_default();
                    leave();
                }>
                <nav aria-label="File">
                    <button type="button" data-file="back" on:click=move |_| leave()>"← Back"</button>
                    {ITEMS.into_iter().map(|(id, label, letter)| item(session, id, label, letter)).collect_view()}
                </nav>
                <section>
                    {move || files::page(session).map(|section| match section {
                        Section::Info => info(session).into_any(),
                        Section::Options => options_part(session).into_any(),
                    })}
                </section>
            </dialog>
        </Show>
    }
}

fn item(session: Session, id: &'static str, label: &'static str, letter: &'static str) -> impl IntoView {
    let limit = Memo::new(move |_| files::limit(session, id));
    let note = move || limit.get().or_else(|| files::detail(session, id).map(str::to_owned));
    let here = move || (id == files::OPTIONS && files::page(session) == Some(Section::Options)).then_some("true");
    view! {
        <button type="button" data-command=id aria-keyshortcuts=letter aria-current=here autofocus=id == files::NEW
            disabled=move || limit.get().is_some() on:click=move |_| act(session, id)>
            <span>{label}<kbd aria-hidden="true">{letter}</kbd></span>
            {move || note().map(|note| view! { <small>{note}</small> })}
        </button>
    }
}

fn info(session: Session) -> impl IntoView {
    view! {
        <h2>{move || session.summary().map(|book| book.name)}</h2>
        <p data-file="condition">{move || condition(session)}</p>
        <p data-file="place">{move || place(session)}</p>
    }
}

fn options_part(session: Session) -> impl IntoView {
    view! {
        <h2>"Options"</h2>
        <dl>
            {move || options(session).into_iter().map(|(id, label, what)| view! {
                // The part's own command takes the page's place.
                <dt on:click=move |_| files::show(session, None)>{command_button(session, id, label)}</dt><dd>{what}</dd>
            }).collect_view()}
        </dl>
    }
}

/// Moves the keyboard among the buttons that can be used, round the ends.
fn step(page: NodeRef<leptos::html::Dialog>, key: &str) {
    let Some(page) = page.get_untracked() else { return };
    let Ok(found) = page.query_selector_all("button:not([disabled])") else { return };
    let buttons: Vec<leptos::web_sys::HtmlElement> =
        (0..found.length()).filter_map(|index| found.item(index)?.dyn_into().ok()).collect();
    let now = document().active_element();
    let at = buttons.iter().position(|button| now.as_ref().is_some_and(|now| now.is_same_node(Some(button))));
    let last = buttons.len().saturating_sub(1);
    let to = match (key, at) {
        ("Home", _) | (_, None) => 0,
        ("End", _) => last,
        ("ArrowDown", Some(at)) => if at == last { 0 } else { at + 1 },
        (_, Some(at)) => at.checked_sub(1).unwrap_or(last),
    };
    if let Some(button) = buttons.get(to) {
        let _ = button.focus();
    }
}
