//! Manage views: the screen in which the person says which views and tools their window offers, in which
//! order, and what it opens on. Everything here changes a draft; Apply saves it and Cancel forgets it.

use std::collections::BTreeMap;

use calc_skin::{Arrangement, ViewId};
use dna_forms::{Control, Event, Form, FormView, Handle, Kind, Place, Value};
use dna_kit::arrange::editor::{self, Asks, Shown};
use dna_kit::pane_form::{self, Column, KeyInput, mark};
use dna_kit::{Focus, Session, ViewCommand};
use dna_skin_runtime::draft::{Origin, Row};
use dna_skin_runtime::skin;
use dna_skin_runtime::workspace::{Source, grid_look};
use leptos::prelude::*;

use super::studio::Studio;

pub(super) const OPEN: &str = "arrange.open";
const APPLY: &str = "arrange.apply";
/// The choice of another view.
const ASK: &str = "arrange-ask";
const CANCEL: &str = "arrange.cancel";
pub(super) const UNDO: &str = "arrange.undo-customization";
const UNDO_ALL: &str = "arrange-undo-all";

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(OPEN, "Manage views…", &[], move |_| editor::open(session)).when("!editing"),
        ViewCommand::global(APPLY, "Apply the changed views", &[], move |_| editor::apply(session)).when("!editing"),
        ViewCommand::global(CANCEL, "Cancel managing the views", &[], move |_| {
            editor::cancel(session);
            Ok(())
        }),
        ViewCommand::global(UNDO, "Undo customization", &[], move |invocation| {
            let view = invocation.args.as_str().map_or_else(|| untrack(|| session.view()), |id| ViewId(id.into()));
            dna_kit::arrange::undo_customization(session, &view).map_err(Into::into)
        })
        .args(dna_kit::commands::Args::Schema(serde_json::json!({ "type": ["null", "string"] }))),
    ]
}

pub(super) fn probe(session: Session) -> serde_json::Value {
    editor::shown(session).map_or(serde_json::Value::Null, |shown| serde_json::json!({
        "rows": shown.rows.iter().map(|row| serde_json::json!({
            "id": row.id, "name": row.name, "from": origin(row), "customized": customized(&shown, row), "included": row.included, "first": row.first, "problem": row.problem,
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

/// The views this line stands for: one, or the two looks of the Grid.
fn views(row: &Row) -> Vec<ViewId> {
    if row.looks { vec![grid_look(false), grid_look(true)] } else { vec![row.id.clone()] }
}

/// The views of this line that came with the installation and that the draft holds the person's version of.
fn changed(shown: &Shown, row: &Row) -> Vec<ViewId> {
    views(row).into_iter().filter(|view| shown.draft.changed.iter().any(|changed| changed.view.id == *view)).collect()
}

fn customized(shown: &Shown, row: &Row) -> bool {
    !changed(shown, row).is_empty()
}

/// Whose arrangement this is, and why it cannot be changed where it cannot.
fn source(shown: &Shown) -> &'static str {
    match shown.would.source {
        _ if !shown.open => "The installation holds these views, so they cannot be changed here.",
        Source::Installation => "The installation chose these views. Your own choice takes their place.",
        Source::Personal => "These are the views you chose.",
        Source::Default => "This is Default: every view, with Grid first.",
    }
}

/// What the window would do, in the words of the menu.
fn summary(shown: &Shown) -> String {
    let name = |id: &ViewId| shown.rows.iter().find(|row| views(row).contains(id)).map_or_else(|| id.0.clone(), |row| row.name.clone());
    let resolved = &shown.would.resolved;
    let Some(first) = &resolved.first else { return "No view could open.".into() };
    let first_line = shown.rows.iter().find(|row| views(row).contains(first)).map(|row| &row.id);
    let others: Vec<String> = resolved.stages()
        .filter(|id| *id != first && Some(*id) != first_line)
        .filter(|id| shown.rows.iter().any(|row| row.id == **id))
        .map(name)
        .collect();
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
    let open = Memo::new(move |_| editor::is_open(session));
    Effect::new(move |was_open: Option<bool>| {
        let open = open.get();
        if was_open == Some(true) && !open && let Some(stage) = session.local::<super::sheet_tabs::StageNode>().0.get_untracked() {
            let _ = stage.focus();
        }
        open
    });
    view! {
        <Show when=move || open.get()>
            {inside(session, studio)}
        </Show>
    }
}

const EDGE: f64 = 9.;
const GAP: f64 = 6.;
const LINE: f64 = 19.;
const FIELD: f64 = 17.;
const IMPORT: &str = "arrange-import-file";
const EXPORT: &str = "arrange-export";
const TAKE_SKIN: &str = "arrange-take-skin";
const REPLACE: &str = "arrange-replace";
const KEEP: &str = "arrange-keep";
/// Before the names of the options below the views, and of the arrangements to start from.
const OPTION: &str = "arrange-option-";
const PRESET: &str = "arrange-preset-";
/// The arrangements to start from: name, caption, and the arrangement, or none for what applies without a choice.
type Preset = (&'static str, &'static str, fn() -> Option<Arrangement>);
const PRESETS: [Preset; 4] = [
    ("default", "Default", || Some(Arrangement::default_preset())),
    ("classic-only", "Grid only", || Some(Arrangement::classic_only())),
    ("app-only", "App only", || Some(Arrangement::app_only())),
    ("reset", "Reset", || None),
];

/// The name of a view's control.
fn control_of(view: &ViewId, part: &str) -> String {
    format!("arrange-{}-{part}", view.0)
}

/// What a person entered that the draft does not have yet.
#[derive(Clone, Copy)]
struct Entered {
    /// A new name of a view, until the keys leave its field.
    names: RwSignal<BTreeMap<String, String>>,
    /// The box or option that was clicked, for one frame: the draft may refuse it, and the form then sees a change back.
    clicked: RwSignal<Option<(String, bool)>>,
    /// Which view opens instead of the one that goes.
    instead: RwSignal<usize>,
}

fn inside(session: Session, studio: Studio) -> impl IntoView {
    let ready = pane_form::ready();
    let element = NodeRef::<leptos::html::Section>::new();
    let size = pane_form::watched(element);
    let file = NodeRef::<leptos::html::Input>::new();
    let handle = Handle::default();
    let shown = Memo::new(move |_| editor::shown(session));
    let skin = Memo::new(move |_| studio.cut_skin());
    let entered = Entered { names: RwSignal::default(), clicked: RwSignal::new(None), instead: RwSignal::new(0) };
    let form = Memo::new(move |_| {
        shown.with(|shown| shown.as_ref().map(|shown| screen(shown, skin.get().as_ref(), entered, size.get()))).unwrap_or_default()
    });

    // The names that were entered, all but the one whose field has the keys.
    let name_views = move |but: Option<&str>| {
        let left: Vec<(String, String)> = entered.names.with_untracked(|names| {
            names.iter().filter(|(id, _)| Some(id.as_str()) != but).map(|(id, name)| (id.clone(), name.clone())).collect()
        });
        if left.is_empty() {
            return Ok(());
        }
        let views = shown.with_untracked(|shown| shown.as_ref().map(|shown| shown.rows.clone())).unwrap_or_default();
        let mut done = Ok(());
        for (id, name) in left {
            if let Some(row) = views.iter().find(|row| control_of(&row.id, "name") == id && row.name != name) {
                done = done.and(editor::rename(session, &row.id, &name));
            }
            entered.names.update(|names| drop(names.remove(&id)));
        }
        done
    };
    let focused = handle.focused();
    let last = StoredValue::new(None::<String>);
    Effect::new(move |_| {
        let now = focused.get();
        act(name_views(now.as_deref()));
        if now.is_some() {
            last.set_value(now);
        }
    });

    // The keys go to a question first. A control that is not there any more, or cannot be used, gives way to the
    // first of its view.
    Effect::new(move |asked: Option<bool>| {
        let asks = shown.with(|shown| shown.as_ref().is_some_and(|shown| shown.asks.is_some()));
        let usable = |id: &str| form.with(|form| form.controls.iter().any(|control| control.id == id && control.enabled));
        let held = last.get_value();
        if asks {
            if asked != Some(true) {
                entered.instead.set(0);
                handle.focus(ASK);
            }
        } else if let Some(held) = held.filter(|held| !usable(held)) {
            let first = held.rsplit_once('-').map(|(view, _)| format!("{view}-offer")).filter(|id| usable(id));
            handle.focus(first.as_deref().unwrap_or(if usable(PRESET_FIRST) { PRESET_FIRST } else { CANCEL }));
        }
        asks
    });

    let view_of = move |id: &str, part: &str| {
        shown.with_untracked(|shown| shown.as_ref()?.rows.iter().find(|row| control_of(&row.id, part) == id).cloned())
    };
    let press = move |id: String| {
        // A button uses the names as they were entered.
        if name_views(None).is_err() {
            return;
        }
        if let Some((.., arrangement)) = PRESETS.iter().find(|(name, ..)| id.strip_prefix(PRESET) == Some(*name)) {
            // Default offers what this program has, its tools too.
            let tools = dna_kit::arrange::tools(session);
            let tools: Vec<_> = tools.iter().map(String::as_str).collect();
            let whole = arrangement().map(|own| if own.include_installed { own.with_tools(&tools) } else { own });
            return act(editor::follow(session, whole));
        }
        match id.as_str() {
            APPLY | CANCEL => {
                let _ = session.command(if id == APPLY { APPLY } else { CANCEL });
            }
            IMPORT => {
                if let Some(file) = file.get_untracked() {
                    file.click();
                }
            }
            EXPORT => act(editor::export(session, None).map(|text| save("arrangement.dnaarrangement.json", &text))),
            TAKE_SKIN => {
                if let Some(skin) = skin.get_untracked() {
                    act(editor::add_skin(session, &skin));
                }
            }
            REPLACE => {
                let next = shown.with_untracked(|shown| {
                    Some(shown.as_ref()?.asks.as_ref()?.instead.get(entered.instead.get_untracked())?.id.clone())
                });
                if let Some(next) = next {
                    act(editor::replace_with(session, &next));
                }
            }
            KEEP => editor::keep_view(session),
            UNDO_ALL => act(editor::undo_all_customization(session)),
            _ => {
                if let Some(row) = view_of(&id, "up") {
                    act(editor::edit(session, |draft, now| draft.shift(now, &row.id, true)));
                } else if let Some(row) = view_of(&id, "down") {
                    act(editor::edit(session, |draft, now| draft.shift(now, &row.id, false)));
                } else if let Some(row) = view_of(&id, "undo") {
                    let changed = shown.with_untracked(|shown| shown.as_ref().map(|shown| changed(shown, &row))).unwrap_or_default();
                    for view in changed {
                        act(editor::undo_customization(session, &view));
                    }
                } else if let Some(row) = view_of(&id, "duplicate") {
                    act(editor::duplicate(session, &row.id));
                } else if let Some(row) = view_of(&id, "export") {
                    act(editor::export(session, Some(&row.id)).map(|text| save(&format!("{}.dnaview.json", row.id.0), &text)));
                } else if let Some(row) = view_of(&id, "remove") {
                    act(editor::drop_view(session, &row.id, true));
                }
            }
        }
    };
    let switch = move |id: String, on: bool| {
        entered.clicked.set(Some((id.clone(), on)));
        request_animation_frame(move || drop(entered.clicked.try_set(None)));
        if let Some(row) = view_of(&id, "offer") {
            act(if row.included {
                editor::drop_view(session, &row.id, false)
            } else {
                editor::edit(session, |draft, now| for view in views(&row) {
                    draft.include(now, &view);
                })
            });
        } else if let Some(row) = view_of(&id, "first") {
            act(editor::edit(session, |draft, now| draft.open_first(now, &row.id)));
        } else if let Some(option) = id.strip_prefix(OPTION) {
            act(editor::edit(session, |draft, now| match option {
                "switch" => draft.let_switch(now, on),
                "follow" => draft.follow_new(now, on),
                tool => draft.offer_tool(now, tool, on),
            }));
        }
    };
    let on_event = Callback::new(move |event: Event| match event {
        Event::Pressed { id } => press(id),
        Event::Changed { id, value: Value::Text(text) } => entered.names.update(|names| drop(names.insert(id, text))),
        Event::Changed { id, value: Value::Flag(Some(on)) } => switch(id, on),
        Event::Changed { value: Value::Rows(rows), .. } => entered.instead.set(rows.first().copied().unwrap_or(0)),
        _ => {}
    });
    let on_key = Callback::new(move |(key, from): (KeyInput, Option<String>)| {
        if key.composing {
            return false;
        }
        match key.key.as_str() {
            "Escape" => {
                editor::escape(session);
                true
            }
            "Enter" if from.is_some_and(|from| entered.names.with_untracked(|names| names.contains_key(&from))) => {
                act(name_views(None));
                true
            }
            _ => {
                let function = key.key.len() > 1 && key.key.starts_with('F');
                let writes = matches!(key.key.as_str(), "a" | "c" | "v" | "x" | "z" | "y");
                (function || (key.ctrl || key.alt || key.meta) && !key.alt_graph && !writes)
                    && session.key_in_component(&key, Focus::ActionField, None)
            }
        }
    });
    let start = move || {
        let open = shown.with_untracked(|shown| shown.as_ref().is_some_and(|shown| shown.open));
        handle.focus(if open { PRESET_FIRST } else { CANCEL });
    };
    view! {
        <section class="dna-book-details dna-arrange" role="dialog" aria-label="Manage views" data-dnacalc="arrange-views" data-dna-action-field node_ref=element>
            <input type="file" hidden=true accept=".json,application/json" data-dnacalc="arrange-import" node_ref=file
                on:change=move |event| read_file(&event, move |text| act(editor::import(session, &text)))/>
            <Show when=move || ready.get() && size.with(|size| size.0 > 0.)>
                {start()}
                <FormView form=form handle=handle on_event=on_event on_key=on_key beside=true/>
            </Show>
        </section>
    }
}

const PRESET_FIRST: &str = "arrange-preset-default";

/// Places the controls from the top down.
struct Pen {
    column: Column,
    open: bool,
}

impl Pen {
    fn put(&mut self, id: &str, kind: Kind, place: Place) -> &mut Control {
        self.column.controls.push(Control { marks: vec![mark("id", id)], ..Control::new(id, kind, place) });
        self.column.controls.last_mut().expect("just added")
    }

    fn words(&mut self, id: &str, text: &str, bold: bool, marks: Vec<(String, String)>) {
        self.column.top = self.column.text(id.into(), text, EDGE, bold, marks) + GAP;
    }

    /// Buttons as wide as their captions, in as many lines as they need. The first is at `left` in every line.
    fn buttons(&mut self, all: Vec<(String, &str, bool, Vec<(String, String)>)>, left: f64) {
        let mut x = left;
        for (id, caption, enabled, marks) in all {
            let width = (dna_forms::text_size(caption, false, None).0 + 14.).max(36.);
            if x > left && x + width > self.column.width - EDGE {
                x = left;
                self.column.top += LINE + 3.;
            }
            let button = self.put(&id, Kind::Button { default: id == APPLY }, Place { x, y: self.column.top, w: width, h: LINE });
            button.caption = caption.into();
            button.enabled = enabled;
            button.marks.extend(marks);
            x += width + 4.;
        }
        self.column.top += LINE + GAP;
    }

    fn check(&mut self, option: &str, label: &str, on: bool) {
        let (top, width, enabled) = (self.column.top, self.column.width - 2. * EDGE, self.open);
        let check = self.put(&format!("{OPTION}{option}"), Kind::Check, Place { x: EDGE, y: top, w: width, h: 15.5 });
        check.caption = label.into();
        check.value = Value::Flag(Some(on));
        check.enabled = enabled;
        check.marks.push(mark("data-arrange-option", option));
        self.column.top += 17.;
    }
}

fn screen(shown: &Shown, cut_skin: Option<&calc_skin::SkinManifest>, entered: Entered, size: (f64, f64)) -> Form {
    let open = shown.open;
    let mut pen = Pen { column: Column::new(size.0, EDGE), open };
    pen.words("title", "Manage views", true, Vec::new());
    pen.words("source", source(shown), false, vec![mark("data-arrange", "source")]);
    for (at, line) in shown.said.iter().enumerate() {
        pen.words(&format!("said {at}"), line, false, vec![mark("role", "alert")]);
    }
    if let Some(asks) = &shown.asks {
        question(&mut pen, shown, asks, entered);
    }

    pen.words("start", "Start from", true, Vec::new());
    pen.buttons(PRESETS.iter().map(|(name, caption, _)| {
        (format!("{PRESET}{name}"), *caption, open, vec![mark("data-arrange-preset", *name)])
    }).collect(), EDGE);

    let places = Columns::of(size.0);
    for (at, (caption, x)) in [("Offer", EDGE), ("View", places.name), ("First", places.first), ("Order", places.up)].into_iter().enumerate() {
        let place = Place { x, y: pen.column.top, w: 32., h: 12. };
        let head = pen.put(&format!("head {at}"), Kind::Label { wrap: false }, place);
        head.caption = caption.into();
        head.bold = true;
        head.marks.clear();
    }
    pen.column.top += 15.;
    let last = shown.rows.iter().filter(|row| row.included).count();
    for (at, row) in shown.rows.iter().enumerate() {
        view_row(&mut pen, row, at, last, &places, entered, customized(shown, row));
    }
    if !shown.draft.changed.is_empty() {
        pen.buttons(vec![(UNDO_ALL.into(), "Undo all customization", open, vec![mark("data-arrange", "undo-all")])], EDGE);
    }
    pen.column.top += GAP;

    pen.words("window", "In the window", true, Vec::new());
    let clicked = entered.clicked.get();
    let on = |option: &str, now: bool| clicked.as_ref().filter(|(id, _)| id.strip_prefix(OPTION) == Some(option)).map_or(now, |(_, on)| *on);
    pen.check("switch", "Let me switch between the views", on("switch", shown.would.arrangement.switch));
    pen.check("follow", "Offer new Custom views by themselves", on("follow", shown.would.arrangement.include_installed));
    for (command, label, offered) in &shown.tools {
        pen.check(command, &format!("Offer the tool {label}"), on(command, *offered));
    }
    pen.column.top += GAP;

    pen.words("files", "Files", true, Vec::new());
    pen.words("files what", "A file can hold a view, a skin or an arrangement.", false, Vec::new());
    pen.buttons(vec![
        (IMPORT.into(), "Import…", open, Vec::new()),
        (EXPORT.into(), "Export the arrangement", open, vec![mark("data-arrange", "export")]),
    ], EDGE);
    if let Some(cut) = cut_skin {
        let text = format!("Classic takes only the look of your skin {}. It leaves out {}.", cut.name, skin::left_out(cut).join(", "));
        pen.words("skin", &text, false, vec![mark("data-arrange", "skin")]);
        pen.buttons(vec![(TAKE_SKIN.into(), "Make a view of it", open, Vec::new())], EDGE);
    }

    pen.words("summary", &summary(shown), false, vec![mark("role", "status"), mark("data-arrange", "summary")]);
    for (at, line) in shown.would.notes.iter().enumerate() {
        pen.words(&format!("note {at}"), line, false, Vec::new());
    }
    let mut end = Vec::new();
    if open {
        end.push((APPLY.to_owned(), "Apply", shown.changed && shown.asks.is_none(), vec![mark("data-command", APPLY)]));
    }
    end.push((CANCEL.to_owned(), if open { "Cancel" } else { "Close" }, true, vec![mark("data-command", CANCEL)]));
    pen.buttons(end, EDGE);
    pen.column.form("Manage views", size.1)
}

/// Where the parts of a view's line start.
struct Columns {
    name: f64,
    first: f64,
    up: f64,
    down: f64,
}

impl Columns {
    fn of(width: f64) -> Self {
        const ARROW: f64 = 20.;
        let down = width - EDGE - ARROW;
        let up = down - ARROW - 2.;
        Self { name: EDGE + 32., first: up - 34., up, down }
    }
}

fn view_row(pen: &mut Pen, row: &Row, at: usize, last: usize, places: &Columns, entered: Entered, customized: bool) {
    let Row { id, name, origin: from, included, first, problem, looks } = row;
    let (open, top) = (pen.open, pen.column.top);
    let usable = problem.is_none();
    let own = *from == Some(Origin::Personal);
    let clicked = entered.clicked.get();
    let on = |control: &str, now: bool| clicked.as_ref().filter(|(id, _)| id == control).map_or(now, |(_, on)| *on);

    let offer = control_of(id, "offer");
    let value = on(&offer, *included);
    let check = pen.put(&offer, Kind::Check, Place { x: EDGE + 6., y: top, w: 16., h: 15.5 });
    check.value = Value::Flag(Some(value));
    check.enabled = open && (*included || usable);
    check.marks.extend([mark("data-arrange", "offer"), mark("data-arrange-view", id.0.clone()), mark("aria-label", format!("Offer {name}"))]);

    let place = Place { x: places.name, y: top, w: places.first - places.name - GAP, h: FIELD };
    let field = control_of(id, "name");
    if own {
        let text = entered.names.with(|names| names.get(&field).cloned()).unwrap_or_else(|| name.clone());
        let input = pen.put(&field, Kind::Text { lines: false, secret: false, locked: false, most: 0 }, place);
        input.value = Value::Text(text);
        input.enabled = open;
        input.marks.push(mark("aria-label", format!("Name of {name}")));
    } else {
        let label = pen.put(&field, Kind::Label { wrap: false }, Place { y: top + 2., h: 12., ..place });
        label.caption = name.clone();
        label.tip = name.clone();
    }

    let opens = control_of(id, "first");
    let value = on(&opens, *first);
    let choice = pen.put(&opens, Kind::Choice { group: "first".into() }, Place { x: places.first + 5., y: top, w: 16., h: 15.5 });
    choice.value = Value::Flag(Some(value));
    choice.enabled = open && usable;
    choice.marks.extend([mark("data-arrange", "first"), mark("aria-label", format!("Open {name} first"))]);

    for (part, caption, x, enabled) in [("up", "↑", places.up, at > 0), ("down", "↓", places.down, at + 1 < last)] {
        let button = pen.put(&control_of(id, part), Kind::Button { default: false }, Place { x, y: top - 1., w: 20., h: 18. });
        button.caption = caption.into();
        button.enabled = open && *included && enabled;
        button.tip = format!("Move {name} {part}");
        button.marks.extend([mark("data-arrange", part), mark("aria-label", format!("Move {name} {part}"))]);
    }

    pen.column.top = top + if own { FIELD + 1. } else { 14. };
    let came = if customized { format!("{} · customized", origin(row)) } else { origin(row).to_owned() };
    let what = problem.as_ref().map_or_else(|| came.clone(), |why| format!("{came} · {why}"));
    pen.column.top = pen.column.text(format!("{field} from"), &what, places.name, false, Vec::new()) + 3.;
    if own || *from == Some(Origin::Installation) || *looks && customized {
        // The Grid is copied where its look is changed, in Customize.
        let mut all = if *looks { Vec::new() } else { vec![("duplicate", "Duplicate"), ("export", "Export")] };
        if own {
            all.push(("remove", "Remove"));
        }
        if customized {
            all.insert(0, ("undo", "Undo customization"));
        }
        let all = all.into_iter().map(|(part, caption)| {
            (control_of(id, part), caption, open || part == "export", vec![mark("data-arrange", part), mark("aria-label", format!("{caption} {name}"))])
        }).collect();
        pen.buttons(all, places.name);
    }
    pen.column.top += 2.;
}

/// The view cannot go before the person says what opens instead.
fn question(pen: &mut Pen, shown: &Shown, asks: &Asks, entered: Entered) {
    let name = shown.rows.iter().find(|row| row.id == asks.view).map_or_else(|| asks.view.0.clone(), |row| row.name.clone());
    let text = format!("The window opens on {name}. What should it open on instead?");
    pen.words("asks", &text, true, vec![mark("role", "alert"), mark("data-arrange", "asks")]);
    let place = Place { x: EDGE, y: pen.column.top, w: (pen.column.width - 2. * EDGE).min(200.), h: FIELD };
    let choice = pen.put(ASK, Kind::Drop, place);
    choice.items = asks.instead.iter().map(|row| vec![row.name.clone()]).collect();
    choice.names = asks.instead.iter().map(|row| row.id.0.clone()).collect();
    choice.value = Value::Rows(vec![entered.instead.get()]);
    choice.marks.push(mark("aria-label", text));
    pen.column.top += FIELD + GAP;
    pen.buttons(vec![
        (REPLACE.into(), if asks.remove { "Remove it" } else { "Leave it out" }, true, vec![mark("data-arrange", "replace")]),
        (KEEP.into(), "Keep it", true, vec![mark("data-arrange", "keep")]),
    ], EDGE);
}

/// The text as the address of a file to download.
fn address(text: &str) -> String {
    let mut href = String::from("data:application/json;charset=utf-8,");
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() {
            href.push(byte.into());
        } else {
            href.push_str(&format!("%{byte:02X}"));
        }
    }
    href
}

/// Downloads this text as a file.
pub(super) fn save(name: &str, text: &str) {
    use leptos::wasm_bindgen::JsCast;
    let link = document().create_element("a").ok().and_then(|link| link.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(link) = link {
        let _ = link.set_attribute("href", &address(text));
        let _ = link.set_attribute("download", name);
        link.click();
    }
}

/// A link that saves this text as a file.
pub(super) fn download(name: &str, text: &str, label: &'static str) -> impl IntoView + use<> {
    view! { <a data-arrange="export" href=address(text) download=name.to_owned()>{label}</a> }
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
