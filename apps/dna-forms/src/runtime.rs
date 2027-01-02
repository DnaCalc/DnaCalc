//! CalcForms' library and DNA Calc's few procedures over it, compiled once for the page.
//!
//! [`Board`] is one form in it. It holds the [`Form`] as CalcForms has it, so that the next one
//! costs only its differences.

use crate::form::{Arrow, Captions, Choose, Control, Event, FONT, FONT_SIZE, Form, Kind, Look, MenuRow, Pick, SheetTab, TreeRow, Value};
use calc_form_drawing::PageLetters;
use calcforms_calcvba_adapter::surface::{self, SharedShaper, SurfaceFactory};
use calcforms_pal::picture::Picture;
use calcforms_pal::scene::{FontFace, Scene, TextKey};
use calcvba_hal::adapters::builder::HostBuilder;
use calcvba_hal::callbacks::HostCallbacks;
use calcvba_hal::model::{HalProfileId, HostPolicy, WasmRuntimeClass};
use calcvba_host::{Backend, BoundProcedure, Module, OwnedSession};
use calcvba_runtime::Variant;
#[cfg(feature = "page")]
use leptos::prelude::{ArcRwSignal, Get, Set};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// After this many steps, minutes of work, a call of the forms library fails rather than hold the page for good.
const MOST_STEPS: u64 = 10_000_000_000;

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
    static SHAPER: RefCell<SharedShaper> = RefCell::new(Arc::new(PageLetters));
    #[cfg(feature = "page")]
    static READY: ArcRwSignal<bool> = ArcRwSignal::new(false);
    #[cfg(feature = "page")]
    static LETTERS: ArcRwSignal<u32> = ArcRwSignal::new(0);
}

/// Measure text with `shaper` in place of the page's letters. For a program that draws forms in windows of its own,
/// before its first form on this thread.
pub fn use_shaper(shaper: SharedShaper) {
    SHAPER.with(|used| *used.borrow_mut() = shaper);
}

fn shaper() -> SharedShaper {
    SHAPER.with(|used| used.borrow().clone())
}

/// Whether the library is compiled, so that a form opens at once. Tracked like a signal.
#[cfg(feature = "page")]
pub fn ready() -> bool {
    READY.with(Clone::clone).get()
}

/// The page writes our windows with other letters from now on: what was placed by the size of its text is placed anew.
#[cfg(all(target_arch = "wasm32", feature = "page"))]
pub(crate) fn letters_changed() {
    use leptos::prelude::Update as _;
    LETTERS.with(|letters| letters.update(|letters| *letters += 1));
}

/// A number that changes with the page's letters. Tracked like a signal.
#[cfg(feature = "page")]
pub(crate) fn letters() -> u32 {
    use leptos::prelude::GetUntracked as _;
    LETTERS.with(|letters| if leptos::reactive::graph::Observer::get().is_some() { letters.get() } else { letters.get_untracked() })
}

/// Compile the library now, which holds the page for a moment.
pub fn warm() -> Result<()> {
    runtime().map(drop)
}

/// Compile the library soon after the page has shown itself, so that the first form opens at once.
#[cfg(feature = "page")]
pub fn warm_soon() {
    leptos::prelude::set_timeout(
        || {
            // One form that no one sees: the browser then has the code of the usual controls ready too.
            let text = Kind::Text { lines: false, secret: false, locked: false, most: 0 };
            let kinds = [Kind::Label { wrap: false }, text, Kind::Check, Kind::Drop, Kind::Button { default: true }];
            let controls = kinds.into_iter().enumerate().map(|(at, kind)| {
                let place = crate::Place { x: 6.0, y: 24.0 * at as f64, w: 60.0, h: 18.0 };
                Control { caption: "Text".into(), ..Control::new(format!("c{at}"), kind, place) }
            });
            let form = Form { title: String::new(), width: 100.0, height: 140.0, controls: controls.collect() };
            let _ = Board::open(&form, Look::default()).and_then(|mut board| board.drawing());
        },
        std::time::Duration::from_millis(1500),
    );
}

fn runtime() -> Result<Rc<Runtime>> {
    if let Some(runtime) = RUNTIME.with(|runtime| runtime.borrow().clone()) {
        return Ok(runtime);
    }
    #[cfg(all(target_arch = "wasm32", feature = "page"))]
    crate::view::tell_letters()?;
    let made = Rc::new(Runtime::new(shaper())?);
    RUNTIME.with(|runtime| *runtime.borrow_mut() = Some(made.clone()));
    #[cfg(feature = "page")]
    READY.with(Clone::clone).set(true);
    Ok(made)
}

/// What a label of several lines needs below them: it begins 0.75 points down (`OxControlPaint.bas`), and a page
/// may draw its last line a pixel lower.
const BELOW_LINES: f64 = 1.5;

/// The width and height of a text in points, broken into lines no wider than `wrap`. A label this large shows all of it.
pub fn text_size(text: &str, bold: bool, wrap: Option<f64>) -> (f64, f64) {
    #[cfg(feature = "page")]
    letters();
    let key = TextKey {
        font: FontFace::id(FONT, u8::from(bold)),
        size_milli_pt: (FONT_SIZE * 1000.0) as _,
        wrap_width_milli_pt: None,
        accelerator_index: None,
        device_scale_micros: None,
        device_em_pixels: None,
    };
    let letters = shaper();
    let measure = |text: &str| letters.shape(&key, text).metrics;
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
    (widest, height * f64::from(lines) + if lines > 1 { BELOW_LINES } else { 0. })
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
/// A color as VBA's properties have it, with red in the last byte.
fn red_last(color: u32) -> i32 {
    (color.swap_bytes() >> 8) as i32
}
fn arrow_code(arrow: Arrow) -> i32 {
    match arrow {
        Arrow::None => 0,
        Arrow::Whole => 1,
        Arrow::Split => 2,
    }
}
fn flag(value: bool) -> Variant {
    Variant::from_bool(value)
}

impl Runtime {
    fn new(shaper: SharedShaper) -> Result<Self> {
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
        // Compiled by the build, with the libraries.
        let session = Module::from_image(include_bytes!(concat!(env!("OUT_DIR"), "/forms.image")))
            .map_err(|error| format!("DNA Calc's forms are not readable: {error}"))?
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
        self.session.call_bound(bound, args, MOST_STEPS).map_err(|error| format!("{name}: {error}"))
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
        list.push(look.corner.to_string());
        list.extend(look.edges.iter().map(i32::to_string));
        self.look.set(look);
        self.call("Look", &[text(&list.join(","))]).map(drop)
    }
}

/// One form in the runtime.
pub struct Board {
    runtime: Rc<Runtime>,
    id: i32,
    look: Look,
    /// The form as CalcForms has it now.
    pub(crate) form: Form,
    /// The number of the drawing that was taken last.
    taken: Option<String>,
    /// The pictures that the page has.
    sent: BTreeSet<u64>,
}

impl Drop for Board {
    fn drop(&mut self) {
        // No VBA while a panic unwinds: a second one would end the program.
        if std::thread::panicking() {
            return;
        }
        let _ = self.runtime.call("Forget", &[whole(self.id)]);
        // `Forget` leaves no form current, also when that was another one.
        self.runtime.current.set(-1);
    }
}

impl Control {
    /// Whether `other` differs only in what a control can change while it is on a form.
    fn is_same_control(&self, other: &Self) -> bool {
        let same_kind = self.kind == other.kind
            || matches!((&self.kind, &other.kind), (
                Kind::List { columns, choose, marks },
                Kind::List { columns: others, choose: chooses, marks: marked },
            ) if columns.len() == others.len() && choose == chooses && marks == marked)
            || matches!((&self.kind, &other.kind), (Kind::RibbonButton { .. }, Kind::RibbonButton { .. }) | (Kind::Reference { .. }, Kind::Reference { .. }) | (Kind::SheetTabs { .. }, Kind::SheetTabs { .. }));
        let fixed = |own: &Self| (own.key, own.underlined, own.bold, own.close, own.is_drawn());
        same_kind && self.id == other.id && self.font == other.font && fixed(self) == fixed(other)
    }

    fn is_drawn(&self) -> bool {
        match self.kind {
            Kind::Group => !self.caption.is_empty(),
            _ => true,
        }
    }

    fn takes_focus(&self) -> bool {
        self.enabled && self.shown && !matches!(self.kind, Kind::Label { .. } | Kind::Group | Kind::Spin | Kind::RibbonGroup)
    }
}

impl Board {
    pub fn open(form: &Form, look: Look) -> Result<Self> {
        let runtime = runtime()?;
        let id = runtime.next.replace(runtime.next.get() + 1);
        let mut board = Self { runtime, id, look, form: Form::default(), taken: None, sent: BTreeSet::new() };
        board.build(form, look)?;
        // The first control has the focus already, before anyone asks for it.
        if let Some(first) = board.focused()?
            && let Some(length) = board.control(&first).and_then(line_length)
        {
            board.focus_at(&first, (0, length))?;
        }
        Ok(board)
    }

    fn build(&mut self, form: &Form, look: Look) -> Result<()> {
        self.look = look;
        self.use_look()?;
        // The new form has nothing of the old one yet: its lists are empty and its sheet tabs stand at the start.
        self.form = Form::default();
        self.runtime.call(
            "Begin",
            &[whole(self.id), text(&form.title), number(form.width), number(form.height), whole(red_last(look.ground))],
        )?;
        self.runtime.current.set(self.id);
        for control in form.controls.iter().filter(|control| control.is_drawn()) {
            let (kind, extra) = match &control.kind {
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
                Kind::Reference { folded } => ("RefEdit", if *folded { "folded".into() } else { String::new() }),
                Kind::Check => ("CheckBox", String::new()),
                Kind::Choice { group } => ("OptionButton", group.clone()),
                Kind::Button { default } => ("CommandButton", if *default { "default".into() } else { String::new() }),
                Kind::Toggle => ("ToggleButton", String::new()),
                Kind::List { columns, choose, marks } => {
                    let mut extra = String::new();
                    match choose {
                        Choose::One => {}
                        Choose::Many => extra.push_str("many "),
                        Choose::Extended => extra.push_str("extended "),
                    }
                    if *marks {
                        extra.push_str("marks ");
                    }
                    if !columns.is_empty() {
                        extra.push_str("columns=");
                        extra.push_str(&widths(columns));
                    }
                    ("ListBox", extra)
                }
                Kind::Palette { columns, automatic, automatic_color, none, more, drop } => (
                    "ColorPalette",
                    [&columns.to_string(), automatic, &automatic_color.to_string(), none, more, &drop.to_string()]
                        .map(String::as_str)
                        .join("\t"),
                ),
                Kind::Drop => ("Drop", String::new()),
                Kind::Combo => ("ComboBox", String::new()),
                Kind::Spin => ("SpinButton", String::new()),
                Kind::Tabs => ("TabStrip", String::new()),
                Kind::RibbonButton { large, arrow } => {
                    ("RibbonButton", format!("{}{}", arrow_code(*arrow), if *large { " large" } else { "" }))
                }
                Kind::RibbonGroup => ("RibbonGroup", String::new()),
                Kind::Menu => ("MenuList", String::new()),
                Kind::Gallery { columns, width, height, captions } => {
                    let captions = match captions {
                        Captions::None => 0,
                        Captions::Over => 1,
                        Captions::Below => 2,
                    };
                    ("Gallery", format!("{columns},{width},{height},{captions}"))
                }
                Kind::Tree { checks } => ("TreeList", if *checks { "checks".into() } else { String::new() }),
                Kind::SheetTabs { .. } => ("SheetTabs", String::new()),
                Kind::Slider { least, middle, most } => ("Slider", format!("{least},{middle},{most}")),
            };
            let [x, y, w, h] = placed(form, control);
            let (font, size) = control.font.as_ref().map_or((FONT, FONT_SIZE), |(font, size)| (font.as_ref(), *size));
            self.runtime.call(
                "Add",
                &[
                    text(kind),
                    text(&control.id),
                    text(&control.caption),
                    text(&control.key.map(String::from).unwrap_or_default()),
                    // CalcForms counts the letters from 1, in UTF-16 units.
                    whole(control.underlined.map_or(0, |at| control.caption.chars().take(at).map(char::len_utf16).sum::<usize>() as i32 + 1)),
                    text(&extra),
                    number(x),
                    number(y),
                    number(w),
                    number(h),
                    text(font),
                    number(size),
                    flag(control.bold),
                    flag(control.close),
                ],
            )?;
            self.fill(control)?;
            self.set(control)?;
            self.picture(control)?;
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

    /// The forms library draws with one set of colors at a time, and another form can have others.
    fn use_look(&self) -> Result<()> {
        if self.runtime.look.get() != self.look {
            self.runtime.set_look(self.look)?;
        }
        Ok(())
    }

    /// Makes this the form that the calls act on. The drawing on the surface can still be another form's.
    fn choose(&self) -> Result<()> {
        self.use_look()?;
        if self.runtime.current.replace(self.id) != self.id {
            self.runtime.call("Use", &[whole(self.id)])?;
        }
        Ok(())
    }

    fn fill(&self, control: &Control) -> Result<()> {
        if control.kind == Kind::Menu {
            let rows: Vec<String> = control.menu.iter().map(|row| self.menu_line(row)).collect();
            return self.runtime.call("SetMenu", &[text(&control.id), text(&rows.join("\n"))]).map(drop);
        }
        if matches!(control.kind, Kind::Gallery { .. }) {
            let rows: Vec<String> = control.menu.iter().map(|row| self.gallery_line(row)).collect();
            return self.runtime.call("SetGallery", &[text(&control.id), text(&rows.join("\n"))]).map(drop);
        }
        if matches!(control.kind, Kind::Tree { .. }) {
            // The mark stays on its row, which can have another number now.
            let marked = match self.control(&control.id) {
                Some(old) if !old.tree.is_empty() => self.menu_state(&control.id)?.0.and_then(|at| old.tree.get(at)),
                _ => None,
            };
            let marked = marked.and_then(|marked| control.tree.iter().position(|row| row.id == marked.id));
            // The rows that no closed one can hide, often thousands at the end, go at once.
            let shown = control.tree.iter().rposition(|row| !row.open && !row.more).map_or(0, |last| {
                let level = control.tree[last].level;
                last + 1 + control.tree[last + 1..].iter().take_while(|row| row.level > level).count()
            });
            let (rows, shown) = control.tree.split_at(shown);
            let rows: Vec<String> = rows.iter().map(|row| tree_line(row, &tree_words(row))).collect();
            let mut list = String::new();
            for row in shown {
                if !list.is_empty() {
                    list.push('\n');
                }
                let line = tree_line(row, &tree_words(row));
                let (level, line) = line.split_once('\t').unwrap_or_default();
                list.push_str(line);
                if level != "0" {
                    list.extend(["\t", level]);
                }
            }
            let marked = marked.map_or(-1, |row| row as i32);
            return self.runtime.call("SetTree", &[text(&control.id), text(&rows.join("\n")), text(&list), whole(marked)]).map(drop);
        }
        if let Kind::SheetTabs { add, moves } = control.kind {
            let active = |control: &Control| match &control.value {
                Value::Rows(rows) => rows.first().copied().filter(|row| *row < control.sheets.len()),
                _ => None,
            };
            let name = |control: &Control| active(control).map(|at| control.sheets[at].id.clone());
            let seek = self.control(&control.id).is_none_or(|old| name(old) != name(control));
            let rows: Vec<String> = control.sheets.iter().map(sheet_line).collect();
            let add = add.map_or(0, |on| if on { 2 } else { 1 });
            let active = active(control).map_or(-1, |at| at as i32);
            let args = [text(&control.id), text(&rows.join("\n")), whole(active), whole(add), flag(moves), flag(seek)];
            return self.runtime.call("SetSheets", &args).map(drop);
        }
        if control.items.is_empty() && self.form.controls.iter().all(|old| old.id != control.id || old.items.is_empty()) {
            return Ok(());
        }
        let clean = |row: &[String], between: &str| row.join(between).replace('\n', " ");
        let rows: Vec<String> = if matches!(control.kind, Kind::Palette { .. }) {
            // One line for each heading, with the colors under it.
            let mut sections: Vec<String> = Vec::new();
            for row in &control.items {
                if row.len() < 2 {
                    sections.push(clean(row, ""));
                    continue;
                }
                if sections.is_empty() {
                    sections.push(String::new());
                }
                let section = sections.last_mut().expect("there is one");
                section.push('\t');
                section.push_str(&clean(row, " "));
            }
            sections
        } else {
            control.items.iter().map(|row| clean(row, "\t")).collect()
        };
        self.runtime.call("SetItems", &[text(&control.id), text(&rows.join("\n"))]).map(drop)
    }

    fn picture(&self, control: &Control) -> Result<()> {
        let Some(source) = &control.picture else { return Ok(()) };
        self.runtime.call("SetPicture", &[text(&control.id), text(&self.kept(source))]).map(drop)
    }

    /// The text that names an SVG picture in CalcForms.
    fn kept(&self, source: &str) -> String {
        // The control scales it to its own size. An SVG file by itself has no text color to take over.
        let source = source.replace("currentColor", &format!("#{:06X}", self.runtime.look.get().ink));
        // The file says its size in pixels.
        let side = |name: &str| {
            let said = source.split_once(&format!(" {name}=\""))?.1.split_once('"')?.0;
            said.parse::<f32>().ok().filter(|pixels| *pixels > 0.0 && pixels.is_finite()).map(|pixels| pixels * 0.75)
        };
        Picture::keep_svg(&source, side("width").unwrap_or(24.0), side("height").unwrap_or(24.0)).1.text()
    }

    /// A row for `SetMenu` of Host.bas.
    fn menu_line(&self, row: &MenuRow) -> String {
        let clean = |text: &str| text.replace(['\n', '\t'], " ");
        let item = match row {
            MenuRow::Line => return "-".into(),
            MenuRow::Heading(caption) => return format!("h\t{}", clean(caption)),
            MenuRow::Item(item) | MenuRow::Picture(item) => item,
        };
        // CalcForms has the access key after an &, and && for an & itself.
        let same = |letter: char| item.key.is_some_and(|key| key.to_lowercase().eq(letter.to_lowercase()));
        let access = item.caption.chars().position(same);
        let mut caption = String::new();
        for (at, letter) in clean(&item.caption).chars().enumerate() {
            if letter == '&' || access == Some(at) {
                caption.push('&');
            }
            caption.push(letter);
        }
        let words = [(!item.enabled, 'd'), (item.checked, 'c'), (item.submenu.is_some(), 's'), (item.submenu == Some(true), 'o')];
        let words: String = words.iter().filter(|word| word.0).map(|word| word.1).collect();
        let picture = item.picture.as_ref().map(|source| self.kept(source)).unwrap_or_default();
        format!("r\t{}\t{caption}\t{}\t{words}\t{picture}", item.id, clean(&item.shortcut))
    }

    /// A row for `SetGallery` of Host.bas.
    fn gallery_line(&self, row: &MenuRow) -> String {
        let clean = |text: &str| text.replace(['\n', '\t'], " ");
        let (letter, item) = match row {
            MenuRow::Line => return "-".into(),
            MenuRow::Heading(caption) => return format!("h\t{}", clean(caption)),
            MenuRow::Item(item) => ('r', item),
            MenuRow::Picture(item) => ('p', item),
        };
        let picture = item.picture.as_ref().map(|source| self.kept(source)).unwrap_or_default();
        let current = if item.checked { "c" } else { "" };
        let tip = item.marks.iter().find(|mark| mark.0 == "title").map_or("", |mark| mark.1.as_str());
        format!("{letter}\t{}\t{}\t{current}\t{picture}\t{}", item.id, clean(&item.caption), clean(tip))
    }

    fn set(&self, control: &Control) -> Result<()> {
        if matches!(control.kind, Kind::SheetTabs { .. }) {
            return Ok(());
        }
        if let (Kind::Slider { .. }, Value::Number(value)) = (&control.kind, &control.value) {
            return self.runtime.call("SetNumber", &[text(&control.id), number(*value)]).map(drop);
        }
        if matches!(control.kind, Kind::Menu | Kind::Gallery { .. } | Kind::Tree { .. }) {
            let Value::Rows(rows) = &control.value else { return Ok(()) };
            let row = rows.first().filter(|row| **row < control.menu.len().max(control.tree.len())).map_or(-1, |row| *row as i32);
            return self.runtime.call("MarkRow", &[text(&control.id), whole(row)]).map(drop);
        }
        let value = match (&control.kind, &control.value) {
            (Kind::Label { .. } | Kind::Group | Kind::Button { .. } | Kind::Spin | Kind::RibbonGroup, _) | (_, Value::None | Value::Number(_)) => return Ok(()),
            (_, Value::Text(value)) => value.replace('\n', "\r\n"),
            (_, Value::Flag(value)) => value.map_or("", |value| if value { "1" } else { "0" }).to_owned(),
            (Kind::Drop | Kind::Tabs | Kind::List { choose: Choose::One, .. }, Value::Rows(rows)) => {
                rows.first().map_or("-1".into(), usize::to_string)
            }
            (_, Value::Color(pick)) => match pick {
                Pick::Nothing => -1,
                Pick::Automatic => -2,
                Pick::NoColor => -3,
                Pick::Color(at) => *at as i64,
            }
            .to_string(),
            (_, Value::Rows(rows)) => rows.iter().map(usize::to_string).collect::<Vec<_>>().join(","),
            (_, Value::Face(face)) => {
                let is = |yes: bool| if yes { "1" } else { "0" };
                format!("{},{},{}", is(face.on == Some(true)), is(face.open), face.mark.map_or(-1, i64::from))
            }
        };
        self.runtime.call("SetValue", &[text(&control.id), text(&value)]).map(drop)
    }

    /// Show `form` now.
    pub fn update(&mut self, form: &Form, look: Look) -> Result<()> {
        let same = self.form.title == form.title
            && self.form.controls.len() == form.controls.len()
            && self.form.controls.iter().zip(&form.controls).all(|(old, new)| old.is_same_control(new));
        if !same || self.look != look {
            let focused = self.focused().ok().flatten();
            let selection = self.selection().ok().flatten();
            self.build(form, look)?;
            let Some(focused) = focused else { return self.leave().map(drop) };
            if form.controls.iter().any(|control| control.id == focused && control.takes_focus()) {
                // The person goes on typing where they were.
                self.focus_at(&focused, selection.unwrap_or((0, -1)))?;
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
            if let (Kind::RibbonButton { large, arrow }, true) = (&new.kind, old.kind != new.kind) {
                self.runtime.call("SetFace", &[id(), flag(*large), whole(arrow_code(*arrow))])?;
            }
            if let (Kind::Reference { folded }, true) = (&new.kind, old.kind != new.kind) {
                self.runtime.call("SetFolded", &[id(), flag(*folded)])?;
            }
            if let (Kind::List { columns, .. }, true) = (&new.kind, old.kind != new.kind) {
                self.runtime.call("SetColumns", &[id(), text(&widths(columns))])?;
            }
            let place = placed(form, new);
            if placed(&self.form, &old) != place {
                let [x, y, w, h] = place.map(number);
                self.runtime.call("Place", &[id(), x, y, w, h])?;
            }
            if old.caption != new.caption {
                self.runtime.call("SetCaption", &[id(), text(&new.caption)])?;
            }
            let sheets = matches!(new.kind, Kind::SheetTabs { .. }) && (&old.sheets, &old.kind, &old.value) != (&new.sheets, &new.kind, &new.value);
            if old.items != new.items || sheets {
                self.fill(new)?;
            }
            let other_rows = old.tree.len() != new.tree.len()
                || old.tree.iter().zip(&new.tree).any(|(old, new)| {
                    (&old.id, old.level, &old.text, &old.detail, old.enabled) != (&new.id, new.level, &new.text, &new.detail, new.enabled)
                });
            if other_rows {
                self.fill(new)?;
            } else if old.tree != new.tree {
                let changed = old.tree.iter().zip(&new.tree).map(|(old, new)| (tree_words(old), tree_words(new))).enumerate();
                let changed: Vec<String> = changed.filter(|(_, (old, new))| old != new).map(|(at, (_, new))| format!("{at}\t{new}")).collect();
                if changed.len() > 200 {
                    // To give all rows again is faster than to go through these.
                    self.fill(new)?;
                } else if !changed.is_empty() {
                    self.runtime.call("ChangeTree", &[id(), text(&changed.join("\n"))])?;
                }
            }
            if old.menu != new.menu {
                if new.kind == Kind::Menu && with_closed(&old.menu) == with_closed(&new.menu) {
                    let open = new.menu.iter().position(is_open).map_or(-1, |row| row as i32);
                    self.runtime.call("OpenSubmenu", &[id(), whole(open)])?;
                } else {
                    self.fill(new)?;
                }
            }
            // New rows leave no row chosen.
            if old.value != new.value || old.items != new.items || other_rows {
                // A text that is chosen as a whole stays so: the person is about to replace it.
                let whole = line_length(new).is_some() && self.focused()?.as_deref() == Some(&new.id)
                    && self.selection()? == line_length(&old).map(|length| (0, length));
                self.set(new)?;
                if let Some(length) = line_length(new).filter(|_| whole) {
                    self.focus_at(&new.id, (0, length))?;
                }
            }
            if old.picture != new.picture {
                self.picture(new)?;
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

    /// Whether the control with the focus has its list open, which then takes the keys.
    pub fn list_open(&self) -> Result<bool> {
        self.choose()?;
        Ok(!self.runtime.ask("ListOpen")?.is_empty())
    }

    /// No control has the focus until one gets it again.
    pub fn leave(&mut self) -> Result<Vec<Event>> {
        self.choose()?;
        self.runtime.call("Leave", &[])?;
        self.take()
    }

    /// The next drawing is one for a page that has none of this form's yet.
    pub fn show_anew(&mut self) {
        self.taken = None;
        self.sent.clear();
    }

    /// A text field that gets the focus has its whole text chosen, so that typing replaces it.
    pub fn focus(&mut self, id: &str) -> Result<Vec<Event>> {
        self.focus_at(id, (0, -1))
    }

    /// The same for a text field, with all of its text chosen also when it had the focus already.
    pub fn choose_text(&mut self, id: &str) -> Result<Vec<Event>> {
        let length = self.form.controls.iter().find(|control| control.id == id).and_then(line_length);
        self.focus_at(id, (0, length.unwrap_or(-1)))
    }

    /// A text field has the focus, and its insertion point stands after this many UTF-16 units.
    pub fn put_caret(&mut self, id: &str, after: u32) -> Result<Vec<Event>> {
        self.focus_at(id, (after as i32, 0))
    }

    /// Where the insertion point of the text field with the focus is, and how much of the text is chosen.
    fn selection(&self) -> Result<Option<(i32, i32)>> {
        let listed = calc_form_drawing::controls(&self.runtime.ask("Described")?)?;
        let focused = listed.as_array().and_then(|list| list.iter().find(|entry| entry["focused"] == true && entry["name"] != ""));
        Ok(focused.and_then(|entry| Some((entry["start"].as_i64()? as i32, entry["length"].as_i64()? as i32))))
    }

    fn focus_at(&mut self, id: &str, (start, length): (i32, i32)) -> Result<Vec<Event>> {
        self.choose()?;
        self.runtime.call("Focus", &[text(id), whole(start), whole(length)])?;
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
            let Some(group) = group_of(control) else { return control.takes_focus() && control.tab_stop };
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
        const ENTER: i16 = 13;
        const SPACE: i16 = 32;
        // CalcForms' own Enter always presses the default button, and Space no button. In a dialog of Windows both
        // press the button that has the focus.
        if matches!(code, ENTER | SPACE) && shift & 7 == 0
            && let Some(id) = self.focused()?
            && let Some(control) = self.form.controls.iter().find(|control| control.id == id && control.enabled)
        {
            match control.kind {
                Kind::Button { .. } => return Ok(if kind == "keydown" { vec![Event::Pressed { id }] } else { Vec::new() }),
                Kind::Toggle if code == ENTER => return self.key(kind, SPACE, shift),
                _ => {}
            }
        }
        if code == TAB && shift & 6 == 0 {
            if kind != "keydown" {
                return Ok(Vec::new());
            }
            let focused = self.focused()?;
            return self.focus_beside(focused.as_deref(), shift & 1 == 0);
        }
        let step = match code {
            37 | 38 => Some(false),
            39 | 40 => Some(true),
            _ => None,
        };
        if let Some(forwards) = step.filter(|_| shift & 7 == 0)
            && let Some(at) = self.focused()?.and_then(|id| self.form.controls.iter().position(|control| control.id == id))
            && let Kind::Choice { group } = self.form.controls[at].kind.clone()
        {
            return if kind == "keydown" { self.choose_beside(at, &group, forwards) } else { Ok(Vec::new()) };
        }
        self.choose()?;
        self.runtime.call("Key", &[text(kind), Variant::from_i16(code), Variant::from_i16(shift)])?;
        self.take()
    }

    /// The arrow keys go round the options of a set and choose the one they come to.
    fn choose_beside(&mut self, at: usize, group: &str, forwards: bool) -> Result<Vec<Event>> {
        let count = self.form.controls.len();
        let next = (1..count).map(|step| if forwards { at + step } else { at + count - step } % count).find(|at| {
            let control = &self.form.controls[*at];
            control.takes_focus() && matches!(&control.kind, Kind::Choice { group: of } if of == group)
        });
        let Some(next) = next else { return Ok(Vec::new()) };
        for control in &mut self.form.controls {
            if matches!(&control.kind, Kind::Choice { group: of } if of == group) {
                control.value = Value::Flag(Some(false));
            }
        }
        let value = Value::Flag(Some(true));
        self.form.controls[next].value = value.clone();
        let id = self.form.controls[next].id.clone();
        self.choose()?;
        self.set(&self.form.controls[next])?;
        let mut events = self.focus(&id)?;
        self.runtime.call("Render", &[])?;
        events.retain(|event| !matches!(event, Event::Changed { .. }));
        events.push(Event::Changed { id, value });
        Ok(events)
    }

    pub fn character(&mut self, letter: &str) -> Result<Vec<Event>> {
        self.choose()?;
        self.runtime.call("Char", &[text(letter)])?;
        self.take()
    }

    /// The control that shows at a place of the form, in points.
    pub fn control_at(&self, x: f64, y: f64) -> Option<String> {
        let mut shown = self.form.controls.iter().rev().filter(|control| control.shown);
        let at = shown.find(|control| {
            let [left, top, width, height] = placed(&self.form, control);
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        });
        at.map(|control| control.id.clone())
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
        if matches!(control.kind, Kind::Tree { .. }) {
            let row = value.parse::<usize>().ok().and_then(|row| control.tree.get(row));
            let row = row.filter(|row| row.enabled && control.enabled);
            return Ok(row.map(|row| Event::Chosen { id: id.into(), row: row.id.clone() }).into_iter().collect());
        }
        if matches!(control.kind, Kind::Menu | Kind::Gallery { .. }) {
            let row = value.parse::<usize>().ok().and_then(|row| Some((row, item(control.menu.get(row)?)?)));
            let Some((row, item)) = row.filter(|(_, item)| item.enabled && control.enabled) else { return Ok(Vec::new()) };
            let id = id.to_owned();
            return Ok(vec![match item.submenu {
                Some(_) => Event::Submenu { top: self.menu_places(control)?[row][1], id, row: item.id.clone(), by_pointer: false },
                None => Event::Chosen { id, row: item.id.clone() },
            }]);
        }
        let value = match control.kind {
            Kind::Text { .. } | Kind::Reference { .. } | Kind::Combo => Value::Text(value.into()),
            Kind::Palette { .. } => {
                let row = value.parse::<usize>().ok().and_then(|row| palette_rows(control).get(row).map(|row| row.0));
                Value::Color(row.unwrap_or_default())
            }
            Kind::Slider { .. } => Value::Number(value.parse().unwrap_or_default()),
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
                "unfold" => {
                    events.push(Event::Unfolded { id: id.into() });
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
                "chosen" => {
                    events.push(Event::Chosen { id: id.into(), row: value.into() });
                    continue;
                }
                "dropped" => {
                    let parts: Vec<usize> = rows();
                    let tab = |at: usize| Some(self.form.controls.iter().find(|control| control.id == id)?.sheets.get(at)?.id.clone());
                    if let [from, before, copies] = parts[..]
                        && let Some(moved) = tab(from)
                    {
                        events.push(Event::Dropped { id: id.into(), tab: moved, before: tab(before), copies: copies == 1 });
                    }
                    continue;
                }
                "row" | "expand" | "check" => {
                    let mut parts = value.split(',');
                    let at = parts.next().and_then(|at| at.parse::<usize>().ok());
                    let on = parts.next() == Some("1");
                    let control = self.form.controls.iter_mut().find(|control| control.id == id);
                    let row = at.and_then(|at| control?.tree.get_mut(at));
                    let Some(row) = row else { continue };
                    let (id, name) = (id.to_owned(), row.id.clone());
                    events.push(match what {
                        "row" => Event::Chosen { id, row: name },
                        "expand" => {
                            row.open = on;
                            Event::Expanded { id, row: name, open: on }
                        }
                        _ => {
                            row.checked = Some(on);
                            Event::Checked { id, row: name, on }
                        }
                    });
                    continue;
                }
                "submenu" => {
                    let mut parts = value.splitn(3, ',');
                    let by_pointer = parts.next() == Some("1");
                    let top = parts.next().and_then(|top| top.parse::<f64>().ok()).unwrap_or_default() / 100.0;
                    let row = parts.next().unwrap_or_default().into();
                    events.push(Event::Submenu { id: id.into(), row, top, by_pointer });
                    continue;
                }
                "submenuleft" => {
                    events.push(Event::SubmenuLeft { id: id.into() });
                    continue;
                }
                "leave" => {
                    events.push(Event::LeftMenu { id: id.into(), escape: value == "1" });
                    continue;
                }
                "text" => Value::Text(value.replace('\u{1}', "\n")),
                "flag" => Value::Flag((!value.is_empty()).then_some(value == "1")),
                "rows" => Value::Rows(rows()),
                "number" => Value::Number(value.parse::<f64>().unwrap_or_default() / 1000.0),
                "color" => Value::Color(match value {
                    "-2" => Pick::Automatic,
                    "-3" => Pick::NoColor,
                    _ => value.parse().map_or(Pick::Nothing, Pick::Color),
                }),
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

    /// The milliseconds after which the press that is held acts again.
    pub fn repeat_delay(&self) -> Result<Option<i32>> {
        self.choose()?;
        Ok(self.runtime.call("RepeatDelay", &[])?.as_i32().filter(|delay| *delay > 0))
    }

    /// The marked row of a menu, a gallery or a tree, how far its rows are scrolled, and the size that they want, in points.
    fn menu_state(&self, id: &str) -> Result<(Option<usize>, f64, [f64; 2])> {
        self.choose()?;
        let state = self.runtime.call("MenuState", &[text(id)])?.as_bstr().map(|text| text.to_string()).unwrap_or_default();
        let parts: Vec<f64> = state.split(',').filter_map(|part| part.parse().ok()).collect();
        let [marked, top, width, height] = parts[..] else { return Err("the menu says nothing".into()) };
        Ok(((marked >= 0.0).then_some(marked as usize), top / 100.0, [width / 100.0, height / 100.0]))
    }

    /// How high a row of a list is, and the first row in view.
    fn list_place(&self, id: &str) -> Result<(f64, usize)> {
        self.choose()?;
        let state = self.runtime.call("ListPlace", &[text(id)])?.as_bstr().map(|text| text.to_string()).unwrap_or_default();
        let (high, first) = state.split_once(',').ok_or("the list says nothing")?;
        Ok((high.parse::<f64>().map_err(|error| error.to_string())? / 100.0, first.parse::<i32>().map_or(0, |first| first.max(0) as usize)))
    }

    /// Marks a row of a menu, a gallery or a tree: the page's focus came to its element.
    pub fn mark(&mut self, id: &str, row: i32) -> Result<()> {
        self.choose()?;
        self.runtime.call("MarkRow", &[text(id), whole(row)])?;
        self.runtime.call("Render", &[]).map(drop)
    }

    /// Whether the mark of a menu is still on this row.
    pub fn is_marked(&self, id: &str, row: &str) -> bool {
        let marked = self.menu_state(id).ok().and_then(|state| state.0);
        let marked = marked.and_then(|at| item(self.control(id)?.menu.get(at)?));
        marked.is_some_and(|item| item.id == row)
    }

    /// The tabs of the sheets for the page: each stands where it is seen, one that isn't has no width.
    fn sheet_places(&self, control: &Control, add: bool) -> Result<(Vec<[f64; 4]>, [f64; 4])> {
        /// How wide the button for a new sheet is in CalcForms' SheetTabs.
        const ADD: f64 = 19.5;
        self.choose()?;
        let said = self.runtime.call("SheetPlaces", &[text(&control.id)])?.as_bstr().map(|text| text.to_string()).unwrap_or_default();
        let parts: Vec<f64> = said.split(',').filter_map(|part| part.parse::<f64>().ok()).map(|part| part / 100.0).collect();
        let (scrolled, tabs) = parts.split_first().ok_or("the tabs say nothing")?;
        let first = tabs.first().map_or(0.0, |left| left + scrolled);
        let end = control.place.w - if add { ADD } else { 0.0 };
        let mut places = Vec::new();
        for tab in tabs.chunks_exact(2) {
            let left = tab[0].clamp(first, end.max(first));
            let right = (tab[0] + tab[1]).clamp(first, end.max(first));
            places.push([left, 0.0, right - left, control.place.h]);
        }
        let last = places.last().map_or(first, |place| place[0] + place[2]);
        Ok((places, [last, 0.0, ADD, control.place.h]))
    }

    /// Where each row of a menu, or each thing in a gallery, stands: left, top, width and height.
    fn menu_places(&self, control: &Control) -> Result<Vec<[f64; 4]>> {
        let scrolled = self.menu_state(&control.id)?.1;
        let mut places = match control.kind {
            Kind::Gallery { columns, width, height, .. } => gallery_places(&control.menu, columns, width, height).0,
            _ => {
                let mut top = MENU_PAD;
                let next = |row: &MenuRow| {
                    let high = menu_row_height(row);
                    top += high;
                    [0.0, top - high, control.place.w, high]
                };
                control.menu.iter().map(next).collect()
            }
        };
        for place in &mut places {
            place[1] -= scrolled;
        }
        Ok(places)
    }

    /// The drawing as a scene, when it is not the one that was taken last. For a program that draws it itself.
    pub fn scene(&mut self) -> Result<Option<Scene>> {
        self.choose()?;
        let mut number = self.runtime.ask("Drawn")?;
        if self.taken.as_ref() == Some(&number) {
            return Ok(None);
        }
        let mut scene = self.runtime.surface.scene()?;
        if scene.as_ref().is_none_or(|scene| scene.frame_hash.to_string() != number) {
            // A form that has not changed since its last drawing does not draw, so the surface still holds another one's.
            self.runtime.call("Repaint", &[])?;
            number = self.runtime.ask("Drawn")?;
            scene = self.runtime.surface.scene()?;
        }
        self.taken = Some(number);
        Ok(scene)
    }

    /// The drawing for the page, when it is not the one that was taken last.
    pub fn drawing(&mut self) -> Result<Option<serde_json::Value>> {
        let Some(scene) = self.scene()? else { return Ok(None) };
        // The page keeps the pictures, so each travels once.
        let mut pictures = serde_json::Map::new();
        for picture in calc_form_drawing::pictures(&scene) {
            if self.sent.insert(picture.handle.0) {
                pictures.insert(picture.handle.0.to_string(), calc_form_drawing::data_url(&picture).into());
            }
        }
        Ok(Some(serde_json::json!({
            "width": self.form.width, "height": self.form.height, "steps": calc_form_drawing::steps(&scene),
            "pictures": pictures,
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
                Kind::Reference { folded } => {
                    entry["split"] = "end".into();
                    entry["folded"] = (*folded).into();
                    entry["arrowMarks"] = serde_json::json!(control.arrow_marks);
                }
                Kind::List { choose, .. } => {
                    entry["many"] = (*choose != Choose::One).into();
                    let (high, first) = self.list_place(&control.id)?;
                    entry["rowHeight"] = high.into();
                    entry["firstRow"] = first.into();
                }
                Kind::RibbonButton { large, arrow } => {
                    entry["caption"] = control.caption.replace('\n', " ").into();
                    // A split button is two buttons: the element of the arrow is told apart.
                    if *arrow == Arrow::Split {
                        entry["split"] = if *large { "below" } else { "beside" }.into();
                        entry["arrowMarks"] = serde_json::json!(control.arrow_marks);
                    }
                }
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
                Value::Number(value) => entry["value"] = (*value).into(),
                Value::Face(face) => {
                    entry["value"] = face.on.into();
                }
                Value::Color(pick) => {
                    entry["value"] = palette_rows(control).iter().position(|row| row.0 == *pick).into_iter().collect::<Vec<_>>().into();
                }
            }
            if matches!(control.kind, Kind::Palette { .. }) {
                let rows = palette_rows(control);
                entry["rows"] = rows.iter().map(|(_, name, text)| serde_json::json!([name, text])).collect::<Vec<_>>().into();
            } else if !control.items.is_empty() {
                let row = |(at, texts): (usize, &Vec<String>)| {
                    let name = control.names.get(at).or(texts.first()).cloned().unwrap_or_default();
                    serde_json::json!([name, texts.join(" ")])
                };
                entry["rows"] = control.items.iter().enumerate().map(row).collect::<Vec<_>>().into();
                entry["rowMarks"] = serde_json::json!(control.row_marks);
            }
            if let Kind::Tree { checks } = control.kind {
                let (marked, scrolled, _) = self.menu_state(&control.id)?;
                let mut top = TREE_EDGE - scrolled;
                let (mut closed, mut place) = (None::<usize>, 0);
                let mut rows = Vec::new();
                for (at, row) in control.tree.iter().enumerate() {
                    if closed.is_some_and(|level| row.level > level) {
                        continue;
                    }
                    let holds = control.tree.get(at + 1).is_some_and(|next| next.level > row.level) || row.more;
                    closed = (holds && !row.open).then_some(row.level);
                    place += 1;
                    // A list can have thousands of rows, so those far from the view have no elements.
                    if top < -TREE_AROUND || top > control.place.h + TREE_AROUND {
                        top += TREE_ROW;
                        continue;
                    }
                    rows.push(serde_json::json!({
                        "kind": "row", "at": at, "number": place, "caption": row.text, "detail": row.detail, "enabled": row.enabled, "level": row.level + 1,
                        "open": holds.then_some(row.open), "checks": checks, "checked": row.checked, "marks": row.marks,
                        "marked": marked == Some(at), "place": [0.0, top, control.place.w, TREE_ROW],
                    }));
                    top += TREE_ROW;
                }
                entry["menu"] = rows.into();
                entry["count"] = place.into();
            }
            if let Kind::Slider { least, most, .. } = control.kind {
                entry["least"] = least.into();
                entry["most"] = most.into();
            }
            if let Kind::SheetTabs { add, .. } = control.kind {
                let (places, last) = self.sheet_places(control, add.is_some())?;
                let tab = |(at, tab): (usize, &SheetTab)| serde_json::json!({
                    "at": at, "caption": tab.text, "enabled": tab.enabled, "vacant": tab.vacant, "marks": tab.marks,
                    "notes": tab.notes.iter().map(|note| &note.2).collect::<Vec<_>>(), "place": places.get(at).unwrap_or(&last),
                });
                let mut tabs: Vec<_> = control.sheets.iter().enumerate().map(tab).collect();
                tabs.extend(add.map(|on| serde_json::json!({
                    "caption": "+", "enabled": on, "vacant": false, "marks": control.arrow_marks, "notes": [], "place": last,
                })));
                entry["menu"] = tabs.into();
            }
            if matches!(control.kind, Kind::Menu | Kind::Gallery { .. }) {
                let marked = self.menu_state(&control.id)?.0;
                let places = self.menu_places(control)?;
                let row = |(at, row): (usize, &MenuRow)| match row {
                    MenuRow::Item(item) | MenuRow::Picture(item) => serde_json::json!({
                        "kind": "item", "at": at, "caption": item.caption, "shortcut": item.shortcut, "enabled": item.enabled,
                        "checked": item.checked, "submenu": item.submenu, "marks": item.marks, "marked": marked == Some(at),
                        "place": places[at],
                    }),
                    MenuRow::Heading(caption) => {
                        serde_json::json!({ "kind": "heading", "at": at, "caption": caption, "place": places[at] })
                    }
                    MenuRow::Line => serde_json::json!({ "kind": "line", "at": at, "place": places[at] }),
                };
                entry["menu"] = control.menu.iter().enumerate().map(row).collect::<Vec<_>>().into();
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

/// The length of a text that stands in one line, as CalcForms counts it.
fn line_length(control: &Control) -> Option<i32> {
    match (&control.kind, &control.value) {
        (Kind::Text { lines: false, .. } | Kind::Reference { .. } | Kind::Combo, Value::Text(text)) => Some(text.encode_utf16().count() as i32),
        _ => None,
    }
}

/// What CalcForms' tab strip adds to the width of each tab's text.
const TAB_PADDING: f64 = 9.0;

// The measures of CalcForms' MenuList, in points.
const MENU_ROW: f64 = 16.5;
const MENU_LINE: f64 = 5.25;
const MENU_PAD: f64 = 2.25;
/// Before the captions, and after them for the mark of a submenu.
const MENU_SIDES: f64 = 21.75 + 12.0;
const MENU_SHORTCUT_GAP: f64 = 18.0;

fn menu_row_height(row: &MenuRow) -> f64 {
    if *row == MenuRow::Line { MENU_LINE } else { MENU_ROW }
}

fn item(row: &MenuRow) -> Option<&crate::MenuItem> {
    if let MenuRow::Item(item) | MenuRow::Picture(item) = row { Some(item) } else { None }
}

// The measures of CalcForms' TreeList and Gallery, in points.
const TREE_EDGE: f64 = 1.5;
/// How high a row of a [`Kind::Tree`] is, in points.
pub const TREE_ROW: f64 = 15.0;
/// How high a row of a list without check boxes is, in points.
const LIST_ROW: f64 = 11.25;

/// The widths of a list's columns as the forms' code reads them.
fn widths(columns: &[f64]) -> String {
    columns.iter().map(|width| format!("{width:.1} pt")).collect::<Vec<_>>().join(";")
}

/// The height of a [`Kind::List`] that shows this many whole rows, in points.
pub const fn list_height(rows: usize) -> f64 {
    rows as f64 * LIST_ROW + 3.0
}

/// How far above and below the view rows have page elements.
const TREE_AROUND: f64 = 50.0 * TREE_ROW;
const GALLERY_PAD: f64 = 3.0;

/// A row for `SetTree` of Host.bas.
fn tree_line(row: &TreeRow, words: &str) -> String {
    let clean = |text: &str| text.replace(['\n', '\t'], " ");
    format!("{}\t{}\t{}\t{}{words}", row.level, clean(&row.text), clean(&row.detail), if row.enabled { "" } else { "d" })
}

/// The letters for what changes most in a row.
fn tree_words(row: &TreeRow) -> String {
    let words = [(!row.open, 'o'), (row.more, 'm'), (row.checked == Some(true), 'c'), (row.checked.is_none(), 'p')];
    words.iter().filter(|word| word.0).map(|word| word.1).collect()
}

/// A row for `SetSheets` of Host.bas.
fn sheet_line(tab: &SheetTab) -> String {
    let clean = |text: &str| text.replace(['\n', '\t'], " ");
    let words = [
        (tab.color.is_some_and(|color| color.1), 'l'), (tab.selected, 's'), (tab.in_span, 'r'), (!tab.enabled, 'd'), (tab.vacant, 'v'),
    ];
    let words: String = words.iter().filter(|word| word.0).map(|word| word.1).collect();
    let color = tab.color.map_or(-1, |color| red_last(color.0));
    let notes: String = tab.notes.iter().map(|note| format!("\t{}\t{}", clean(&note.0), red_last(note.1))).collect();
    format!("{}\t{}\t{color}\t{words}{notes}", tab.id, clean(&tab.text))
}

/// Where everything in an unscrolled gallery stands, and how high it is.
fn gallery_places(rows: &[MenuRow], columns: usize, width: f64, height: f64) -> (Vec<[f64; 4]>, f64) {
    let (mut top, mut column) = (GALLERY_PAD, 0);
    let mut places = Vec::new();
    for row in rows {
        if matches!(row, MenuRow::Picture(_)) {
            if column == columns {
                column = 0;
                top += height;
            }
            places.push([GALLERY_PAD + column as f64 * width, top, width, height]);
            column += 1;
        } else {
            if column > 0 {
                top += height;
                column = 0;
            }
            let high = menu_row_height(row);
            places.push([GALLERY_PAD, top, columns as f64 * width, high]);
            top += high;
        }
    }
    if column > 0 {
        top += height;
    }
    (places, top + GALLERY_PAD)
}

/// The width and height that hold everything of a [`Kind::Gallery`], in points. A lower one scrolls, and needs
/// [`SCROLL_BAR`] more beside the pictures.
pub fn gallery_size(rows: &[MenuRow], columns: usize, width: f64, height: f64) -> (f64, f64) {
    (columns as f64 * width + 2.0 * GALLERY_PAD, gallery_places(rows, columns, width, height).1)
}

/// How wide the scroll bar of a gallery is, in points.
pub const SCROLL_BAR: f64 = 12.75;

fn is_open(row: &MenuRow) -> bool {
    item(row).is_some_and(|item| item.submenu == Some(true))
}

fn with_closed(rows: &[MenuRow]) -> Vec<MenuRow> {
    let mut rows = rows.to_vec();
    for row in &mut rows {
        if let MenuRow::Item(item) = row {
            item.submenu = item.submenu.map(|_| false);
        }
    }
    rows
}

/// Where a row of an unscrolled menu begins, in points.
pub fn menu_row_top(rows: &[MenuRow], at: usize) -> f64 {
    MENU_PAD + rows[..at].iter().map(menu_row_height).sum::<f64>()
}

/// The width and height that hold every row of a menu, in points.
pub fn menu_size(rows: &[MenuRow]) -> (f64, f64) {
    let (mut captions, mut shortcuts) = (0.0f64, 0.0f64);
    for row in rows {
        let (caption, shortcut) = match row {
            MenuRow::Item(item) | MenuRow::Picture(item) => (item.caption.as_str(), item.shortcut.as_str()),
            MenuRow::Heading(caption) => (caption.as_str(), ""),
            MenuRow::Line => continue,
        };
        captions = captions.max(text_size(caption, false, None).0);
        if !shortcut.is_empty() {
            shortcuts = shortcuts.max(MENU_SHORTCUT_GAP + text_size(shortcut, false, None).0);
        }
    }
    let height: f64 = rows.iter().map(menu_row_height).sum();
    // A little more than the texts: the page rounds places to whole pixels.
    ((MENU_SIDES + MENU_PAD + captions + shortcuts + 0.75).ceil(), height + 2.0 * MENU_PAD)
}

/// The choices of a palette for its page element: each with its value there and its caption.
fn palette_rows(control: &Control) -> Vec<(Pick, String, String)> {
    let Kind::Palette { automatic, none, .. } = &control.kind else { return Vec::new() };
    let first = [(Pick::Automatic, "automatic", automatic), (Pick::NoColor, "none", none)];
    let first = first.into_iter().filter(|row| !row.2.is_empty()).map(|(pick, name, caption)| (pick, name.into(), caption.clone()));
    let colors = control.items.iter().filter_map(|row| match row.as_slice() {
        [color, name, ..] => Some((color, name)),
        _ => None,
    });
    let colors = colors.enumerate().map(|(at, (color, name))| {
        (Pick::Color(at), control.names.get(at).unwrap_or(color).clone(), name.clone())
    });
    first.chain(colors).collect()
}

fn kind_word(kind: &Kind) -> &'static str {
    match kind {
        Kind::Label { .. } => "label",
        Kind::Group => "group",
        Kind::Text { .. } | Kind::Reference { .. } => "text",
        Kind::Check => "check",
        Kind::Choice { .. } => "choice",
        Kind::Button { .. } => "button",
        Kind::Toggle => "toggle",
        Kind::List { .. } => "list",
        Kind::Palette { .. } => "palette",
        Kind::Drop => "drop",
        Kind::Combo => "combo",
        Kind::Spin => "spin",
        Kind::Tabs => "tabs",
        Kind::RibbonButton { .. } => "ribbon",
        Kind::RibbonGroup => "ribbon-group",
        Kind::Menu => "menu",
        Kind::Gallery { .. } => "gallery",
        Kind::Tree { .. } => "tree",
        Kind::SheetTabs { .. } => "sheets",
        Kind::Slider { .. } => "slider",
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
    use crate::{Face, Place};

    fn control(id: &str, kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Control {
        Control { caption: id.into(), ..Control::new(id, kind, Place { x, y, w, h }) }
    }

    fn rows(rows: &[&str]) -> Vec<Vec<String>> {
        rows.iter().map(|row| row.split('|').map(String::from).collect()).collect()
    }

    fn sample() -> Form {
        let choice = |id: &str, y: f64, on: bool| Control {
            parent: Some("kind".into()),
            value: Value::Flag(Some(on)),
            ..control(id, Kind::Choice { group: "kind".into() }, 6.0, y, 70.0, 15.0)
        };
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
                    ..control("list", Kind::List { columns: vec![40.0, 40.0], choose: Choose::One, marks: false }, 9.0, 130.0, 100.0, 50.0)
                },
                Control { tab_stop: false, ..control("passed", Kind::Check, 200.0, 130.0, 60.0, 15.0) },
                Control {
                    items: rows(&["red", "green"]),
                    value: Value::Rows(vec![1]),
                    ..control("drop", Kind::Drop, 9.0, 190.0, 90.0, 18.0)
                },
                Control { shown: false, ..control("unseen", Kind::Check, 200.0, 190.0, 90.0, 15.0) },
                Control {
                    items: rows(&["Theme colors", "FF0000|Red", "00FF00|Green", "0000FF|Blue"]),
                    value: Value::Color(Pick::Color(0)),
                    ..control(
                        "color",
                        Kind::Palette {
                            columns: 8,
                            automatic: "Automatic".into(),
                            automatic_color: 0,
                            none: "No Color".into(),
                            more: String::new(),
                            drop: false,
                        },
                        190.0,
                        90.0,
                        100.0,
                        90.0,
                    )
                },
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

        // The arrow keys go round the options.
        assert_eq!(board.key("keydown", 38, 0).unwrap(), [Event::Changed { id: "kind=a".into(), value: Value::Flag(Some(true)) }]);
        assert_eq!(board.focused().unwrap().as_deref(), Some("kind=a"));
        assert_eq!(board.key("keydown", 37, 0).unwrap(), [Event::Changed { id: "kind=b".into(), value: Value::Flag(Some(true)) }]);
        assert_eq!(board.control("kind=a").unwrap().value, Value::Flag(Some(false)));

        // Tab: from the options to the text field, past the label; then typing.
        assert_eq!(board.key("keydown", 9, 0).unwrap(), []);
        assert_eq!(board.focused().unwrap().as_deref(), Some("text"));
        assert_eq!(board.selection().unwrap(), Some((0, 3)), "typing replaces the text");
        board.key("keydown", 35, 0).unwrap();
        assert_eq!(board.character("d").unwrap(), [Event::Changed { id: "text".into(), value: Value::Text("abcd".into()) }]);
        // The owner fills a field whose text is chosen.
        board.focus("ok").unwrap();
        board.focus("text").unwrap();
        let mut filled = board.form.clone();
        filled.controls.iter_mut().find(|control| control.id == "text").unwrap().value = Value::Text("filled".into());
        board.update(&filled, look).unwrap();
        assert_eq!(board.selection().unwrap(), Some((0, 6)));
        filled.controls.iter_mut().find(|control| control.id == "text").unwrap().value = Value::Text("abcd".into());
        board.update(&filled, look).unwrap();
        board.key("keydown", 35, 0).unwrap();
        // One control fewer, and the person types on.
        let mut fewer = board.form.clone();
        fewer.controls.retain(|control| control.id != "unseen");
        board.update(&fewer, look).unwrap();
        assert_eq!(board.selection().unwrap(), Some((4, 0)));
        board.focus("text").unwrap();
        assert_eq!(board.selection().unwrap(), Some((4, 0)), "it had the focus, so the insertion point stays");
        board.choose_text("text").unwrap();
        assert_eq!(board.selection().unwrap(), Some((0, 4)));
        board.put_caret("text", 2).unwrap();
        assert_eq!(board.selection().unwrap(), Some((2, 0)));
        // The spin arrows take no focus; after the list comes the drop-down.
        board.focus("list").unwrap();
        assert_eq!(board.key("keydown", 40, 0).unwrap(), [Event::Changed { id: "list".into(), value: Value::Rows(vec![2]) }]);
        assert_eq!(board.key("keydown", 9, 0).unwrap(), []);
        assert_eq!(board.focused().unwrap().as_deref(), Some("drop"));
        assert_eq!(board.key("keydown", 38, 0).unwrap(), [Event::Changed { id: "drop".into(), value: Value::Rows(vec![0]) }]);

        assert_eq!(board.enter("color", "1").unwrap(), [Event::Changed { id: "color".into(), value: Value::Color(Pick::NoColor) }]);
        let changed = click(&mut board, "color");
        assert!(matches!(changed.as_slice(), [Event::Changed { value: Value::Color(Pick::Color(_)), .. }]), "{changed:?}");

        // The owner's answer: a value of its own, a grey field and one more row.
        form = board.form.clone();
        for control in &mut form.controls {
            match control.id.as_str() {
                "text" => control.value = Value::Text("owner".into()),
                "check" => control.enabled = false,
                "list" => control.items.push(vec!["r4".into(), "w".into()]),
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
    fn a_tree_reports_its_rows_and_keeps_its_mark() {
        let row = |id: &str, level, open| TreeRow {
            id: id.into(), text: id.to_uppercase(), level, open, enabled: true, checked: Some(false), ..TreeRow::default()
        };
        let tree = Control {
            tree: vec![row("a", 0, true), row("a1", 1, true), row("b", 0, false), row("b1", 1, true), row("c", 0, true)],
            ..Control::new("tree", Kind::Tree { checks: true }, Place { x: 0.0, y: 0.0, w: 120.0, h: 80.0 })
        };
        let mut form = Form { title: "Tree".into(), width: 120.0, height: 80.0, controls: vec![tree] };
        let look = Look::default();
        let mut board = Board::open(&form, look).unwrap();
        assert!(board.drawing().unwrap().is_some());
        let tops = |board: &Board| {
            let listed = board.described().unwrap();
            let rows = listed[0]["menu"].as_array().unwrap().iter();
            rows.map(|row| (row["at"].as_u64().unwrap(), row["place"][1].as_f64().unwrap())).collect::<Vec<_>>()
        };
        assert_eq!(tops(&board), [(0, 1.5), (1, 16.5), (2, 31.5), (4, 46.5)]);
        // The pointer: the text of a row, its check box and its arrow.
        let press = |board: &mut Board, x: f64, y: f64| {
            let mut events = board.mouse("mousedown", x as i32, y as i32, 1, 0).unwrap();
            events.extend(board.mouse("mouseup", x as i32, y as i32, 1, 0).unwrap());
            events
        };
        let id = || "tree".to_owned();
        let marked = |row: usize| Event::Changed { id: "tree".into(), value: Value::Rows(vec![row]) };
        assert_eq!(press(&mut board, 60.0, 24.0), [marked(1), Event::Chosen { id: id(), row: "a1".into() }]);
        assert_eq!(press(&mut board, 19.0, 54.0), [marked(4), Event::Checked { id: id(), row: "c".into(), on: true }]);
        assert_eq!(press(&mut board, 6.0, 39.0), [Event::Expanded { id: id(), row: "b".into(), open: true }]);
        assert_eq!(tops(&board).len(), 5);
        // The owner's rows: the mark goes along with the row that has it.
        form.controls[0].tree.insert(0, row("new", 0, true));
        form.controls[0].tree[3].open = true;
        board.update(&form, look).unwrap();
        assert!(board.menu_state("tree").unwrap().0.is_some_and(|at| form.controls[0].tree[at].id == "c"), "{:?}", board.menu_state("tree"));
        assert_eq!(board.enter("tree", "0").unwrap(), [Event::Chosen { id: id(), row: "new".into() }]);
        // A long list: the owner marks a row far down, and only rows around it have elements.
        form.controls[0].tree = (0..500).map(|at| TreeRow { text: at.to_string(), ..row(&format!("r{at}"), 0, true) }).collect();
        form.controls[0].value = Value::Rows(vec![400]);
        board.update(&form, look).unwrap();
        form.controls[0].tree[401].checked = Some(true);
        board.update(&form, look).unwrap();
        let shown = tops(&board);
        assert!(shown.iter().any(|(at, top)| *at == 400 && (0.0..80.0).contains(top)), "{shown:?}");
        assert!(shown.len() < 120 && !shown.iter().any(|(at, _)| *at == 300), "{shown:?}");
        board.focus("tree").unwrap();
        assert_eq!(board.key("keydown", 40, 0).unwrap(), [marked(401)]);
        assert_eq!(board.key("keydown", 32, 0).unwrap(), [Event::Checked { id: id(), row: "r401".into(), on: false }]);
    }

    #[test]
    fn dc_2y7n7__plain_rows_after_the_others_show_their_text_and_checks() {
        let row = |id: &str, level: usize, checked| TreeRow {
            id: id.into(), level, text: id.into(), open: true, enabled: true, checked, ..TreeRow::default()
        };
        // A closed row with a row below it, far out of view, has all rows read one by one.
        let drawn = |closed: bool| {
            let mut tree = vec![row("2026", 0, None), row("May", 1, Some(false)), row("0", 0, Some(true)), row("", 0, Some(false))];
            tree.extend((0..1_000).map(|at| row(&format!("v{at}"), 0, Some(true))));
            tree.push(TreeRow { open: !closed, ..row("last", 0, Some(true)) });
            if closed {
                tree.push(row("hidden", 1, Some(true)));
            }
            let place = Place { x: 0.0, y: 0.0, w: 120.0, h: 153.0 };
            let tree = Control { tree, ..Control::new("tree", Kind::Tree { checks: true }, place) };
            let mut form = Form { title: "Tree".into(), width: 120.0, height: 153.0, controls: vec![tree] };
            let mut board = Board::open(&form, Look::default()).unwrap();
            let first = board.drawing().unwrap().unwrap()["steps"].to_string();
            for row in &mut form.controls[0].tree {
                row.checked = Some(false);
            }
            board.update(&form, Look::default()).unwrap();
            [first, board.drawing().unwrap().unwrap()["steps"].to_string()]
        };
        let [first, cleared] = drawn(false);
        assert!(first.contains("v3") && first != cleared, "{first}");
        assert_eq!([first, cleared], drawn(true));
    }

    #[test]
    fn dc_2y7n7__the_rows_below_a_closed_one_can_come_when_it_opens() {
        let row = |id: &str, level: usize, more: bool| TreeRow {
            id: id.into(), level, text: id.into(), open: !more, more, enabled: true, checked: Some(true), ..TreeRow::default()
        };
        let place = Place { x: 0.0, y: 0.0, w: 120.0, h: 153.0 };
        let tree = vec![row("2025", 0, true), row("2026", 0, true), row("Blanks", 0, false)];
        let tree = Control { tree, ..Control::new("tree", Kind::Tree { checks: true }, place) };
        let mut form = Form { title: "Tree".into(), width: 120.0, height: 153.0, controls: vec![tree] };
        let mut board = Board::open(&form, Look::default()).unwrap();
        board.drawing().unwrap();
        let listed = |board: &Board| {
            let said = board.described().unwrap();
            let rows = said[0]["menu"].as_array().unwrap().iter();
            rows.map(|row| (row["caption"].as_str().unwrap().to_owned(), row["open"].as_bool(), row["level"].as_u64().unwrap())).collect::<Vec<_>>()
        };
        let closed = [("2025".to_owned(), Some(false), 1), ("2026".to_owned(), Some(false), 1), ("Blanks".to_owned(), None, 1)];
        assert_eq!(listed(&board), closed);
        board.focus("tree").unwrap();
        board.mark("tree", 1).unwrap();
        let expanded = |open| Event::Expanded { id: "tree".into(), row: "2026".into(), open };
        assert!(board.key("keydown", 39, 0).unwrap().contains(&expanded(true)));
        form.controls[0].tree.splice(1..2, [row("2026", 0, false), row("May", 1, true), row("June", 1, false)]);
        board.update(&form, Look::default()).unwrap();
        let open = [("2025".to_owned(), Some(false), 1), ("2026".to_owned(), Some(true), 1), ("May".to_owned(), Some(false), 2),
            ("June".to_owned(), None, 2), ("Blanks".to_owned(), None, 1)];
        assert_eq!(listed(&board), open);
        // The mark is still on its row: Right goes to the first below it, Left back, and Left once more closes it.
        board.key("keydown", 39, 0).unwrap();
        assert_eq!(board.menu_state("tree").unwrap().0, Some(2));
        board.key("keydown", 37, 0).unwrap();
        assert!(board.key("keydown", 37, 0).unwrap().contains(&expanded(false)));
        form.controls[0].tree.splice(1..4, [row("2026", 0, true)]);
        board.update(&form, Look::default()).unwrap();
        assert_eq!(listed(&board), closed);
        assert_eq!(board.menu_state("tree").unwrap().0, Some(1));
    }

    /// `cargo test --release -p dna-forms -- --ignored --nocapture time_of`
    #[test]
    #[ignore = "a measurement"]
    fn time_of_a_long_tree() {
        let row = |at: usize| TreeRow { id: at.to_string(), text: format!("Value {at}"), open: true, enabled: true, checked: Some(true), ..TreeRow::default() };
        let place = Place { x: 0.0, y: 0.0, w: 120.0, h: 153.0 };
        let tree = Control { tree: (0..100_000).map(row).collect(), ..Control::new("tree", Kind::Tree { checks: true }, place) };
        let mut form = Form { title: "Tree".into(), width: 120.0, height: 153.0, controls: vec![tree] };
        let time = |what: &str, run: &mut dyn FnMut()| {
            let start = std::time::Instant::now();
            run();
            println!("{what}: {:?}", start.elapsed());
        };
        let mut board = None;
        time("open", &mut || board = Some(Board::open(&form, Look::default()).unwrap()));
        let mut board = board.unwrap();
        for row in &mut form.controls[0].tree {
            row.checked = Some(false);
        }
        time("clear every check", &mut || board.update(&form, Look::default()).unwrap());
        form.controls[0].tree.truncate(5_000);
        time("half of the rows", &mut || board.update(&form, Look::default()).unwrap());
        form.controls[0].tree[3].checked = Some(true);
        time("one check", &mut || board.update(&form, Look::default()).unwrap());
    }

    #[test]
    fn a_button_in_a_group_takes_the_focus_and_enter() {
        let place = |x: f64| Place { x, y: 5.0, w: 40.0, h: 18.0 };
        let inside = Control { caption: "Add".into(), parent: Some("own".into()), ..Control::new("own:add", Kind::Button { default: false }, place(5.0)) };
        let form = Form {
            title: "Group".into(), width: 200.0, height: 60.0,
            controls: vec![
                Control { caption: "Case".into(), ..Control::new("case", Kind::Check, place(100.0)) },
                Control::new("own", Kind::Group, Place { x: 0.0, y: 0.0, w: 90.0, h: 40.0 }),
                inside,
                Control { caption: "OK".into(), ..Control::new("ok", Kind::Button { default: true }, place(150.0)) },
            ],
        };
        let mut board = Board::open(&form, Look::default()).unwrap();
        board.focus("case").unwrap();
        board.focus("own:add").unwrap();
        assert_eq!(board.focused().unwrap().as_deref(), Some("own:add"));
        let pressed = || [Event::Pressed { id: "own:add".into() }];
        assert_eq!(board.key("keydown", 13, 0).unwrap(), pressed());
        assert_eq!(board.key("keyup", 13, 0).unwrap(), []);
        assert_eq!(board.key("keydown", 32, 0).unwrap(), pressed());
        assert_eq!(board.focused().unwrap().as_deref(), Some("own:add"));
    }

    #[test]
    #[ignore = "a measurement"]
    fn time_of_a_long_list() {
        for count in [250, 1_000] {
            let place = Place { x: 0.0, y: 0.0, w: 400.0, h: 90.0 };
            let items = (0..count).map(|at| vec!["Sheet1".into(), format!("$A${at}"), "match".into(), String::new()]).collect();
            let kind = Kind::List { columns: vec![60., 60., 100., 150.], choose: Choose::One, marks: false };
            let list = Control { items, value: Value::Rows(Vec::new()), ..Control::new("list", kind, place) };
            let mut form = Form { title: "List".into(), width: 400.0, height: 90.0, controls: vec![list] };
            let time = |what: &str, run: &mut dyn FnMut()| {
                let start = std::time::Instant::now();
                run();
                println!("{count} rows, {what}: {:?}", start.elapsed());
            };
            let mut board = None;
            time("open", &mut || board = Some(Board::open(&form, Look::default()).unwrap()));
            let mut board = board.unwrap();
            time("drawing", &mut || drop(board.drawing().unwrap()));
            time("described", &mut || drop(board.described().unwrap()));
            form.controls[0].value = Value::Rows(vec![count - 1]);
            time("the last row", &mut || board.update(&form, Look::default()).unwrap());
            time("drawing", &mut || drop(board.drawing().unwrap()));
        }
    }

    #[test]
    fn sheet_tabs_scroll_and_say_where_one_was_dropped() {
        let tab = |at: usize| SheetTab { id: format!("k{at}"), text: format!("Sheet{at}"), enabled: true, ..SheetTab::default() };
        let tabs = Control {
            sheets: (1..=3).map(tab).collect(),
            value: Value::Rows(vec![0]),
            ..Control::new("tabs", Kind::SheetTabs { add: Some(true), moves: true }, Place { x: 0.0, y: 0.0, w: 300.0, h: 20.0 })
        };
        let slider = Control {
            value: Value::Number(100.0),
            ..Control::new("zoom", Kind::Slider { least: 10.0, middle: 100.0, most: 400.0 }, Place { x: 300.0, y: 0.0, w: 80.0, h: 12.0 })
        };
        let mut form = Form { title: String::new(), width: 400.0, height: 20.0, controls: vec![tabs, slider] };
        let look = Look::default();
        let mut board = Board::open(&form, look).unwrap();
        let places = |board: &mut Board| {
            board.drawing().unwrap();
            let menu = board.described().unwrap()[0]["menu"].clone();
            menu.as_array().unwrap().iter().map(|tab| (tab["place"][0].as_f64().unwrap(), tab["place"][2].as_f64().unwrap())).collect::<Vec<_>>()
        };
        let all = places(&mut board);
        assert_eq!(all.len(), 4, "three tabs and the button");
        assert!(all.iter().all(|place| place.1 > 15.0), "{all:?}");
        let middle = |at: usize| (all[at].0 + all[at].1 / 2.0) as i32;
        // The first tab goes to the end.
        board.mouse("mousedown", middle(0), 8, 1, 0).unwrap();
        board.mouse("mousemove", middle(1), 8, 1, 0).unwrap();
        board.mouse("mousemove", middle(3), 8, 1, 0).unwrap();
        let dropped = Event::Dropped { id: "tabs".into(), tab: "k1".into(), before: None, copies: false };
        assert_eq!(board.mouse("mouseup", middle(3), 8, 1, 0).unwrap(), [dropped]);
        // A new active tab comes into view, and one that is scrolled away has no width.
        form.controls[0].sheets = (1..=20).map(tab).collect();
        form.controls[0].value = Value::Rows(vec![19]);
        board.update(&form, look).unwrap();
        let many = places(&mut board);
        assert!(many[19].1 > 15.0 && many[0].1 == 0.0, "{many:?}");
        // It stays there when the page gets other colors.
        board.update(&form, Look { ground: 0x09161F, ..look }).unwrap();
        assert_eq!(places(&mut board), many);
        // The slider says its value when it is let go.
        board.mouse("mousedown", 340, 6, 1, 0).unwrap();
        board.mouse("mousemove", 378, 6, 1, 0).unwrap();
        let events = board.mouse("mouseup", 378, 6, 1, 0).unwrap();
        assert!(matches!(&events[..], [Event::Changed { id, value: Value::Number(value) }] if id == "zoom" && *value > 300.0), "{events:?}");
    }

    #[test]
    fn a_gallery_reports_the_picture_that_was_chosen() {
        use crate::MenuItem;
        let picture = |id: &str| MenuRow::Picture(MenuItem { checked: id == "p2", ..MenuItem::new(id, id) });
        let rows = vec![
            MenuRow::Heading("Light".into()), picture("p1"), picture("p2"), picture("p3"), MenuRow::Line,
            MenuRow::Item(MenuItem::new("new", "New…")),
        ];
        let (width, height) = gallery_size(&rows, 2, 30.0, 20.0);
        let kind = Kind::Gallery { columns: 2, width: 30.0, height: 20.0, captions: Captions::None };
        let gallery = Control { menu: rows, ..Control::new("g", kind, Place { x: 0.0, y: 0.0, w: width, h: height }) };
        let form = Form { title: "Styles".into(), width, height, controls: vec![gallery] };
        let mut board = Board::open(&form, Look::default()).unwrap();
        assert!(board.drawing().unwrap().is_some());
        assert_eq!(board.menu_state("g").unwrap().2, [width, height], "the library's own sizes");
        for (at, id) in [(2, "p2"), (3, "p3"), (5, "new")] {
            let [x, y, w, h] = board.menu_places(&form.controls[0]).unwrap()[at];
            let (x, y) = ((x + w / 2.0) as i32, (y + h / 2.0) as i32);
            board.mouse("mousemove", x, y, 0, 0).unwrap();
            assert_eq!(board.menu_state("g").unwrap().0, Some(at));
            let mut events = board.mouse("mousedown", x, y, 1, 0).unwrap();
            events.extend(board.mouse("mouseup", x, y, 1, 0).unwrap());
            assert_eq!(events, [Event::Chosen { id: "g".into(), row: id.into() }]);
        }
    }

    #[test]
    fn a_menu_reports_its_rows_submenus_and_the_way_out() {
        use crate::MenuItem;
        let item = |id: &str, caption: &str, key: char| MenuItem { key: Some(key), ..MenuItem::new(id, caption) };
        let rows = vec![
            MenuRow::Heading("Edit".into()),
            MenuRow::Item(MenuItem { shortcut: "Ctrl+X".into(), ..item("cut", "Cut & go", 't') }),
            MenuRow::Item(MenuItem { enabled: false, ..item("copy", "Copy", 'C') }),
            MenuRow::Line,
            MenuRow::Item(MenuItem { submenu: Some(false), ..item("more", "More things", 'M') }),
            MenuRow::Item(MenuItem { checked: true, ..item("wrap", "Wrap", 'W') }),
        ];
        let (width, height) = menu_size(&rows);
        let menu = Control {
            menu: rows,
            value: Value::Rows(vec![1]),
            ..Control::new("menu", Kind::Menu, Place { x: 0.0, y: 0.0, w: width, h: height })
        };
        let mut form = Form { title: "Edit".into(), width, height, controls: vec![menu] };
        let mut board = Board::open(&form, Look::default()).unwrap();
        board.drawing().unwrap().expect("a drawing");
        let (marked, _, [best_width, best_height]) = board.menu_state("menu").unwrap();
        assert_eq!((marked, best_height), (Some(1), height));
        assert!((best_width..best_width + 2.5).contains(&width), "{width} for {best_width}");

        let chosen = |row: &str| Event::Chosen { id: "menu".into(), row: row.into() };
        let submenu = |by_pointer| Event::Submenu { id: "menu".into(), row: "more".into(), top: 57.0, by_pointer };
        // Keys: Enter does nothing on a row that is off, and a letter with one row chooses it.
        assert_eq!(board.key("keydown", 13, 0).unwrap(), [chosen("cut")]);
        board.key("keydown", 40, 0).unwrap();
        assert_eq!(board.key("keydown", 13, 0).unwrap(), []);
        board.key("keydown", 40, 0).unwrap();
        assert_eq!(board.key("keydown", 39, 0).unwrap(), [submenu(false)]);
        assert_eq!(board.character("w").unwrap(), [chosen("wrap")]);
        assert_eq!(board.key("keydown", 27, 0).unwrap(), [Event::LeftMenu { id: "menu".into(), escape: true }]);
        assert_eq!(board.key("keydown", 37, 0).unwrap(), [Event::LeftMenu { id: "menu".into(), escape: false }]);

        // The pointer: the row asks for its submenu, keeps its mark while it is open, and says when it is left.
        assert_eq!(board.mouse("mousemove", 40, 66, 0, 0).unwrap(), [submenu(true)]);
        assert!(board.is_marked("menu", "more"));
        let MenuRow::Item(more) = &mut form.controls[0].menu[4] else { panic!() };
        more.submenu = Some(true);
        board.update(&form, Look::default()).unwrap();
        assert!(board.is_marked("menu", "more"));
        assert_eq!(board.mouse("mousemove", 40, 80, 0, 0).unwrap(), [Event::SubmenuLeft { id: "menu".into() }]);
        board.mouse("mousedown", 40, 80, 1, 0).unwrap();
        assert_eq!(board.mouse("mouseup", 40, 80, 1, 0).unwrap(), [chosen("wrap")]);

        // By the page elements, and the rows that do not fit.
        assert_eq!(board.enter("menu", "4").unwrap(), [submenu(false)]);
        assert_eq!(board.enter("menu", "2").unwrap(), [], "it is off");
        form.controls[0].place.h = 40.0;
        board.update(&form, Look::default()).unwrap();
        board.key("keydown", 36, 0).unwrap();
        assert_eq!(board.repeat_delay().unwrap(), None);
        board.mouse("mousedown", 40, 36, 1, 0).unwrap();
        let before = board.menu_state("menu").unwrap().1;
        assert!(board.repeat_delay().unwrap().is_some());
        board.mouse("repeat", 40, 36, 1, 0).unwrap();
        assert!(board.menu_state("menu").unwrap().1 > before);
        board.mouse("mouseup", 40, 36, 1, 0).unwrap();
        assert_eq!(board.repeat_delay().unwrap(), None);
        let listed = board.described().unwrap();
        assert!(listed[0]["menu"][1]["place"][1].as_f64().unwrap() < 0.0, "{listed}");
    }

    #[test]
    fn a_menu_that_changes_under_a_press_still_gives_the_row() {
        use crate::MenuItem;
        let rows = ["one", "two", "three"].map(|id| MenuRow::Item(MenuItem::new(id, id))).to_vec();
        let (width, height) = menu_size(&rows);
        let menu = Control { menu: rows, ..Control::new("menu", Kind::Menu, Place { x: 0.0, y: 0.0, w: width, h: height }) };
        let form = Form { title: "Menu".into(), width, height, controls: vec![menu] };
        let y = (menu_row_top(&form.controls[0].menu, 1) + 6.0) as i32;
        let other = |change: &dyn Fn(&mut MenuItem)| {
            let mut form = form.clone();
            let MenuRow::Item(first) = &mut form.controls[0].menu[0] else { panic!() };
            change(first);
            form
        };
        let other_look = Look { ground: 0x202020, ..Look::default() };
        let changes = [
            ("nothing", form.clone(), Look::default()),
            ("another row goes off", other(&|row| row.enabled = false), Look::default()),
            ("another row is checked", other(&|row| row.checked = true), Look::default()),
            ("the page's look", form.clone(), other_look),
        ];
        for (what, now, look) in changes {
            let mut board = Board::open(&form, Look::default()).unwrap();
            board.leave().unwrap();
            board.drawing().unwrap();
            board.mouse("mousedown", 20, y, 1, 0).unwrap();
            board.update(&now, look).unwrap();
            board.leave().unwrap();
            let chosen = Event::Chosen { id: "menu".into(), row: "two".into() };
            assert_eq!(board.mouse("mouseup", 20, y, 1, 0).unwrap(), [chosen], "{what}");
        }
    }

    #[test]
    fn of_two_open_forms_each_keeps_its_own_drawing() {
        let mut first = Board::open(&sample(), Look::default()).unwrap();
        let drawn = first.drawing().unwrap().expect("a drawing");
        let small = Form { width: 60.0, height: 30.0, ..Form::default() };
        let mut second = Board::open(&small, Look::default()).unwrap();
        second.drawing().unwrap().expect("a drawing");
        // Nothing changed in the first one, so there is nothing to draw.
        first.mouse("mouseup", 1, 1, 1, 0).unwrap();
        assert_eq!(first.drawing().unwrap(), None);
        // Asked for afresh, it is its own drawing again.
        second.drawing().unwrap();
        first.taken = None;
        assert_eq!(first.drawing().unwrap().expect("a drawing")["steps"], drawn["steps"]);
    }

    /// `cargo test --release -p dna-forms -- --ignored --nocapture time_of`
    #[test]
    #[ignore = "a measurement"]
    fn time_of_the_first_form_and_of_the_next() {
        let at = std::time::Instant::now();
        warm().unwrap();
        let compiled = at.elapsed();
        let mut board = Board::open(&sample(), Look::default()).unwrap();
        board.drawing().unwrap();
        let opened = at.elapsed();
        for _ in 0..10 {
            click(&mut board, "check");
            board.drawing().unwrap();
        }
        println!("compiled {compiled:?}, opened {:?}, a click {:?}", opened - compiled, (at.elapsed() - opened) / 10);
    }

    #[test]
    fn a_form_opens_with_the_text_of_its_first_field_chosen() {
        let kind = Kind::Text { lines: false, secret: false, locked: false, most: 0 };
        let field = Control { value: Value::Text("100".into()), ..control("percent", kind, 9.0, 9.0, 80.0, 18.0) };
        let form = Form { width: 100.0, height: 60.0, controls: vec![field], ..Form::default() };
        let board = Board::open(&form, Look::default()).unwrap();
        assert_eq!((board.focused().unwrap().as_deref(), board.selection().unwrap()), (Some("percent"), Some((0, 3))));
    }

    /// The page puts each row's element where the row is painted, by the height that the list tells.
    #[test]
    fn dc_jiaqa__a_click_at_a_rows_element_chooses_that_row() {
        let rows = (0..40).map(|row| vec![format!("Row {row}"), "x".to_owned()]).collect();
        let list = Control { items: rows, ..control("list", Kind::List { columns: vec![60.0, 40.0], choose: Choose::One, marks: false }, 9.0, 14.0, 140.0, 84.0) };
        let mut board = Board::open(&Form { title: "A list".into(), width: 200.0, height: 120.0, controls: vec![list] }, Look::default()).unwrap();
        let place = |board: &Board| {
            let listed = board.described().unwrap();
            (listed[0]["rowHeight"].as_f64().unwrap(), listed[0]["firstRow"].as_u64().unwrap())
        };
        let press = |board: &mut Board, row: f64| {
            let (high, _) = place(board);
            let (x, y) = (20, (14.0 + 1.5 + high * (row + 0.5)) as i32);
            board.mouse("mousedown", x, y, 1, 0).unwrap();
            board.mouse("mouseup", x, y, 1, 0).unwrap();
            board.described().unwrap()[0]["value"].clone()
        };
        assert_eq!(press(&mut board, 2.0), serde_json::json!([2]));
        assert_eq!(press(&mut board, 5.0), serde_json::json!([5]));
        board.scroll("list", 4).unwrap();
        let (_, first) = place(&board);
        assert!(first > 0);
        assert_eq!(press(&mut board, 4.0), serde_json::json!([first + 4]));
    }

    /// Excel counts a last row that is cut off as shown, and then no scroll bar comes and the row is never seen whole.
    /// In our own windows that row can always be scrolled to, at every height of the list.
    #[test]
    fn the_last_row_of_a_list_of_any_height_can_be_seen_whole() {
        let mut form = Form { title: "A list".into(), width: 200.0, height: 200.0, controls: Vec::new() };
        let mut board = None;
        for (count, marks) in [(8, false), (8, true), (3, false)] {
            let items = (0..count).map(|row| vec![format!("Row {row}")]).collect();
            let kind = Kind::List { columns: vec![60.0], choose: if marks { Choose::Many } else { Choose::One }, marks };
            form.controls = vec![Control { items, ..control("list", kind, 9.0, 9.0, 140.0, 0.0) }];
            for quarters in 24..160 {
                let height = f64::from(quarters) * 0.75;
                form.controls[0].place.h = height;
                match &mut board {
                    None => board = Some(Board::open(&form, Look::default()).unwrap()),
                    Some(board) => board.update(&form, Look::default()).unwrap(),
                }
                let board = board.as_mut().unwrap();
                board.scroll("list", 100).unwrap();
                let (row, first) = board.list_place("list").unwrap();
                let (room, seen) = (height - 3.0, (count - first) as f64 * row);
                assert!(seen <= room + 0.01 || first + 1 == count, "{count} rows in {height}: from row {first} they take {seen} of {room}");
                assert!(first == 0 || seen + row > room + 0.01, "{count} rows in {height}: row {first} is the first, though more fit ({row} high)");
                board.scroll("list", -100).unwrap();
            }
        }
        // The height for whole rows is just that: one row more has to be scrolled to.
        let board = board.as_mut().unwrap();
        let rows = |count: usize| (0..count).map(|row| vec![format!("Row {row}")]).collect();
        let kind = Kind::List { columns: Vec::new(), choose: Choose::One, marks: false };
        for (count, first) in [(8, 0), (9, 1)] {
            form.controls = vec![Control { items: rows(count), ..control("list", kind.clone(), 9.0, 9.0, 140.0, list_height(8)) }];
            board.update(&form, Look::default()).unwrap();
            board.scroll("list", 100).unwrap();
            assert_eq!(board.list_place("list").unwrap(), (LIST_ROW, first));
        }
    }

    /// While a window is made larger its lists keep their rows, their place and the focus.
    #[test]
    fn a_list_takes_other_column_widths_and_keeps_its_place() {
        let items = (0..40).map(|row| vec![format!("Row {row}"), "x".into()]).collect();
        let kind = |first| Kind::List { columns: vec![first, 40.0], choose: Choose::One, marks: false };
        let list = Control { items, value: Value::Rows(vec![7]), ..control("list", kind(60.0), 9.0, 9.0, 140.0, list_height(8)) };
        let mut form = Form { title: "A list".into(), width: 300.0, height: 200.0, controls: vec![list] };
        let mut board = Board::open(&form, Look::default()).unwrap();
        board.focus("list").unwrap();
        board.scroll("list", 3).unwrap();
        let before = board.drawing().unwrap();
        form.controls[0].kind = kind(120.0);
        form.controls[0].place.w = 240.0;
        board.update(&form, Look::default()).unwrap();
        assert_ne!(board.drawing().unwrap(), before);
        assert_eq!((board.list_place("list").unwrap().1, board.focused().unwrap().as_deref()), (3, Some("list")));
        assert_eq!(board.described().unwrap()[0]["value"], serde_json::json!([7]));
    }

    #[test]
    fn dc_2y7n7__a_form_works_on_after_another_one_closes() {
        let mut ribbon = Board::open(&sample(), Look::default()).unwrap();
        let menu = Board::open(&sample(), Look::default()).unwrap();
        assert_eq!(click(&mut ribbon, "ok"), [Event::Pressed { id: "ok".into() }]);
        drop(menu);
        assert_eq!(click(&mut ribbon, "ok"), [Event::Pressed { id: "ok".into() }]);
    }

    #[test]
    fn an_open_list_says_so() {
        let palette = |drop| Kind::Palette {
            columns: 2, automatic: "Automatic".into(), automatic_color: 0, none: String::new(), more: String::new(), drop,
        };
        let colors = |id, drop, x| Control { items: rows(&["Colors", "FF0000|Red"]), ..control(id, palette(drop), x, 9.0, 80.0, 18.0) };
        let list = Control { items: rows(&["red", "green"]), ..control("drop", Kind::Drop, 100.0, 9.0, 80.0, 18.0) };
        let form = Form {
            width: 300.0,
            height: 200.0,
            controls: vec![colors("box", true, 9.0), list, colors("open", false, 200.0)],
            ..Form::default()
        };
        let mut board = Board::open(&form, Look::default()).unwrap();
        const F4: i16 = 115;
        const ESCAPE: i16 = 27;
        for id in ["box", "drop"] {
            board.focus(id).unwrap();
            assert!(!board.list_open().unwrap(), "{id}");
            board.key("keydown", F4, 0).unwrap();
            assert!(board.list_open().unwrap(), "{id}");
            board.key("keydown", ESCAPE, 0).unwrap();
            assert!(!board.list_open().unwrap(), "{id}");
        }
        board.focus("open").unwrap();
        assert!(!board.list_open().unwrap());
    }

    #[test]
    fn a_ribbon_button_says_what_was_pressed_and_keeps_the_focus_where_it_was() {
        let picture = |color: &str| Some(format!("<svg xmlns='http://www.w3.org/2000/svg'><path fill='{color}' d='M0 0h9v9H0z'/></svg>").into());
        let button = |id: &str, large, arrow, x| Control {
            picture: picture("red"),
            value: Value::Face(Face::default()),
            ..control(id, Kind::RibbonButton { large, arrow }, x, 0.0, 40.0, 54.0)
        };
        let off = Control { enabled: false, parent: Some("group".into()), ..button("paste", true, Arrow::Split, 150.) };
        let mut form = Form {
            title: "Home".into(),
            width: 300.0,
            height: 90.0,
            controls: vec![
                control("group", Kind::RibbonGroup, 0.0, 0.0, 200.0, 69.0),
                button("bold", true, Arrow::None, 0.0),
                button("fill", true, Arrow::Split, 50.0),
                button("menu", true, Arrow::Whole, 100.0),
                off,
                control("text", Kind::Text { lines: false, secret: false, locked: false, most: 0 }, 210.0, 5.0, 60.0, 18.0),
            ],
        };
        let mut board = Board::open(&form, Look::default()).unwrap();
        board.focus("text").unwrap();
        let drawing = board.drawing().unwrap().unwrap();
        assert_eq!(drawing["pictures"].as_object().unwrap().len(), 1);
        let press = |board: &mut Board, x, y| {
            let mut events = board.mouse("mousedown", x, y, 1, 0).unwrap();
            events.extend(board.mouse("mouseup", x, y, 1, 0).unwrap());
            events
        };
        assert_eq!(press(&mut board, 20, 20), [Event::Pressed { id: "bold".into() }]);
        assert_eq!(press(&mut board, 70, 20), [Event::Pressed { id: "fill".into() }]);
        assert_eq!(press(&mut board, 70, 48), [Event::Unfolded { id: "fill".into() }]);
        assert_eq!(press(&mut board, 120, 20), [Event::Unfolded { id: "menu".into() }]);
        assert_eq!(board.focused().unwrap().as_deref(), Some("text"));
        board.leave().unwrap();
        assert_eq!(board.focused().unwrap(), None);
        let before = board.drawing().unwrap().unwrap();
        form.controls[1].value = Value::Face(Face { on: Some(true), open: false, mark: Some(0xFF0000) });
        form.controls[2].picture = picture("blue");
        form.controls[4].enabled = true;
        board.update(&form, Look::default()).unwrap();
        assert_eq!(board.focused().unwrap(), None);
        let after = board.drawing().unwrap().unwrap();
        assert_ne!(before["steps"], after["steps"]);
        // Only the new picture travels.
        assert_eq!(after["pictures"].as_object().unwrap().len(), 1);
        let described = board.described().unwrap();
        assert_eq!((&described[1]["split"], &described[2]["split"]), (&serde_json::Value::Null, &serde_json::json!("below")));
        // A button gives way to a small one without a new form.
        form.controls[2].kind = Kind::RibbonButton { large: false, arrow: Arrow::Split };
        form.controls[2].place = Place { x: 50.0, y: 0.0, w: 50.0, h: 18.0 };
        board.update(&form, Look::default()).unwrap();
        assert_eq!(press(&mut board, 60, 9), [Event::Pressed { id: "fill".into() }]);
        assert_eq!(press(&mut board, 95, 9), [Event::Unfolded { id: "fill".into() }]);
    }

    #[test]
    fn a_form_says_which_letter_is_underlined_and_where_texts_start() {
        let mut form = Form {
            title: String::new(), width: 200.0, height: 60.0,
            controls: vec![
                Control { caption: "Create Chart".into(), key: Some('t'), ..control("go", Kind::Button { default: false }, 0.0, 0.0, 90.0, 18.0) },
                Control { value: Value::Text("text".into()), ..control("text", Kind::Text { lines: false, secret: false, locked: false, most: 0 }, 0.0, 30.0, 90.0, 18.0) },
            ],
        };
        let drawn = |form: &Form| Board::open(form, Look::default()).unwrap().drawing().unwrap().unwrap()["steps"].clone();
        let first = drawn(&form);
        form.controls[0].underlined = Some(4);
        assert_eq!(drawn(&form), first);
        form.controls[0].underlined = Some(11);
        let last = drawn(&form);
        assert_ne!(last, first);
        form.controls[1].close = true;
        assert_ne!(drawn(&form), last);
        // A text too long for its place starts there, on one line.
        for (kind, wide) in [(Kind::Button { default: false }, 30.0), (Kind::Check, 50.0), (Kind::Choice { group: "g".into() }, 50.0)] {
            form.controls[0] = Control { caption: "Create Rays Chart".into(), ..control("go", kind.clone(), 0.0, 0.0, wide, 14.0) };
            let own = drawn(&form);
            form.controls[0].close = true;
            assert_ne!(drawn(&form), own, "{kind:?}");
        }
    }

    #[test]
    fn a_long_text_breaks_into_lines() {
        let (width, height) = text_size("one two three", false, None);
        let (narrow, higher) = text_size("one two three", false, Some(width / 2.0));
        assert!(narrow <= width / 2.0 && higher >= height * 2.0 + BELOW_LINES);
    }
}
