//! The File page: what can be done with the workbook as a file, over the whole window as in Excel. Esc goes
//! back to the workbook. An item this window cannot carry out stays in the list and says why.

use calc_skin::query::PropertiesOf;
use calc_skin::{WorkbookProperties, WorkbookPropertyKind};
use dna_kit::files::{self, Section};
use dna_kit::{Live, Session};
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
        found.push((arranging::OPEN, "Manage views…", "Which views and tools this window offers, and in which order"));
        found.push((studio::OPEN, "Colors and spacing…", "The look of the window, as a skin"));
    }
    if session.document().is_none() {
        found.push((
            dna_kit::dialogs::customize_ribbon::COMMAND,
            "Customize Ribbon…",
            "Which tabs and groups the ribbon of Classic shows, and tabs of your own",
        ));
        found.push((
            dna_kit::dialogs::customize_toolbar::COMMAND,
            "Quick Access Toolbar…",
            "Your own few commands above or below the ribbon",
        ));
    }
    found.push((
        dna_kit::dialogs::custom_lists::OPEN,
        "Edit Custom Lists…",
        "The lists the fill handle continues, such as the days of the week",
    ));
    found.push((
        dna_kit::dialogs::add_ins::OPEN,
        "Add-ins…",
        "The add-ins whose functions your workbooks can use",
    ));
    found.push((
        "shell.help",
        "Keyboard shortcuts",
        "The keys of the view on show",
    ));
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
        {properties(session)}
    }
}

/// The document properties with Excel's names, in the order of its Info page. What the file leaves out is left out.
fn stated(properties: WorkbookProperties) -> Vec<(String, String)> {
    let WorkbookProperties {
        title, subject, author, manager, company, category, tags, comments, status, last_modified_by, created,
        modified, last_printed, program, custom,
    } = properties;
    let moment = |at: Option<String>| at.map(|at| moment(&at));
    let named = [
        ("Title", title),
        ("Tags", tags),
        ("Comments", comments),
        ("Status", status),
        ("Categories", category),
        ("Subject", subject),
        ("Company", company),
        ("Last Modified", moment(modified)),
        ("Created", moment(created)),
        ("Last Printed", moment(last_printed)),
        ("Manager", manager),
        ("Author", author),
        ("Last Modified By", last_modified_by),
        ("Program", program),
    ];
    let named = named.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?)));
    named.chain(custom.into_iter().map(|property| {
        let value = match property.kind {
            WorkbookPropertyKind::Date => self::moment(&property.value),
            WorkbookPropertyKind::YesNo => {
                if matches!(property.value.as_str(), "true" | "1") { "Yes" } else { "No" }.into()
            }
            WorkbookPropertyKind::Text | WorkbookPropertyKind::Number => property.value,
        };
        (property.name, value)
    })).collect()
}

/// A date and time of the file as people here write it; the file's own text when it is not one.
fn moment(at: &str) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::web_sys::js_sys::Date;
        let date = Date::new(&leptos::wasm_bindgen::JsValue::from_str(at));
        if !date.get_time().is_nan() {
            return String::from(date.to_locale_string("default", &leptos::wasm_bindgen::JsValue::UNDEFINED));
        }
    }
    at.to_owned()
}

fn properties(session: Session) -> impl IntoView {
    let read = session.following::<PropertiesOf>();
    view! {
        <section data-file="properties">
            <h3>"Properties"</h3>
            {move || match read.at(Some(PropertiesOf {})) {
                Live::Ready(answer) => {
                    let stated = stated(answer.body);
                    if stated.is_empty() {
                        return view! { <p>"The file states no title, author or other properties."</p> }.into_any();
                    }
                    view! {
                        <p>"As the file had them when it was opened."</p>
                        <dl>{stated.into_iter().map(|(name, value)| view! { <dt>{name}</dt><dd>{value}</dd> }).collect_view()}</dl>
                    }.into_any()
                }
                Live::Refused(why) => view! { <p>{dna_kit::refusal_text(why)}</p> }.into_any(),
                _ => view! { <p aria-busy="true">"Reading the file's properties…"</p> }.into_any(),
            }}
        </section>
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
