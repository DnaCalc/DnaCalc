//! UserForms on CalcForms, the MSForms library that is itself VBA.
//!
//! A project that is loaded with [`crate::LoadContext::with_calcforms`] refers to the CalcForms
//! library where other projects refer to the MSForms type library, and each form module is a class
//! that builds its controls from the saved design ([`compose`]). Showing, focus, events and
//! drawing are VBA. The host gives that code two objects by `CreateObject`: `CalcForms.Surface`,
//! which measures text and keeps the drawing, and `CalcForms.Pump`, which opens the windows of
//! the application's [`FormPresenter`](crate::forms::FormPresenter) and brings their input.

mod drawing;
mod message_link;

use crate::dialog::{self, DialogQuestion, DialogReply, Served};
use crate::events::{ModuleKind, ProjectModule};
use crate::forms::{ControlDesign, ControlKind, DECLARED_LINE, FormDesign, FormView, FormWindow, PictureFit};
use calcforms_calcvba_adapter::office::{self, PersistedControl, PersistedPage, SavedForm, WorkbookForm};
use calcforms_pal::accessibility::AccessibilitySnapshot;
use calcforms_calcvba_adapter::surface::{SURFACE_PROG_ID, SurfaceFactory};
use calcvba_com::platform::portable::{PortableDispatch, PortableObjectFactory};
use calcvba_host_api::object::{DynamicMemberCall, DynamicMemberKind, HostObjectServices};
use calcvba_host_api::{HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_runtime::Variant;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::{Rc, Weak},
    sync::Arc,
};

pub use calcforms_calcvba_adapter::session::FormInput;
pub use calcforms_calcvba_adapter::surface::SharedShaper;
pub use drawing::{LetterWidths, PageLetters};
pub use message_link::{LETTERS_MARK, MessageLink};

const PUMP_PROG_ID: &str = "CalcForms.Pump";
/// The module of CalcForms' procedures that the host calls between macros.
pub(crate) const LIFETIME_MODULE: &str = "CalcFormsWorkbookLifetime";
/// What one input to a form, or the work of its modeless windows between macros, may run.
const TURN_BLOCKS: u64 = 50_000_000;

thread_local! {
    /// The one surface of the thread's forms. A form draws itself on it whole when another form
    /// drew in between, and its window then gets the drawing.
    static SURFACE: RefCell<Option<Arc<SurfaceFactory>>> = const { RefCell::new(None) };
    /// Whether a form drew since the last `Pump.Changed`, which comes just after its `Render`.
    static DRAWN: Cell<bool> = const { Cell::new(false) };
    static WINDOWS: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
    /// Modeless forms wait for the host to serve them ([`take_due`]).
    static DUE: Cell<bool> = const { Cell::new(false) };
    static FOR_ALL: Cell<bool> = const { Cell::new(false) };
    static ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
    static NEXT_WINDOW: Cell<i32> = const { Cell::new(1) };
    static PROJECTS: RefCell<Vec<Weak<calcvba_host::OwnedSession>>> = const { RefCell::new(Vec::new()) };
}

/// Run the UserForms of every project that this thread loads from now on on CalcForms, as
/// [`crate::LoadContext::with_calcforms`] does for one.
pub fn use_for_all_projects() {
    FOR_ALL.with(|all| all.set(true));
}

pub(crate) fn for_all_projects() -> bool {
    FOR_ALL.with(Cell::get)
}

/// Set the thread's text measure: the one of the canvas that will draw the forms.
pub fn set_text_shaper(shaper: Option<SharedShaper>) {
    SURFACE.with(|surface| *surface.borrow_mut() = Some(new_surface(shaper)));
}

fn new_surface(shaper: Option<SharedShaper>) -> Arc<SurfaceFactory> {
    let shaper = shaper.unwrap_or_else(|| Arc::new(calcforms_calcvba_adapter::StubShaper));
    Arc::new(SurfaceFactory::with_shaper(shaper))
}

fn surface() -> Arc<SurfaceFactory> {
    SURFACE.with(|surface| surface.borrow_mut().get_or_insert_with(|| new_surface(None)).clone())
}

/// What the form answered to an input that asks it (`focus`, `accessibility`).
pub fn take_answer() -> Option<String> {
    ANSWER.with(|answer| answer.borrow_mut().take())
}

struct Window {
    id: i32,
    view: Rc<dyn FormView>,
    caption: String,
    frame: Option<u64>,
    /// The pictures that its page has.
    pictures: BTreeSet<u64>,
}

/// The form that the storage of `module` holds in a VBA project's compound file.
pub fn read_saved(project: &[u8], module: &str) -> Result<Arc<SavedForm>, String> {
    office::read_saved_form(project, std::path::Path::new(&format!("/{module}"))).map(Arc::new)
}

/// A form module on CalcForms, or why its design cannot run there.
pub fn compose(module: &ProjectModule, design: &FormDesign) -> Result<ProjectModule, String> {
    let caption = if design.caption.is_empty() { &module.name } else { &design.caption };
    let mut form = WorkbookForm::new(&module.name, design.inside_width.into(), design.inside_height.into());
    form.caption = caption.clone();
    form.start_up_position = design.start_up_position;
    match &design.saved {
        Some(saved) => {
            let saved = SavedForm::clone(saved.as_ref().map_err(String::clone)?);
            form.back_color = saved.back_color;
            form.picture = saved.picture;
            form.properties = saved.properties;
            form.controls = saved.controls;
        }
        None => {
            form.back_color = (design.back_color != FormDesign::default().back_color).then_some(design.back_color);
            form.picture = design.picture.clone();
            form.properties = picture_fit(design.picture_fit);
            form.controls = design.controls.iter().map(control).collect();
        }
    }
    form.cells = true;
    form.original_source = module.source.clone();
    // The place in the tab order of its container: the saved numbers, and the site order where they
    // are equal.
    let places: Vec<_> = form.controls.iter().map(|own| (own.parent, own.page, own.tab_index)).collect();
    for (at, &(parent, page, tab_index)) in places.iter().enumerate() {
        form.controls[at].tab_index = places
            .iter()
            .enumerate()
            .filter(|(other, sibling)| {
                (sibling.0, sibling.1) == (parent, page) && (sibling.2, *other) < (tab_index, at)
            })
            .count() as i16;
    }
    let (unit, generated) = form.module_and_generated_lines()?;
    let mut source = String::with_capacity(unit.source.len() * 2);
    for (at, line) in unit.source.lines().enumerate() {
        if generated.contains(&at) {
            push_own_line(&mut source, line);
        } else {
            source.push_str(line);
            source.push('\n');
        }
    }
    Ok(ProjectModule { name: module.name.clone(), source, kind: ModuleKind::CalcForm })
}

/// Add a line that the VBA editor does not show. The mark at its end is a comment, which can't
/// follow a line continuation: a continued line is joined with its next one.
fn push_own_line(source: &mut String, line: &str) {
    match line.strip_suffix(" _") {
        Some(part) => {
            source.push_str(part);
            source.push(' ');
        }
        None => {
            source.push_str(line);
            source.push_str(DECLARED_LINE);
            source.push('\n');
        }
    }
}

/// The modules a project with CalcForms forms has beside them.
pub fn support_modules() -> impl Iterator<Item = ProjectModule> {
    office::support_modules().into_iter().map(|unit| ProjectModule {
        name: unit.module_name,
        source: unit.source.lines().fold(String::new(), |mut source, line| {
            push_own_line(&mut source, line);
            source
        }),
        kind: match unit.module_kind {
            calcvba_symbol::manifest::ModuleKind::Procedural => ModuleKind::Standard,
            _ => ModuleKind::Class,
        },
    })
}

/// A control of a form that no file holds.
fn control(design: &ControlDesign) -> PersistedControl {
    use office::ControlKind as K;
    let kind = match design.kind {
        ControlKind::Label => K::Label,
        ControlKind::TextBox => K::TextBox,
        ControlKind::CommandButton => K::CommandButton,
        ControlKind::CheckBox => K::CheckBox,
        ControlKind::OptionButton => K::OptionButton,
        ControlKind::ToggleButton => K::ToggleButton,
        ControlKind::ComboBox => K::ComboBox,
        ControlKind::ListBox => K::ListBox,
        ControlKind::Frame => K::Frame,
        ControlKind::MultiPage => K::MultiPage,
        ControlKind::TabStrip => K::TabStrip,
        ControlKind::ScrollBar => K::ScrollBar,
        ControlKind::SpinButton => K::SpinButton,
        ControlKind::Image => K::Image,
    };
    let default = ControlDesign::new("", design.kind);
    let mut control = PersistedControl::new(design.name.clone(), kind);
    control.parent = design.parent;
    control.page = design.page;
    control.left = design.left.into();
    control.top = design.top.into();
    control.width = design.width.into();
    control.height = design.height.into();
    control.caption = design.caption.clone();
    control.value = design.value.clone();
    if design.kind.is_check() && control.value.is_empty() {
        control.value = "0".into();
    }
    control.tab_index = design.tab_index;
    control.visible = design.visible;
    control.enabled = design.enabled;
    control.tab_stop = design.tab_stop;
    control.default_button = design.default;
    control.cancel_button = design.cancel;
    control.word_wrap = design.word_wrap;
    control.multi_line = design.multi_line;
    control.font_name = design.font.name.clone();
    control.font_size = design.font.size.into();
    control.bold = design.font.bold;
    control.italic = design.font.italic;
    control.underline = design.font.underline;
    control.strikethrough = design.font.strikeout;
    control.accelerator = design.accelerator;
    control.tag = design.tag.clone();
    control.tip = design.tip.clone();
    control.group_name = design.group_name.clone();
    control.control_source = design.control_source.clone();
    control.row_source = design.row_source.clone();
    fn changed<T: PartialEq>(value: T, default: T) -> Option<T> {
        (value != default).then_some(value)
    }
    control.orientation = changed(design.orientation, default.orientation);
    control.back_color = changed(design.back_color, default.back_color);
    control.fore_color = changed(design.fore_color, default.fore_color);
    control.border_style = changed(design.border_style, default.border_style);
    control.special_effect = changed(design.special_effect, default.special_effect);
    control.column_count = changed(design.column_count, default.column_count);
    control.bound_column = changed(design.bound_column, default.bound_column);
    control.text_column = changed(design.text_column, default.text_column);
    control.multi_select = changed(design.multi_select, default.multi_select);
    control.min = changed(design.min, default.min);
    control.max = changed(design.max, default.max);
    control.small_change = changed(design.small_change, default.small_change);
    control.large_change = changed(design.large_change, default.large_change);
    control.pages = design
        .pages
        .iter()
        .map(|page| PersistedPage { name: page.name.clone(), caption: page.caption.clone(), ..Default::default() })
        .collect();
    if design.text_align != default.text_align {
        control.set_text_align(design.text_align);
    }
    if let Some(bits) = design.various {
        control.set_various(bits);
    }
    control.set_column_widths(&design.column_widths);
    if let Some(saved) = design.picture_position {
        control.set_picture_position(saved);
    }
    let is_combo = design.kind == ControlKind::ComboBox;
    if design.kind == ControlKind::TextBox
        && let Some(letter) = design.password_char
    {
        control.set_letter("PasswordChar", letter);
    }
    for (differs, property, value) in [
        (design.max_length != 0 && (is_combo || design.kind == ControlKind::TextBox), "MaxLength", design.max_length.to_string()),
        (is_combo && design.list_rows != default.list_rows, "ListRows", design.list_rows.to_string()),
        (is_combo && design.list_width > 0.0, "ListWidth", format!("{:.2}", design.list_width)),
        (is_combo && design.drop_list, "Style", "2".into()),
        (design.kind == ControlKind::CommandButton && !design.take_focus_on_click, "TakeFocusOnClick", "False".into()),
    ] {
        if differs {
            control.properties.push((property, value));
        }
    }
    if matches!(design.kind, ControlKind::Image | ControlKind::Frame) {
        control.properties.extend(picture_fit(design.picture_fit));
    }
    // The library shows these two kinds without their picture, as it does a MultiPage.
    if matches!(design.kind, ControlKind::CheckBox | ControlKind::OptionButton) {
        control.omitted.extend(design.picture.as_ref().map(|_| "Picture"));
    } else {
        control.picture = design.picture.clone();
    }
    control
}

fn picture_fit(fit: PictureFit) -> Vec<(&'static str, String)> {
    office::picture_fit(fit.size_mode, fit.alignment, fit.tiled)
}

/// Whether `prog_id` is one of the two objects that [`create`] makes.
pub(crate) fn is_own_class(prog_id: &str) -> bool {
    [SURFACE_PROG_ID, PUMP_PROG_ID].iter().any(|own| own.eq_ignore_ascii_case(prog_id))
}

/// The host object for one of CalcForms' two ProgIDs.
pub(crate) fn create(prog_id: &str) -> Option<HostObject> {
    if prog_id.eq_ignore_ascii_case(SURFACE_PROG_ID) {
        return Some(HostSide::object(HostSide::Surface(surface().create())));
    }
    prog_id
        .eq_ignore_ascii_case(PUMP_PROG_ID)
        .then(|| HostSide::object(HostSide::Pump))
}

enum HostSide {
    Surface(Box<dyn PortableDispatch>),
    Pump,
}

/// Not an interface of any library: the objects are only called by name.
const INTERFACE: InterfaceId = *b"CalcForms.Host.1";

impl HostSide {
    fn object(self) -> HostObject {
        let own = Rc::new(self);
        let identity = Rc::as_ptr(&own).cast();
        // SAFETY: the retained payload and the services keep this identity live.
        unsafe { HostObject::new_with_services(INTERFACE, vec![], own.clone(), identity, own) }
    }
}

impl HostObjectServices for HostSide {
    fn changes_arguments(&self) -> bool {
        false
    }

    fn invoke_dynamic(
        &self,
        call: &DynamicMemberCall,
        args: &mut [Variant],
        context: &mut TypedContext,
    ) -> Result<Variant, TypedFault> {
        let member = call.name.as_deref().unwrap_or_default();
        match self {
            Self::Surface(object) => {
                if member.eq_ignore_ascii_case("SubmitPatch") {
                    DRAWN.with(|drawn| drawn.set(true));
                }
                match call.kind {
                    DynamicMemberKind::Get if args.is_empty() => object.get(member),
                    _ => object.invoke(member, args),
                }
            }
            Self::Pump => pump(member, args, context),
        }
        .map_err(|description| TypedFault {
            number: 5,
            description,
            source: None,
            help_file: None,
            help_context: None,
        })
    }
}

fn pump(member: &str, args: &[Variant], context: &mut TypedContext) -> Result<Variant, String> {
    let text = |at: usize| args.get(at).and_then(Variant::as_bstr).map(|text| text.to_string()).unwrap_or_default();
    let number = |at: usize| args.get(at).and_then(Variant::as_f64).unwrap_or(0.0);
    let whole = |at: usize| args.get(at).and_then(Variant::as_i32).unwrap_or(0);
    let nothing = || Ok(Variant::from_string(""));
    match member.to_ascii_lowercase().as_str() {
        "opened" => {
            let presenter = crate::forms::presenter()
                .ok_or("UserForm.Show requires a window")?;
            let modal = args.get(4).and_then(Variant::as_bool).unwrap_or(true);
            let place = whole(5) as i16;
            let corner = |at| (!matches!(place, 1 | 2)).then(|| number(at) as f32);
            let window = FormWindow {
                caption: text(1),
                modal,
                geometry: [corner(6), corner(7), Some(number(2) as f32), Some(number(3) as f32)],
                start_up_position: place,
                model: None,
                drawn: true,
            };
            let view = presenter.present(&window)?;
            let id = NEXT_WINDOW.with(|next| next.replace(next.get() + 1));
            WINDOWS.with(|windows| {
                windows.borrow_mut().push(Window {
                    id,
                    view,
                    caption: text(1),
                    frame: None,
                    pictures: BTreeSet::new(),
                })
            });
            Ok(Variant::from_i32(id))
        }
        "corner" => match view(whole(0)).and_then(|view| view.corner()) {
            Some([left, top]) => Ok(Variant::from_string(format!("{left}\t{top}"))),
            None => nothing(),
        },
        "changed" => {
            changed(whole(0), text(1), [number(2), number(3)]).map(Variant::from_bool)
        }
        "described" => {
            if let Some(view) = view(whole(0)) {
                view.describe(&described(&text(1))?)?;
            }
            Ok(Variant::empty())
        }
        "nextinput" => {
            let view = view(whole(0)).ok_or("the form's window has closed")?;
            // The person's next step gets a budget of its own, as an event does.
            context.remaining_blocks = context.remaining_blocks.max(TURN_BLOCKS);
            let input = if !view.visible() {
                None
            } else if view.holds_thread() {
                view.next_input()?
            } else {
                input_after_pause(&*view)?
            };
            Ok(Variant::from_string(input.unwrap_or_else(|| FormInput::Close.turn())))
        }
        "waitinginput" => match view(whole(0)) {
            Some(view) if !view.visible() => Ok(Variant::from_string(FormInput::Close.turn())),
            Some(view) => {
                let input = view.try_input()?;
                if input.is_some() {
                    context.remaining_blocks = context.remaining_blocks.max(TURN_BLOCKS);
                }
                Ok(Variant::from_string(input.unwrap_or_default()))
            }
            None => nothing(),
        },
        "copied" => {
            if let Some(view) = view(whole(0)) {
                view.copy(&text(1))?;
            }
            Ok(Variant::empty())
        }
        "pointer" => {
            if let Some(view) = view(whole(0)) {
                view.show_pointer(whole(1))?;
            }
            Ok(Variant::empty())
        }
        "answer" => {
            ANSWER.with(|answer| *answer.borrow_mut() = Some(text(0)));
            Ok(Variant::empty())
        }
        "closed" => {
            let closed = WINDOWS.with(|windows| {
                let mut windows = windows.borrow_mut();
                let at = windows.iter().position(|window| window.id == whole(0))?;
                Some(windows.remove(at))
            });
            if let Some(window) = closed {
                window.view.close();
            }
            Ok(Variant::empty())
        }
        _ => Err(format!("CalcForms.Pump has no {member}")),
    }
}

/// The input of a window that should not hold the thread: the run is parked at this call until there is some.
/// A run that cannot be parked holds the thread after all, where the window can.
fn input_after_pause(view: &dyn FormView) -> Result<Option<String>, String> {
    loop {
        let mut input = Ok(None);
        let served = dialog::serve(|| {
            input = view.try_input();
            matches!(input, Ok(None)).then_some(DialogQuestion::FormInput)
        });
        match served {
            Some(Served::Withdrawn) => return input,
            // It may have been another form's.
            Some(Served::Reply(DialogReply::FormInput)) => {}
            Some(Served::Later) => return Err("The form waits for the person".into()),
            Some(Served::CannotWait) | None if view.can_hold_thread() => return view.next_input(),
            Some(Served::Reply(_) | Served::CannotWait) | None => {
                return Err("A modal form cannot wait for the person here".into());
            }
        }
    }
}

fn view(id: i32) -> Option<Rc<dyn FormView>> {
    WINDOWS.with(|windows| {
        windows.borrow().iter().find(|window| window.id == id).map(|window| window.view.clone())
    })
}

/// The visible controls of CalcForms' accessibility rows, as the page reads them. The form itself is
/// the first, without a name, and has the focus when no control does.
fn described(rows: &str) -> Result<String, String> {
    let list = AccessibilitySnapshot::parse(rows).map_err(|error| format!("{error:?}"))?;
    let controls: Vec<_> = list
        .nodes
        .iter()
        .filter(|node| node.visible)
        .map(|node| {
            serde_json::json!({
                "role": node.role, "name": if node.role == "form" { "" } else { &node.name },
                "value": node.value, "caption": node.caption, "tip": node.tip,
                "enabled": node.enabled, "focused": node.focused, "focusable": node.focusable,
                "place": node.place, "tab": node.tab_index,
                "start": node.selection_start, "length": node.selection_length, "chosen": node.selection_text,
                "rows": node.row_count, "multiLine": node.patterns.iter().any(|pattern| pattern == "multiline"),
            })
        })
        .collect();
    Ok(serde_json::Value::from(controls).to_string())
}

/// Tell a window its caption, its size and its drawing, each where it changed. Gives whether the
/// drawing did: what a screen reader hears of the form then differs too.
fn changed(id: i32, caption: String, size: [f64; 2]) -> Result<bool, String> {
    let scene = if DRAWN.with(|drawn| drawn.replace(false)) { surface().snapshot()?.scene } else { None };
    let (view, new_caption, post, pictures) = WINDOWS.with(|windows| {
        let mut windows = windows.borrow_mut();
        let window = windows
            .iter_mut()
            .find(|window| window.id == id)
            .ok_or("the form's window has closed")?;
        let new_caption = window.caption != caption;
        window.caption.clone_from(&caption);
        let post = scene.filter(|scene| window.frame != Some(scene.frame_hash));
        let mut pictures = serde_json::Map::new();
        if let Some(scene) = &post {
            window.frame = Some(scene.frame_hash);
            for picture in drawing::pictures(scene) {
                if window.pictures.insert(picture.handle.0) {
                    pictures.insert(picture.handle.0.to_string(), drawing::data_url(&picture).into());
                }
            }
        }
        Ok::<_, String>((window.view.clone(), new_caption, post, pictures))
    })?;
    if new_caption {
        view.set_caption(&caption)?;
    }
    let Some(scene) = post else { return Ok(false) };
    let mut state = serde_json::json!({ "width": size[0], "height": size[1], "steps": drawing::steps(&scene) });
    if !pictures.is_empty() {
        state["pictures"] = pictures.into();
    }
    view.post(&state.to_string())?;
    Ok(true)
}

/// The session of a project with CalcForms forms, for the calls between macros.
pub(crate) fn attach(session: Weak<calcvba_host::OwnedSession>) {
    PROJECTS.with(|projects| {
        let mut projects = projects.borrow_mut();
        projects.retain(|project| project.strong_count() > 0);
        projects.push(session);
    });
}

/// The end of a macro, or its `DoEvents`: the modeless forms it showed activate, take their
/// waiting input when `take_input` says so, and draw themselves. Where the person's input and
/// answers come between two calls, the forms' code must be able to pause, so the host serves the
/// forms by [`crate::events::EventProject::serve_forms`] when this has ended.
pub(crate) fn settle(take_input: bool) -> Result<(), TypedFault> {
    if WINDOWS.with(|windows| windows.borrow().iter().any(|window| !window.view.holds_thread())) {
        DUE.set(true);
        return Ok(());
    }
    call_projects("CalcFormsHostSettle", &[Variant::from_bool(take_input)])
}

/// Whether forms wait to be served since the last call.
pub fn take_due() -> bool {
    DUE.take()
}

/// The outermost run failed: the modeless forms it showed go away without their events.
pub(crate) fn end_failed_run() {
    // The run's own error is the one to report.
    let _ = call_projects("CalcFormsHostEndUnactivated", &[]);
}

fn call_projects(procedure: &str, args: &[Variant]) -> Result<(), TypedFault> {
    if WINDOWS.with(|windows| windows.borrow().is_empty()) {
        return Ok(());
    }
    let projects: Vec<_> = PROJECTS.with(|projects| projects.borrow().iter().filter_map(Weak::upgrade).collect());
    for session in projects {
        let Some(found) = session
            .procedures()
            .find(|found| found.module == LIFETIME_MODULE && found.name == procedure)
            .cloned()
        else {
            continue;
        };
        let result = session.bind_procedure(&found).and_then(|bound| {
            match session.call_bound(&bound, args, TURN_BLOCKS) {
                // `DoEvents`: the project's own macro is running.
                Err(calcvba_host::Error::Reentry) => session.call_bound_reentrant(&bound, args),
                other => other,
            }
        });
        result.map_err(|error| TypedFault {
            number: 438,
            description: error.to_string(),
            source: None,
            help_file: None,
            help_context: None,
        })?;
    }
    Ok(())
}
