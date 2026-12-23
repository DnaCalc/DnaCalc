//! CalcForms' library and DNA Calc's few procedures over it, compiled once for the page.
//!
//! [`Board`] is one form in it. It holds the [`Form`] as CalcForms has it, so that the next one
//! costs only its differences.

use crate::form::{Control, Event, FONT, FONT_SIZE, Form, Kind, Look, Value};
use calc_form_drawing::PageLetters;
use calcforms_calcvba_adapter::surface::{self, SharedShaper, SurfaceFactory};
use calcforms_pal::scene::{FontFace, TextKey, TextShaper};
use calcvba_hal::adapters::builder::HostBuilder;
use calcvba_hal::callbacks::HostCallbacks;
use calcvba_hal::model::{HalProfileId, HostPolicy, WasmRuntimeClass};
use calcvba_host::{Backend, BoundProcedure, Module, OwnedSession};
use calcvba_runtime::Variant;
use calcvba_symbol::manifest as m;
use leptos::prelude::{ArcRwSignal, Get, Set};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

type Result<T> = std::result::Result<T, String>;

const LIBRARY: &str = "MSForms";
/// The library's module that picks every color and edge, and DNA Calc's version of some of its procedures.
const THEME: &str = "OxTheme";
const OWN_THEME: &str = include_str!("../vba/Look.bas");
/// The radius of the corners of buttons and fields, in points.
const CORNER: f64 = 2.25;

struct Quiet;
impl HostCallbacks for Quiet {
    fn on_msg_box(&self, _: &str, _: i32) -> i32 {
        1
    }
    fn on_input_box(&self, _: &str, default: &str) -> String {
        default.into()
    }
    fn on_status_bar(&self, _: &str) {}
    fn on_debug_print(&self, _: &str) {}
}

/// The compiled library with the procedures of `vba/Host.bas`.
struct Runtime {
    session: OwnedSession,
    calls: BTreeMap<String, BoundProcedure>,
    surface: Arc<SurfaceFactory>,
    /// The board that `Use` chose last: the surface holds its drawing.
    current: Cell<i32>,
    next: Cell<i32>,
    look: Cell<Look>,
}

thread_local! {
    static RUNTIME: RefCell<Option<Rc<Runtime>>> = const { RefCell::new(None) };
    static READY: ArcRwSignal<bool> = ArcRwSignal::new(false);
}

/// Whether the library is compiled, so that a form opens at once. Tracked like a signal.
pub fn ready() -> bool {
    READY.with(Clone::clone).get()
}

/// Compile the library now, which holds the page for a moment.
pub fn warm() -> Result<()> {
    runtime().map(drop)
}

fn runtime() -> Result<Rc<Runtime>> {
    if let Some(runtime) = RUNTIME.with(|runtime| runtime.borrow().clone()) {
        return Ok(runtime);
    }
    #[cfg(target_arch = "wasm32")]
    crate::view::tell_letters()?;
    let made = Rc::new(Runtime::new(Arc::new(PageLetters))?);
    RUNTIME.with(|runtime| *runtime.borrow_mut() = Some(made.clone()));
    READY.with(Clone::clone).set(true);
    Ok(made)
}

/// The width and height of a text in points, broken into lines no wider than `wrap`.
pub fn text_size(text: &str, bold: bool, wrap: Option<f64>) -> (f64, f64) {
    let key = TextKey {
        font: FontFace::id(FONT, u8::from(bold)),
        size_milli_pt: (FONT_SIZE * 1000.0) as _,
        wrap_width_milli_pt: None,
        accelerator_index: None,
        device_scale_micros: None,
        device_em_pixels: None,
    };
    let measure = |text: &str| PageLetters.shape(&key, text).metrics;
    let line = measure("Hg");
    let height = f64::from(line.ascent + line.descent + line.line_gap);
    let (mut widest, mut lines) = (0.0f64, 0);
    for paragraph in text.split('\n') {
        let mut so_far = String::new();
        for word in paragraph.split_inclusive(' ') {
            let longer = format!("{so_far}{word}");
            if !so_far.is_empty() && wrap.is_some_and(|wrap| f64::from(measure(longer.trim_end()).advance) > wrap) {
                widest = widest.max(measure(so_far.trim_end()).advance.into());
                lines += 1;
                so_far = word.into();
            } else {
                so_far = longer;
            }
        }
        widest = widest.max(measure(&so_far).advance.into());
        lines += 1;
    }
    (widest, height * f64::from(lines))
}

/// Puts DNA Calc's procedures in place of the ones of the same names, and its other lines before them.
fn with_own_look(source: &str) -> String {
    let is_start = |line: &str| {
        let line = line.trim_start_matches("Public ").trim_start_matches("Private ");
        line.starts_with("Sub ") || line.starts_with("Function ")
    };
    let is_end = |line: &str| matches!(line.trim_end(), "End Sub" | "End Function");
    let name = |line: &str| {
        let line = line.split('(').next().unwrap_or_default();
        line.rsplit(' ').next().unwrap_or_default().to_owned()
    };
    let own: Vec<String> = OWN_THEME.lines().filter(|line| is_start(line)).map(name).collect();
    let (mut before, mut procedures, mut started, mut leaves_out) = (String::new(), String::new(), false, false);
    for line in source.lines() {
        if is_start(line) {
            started = true;
            leaves_out = own.contains(&name(line));
        }
        if !leaves_out {
            let part = if started { &mut procedures } else { &mut before };
            part.push_str(line);
            part.push('\n');
        }
        if is_end(line) {
            leaves_out = false;
        }
    }
    format!("{before}\n{OWN_THEME}\n{procedures}")
}

fn text(value: &str) -> Variant {
    Variant::from_string(value)
}
fn number(value: f64) -> Variant {
    Variant::from_f64(value)
}
fn whole(value: i32) -> Variant {
    Variant::from_i32(value)
}
fn flag(value: bool) -> Variant {
    Variant::from_bool(value)
}

impl Runtime {
    fn new(shaper: SharedShaper) -> Result<Self> {
        let mut library = calcforms_calcvba_adapter::library_modules();
        for module in &mut library {
            if module.module_kind == m::ModuleKind::Class {
                module.attributes.vb_exposed = true;
                module.attributes.vb_creatable = true;
            }
            if module.module_name == THEME {
                module.source = with_own_look(&module.source);
            }
        }
        let unit = |name: &str, module_kind, source: &str| m::ModuleUnit {
            module_name: name.into(),
            module_kind,
            attributes: m::ModuleAttributes::named(name),
            source: source.into(),
        };
        let project = |name: &str, modules, references, reference_projects| m::SymbolProjectManifest {
            project_name: name.into(),
            project_kind: m::ProjectKind::Library,
            modules,
            references,
            reference_projects,
            conditional_constants: Default::default(),
            conditional_compilation_target: Default::default(),
            codepage: None,
        };
        let own = project(
            "DnaForms",
            vec![
                unit("Watch", m::ModuleKind::Class, include_str!("../vba/Watch.cls")),
                unit("Host", m::ModuleKind::Procedural, include_str!("../vba/Host.bas")),
            ],
            vec![m::ProjectReference::Project { referenced_project_name: LIBRARY.into() }],
            vec![m::ReferencedProjectManifest {
                project_name: LIBRARY.into(),
                project_kind: m::ProjectKind::Library,
                modules: library.clone(),
                conditional_constants: Default::default(),
                conditional_compilation_target: None,
            }],
        );
        let surface = Arc::new(SurfaceFactory::with_shaper(shaper));
        let objects = Arc::new(calcvba_com::PortableComProjection::new());
        surface::register_surface(&objects, surface.clone());
        let profile = if cfg!(target_arch = "wasm32") { HalProfileId::Wasm } else { HalProfileId::Linux };
        let host = HostBuilder::new()
            .profile(profile)
            .policy(HostPolicy::native().with_wasm_runtime_class(WasmRuntimeClass::BrowserSandbox))
            .callbacks(Arc::new(Quiet))
            .portable_objects(objects)
            .build();
        let graph = [project(LIBRARY, library, vec![], vec![]), own];
        let session = Module::load_project_graph(&graph, &calcvba_symbol::CatalogTypeLibResolver)
            .map_err(|error| format!("the forms library does not compile: {error}"))?
            .with_host(host)
            .into_session(Backend::Interpreter)
            .map_err(|error| format!("the forms library does not start: {error}"))?;
        let mut calls = BTreeMap::new();
        for procedure in session.procedures().filter(|procedure| procedure.module == "Host") {
            if let Ok(bound) = session.bind_procedure(procedure) {
                calls.insert(procedure.name.clone(), bound);
            }
        }
        let made = Self { session, calls, surface, current: Cell::new(-1), next: Cell::new(0), look: Cell::default() };
        made.set_look(Look::default())?;
        Ok(made)
    }

    fn call(&self, name: &str, args: &[Variant]) -> Result<Variant> {
        let bound = self.calls.get(name).ok_or_else(|| format!("no procedure {name}"))?;
        self.session.call_bound(bound, args, u64::MAX).map_err(|error| format!("{name}: {error}"))
    }

    fn ask(&self, name: &str) -> Result<String> {
        Ok(self.call(name, &[])?.as_bstr().map(|text| text.to_string()).unwrap_or_default())
    }

    fn set_look(&self, look: Look) -> Result<()> {
        let colors = [
            look.ground, look.field, look.ink, look.pale_ink, look.line, look.accent, look.ink_on_accent, look.button,
            look.pressed_button,
        ];
        let mut list: Vec<String> = colors.iter().map(u32::to_string).collect();
        list.push(((CORNER * 10.0) as u32).to_string());
        self.look.set(look);
        self.call("Look", &[text(&list.join(","))]).map(drop)
    }
}

/// One form in the runtime.
pub(crate) struct Board {
    runtime: Rc<Runtime>,
    id: i32,
    /// The form as CalcForms has it now.
    form: Form,
    /// The number of the drawing that was taken last.
    taken: Option<u64>,
}

impl Drop for Board {
    fn drop(&mut self) {
        let _ = self.runtime.call("Forget", &[whole(self.id)]);
        self.runtime.current.set(-1);
    }
}

impl Control {
    /// Whether `other` differs only in what a control can change while it is on a form.
    fn is_same_control(&self, other: &Self) -> bool {
        (&self.id, &self.kind, self.key, self.bold, self.is_drawn()) == (&other.id, &other.kind, other.key, other.bold, other.is_drawn())
    }

    fn is_drawn(&self) -> bool {
        match self.kind {
            Kind::Hole => false,
            Kind::Group => !self.caption.is_empty(),
            _ => true,
        }
    }

    fn takes_focus(&self) -> bool {
        self.enabled && self.shown && !matches!(self.kind, Kind::Label { .. } | Kind::Group | Kind::Spin)
    }
}

impl Board {
    pub fn open(form: &Form, look: Look) -> Result<Self> {
        let runtime = runtime()?;
        let id = runtime.next.replace(runtime.next.get() + 1);
        let mut board = Self { runtime, id, form: Form::default(), taken: None };
        board.build(form, look)?;
        Ok(board)
    }

    fn build(&mut self, form: &Form, look: Look) -> Result<()> {
        if self.runtime.look.get() != look {
            self.runtime.set_look(look)?;
        }
        self.runtime.call(
            "Begin",
            &[whole(self.id), text(&form.title), number(form.width), number(form.height), whole(look.ground as i32)],
        )?;
        self.runtime.current.set(self.id);
        for control in form.controls.iter().filter(|control| control.is_drawn()) {
            let (kind, extra) = match &control.kind {
                Kind::Hole => unreachable!("a hole is not drawn"),
                Kind::Label { wrap } => ("Label", if *wrap { "wrap".to_owned() } else { String::new() }),
                Kind::Group => ("Frame", String::new()),
                Kind::Text { lines, secret, locked, most } => {
                    let words = [(*lines, "lines"), (*secret, "secret"), (*locked, "locked")];
                    let mut extra: Vec<String> = words.iter().filter(|word| word.0).map(|word| word.1.into()).collect();
                    if *most > 0 {
                        extra.push(format!("most={most}"));
                    }
                    ("TextBox", extra.join(" "))
                }
                Kind::Check => ("CheckBox", String::new()),
                Kind::Choice { group } => ("OptionButton", group.clone()),
                Kind::Button { default } => ("CommandButton", if *default { "default".into() } else { String::new() }),
                Kind::Toggle => ("ToggleButton", String::new()),
                Kind::List { columns, many, marks } => {
                    let mut extra = String::new();
                    if *many {
                        extra.push_str("many ");
                    }
                    if *marks {
                        extra.push_str("marks ");
                    }
                    if !columns.is_empty() {
                        let widths: Vec<String> = columns.iter().map(|width| format!("{width:.1} pt")).collect();
                        extra.push_str("columns=");
                        extra.push_str(&widths.join(";"));
                    }
                    ("ListBox", extra)
                }
                Kind::Drop => ("Drop", String::new()),
                Kind::Combo => ("ComboBox", String::new()),
                Kind::Spin => ("SpinButton", String::new()),
                Kind::Tabs => ("TabStrip", String::new()),
            };
            let [x, y, w, h] = placed(form, control);
            self.runtime.call(
                "Add",
                &[
                    text(kind),
                    text(&control.id),
                    text(&control.caption),
                    text(&control.key.map(String::from).unwrap_or_default()),
                    text(&extra),
                    number(x),
                    number(y),
                    number(w),
                    number(h),
                    text(FONT),
                    number(FONT_SIZE),
                    flag(control.bold),
                ],
            )?;
            self.fill(control)?;
            self.set(control)?;
            if !control.enabled {
                self.runtime.call("SetEnabled", &[text(&control.id), flag(false)])?;
            }
            if !control.shown {
                self.runtime.call("SetVisible", &[text(&control.id), flag(false)])?;
            }
        }
        self.form = form.clone();
        self.taken = None;
        self.runtime.call("Show", &[])?;
        Ok(())
    }

    /// Makes this the form that the calls act on. The drawing on the surface may be another form's.
    fn choose(&self) -> Result<()> {
        if self.runtime.current.replace(self.id) != self.id {
            self.runtime.call("Use", &[whole(self.id)])?;
            self.runtime.call("Render", &[])?;
        }
        Ok(())
    }

    fn fill(&self, control: &Control) -> Result<()> {
        if control.items.is_empty() && self.form.controls.iter().all(|old| old.id != control.id || old.items.is_empty()) {
            return Ok(());
        }
        let rows: Vec<String> = control.items.iter().map(|row| row.join("\t").replace('\n', " ")).collect();
        self.runtime.call("SetItems", &[text(&control.id), text(&rows.join("\n"))]).map(drop)
    }

    fn set(&self, control: &Control) -> Result<()> {
        let value = match (&control.kind, &control.value) {
            (Kind::Label { .. } | Kind::Group | Kind::Button { .. } | Kind::Spin | Kind::Hole, _) | (_, Value::None) => return Ok(()),
            (_, Value::Text(value)) => value.replace('\n', "\r\n"),
            (_, Value::Flag(value)) => value.map_or("", |value| if value { "1" } else { "0" }).to_owned(),
            (Kind::Drop | Kind::Tabs | Kind::List { many: false, .. }, Value::Rows(rows)) => {
                rows.first().map_or("-1".into(), usize::to_string)
            }
            (_, Value::Rows(rows)) => rows.iter().map(usize::to_string).collect::<Vec<_>>().join(","),
        };
        self.runtime.call("SetValue", &[text(&control.id), text(&value)]).map(drop)
    }

    /// Show `form` now.
    pub fn update(&mut self, form: &Form, look: Look) -> Result<()> {
        let same = self.form.title == form.title
            && self.form.controls.len() == form.controls.len()
            && self.form.controls.iter().zip(&form.controls).all(|(old, new)| old.is_same_control(new));
        if !same || self.runtime.look.get() != look {
            let focused = self.focused().ok().flatten();
            self.build(form, look)?;
            if let Some(focused) = focused
                && form.controls.iter().any(|control| control.id == focused && control.takes_focus())
            {
                self.focus(&focused)?;
            }
            return Ok(());
        }
        if self.form == *form {
            return Ok(());
        }
        self.choose()?;
        if (self.form.width, self.form.height) != (form.width, form.height) {
            self.runtime.call("Resize", &[number(form.width), number(form.height)])?;
        }
        for new in &form.controls {
            let old = self.control(&new.id).ok_or("a control is missing")?.clone();
            if !new.is_drawn() {
                continue;
            }
            let id = || text(&new.id);
            let place = placed(form, new);
            if placed(&self.form, &old) != place {
                let [x, y, w, h] = place.map(number);
                self.runtime.call("Place", &[id(), x, y, w, h])?;
            }
            if old.caption != new.caption {
                self.runtime.call("SetCaption", &[id(), text(&new.caption)])?;
            }
            if old.items != new.items {
                self.fill(new)?;
            }
            // New rows leave no row chosen.
            if old.value != new.value || old.items != new.items {
                self.set(new)?;
            }
            if old.enabled != new.enabled {
                self.runtime.call("SetEnabled", &[id(), flag(new.enabled)])?;
            }
            if old.shown != new.shown {
                self.runtime.call("SetVisible", &[id(), flag(new.shown)])?;
            }
        }
        self.form = form.clone();
        self.runtime.call("Render", &[])?;
        Ok(())
    }

    fn control(&self, id: &str) -> Option<&Control> {
        self.form.controls.iter().find(|control| control.id == id)
    }

    pub fn focused(&self) -> Result<Option<String>> {
        self.choose()?;
        Ok(Some(self.runtime.ask("Focused")?).filter(|name| !name.is_empty()))
    }

    pub fn focus(&mut self, id: &str) -> Result<Vec<Event>> {
        self.choose()?;
        if self.control(id).is_some_and(|control| control.kind == Kind::Hole) {
            return Ok(vec![Event::EnteredHole { id: id.into(), forwards: true }]);
        }
        self.runtime.call("Focus", &[text(id)])?;
        self.take()
    }

    /// Moves the focus as Tab does. A set of options is one stop: its chosen one, else its first.
    pub fn focus_beside(&mut self, id: Option<&str>, forwards: bool) -> Result<Vec<Event>> {
        let controls = &self.form.controls;
        let group_of = |control: &Control| match &control.kind {
            Kind::Choice { group } => Some(group.clone()),
            _ => None,
        };
        let from = id.and_then(|id| controls.iter().position(|control| control.id == id));
        let own_group = from.and_then(|at| group_of(&controls[at]));
        let is_stop = |at: usize| {
            let control = &controls[at];
            let Some(group) = group_of(control) else { return control.takes_focus() };
            if !control.takes_focus() || own_group.as_ref() == Some(&group) {
                return false;
            }
            let of_group = || controls.iter().filter(|other| other.takes_focus() && group_of(other).as_ref() == Some(&group));
            let chosen = of_group().find(|other| other.value == Value::Flag(Some(true))).or_else(|| of_group().next());
            chosen.is_some_and(|chosen| chosen.id == control.id)
        };
        let count = controls.len();
        let next = (1..=count).map(|step| match (from, forwards) {
            (Some(at), true) => (at + step) % count,
            (Some(at), false) => (at + count - step) % count,
            (None, true) => step - 1,
            (None, false) => count - step,
        });
        let Some(target) = next.into_iter().find(|at| is_stop(*at)).map(|at| controls[at].clone()) else {
            return Ok(Vec::new());
        };
        if target.kind == Kind::Hole {
            return Ok(vec![Event::EnteredHole { id: target.id, forwards }]);
        }
        self.focus(&target.id)
    }

    pub fn mouse(&mut self, kind: &str, x: i32, y: i32, button: i16, shift: i16) -> Result<Vec<Event>> {
        self.choose()?;
        let args = [text(kind), whole(x), whole(y), Variant::from_i16(button), Variant::from_i16(shift)];
        self.runtime.call("Mouse", &args)?;
        self.take()
    }

    /// A key of the control with the focus. `kind` is `keydown` or `keyup`.
    pub fn key(&mut self, kind: &str, code: i16, shift: i16) -> Result<Vec<Event>> {
        const TAB: i16 = 9;
        if code == TAB && shift & 6 == 0 {
            if kind != "keydown" {
                return Ok(Vec::new());
            }
            let focused = self.focused()?;
            return self.focus_beside(focused.as_deref(), shift & 1 == 0);
        }
        self.choose()?;
        self.runtime.call("Key", &[text(kind), Variant::from_i16(code), Variant::from_i16(shift)])?;
        self.take()
    }

    pub fn character(&mut self, letter: &str) -> Result<Vec<Event>> {
        self.choose()?;
        self.runtime.call("Char", &[text(letter)])?;
        self.take()
    }

    /// The wheel over a control.
    pub fn scroll(&mut self, id: &str, rows: i32) -> Result<()> {
        self.choose()?;
        self.runtime.call("Scroll", &[text(id), whole(rows)]).map(drop)
    }

    /// The person set a value by its page element instead of the mouse or the keys, as a screen reader does.
    pub fn enter(&mut self, id: &str, value: &str) -> Result<Vec<Event>> {
        let Some(at) = self.form.controls.iter().position(|control| control.id == id) else { return Ok(Vec::new()) };
        let control = &self.form.controls[at];
        let value = match control.kind {
            Kind::Text { .. } | Kind::Combo => Value::Text(value.into()),
            _ => Value::Rows(value.split(',').filter_map(|row| row.parse().ok()).collect()),
        };
        if !control.enabled || control.value == value {
            return Ok(Vec::new());
        }
        self.choose()?;
        self.form.controls[at].value = value.clone();
        self.set(&self.form.controls[at])?;
        self.runtime.call("Render", &[])?;
        Ok(vec![Event::Changed { id: id.into(), value }])
    }

    /// The text that Ctrl+V pastes next.
    pub fn clipboard(&mut self, value: &str) -> Result<()> {
        self.choose()?;
        self.runtime.call("Clipboard", &[text(value)]).map(drop)
    }

    /// The text that the person copied or cut since the last call.
    pub fn copied(&self) -> Result<Option<String>> {
        self.choose()?;
        Ok(Some(self.runtime.ask("Copied")?).filter(|text| !text.is_empty()))
    }

    fn take(&mut self) -> Result<Vec<Event>> {
        let mut events = Vec::new();
        for line in self.runtime.ask("TakeChanges")?.lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(id), Some(what), Some(value)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let rows = || value.split(',').filter_map(|row| row.parse().ok()).collect::<Vec<usize>>();
            let changed = match what {
                "press" => {
                    events.push(Event::Pressed { id: id.into() });
                    continue;
                }
                "step" => {
                    events.push(Event::Stepped { id: id.into(), up: value == "1" });
                    continue;
                }
                "open" => {
                    events.extend(rows().first().map(|row| Event::Opened { id: id.into(), row: *row }));
                    continue;
                }
                "text" => Value::Text(value.replace('\u{1}', "\n")),
                "flag" => Value::Flag((!value.is_empty()).then_some(value == "1")),
                "rows" => Value::Rows(rows()),
                _ => continue,
            };
            let Some(at) = self.form.controls.iter().position(|control| control.id == id) else { continue };
            if let Kind::Choice { group } = self.form.controls[at].kind.clone() {
                for other in &mut self.form.controls {
                    if matches!(&other.kind, Kind::Choice { group: of } if *of == group) {
                        other.value = Value::Flag(Some(false));
                    }
                }
            }
            if self.form.controls[at].value == changed {
                continue;
            }
            self.form.controls[at].value = changed.clone();
            // Only the last of several changes of one control in one turn counts.
            events.retain(|event| !matches!(event, Event::Changed { id: of, .. } if of == id));
            events.push(Event::Changed { id: id.into(), value: changed });
        }
        Ok(events)
    }

    /// The drawing for the page, when it is not the one that was taken last.
    pub fn drawing(&mut self) -> Result<Option<serde_json::Value>> {
        self.choose()?;
        let Some(scene) = self.runtime.surface.snapshot()?.scene else { return Ok(None) };
        if self.taken.replace(scene.frame_hash) == Some(scene.frame_hash) {
            return Ok(None);
        }
        Ok(Some(serde_json::json!({
            "width": self.form.width, "height": self.form.height, "steps": calc_form_drawing::steps(&scene),
        })))
    }

    /// The controls for the page's own elements, which screen readers and tests read. Places are within the
    /// parent's.
    pub fn described(&self) -> Result<serde_json::Value> {
        let focused = self.focused()?;
        let caret = calc_form_drawing::controls(&self.runtime.ask("Described")?)?;
        let caret = caret.as_array().and_then(|list| list.iter().find(|entry| entry["focused"] == true && entry["name"] != ""));
        let mut label = String::new();
        let mut list = Vec::new();
        for control in &self.form.controls {
            let mut entry = serde_json::json!({
                "name": control.id, "kind": kind_word(&control.kind), "parent": control.parent, "caption": control.caption,
                "place": [control.place.x, control.place.y, control.place.w, control.place.h], "tip": control.tip,
                "enabled": control.enabled, "shown": control.shown, "marks": control.marks,
                "focused": focused.as_deref() == Some(&control.id),
            });
            match &control.kind {
                Kind::Label { .. } => label.clone_from(&control.caption),
                Kind::Choice { group } => entry["group"] = group.as_str().into(),
                Kind::Text { lines, secret, .. } => {
                    entry["lines"] = (*lines).into();
                    entry["secret"] = (*secret).into();
                }
                Kind::List { many, .. } => entry["many"] = (*many).into(),
                _ => {}
            }
            if !matches!(control.kind, Kind::Label { .. }) {
                entry["label"] = if control.caption.is_empty() { std::mem::take(&mut label) } else { control.caption.clone() }.into();
            }
            match &control.value {
                Value::None => {}
                Value::Text(value) => entry["value"] = value.as_str().into(),
                Value::Flag(value) => entry["value"] = (*value).into(),
                Value::Rows(rows) => entry["value"] = rows.clone().into(),
            }
            if !control.items.is_empty() {
                let row = |(at, texts): (usize, &Vec<String>)| {
                    let name = control.names.get(at).or(texts.first()).cloned().unwrap_or_default();
                    serde_json::json!([name, texts.join(" ")])
                };
                entry["rows"] = control.items.iter().enumerate().map(row).collect::<Vec<_>>().into();
            }
            if control.kind == Kind::Tabs {
                let widths = control.items.iter().map(|row| text_size(&row.join(" "), control.bold, None).0 + TAB_PADDING);
                entry["widths"] = widths.collect::<Vec<_>>().into();
            }
            if let Some(caret) = caret.filter(|caret| caret["name"] == control.id.as_str()) {
                entry["start"] = caret["start"].clone();
                entry["length"] = caret["length"].clone();
            }
            list.push(entry);
        }
        Ok(list.into())
    }
}

/// What CalcForms' tab strip adds to the width of each tab's text.
const TAB_PADDING: f64 = 9.0;

fn kind_word(kind: &Kind) -> &'static str {
    match kind {
        Kind::Label { .. } => "label",
        Kind::Group => "group",
        Kind::Text { .. } => "text",
        Kind::Check => "check",
        Kind::Choice { .. } => "choice",
        Kind::Button { .. } => "button",
        Kind::Toggle => "toggle",
        Kind::List { .. } => "list",
        Kind::Drop => "drop",
        Kind::Combo => "combo",
        Kind::Spin => "spin",
        Kind::Tabs => "tabs",
        Kind::Hole => "hole",
    }
}

/// A control's place on the form: left, top, width, height.
pub(crate) fn placed(form: &Form, control: &Control) -> [f64; 4] {
    let mut at = [control.place.x, control.place.y, control.place.w, control.place.h];
    let mut parent = control.parent.as_deref();
    while let Some(group) = parent.and_then(|id| form.controls.iter().find(|group| group.id == id && group.id != control.id)) {
        at[0] += group.place.x;
        at[1] += group.place.y;
        parent = group.parent.as_deref();
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Place;

    fn control(id: &str, kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Control {
        Control { caption: id.into(), ..Control::new(id, kind, Place { x, y, w, h }) }
    }

    fn sample() -> Form {
        let choice = |id: &str, y: f64, on: bool| Control {
            parent: Some("kind".into()),
            value: Value::Flag(Some(on)),
            ..control(id, Kind::Choice { group: "kind".into() }, 6.0, y, 70.0, 15.0)
        };
        let rows = |rows: &[&str]| rows.iter().map(|row| row.split('|').map(String::from).collect()).collect();
        Form {
            title: "Sample".into(),
            width: 300.0,
            height: 260.0,
            controls: vec![
                Control { items: rows(&["One", "Two"]), value: Value::Rows(vec![0]), ..control("tabs", Kind::Tabs, 0.0, 0.0, 300.0, 18.0) },
                control("kind", Kind::Group, 9.0, 24.0, 82.0, 60.0),
                choice("kind=a", 12.0, true),
                choice("kind=b", 30.0, false),
                control("label", Kind::Label { wrap: false }, 9.0, 92.0, 50.0, 14.0),
                Control {
                    value: Value::Text("abc".into()),
                    marks: vec![("data-field".into(), "text".into())],
                    ..control("text", Kind::Text { lines: false, secret: false, locked: false, most: 0 }, 60.0, 90.0, 80.0, 18.0)
                },
                control("spin", Kind::Spin, 140.0, 90.0, 12.0, 18.0),
                Control { value: Value::Flag(Some(false)), ..control("check", Kind::Check, 9.0, 112.0, 90.0, 15.0) },
                Control {
                    items: rows(&["r1|x", "r2|y", "r3|z"]),
                    value: Value::Rows(vec![1]),
                    ..control("list", Kind::List { columns: vec![40.0, 40.0], many: false, marks: false }, 9.0, 130.0, 100.0, 50.0)
                },
                control("hole", Kind::Hole, 120.0, 130.0, 50.0, 50.0),
                Control {
                    items: rows(&["red", "green"]),
                    value: Value::Rows(vec![1]),
                    ..control("drop", Kind::Drop, 9.0, 190.0, 90.0, 18.0)
                },
                Control { shown: false, ..control("unseen", Kind::Check, 200.0, 190.0, 90.0, 15.0) },
                control("ok", Kind::Button { default: true }, 160.0, 220.0, 60.0, 20.0),
            ],
        }
    }

    fn click(board: &mut Board, id: &str) -> Vec<Event> {
        let [x, y, w, h] = placed(&board.form, board.control(id).unwrap());
        let (x, y) = ((x + w.min(20.0) / 2.0) as i32, (y + h / 2.0) as i32);
        let mut events = board.mouse("mousedown", x, y, 1, 0).unwrap();
        events.extend(board.mouse("mouseup", x, y, 1, 0).unwrap());
        events
    }

    #[test]
    fn a_form_shows_its_data_and_reports_what_the_person_did() {
        let look = Look::default();
        let mut form = sample();
        let mut board = Board::open(&form, look).unwrap();
        assert!(board.drawing().unwrap().is_some());
        assert!(board.drawing().unwrap().is_none(), "nothing changed");
        let listed = board.described().unwrap();
        let field = listed.as_array().unwrap().iter().find(|entry| entry["name"] == "text").unwrap();
        assert_eq!((&field["value"], &field["marks"][0][1]), (&"abc".into(), &"text".into()));

        assert_eq!(click(&mut board, "ok"), [Event::Pressed { id: "ok".into() }]);
        assert_eq!(click(&mut board, "check"), [Event::Changed { id: "check".into(), value: Value::Flag(Some(true)) }]);
        assert_eq!(click(&mut board, "kind=b"), [Event::Changed { id: "kind=b".into(), value: Value::Flag(Some(true)) }]);
        assert_eq!(board.control("kind=a").unwrap().value, Value::Flag(Some(false)));

        // Tab: from the options to the text field, past the label; then typing.
        assert_eq!(board.key("keydown", 9, 0).unwrap(), []);
        assert_eq!(board.focused().unwrap().as_deref(), Some("text"));
        board.key("keydown", 35, 0).unwrap();
        assert_eq!(board.character("d").unwrap(), [Event::Changed { id: "text".into(), value: Value::Text("abcd".into()) }]);
        // The spin arrows take no focus; after the list comes the hole.
        board.focus("list").unwrap();
        assert_eq!(board.key("keydown", 40, 0).unwrap(), [Event::Changed { id: "list".into(), value: Value::Rows(vec![2]) }]);
        assert_eq!(board.key("keydown", 9, 0).unwrap(), [Event::EnteredHole { id: "hole".into(), forwards: true }]);
        board.focus_beside(Some("hole"), true).unwrap();
        assert_eq!(board.focused().unwrap().as_deref(), Some("drop"));
        assert_eq!(board.key("keydown", 38, 0).unwrap(), [Event::Changed { id: "drop".into(), value: Value::Rows(vec![0]) }]);

        // The owner's answer: a value of its own, a grey field and one more row.
        form = board.form.clone();
        for control in &mut form.controls {
            match control.id.as_str() {
                "text" => control.value = Value::Text("owner".into()),
                "check" => control.enabled = false,
                "list" => control.items.push(vec!["r4".into(), "w".into()]),
                "unseen" => control.shown = true,
                _ => {}
            }
        }
        board.update(&form, look).unwrap();
        assert!(board.drawing().unwrap().is_some());
        let listed = board.described().unwrap().to_string();
        assert!(listed.contains("owner") && listed.contains("r4 w"), "{listed}");
        assert_eq!(click(&mut board, "check"), []);

        // A second form beside it, and back.
        let mut other = Board::open(&sample(), look).unwrap();
        assert_eq!(click(&mut other, "ok"), [Event::Pressed { id: "ok".into() }]);
        drop(other);
        board.focus("text").unwrap();
        assert_eq!(board.focused().unwrap().as_deref(), Some("text"));
    }

    #[test]
    fn each_procedure_of_the_own_look_takes_the_place_of_one_in_the_library() {
        let library = calcforms_calcvba_adapter::library_modules();
        let theme = library.iter().find(|module| module.module_name == THEME).unwrap();
        let source = with_own_look(&theme.source);
        for name in ["OxThemeFaceColor(", "OxThemePaintControlFrame(", "PaintBevel("] {
            let starts = source.lines().filter(|line| line.contains(&format!(" {name}")) && !line.contains('='));
            let starts = starts.filter(|line| line.contains("Sub ") || line.contains("Function "));
            assert_eq!(starts.count(), 1, "{name}");
        }
    }

    #[test]
    fn a_long_text_breaks_into_lines() {
        let (width, height) = text_size("one two three", false, None);
        let (narrow, higher) = text_size("one two three", false, Some(width / 2.0));
        assert!(narrow <= width / 2.0 && higher > height * 1.5);
    }
}
