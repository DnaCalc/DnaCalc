//! The File page: what can be done with the workbook as a file, over the whole window as in Excel. Esc goes
//! back to the workbook. An item this window cannot carry out stays in the list and says why.

use calc_skin::query::PropertiesOf;
use calc_skin::{Answer, WorkbookProperties, WorkbookPropertyKind};
use dna_forms::{Control, Event, Face, Form, FormView, Handle, Kind, Place, Value};
use dna_kit::files::{self, Section};
use dna_kit::pane_form::{self, Column, KeyInput, mark};
use dna_kit::{Focus, Live, Session};
use leptos::prelude::*;

use super::{arranging, customize, update};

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
        found.push((customize::OPEN, "Customize…", "The colors, the ribbon's tabs, the bars and a view of your own"));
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
        dna_kit::dialogs::autocorrect::OPEN,
        "AutoCorrect Options…",
        "Whether tables take in what you type beside them, and fill their columns with formulas",
    ));
    found.push((
        dna_kit::dialogs::processor::OPEN,
        "Processor and Excel Version…",
        "Whose last digits and which version of Excel your workbooks give the results of",
    ));
    found.push((
        dna_kit::dialogs::add_ins::OPEN,
        "Add-ins…",
        "The add-ins whose functions your workbooks can use",
    ));
    found.push((
        dna_kit::dialogs::report::OPEN,
        "Tell us what's missing…",
        "Send us a short report. You see all of it before it goes",
    ));
    if update::offered(session) {
        found.push((
            update::OPEN,
            "Updates…",
            "Whether DNA Calc looks for newer versions of itself",
        ));
    }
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
    view! {
        <Show when=move || open.get()>
            <dialog class="dna-file-page" data-dnacalc="file-page" node_ref=shown data-dna-action-field aria-label="File"
                on:cancel=move |event: leptos::ev::Event| {
                    event.prevent_default();
                    leave();
                }>
                {inside(session, leave)}
            </dialog>
        </Show>
    }
}

const BACK: &str = "back";
/// The room at the edges, and between two parts.
const EDGE: f64 = 9.;
const GAP: f64 = 6.;
const ROW: f64 = 21.;

/// The two forms: what can be done, and what is known of the workbook or the options.
fn inside(session: Session, leave: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let ready = pane_form::ready();
    let (nav, section) = (NodeRef::<leptos::html::Nav>::new(), NodeRef::<leptos::html::Section>::new());
    let (nav_size, section_size) = (pane_form::watched(nav), pane_form::watched(section));
    let read = session.following::<PropertiesOf>();
    let items = Memo::new(move |_| items(session, nav_size.get()));
    let part = Memo::new(move |_| match files::page(session) {
        Some(Section::Options) => options_part(session, section_size.get()),
        _ => info(session, section_size.get(), read.at(Some(PropertiesOf {}))),
    });
    let (left, right) = (Handle::default(), Handle::default());
    // The keys go through the buttons of both forms.
    let step = move |from: Option<&str>, key: &str| {
        let buttons = |form: Memo<Form>| form.with_untracked(|form| {
            let usable = form.controls.iter().filter(|control| control.enabled && !matches!(control.kind, Kind::Label { .. }));
            usable.map(|control| control.id.clone()).collect::<Vec<_>>()
        });
        let first = buttons(items);
        let all: Vec<String> = first.iter().cloned().chain(buttons(part)).collect();
        let at = from.and_then(|from| all.iter().position(|id| id == from));
        let last = all.len().saturating_sub(1);
        let to = match (key, at) {
            ("Home", _) | (_, None) => 0,
            ("End", _) => last,
            ("ArrowDown", Some(at)) => if at == last { 0 } else { at + 1 },
            (_, Some(at)) => at.checked_sub(1).unwrap_or(last),
        };
        if let Some(id) = all.get(to) {
            if to < first.len() { left.focus(id) } else { right.focus(id) }
        }
    };
    let on_key = Callback::new(move |(key, from): (KeyInput, Option<String>)| {
        if key.composing {
            return false;
        }
        let function = key.key.len() > 1 && key.key.starts_with('F');
        if key.ctrl || key.alt || key.meta || function {
            return session.key_in_component(&key, Focus::Dialog, None);
        }
        let item = ITEMS.iter().find(|(.., letter)| key.key.eq_ignore_ascii_case(letter));
        match key.key.as_str() {
            "Escape" => leave(),
            "Tab" => step(from.as_deref(), if key.shift { "ArrowUp" } else { "ArrowDown" }),
            to @ ("ArrowDown" | "ArrowUp" | "Home" | "End") => step(from.as_deref(), to),
            _ => match item {
                Some((id, ..)) => act(session, id),
                None => return false,
            },
        }
        true
    });
    let on_event = Callback::new(move |event: Event| {
        let Event::Pressed { id } = event else { return };
        if id == BACK {
            leave();
        } else if let Some((id, ..)) = ITEMS.iter().find(|item| item.0 == id) {
            act(session, id);
        } else if let Some((id, ..)) = options(session).iter().find(|option| option.0 == id) {
            // The part's own command takes the page's place.
            let _ = session.command(*id);
            files::show(session, None);
        }
    });
    let sized = |size: RwSignal<(f64, f64)>| move || ready.get() && size.with(|size| size.0 > 0.);
    let start = move || {
        let new = items.with_untracked(|form| form.controls.iter().any(|control| control.id == files::NEW && control.enabled));
        left.focus(if new { files::NEW } else { BACK });
    };
    // The keys that come before the forms are there, as in Alt F T typed in one go.
    let early = window_event_listener(leptos::ev::keydown, move |event| {
        use leptos::wasm_bindgen::JsCast;
        let on_form = event.target().and_then(|at| at.dyn_into::<leptos::web_sys::Element>().ok())
            .is_some_and(|at| at.closest(".dna-form").ok().flatten().is_some());
        if !on_form && !event.default_prevented() && on_key.run((super::key_input(&event), None)) {
            event.prevent_default();
        }
    });
    on_cleanup(move || early.remove());
    view! {
        <nav node_ref=nav aria-label="File">
            <Show when=sized(nav_size)>
                {start()}
                <FormView form=items handle=left on_event=on_event on_key=on_key beside=true/>
            </Show>
        </nav>
        <section node_ref=section>
            <Show when=sized(section_size)>
                <FormView form=part handle=right on_event=on_event on_key=on_key beside=true/>
            </Show>
        </section>
    }
}

fn line(column: &mut Column, id: &str, text: &str, bold: bool) {
    column.top = column.text(id.to_owned(), text, EDGE, bold, vec![mark("data-file", id)]) + GAP;
}

/// What is inside the picture of an item.
fn picture(id: &str) -> &'static str {
    match id {
        BACK => r#"<path d="M14 8H2.5 M7 3.5L2.5 8L7 12.5"/>"#,
        files::NEW => dna_kit::icons::picture("new").unwrap_or_default(),
        files::OPEN => dna_kit::icons::picture("open").unwrap_or_default(),
        files::SAVE => dna_kit::icons::picture("save").unwrap_or_default(),
        files::SAVE_AS => r#"<path d="M7 14.5h-5.5v-13h11l2 2v3 M4.5 1.5v4h6v-4 M9 14.5l.5-2.5 4-4 2 2-4 4z"/>"#,
        files::PRINT => dna_kit::icons::picture("print").unwrap_or_default(),
        files::CLOSE => r#"<path d="M3.5 3.5l9 9 M12.5 3.5l-9 9"/>"#,
        _ => r#"<path d="M1.5 4h5 M10.5 4h4 M1.5 11.5h2 M7.5 11.5h7"/><circle cx="8.5" cy="4" r="2"/><circle cx="5.5" cy="11.5" r="2"/>"#,
    }
}

/// The forms of the File page, each with its name, as they are with these properties of the file. `list` is the room of
/// the commands and `part` that beside them, in points. For tests that look at what is drawn without a page.
pub fn forms(session: Session, list: (f64, f64), part: (f64, f64), properties: Answer<WorkbookProperties>) -> [(&'static str, Form); 3] {
    leptos::prelude::untrack(|| [
        ("commands", items(session, list)),
        ("workbook", info(session, part, Live::Ready(properties))),
        ("options", options_part(session, part)),
    ])
}

fn items(session: Session, size: (f64, f64)) -> Form {
    let mut column = Column::new(size.0, EDGE);
    let button = |id: &str, caption: &str, y: f64| Control {
        caption: caption.into(),
        picture: Some(dna_kit::icons::file(picture(id))),
        ..Control::new(id, Kind::RibbonButton { large: false, arrow: Default::default() }, Place { x: 3., y, w: size.0 - 6., h: ROW })
    };
    column.controls.push(Control { marks: vec![mark("data-file", BACK)], ..button(BACK, "Back", column.top) });
    column.top += ROW + GAP;
    for (id, label, letter) in ITEMS {
        let limit = files::limit(session, id);
        let here = id == files::OPTIONS && files::page(session) == Some(Section::Options);
        let mut marks = vec![mark("data-command", id), mark("aria-keyshortcuts", letter)];
        marks.extend(here.then(|| mark("aria-current", "true")));
        column.controls.push(Control {
            enabled: limit.is_none(),
            value: Value::Face(Face { on: here.then_some(true), ..Face::default() }),
            tip: limit.clone().unwrap_or_default(),
            marks,
            ..button(id, label, column.top)
        });
        column.top += ROW;
        if let Some(note) = limit.or_else(|| files::detail(session, id).map(str::to_owned)) {
            column.top = column.text(format!("{id} note"), &note, 21., false, Vec::new());
        }
        column.top += 3.;
    }
    column.form("File", size.1)
}

fn info(session: Session, size: (f64, f64), properties: Live<Answer<WorkbookProperties>>) -> Form {
    let mut column = Column::new(size.0, EDGE);
    line(&mut column, "name", &session.summary().map(|book| book.name).unwrap_or_default(), true);
    line(&mut column, "condition", condition(session).unwrap_or_default(), false);
    line(&mut column, "place", place(session), false);
    column.top += GAP;
    line(&mut column, "heading", "Properties", true);
    let stated = match properties {
        Live::Ready(answer) => stated(answer.body),
        other => {
            let text = if let Live::Refused(why) = other { dna_kit::refusal_text(why) } else { "Reading the file's properties…".into() };
            line(&mut column, "properties", &text, false);
            return column.form("Workbook", size.1);
        }
    };
    let empty = stated.is_empty();
    line(&mut column, "properties", if empty { "The file states no title, author or other properties." } else { "As the file had them when it was opened." }, false);
    let names = stated.iter().map(|(name, _)| dna_forms::text_size(name, false, None).0).fold(0., f64::max);
    let left = EDGE + names.min(size.0 / 3.) + 2. * EDGE;
    for (at, (name, value)) in stated.iter().enumerate() {
        column.text(format!("name {at}"), name, EDGE, false, vec![mark("data-property", name)]);
        column.top = column.text(format!("value {at}"), value, left, false, vec![mark("data-property-value", name)]) + GAP;
    }
    column.form("Workbook", size.1)
}

fn options_part(session: Session, size: (f64, f64)) -> Form {
    const BUTTON: f64 = 132.;
    let mut column = Column::new(size.0, EDGE);
    line(&mut column, "heading", "Options", true);
    for (id, label, what) in options(session) {
        let hint = session.chords_for(&dna_kit::commands::CommandId::new(id)).first().map(dna_kit::mac::shown).unwrap_or_default();
        column.controls.push(Control {
            caption: label.into(),
            tip: hint,
            marks: vec![mark("data-command", id)],
            ..Control::new(id, Kind::Button { default: false }, Place { x: EDGE, y: column.top, w: BUTTON, h: ROW })
        });
        let top = column.top;
        column.top += 4.;
        let end = column.text(format!("{id} what"), what, EDGE + BUTTON + EDGE, false, Vec::new());
        column.top = end.max(top + ROW) + GAP;
    }
    column.form("Options", size.1)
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
