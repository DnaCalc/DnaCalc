//! Customize: the one panel where a person changes how the window looks and what it shows. Each change shows at once
//! and stays, and "Undo customization" takes it all back. What needs more than a click has its own place, which the
//! panel leads to: a dialog, Manage views, or the text of a view or a skin.

use calc_skin::ViewId;
use dna_kit::arrange::{self, editor, qat, ribbon};
use dna_kit::commands::{Args, CommandId};
use dna_kit::dialogs::{customize_ribbon, customize_toolbar, settings_file};
use dna_kit::formula_bar::FormulaBar;
use dna_kit::pane_form::{Column, Control, Event, Kind, Pane, Place, Room, Value, mark, pane};
use dna_kit::{Invocation, Session, ViewCommand};
use dna_skin_runtime::qat::{LISTED, Qat};
use dna_skin_runtime::ribbon::customize::Layer;
use dna_skin_runtime::ribbon::personal::Tree;
use dna_skin_runtime::ribbon::RibbonProfile;
use dna_skin_runtime::starters::{self, Starter};
use leptos::prelude::*;
use serde_json::{Value as Json, json};

use super::studio::{self, Studio};
use super::{arranging, document_chrome, host_desktop, quick_access};

pub(super) const OPEN: &str = "customize.open";
const CLOSE: &str = "customize.close";
const COLORS: &str = "customize.colors";
const TAB: &str = "customize.ribbon-tab";
const MAKE_VIEW: &str = "customize.make-view";
const UNDO: &str = "customize.undo";
const BRING_BACK: &str = "customize.bring-back";

/// The colors DNA Calc has, by their names here.
const THEMES: [(&str, &str); 3] = [("cockpit-light", "Light"), ("cockpit-dark", "Dark"), ("high-contrast", "High contrast")];
/// The bars a view document can have beside its own toolbars.
const BARS: [(&str, &str); 3] = [("ribbon", "Ribbon"), ("formula-bar", "Formula bar"), ("status-bar", "Status bar")];

/// What "Undo customization" took away, until the panel is closed.
#[derive(Clone, PartialEq)]
struct Undone {
    view: ViewId,
    ribbon: Option<Layer>,
    toolbar: Option<Qat>,
    colors: Option<String>,
    document: Option<calc_skin::ViewManifest>,
}

#[derive(Clone, Copy)]
struct State {
    open: RwSignal<bool>,
    /// How wide the panel is, in CSS pixels. It keeps its width while the window is open.
    width: RwSignal<f64>,
    /// The name for a new view.
    name: RwSignal<String>,
    /// The box or option that was clicked, for one frame: a change may be refused, and the form then sees it go back.
    clicked: RwSignal<Option<(String, bool)>>,
    /// Why the last change was refused, and whether that was a new view, whose place is far down the panel.
    said: RwSignal<Option<(bool, String)>>,
    undone: RwSignal<Option<Undone>>,
    /// The window's skins and colors, for a test that has only the session.
    studio: StoredValue<Option<Studio>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: RwSignal::new(false),
            width: RwSignal::new(320.0),
            name: RwSignal::new(String::new()),
            clicked: RwSignal::new(None),
            said: RwSignal::new(None),
            undone: RwSignal::new(None),
            studio: StoredValue::new(None),
        }
    }
}

fn is_grid(session: Session) -> bool {
    session.view().0 == calc_skin::Arrangement::CLASSIC && session.document().is_none()
}

/// The Quick Access Toolbar belongs to the person. The views that came with DNA Calc show it, one with a document has
/// its own.
fn has_toolbar(session: Session) -> bool {
    session.document().is_none()
}

/// What the view is made of: its document, as it is or as it came, or the grid with the person's ribbon.
fn document_of(session: Session) -> Result<calc_skin::ViewManifest, String> {
    let view = untrack(|| session.view());
    if let Some(document) = untrack(|| session.view_document(&view)).map(|document| document.source.clone()) {
        return Ok(document);
    }
    if let Some(document) = arrange::as_it_came(session, &view) {
        return Ok(document);
    }
    if view.0 != calc_skin::Arrangement::CLASSIC {
        return Err(format!("{} cannot be copied yet", untrack(|| session.view_name(&view))));
    }
    let mut document = Starter::ExcelRibbon.view(view);
    if let Some(layer) = untrack(|| ribbon::layer(session)) {
        // The tabs are the person's. The ribbon they were copied from is Excel's, which every window knows.
        if let Some(ribbon) = &mut document.chrome.ribbon {
            ribbon.tabs = Tree::applied(RibbonProfile::excel(), &layer).0.snapshot().tabs;
        }
    }
    Ok(document)
}

fn make_view(session: Session, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the view a name first.".into());
    }
    let mut view = document_of(session)?;
    view.id = arrange::free_view_id(session, &starters::wanted_id(name).0)?;
    view.name = name.to_owned();
    let id = view.id.clone();
    arrange::install_view(session, view)?;
    session.request_view(id, dna_kit::session::ViewCause::Person)
}

fn show_tab(session: Session, id: &str) -> Result<(), String> {
    let excel = RibbonProfile::excel();
    let mut tree = Tree::of(excel, untrack(|| ribbon::layer(session)).as_ref());
    let tab = tree.tabs.iter_mut().find(|tab| tab.id == id).ok_or_else(|| format!("The ribbon has no tab {id}"))?;
    tab.visible = !tab.visible;
    if !tree.tabs.iter().any(|tab| tab.visible) {
        return Err("The ribbon needs one tab.".into());
    }
    ribbon::change(session, tree.layer(excel))
}

/// What there is to take back in the view that is shown.
fn changes(session: Session, studio: Studio) -> Undone {
    let view = session.view();
    Undone {
        ribbon: ribbon::layer(session).filter(|_| is_grid(session)),
        toolbar: qat::own(session).filter(|_| has_toolbar(session)),
        colors: studio.colors(),
        document: arrange::is_customized(session, &view).then(|| session.view_document(&view)).flatten().map(|document| document.source.clone()),
        view,
    }
}

impl Undone {
    fn is_empty(&self) -> bool {
        self.ribbon.is_none() && self.toolbar.is_none() && self.colors.is_none() && self.document.is_none()
    }
}

fn undo(session: Session, studio: Studio) -> Result<(), String> {
    let changes = untrack(|| changes(session, studio));
    if changes.is_empty() {
        return Err("Nothing here was customized.".into());
    }
    if changes.document.is_some() {
        arrange::undo_customization(session, &changes.view)?;
    }
    if changes.ribbon.is_some() {
        ribbon::change(session, None)?;
    }
    if changes.toolbar.is_some() {
        qat::reset(session)?;
    }
    if changes.colors.is_some() {
        studio.choose_colors(None)?;
    }
    session.local::<State>().undone.set(Some(changes));
    Ok(())
}

fn bring_back(session: Session, studio: Studio) -> Result<(), String> {
    let undone = session.local::<State>().undone;
    let was = undone.get_untracked().ok_or("There is nothing to bring back.")?;
    if let Some(document) = was.document {
        arrange::install_view(session, document)?;
    }
    if was.ribbon.is_some() {
        ribbon::change(session, was.ribbon)?;
    }
    if let Some(toolbar) = was.toolbar {
        qat::change(session, |now| {
            *now = toolbar;
            Ok(())
        })?;
    }
    if was.colors.is_some() {
        studio.choose_colors(was.colors.as_deref())?;
    }
    undone.set(None);
    Ok(())
}

/// Closes the panel, when it is open, and gives the keys back to the view.
pub(super) fn close(session: Session) -> bool {
    let state = session.local::<State>();
    if !state.open.get_untracked() {
        return false;
    }
    hide(state);
    if let Some(stage) = session.local::<super::sheet_tabs::StageNode>().0.get_untracked() {
        let _ = stage.focus();
    }
    true
}

fn hide(state: State) {
    state.open.set(false);
    state.said.set(None);
    state.undone.set(None);
}

pub(super) fn commands(session: Session, studio: Studio) -> Vec<ViewCommand> {
    session.local::<State>().studio.set_value(Some(studio));
    vec![
        ViewCommand::global(OPEN, "Customize", &[], move |_| {
            if !untrack(|| session.arrangement()).is_some_and(|now| now.can_amend()) {
                return Err("The installation chose how this window looks.".into());
            }
            if untrack(|| editor::is_open(session)) {
                return Err("Apply or cancel the changes in Manage views first.".into());
            }
            // One panel at a time. A text that was being edited stays.
            if untrack(|| studio.editing()) {
                studio.close(session);
            }
            session.local::<State>().open.set(true);
            Ok(())
        }),
        ViewCommand::global(CLOSE, "Close Customize", &[], move |_| {
            close(session);
            Ok(())
        }),
        ViewCommand::global(COLORS, "Choose the colors", &[], move |invocation| {
            // The desktop's own colors go once the person chooses others.
            if invocation.args.is_string() && host_desktop::offers_look() && untrack(|| host_desktop::follows(session)) {
                session.command(host_desktop::FOLLOW).map_err(|_| session.notice())?;
            }
            studio.choose_colors(invocation.args.as_str()).map_err(Into::into)
        })
        .args(Args::Schema(json!({
            "type": ["null", "string"],
            "enum": std::iter::once(Json::Null).chain(THEMES.map(|(id, _)| id.into())).collect::<Vec<_>>(),
        }))),
        ViewCommand::global(TAB, "Show or hide a tab of the ribbon", &[], move |invocation| {
            show_tab(session, invocation.args.as_str().unwrap_or_default()).map_err(Into::into)
        })
        .args(Args::Schema(json!({ "type": "string" }))),
        ViewCommand::global(MAKE_VIEW, "Make a view that starts as this one", &[], move |invocation| {
            make_view(session, invocation.args.as_str().unwrap_or_default()).map_err(Into::into)
        })
        .args(Args::Schema(json!({ "type": "string" }))),
        ViewCommand::global(UNDO, "Undo all customization of this view", &[], move |_| undo(session, studio).map_err(Into::into)),
        ViewCommand::global(BRING_BACK, "Bring the undone customization back", &[], move |_| bring_back(session, studio).map_err(Into::into)),
    ]
}

const GAP: f64 = 6.;
const LINE: f64 = 19.;
const ROW: f64 = 17.;

const NAME: &str = "customize-name";
const MAKE: &str = "customize-make";
const FILE: &str = "customize-file";
const SAVE: &str = "customize-save";
const COLOR: &str = "customize-color-";
const DESKTOP: &str = "desktop";
const RIBBON_TAB: &str = "customize-tab-";
const QUICK: &str = "customize-quick-";
const BAR: &str = "customize-bar-";
/// A button that only runs a command, which stands behind this.
const RUN: &str = "customize-run-";

struct Pen {
    column: Column,
    clicked: Option<(String, bool)>,
}

impl Pen {
    fn put(&mut self, id: &str, kind: Kind, place: Place) -> &mut Control {
        self.column.controls.push(Control { marks: vec![mark("data-dnacalc", id)], ..Control::new(id, kind, place) });
        self.column.controls.last_mut().expect("just added")
    }

    fn heading(&mut self, id: &str, text: &str) {
        self.column.top += GAP;
        self.column.top = self.column.text(format!("{id} heading"), text, self.column.edge, true, Vec::new()) + 3.;
    }

    fn words(&mut self, id: &str, text: &str) {
        let marks = vec![mark("data-dnacalc", id)];
        self.column.top = self.column.text(id.into(), text, self.column.edge, false, marks) + 4.;
    }

    /// Why a change was refused, near what was pressed.
    fn refusal(&mut self, text: &str) {
        let marks = vec![mark("role", "alert"), mark("data-dnacalc", "customize-said")];
        self.column.top = self.column.text("said".into(), text, self.column.edge, true, marks) + 4.;
    }

    /// Boxes or options side by side, as many as there is room for.
    fn choices(&mut self, kind: Kind, all: Vec<(String, String, bool, bool)>) {
        let room = self.column.width - 2. * self.column.edge;
        let widest = all.iter().map(|(_, caption, ..)| dna_forms::text_size(caption, false, None).0 + 20.).fold(0., f64::max);
        let across = ((room / widest).floor() as usize).clamp(1, 3);
        let width = room / across as f64;
        let lines = all.len().div_ceil(across);
        for (at, (id, caption, on, enabled)) in all.into_iter().enumerate() {
            let on = self.clicked.as_ref().filter(|(clicked, _)| *clicked == id).map_or(on, |(_, on)| *on);
            // Down first, as a list is read.
            let place = Place {
                x: self.column.edge + (at / lines) as f64 * width, y: self.column.top + (at % lines) as f64 * ROW, w: width - 2., h: 16.5,
            };
            let control = self.put(&id, kind.clone(), place);
            control.tip.clone_from(&caption);
            control.caption = caption;
            control.value = Value::Flag(Some(on));
            control.enabled = enabled;
        }
        self.column.top += lines as f64 * ROW + 4.;
    }

    /// A button as wide as its caption, beside the last one where there is room. `node` is its name in the menus.
    fn buttons(&mut self, all: Vec<(String, String, Vec<(String, String)>, bool)>) {
        if all.is_empty() {
            return;
        }
        let (left, right) = (self.column.edge, self.column.width - self.column.edge);
        let mut x = left;
        for (id, caption, marks, enabled) in all {
            let width = (dna_forms::text_size(&caption, false, None).0 + 14.).clamp(36., right - left);
            if x > left && x + width > right {
                x = left;
                self.column.top += LINE + 3.;
            }
            let button = self.put(&id, Kind::Button { default: false }, Place { x, y: self.column.top, w: width, h: LINE });
            button.caption = caption;
            button.enabled = enabled;
            button.marks.extend(marks);
            x += width + 4.;
        }
        self.column.top += LINE + GAP;
    }
}

fn run(command: &str, caption: &str, node: &str) -> (String, String, Vec<(String, String)>, bool) {
    (format!("{RUN}{command}"), caption.into(), vec![mark("data-command", command), mark("data-node", node)], true)
}

/// The colors to choose from: their names, captions and which is on. Without a choice the window has the colors of
/// what is beneath: a kept skin, the desktop or the computer's light or dark setting.
fn colors(session: Session, studio: Studio) -> Vec<(String, String, bool, bool)> {
    let chosen = studio.colors();
    let desktop = host_desktop::offers_look() && host_desktop::follows(session) && chosen.is_none();
    let mut all = Vec::new();
    let beneath = studio.kept_skin().unwrap_or_else(|| "As this computer".into());
    if host_desktop::offers_look() {
        all.push((format!("{COLOR}{DESKTOP}"), "As the desktop".into(), desktop, true));
    }
    if !host_desktop::offers_look() || studio.kept_skin().is_some() {
        all.push((COLOR.to_owned(), beneath, chosen.is_none() && !desktop, true));
    }
    all.extend(THEMES.map(|(id, caption)| (format!("{COLOR}{id}"), caption.into(), chosen.as_deref() == Some(id), true)));
    all
}

/// The bars of the view that can be hidden.
fn bars(session: Session) -> Vec<(String, String, bool, bool)> {
    let Some(document) = session.document() else {
        return vec![(format!("{BAR}formula-bar"), "Formula bar".into(), session.local::<FormulaBar>().shown(), true)];
    };
    let toolbars = document.manifest.chrome.toolbars.iter().map(|bar| (bar.id.clone(), bar.label.clone()));
    BARS.iter().map(|(id, label)| ((*id).to_owned(), (*label).to_owned())).chain(toolbars)
        .filter_map(|(id, label)| Some((format!("{BAR}{id}"), label, document_chrome::bar_shown(session, &id)?, true)))
        .collect()
}

fn screen(session: Session, studio: Studio, state: State, room: Room) -> Vec<Control> {
    let mut column = Column::new(room.left * 2. + room.width, room.left);
    column.top = room.top;
    let mut pen = Pen { column, clicked: state.clicked.get() };
    let view = session.view();
    let name = session.view_name(&view);
    let document = session.document();
    let grid = is_grid(session);
    // An App is changed in its builder, not as a view.
    let own_builder = matches!(view.0.as_str(), "app" | "forms");
    let changeable = !own_builder && (grid || document.is_some() || arrange::as_it_came(session, &view).is_some());

    pen.words("customize-about", "Each change shows at once and stays.");
    let said = state.said.get();
    if let Some((_, said)) = said.as_ref().filter(|(making, _)| !making) {
        pen.refusal(said);
    }

    pen.heading("colors", "Colors in every view");
    pen.choices(Kind::Choice { group: "colors".into() }, colors(session, studio));
    if session.view_look(&view).is_some() {
        pen.words("customize-own-look", &format!("{name} has colors of its own, so your choice shows in the other views."));
    }
    if studio.has_personal_skin() {
        pen.buttons(vec![run(studio::CLEAR_PROFILE, "Clear my saved skin", "views.clear-skin")]);
    }

    if has_toolbar(session) {
        pen.heading("quick", "Top left buttons");
        let toolbar = qat::toolbar(session);
        let shown = |command: &str| toolbar.placements.iter().any(|place| place.command == command && place.args.is_null() && !place.hidden);
        let known = LISTED.iter().filter(|(command, _)| session.command_known(&CommandId::from(*command)));
        pen.choices(Kind::Check, known.map(|(command, label)| (format!("{QUICK}{command}"), if *command == "file.print" { "Print".into() } else { (*label).into() }, shown(command), true)).collect());
        pen.buttons(vec![run(customize_toolbar::COMMAND, "Any other command…", "views.toolbar")]);
    }

    if grid && session.layout().ribbon {
        pen.heading("tabs", &format!("Ribbon tabs in {name}"));
        let tree = Tree::of(RibbonProfile::excel(), ribbon::layer(session).as_ref());
        pen.choices(Kind::Check, tree.tabs.iter().map(|tab| (format!("{RIBBON_TAB}{}", tab.id), tab.label.clone(), tab.visible, true)).collect());
        pen.buttons(vec![
            run(customize_ribbon::COMMAND, "Groups, and tabs of your own…", "views.edit"),
            run(settings_file::IMPORT, "Bring my ribbon from Excel…", "views.import-ribbon"),
        ]);
    }

    let bars = bars(session);
    if !bars.is_empty() && !own_builder {
        pen.heading("bars", &format!("Bars in {name}"));
        pen.choices(Kind::Check, bars);
        pen.words("customize-bars-last", "A hidden bar is back when you open a new window.");
    }

    if changeable {
        pen.heading("own", "A view of your own");
        pen.words("customize-own-about", &format!("It starts as {name} is now. What you change in it leaves {name} alone."));
        let button = 52.;
        let place = Place { x: room.left, y: pen.column.top, w: room.width - button - 4., h: 17. };
        let field = pen.put(NAME, Kind::Text { lines: false, secret: false, locked: false, most: 0 }, place);
        field.value = Value::Text(state.name.get());
        field.marks.push(mark("aria-label", "Name of the new view"));
        let place = Place { x: room.left + room.width - button, y: pen.column.top - 1., w: button, h: LINE };
        let make = pen.put(MAKE, Kind::Button { default: false }, place);
        make.caption = "Make it".into();
        make.enabled = !state.name.with(|name| name.trim().is_empty());
        pen.column.top += LINE + GAP;
        if let Some((_, said)) = said.as_ref().filter(|(making, _)| *making) {
            pen.refusal(said);
        }
    }
    pen.buttons(vec![
        run(studio::NEW_VIEW, "Start from something else…", "views.new"),
        run(arranging::OPEN, "Manage views…", "views.arrange"),
    ]);

    pen.heading("files", "Files and text");
    let mut files = vec![(FILE.to_owned(), "Open a view or colors…".into(), Vec::new(), true)];
    if changeable {
        files.push((SAVE.to_owned(), format!("Save {name} to a file"), Vec::new(), true));
    }
    if changeable && !grid {
        files.push(run(studio::EDIT_VIEW, "Edit this view as text…", "views.edit"));
        files.push(run(studio::COPY_VIEW, "Edit a copy as text…", "views.copy"));
    } else if grid {
        files.push(run(studio::COPY_VIEW, "Edit a copy as text…", "views.copy"));
    }
    files.push(run(studio::OPEN, "Edit colors as text…", "views.look"));
    if document.is_some_and(|document| document.source.chrome.ribbon.as_ref().and_then(dna_kit::ribbon::renewal).is_some()) {
        files.push(run(studio::RENEW_RIBBON, "Take the new Excel ribbon…", "views.renew-ribbon"));
    }
    pen.buttons(files);

    pen.column.top += GAP;
    let changed = !changes(session, studio).is_empty();
    let mut last = vec![run(UNDO, "Undo customization", "views.undo")];
    last[0].3 = changed;
    if !changed && state.undone.with(|undone| undone.as_ref().is_some_and(|undone| undone.view == view)) {
        last.push(run(BRING_BACK, "Bring it back", "views.bring-back"));
    }
    pen.buttons(last);
    pen.column.controls
}

/// The panel, while it is open.
pub(super) fn panel(session: Session, studio: Studio) -> impl IntoView {
    let state = session.local::<State>();
    let sizing = RwSignal::new(None::<(f64, f64)>);
    // One panel at a time: a text or Manage views takes this one's place.
    Effect::new(move |_| {
        if studio.editing() || editor::is_open(session) {
            hide(state);
        }
    });
    let open = Memo::new(move |_| state.open.get() && session.arrangement().is_some_and(|now| now.can_amend()));
    view! {
        <Show when=move || open.get()>
            <div class="dna-customize" class:is-sizing=move || sizing.with(Option::is_some)
                style:flex-basis=move || format!("{}px", state.width.get())>
                {dna_kit::office_panes::pane_edge("customize-edge", state.width, sizing, || {})}
                {inside(session, studio, state)}
            </div>
        </Show>
    }
}

fn inside(session: Session, studio: Studio, state: State) -> impl IntoView {
    let file = NodeRef::<leptos::html::Input>::new();
    let act = move |command: &str, args: Json| {
        let done = session.run(&Invocation { command: CommandId::from(command), args });
        state.said.set(done.is_err().then(|| (command == MAKE_VIEW, session.notice())).filter(|(_, said)| !said.is_empty()));
    };
    let make = move || {
        let name = state.name.get_untracked();
        act(MAKE_VIEW, name.into());
        if state.said.with_untracked(Option::is_none) {
            state.name.set(String::new());
        }
    };
    let press = move |id: String| match id.as_str() {
        MAKE => make(),
        FILE => {
            if let Some(file) = file.get_untracked() {
                file.click();
            }
        }
        SAVE => match document_of(session) {
            Ok(mut view) => {
                // A file cannot stand for a view of DNA Calc's own, so what it holds is a view of the person's.
                if !view.id.0.starts_with("custom.") {
                    view.id = starters::wanted_id(&untrack(|| session.view_name(&view.id)));
                }
                arranging::save(&format!("{}.dnaview.json", view.id.0), &studio::write_view(&view));
            }
            Err(why) => state.said.set(Some((false, why))),
        },
        _ => {
            if let Some(command) = id.strip_prefix(RUN) {
                act(command, Json::Null);
            }
        }
    };
    let switch = move |id: String, on: bool| {
        state.clicked.set(Some((id.clone(), on)));
        request_animation_frame(move || drop(state.clicked.try_set(None)));
        state.undone.set(None);
        if let Some(base) = id.strip_prefix(COLOR) {
            match base {
                DESKTOP => {
                    act(COLORS, Json::Null);
                    if !untrack(|| host_desktop::follows(session)) {
                        act(host_desktop::FOLLOW, Json::Null);
                    }
                }
                "" => {
                    if host_desktop::offers_look() && untrack(|| host_desktop::follows(session)) {
                        act(host_desktop::FOLLOW, Json::Null);
                    }
                    act(COLORS, Json::Null);
                }
                base => act(COLORS, base.into()),
            }
        } else if let Some(tab) = id.strip_prefix(RIBBON_TAB) {
            act(TAB, tab.into());
        } else if let Some(command) = id.strip_prefix(QUICK) {
            act(quick_access::TOGGLE, json!({ "command": command }));
        } else if let Some(bar) = id.strip_prefix(BAR) {
            if untrack(|| session.document()).is_some() {
                act(document_chrome::TOGGLE_BAR, bar.into());
            } else {
                act("shell.show-formula-bar", Json::Null);
            }
        }
    };
    let close_it = Callback::new(move |()| {
        close(session);
    });
    view! {
        <input type="file" hidden=true accept=".json,application/json" data-dnacalc="customize-open-file" node_ref=file
            on:change=move |event| arranging::read_file(&event, move |text| act(studio::TRY, text.into()))/>
        {pane(
            session,
            Pane { component: "customize", title: "Customize", close: close_it, dropped: None },
            move |room| screen(session, studio, state, room),
            move |event| match event {
                Event::Pressed { id } => press(id),
                Event::Changed { id, value: Value::Text(text) } if id == NAME => state.name.set(text),
                Event::Changed { id, value: Value::Flag(Some(on)) } => switch(id, on),
                _ => {}
            },
            move |key, from| match key.key.as_str() {
                "Escape" => close(session),
                "Enter" if from == Some(NAME) => {
                    make();
                    true
                }
                _ => false,
            },
        )}
    }
}

pub(super) fn probe(session: Session) -> Json {
    let state = session.local::<State>();
    let Some(studio) = state.studio.get_value().filter(|_| state.open.get()) else { return Json::Null };
    let room = Room { left: 6., top: 24., width: 228., height: 600. };
    Json::Array(screen(session, studio, state, room).into_iter().filter(|control| !matches!(control.kind, Kind::Label { .. })).map(|control| {
        json!({ "id": control.id, "label": control.caption, "on": match control.value { Value::Flag(on) => on, _ => None }, "enabled": control.enabled })
    }).collect())
}
