//! UserForms on CalcForms, the MSForms library that is itself VBA.
//!
//! A project with forms refers to the CalcForms library where other projects refer to the MSForms
//! type library, and each form module is a class that builds its controls from the saved design
//! ([`compose`]). Showing, focus, events and
//! drawing are VBA. The host gives that code two objects by `CreateObject`: `CalcForms.Surface`,
//! which measures text and keeps the drawing, and `CalcForms.Pump`, which opens the windows of
//! the application's [`FormPresenter`](crate::forms::FormPresenter) and brings their input.

mod message_link;

use crate::dialog::{self, DialogQuestion, DialogReply, Served};
use crate::events::{ModuleKind, ProjectModule};
use crate::forms::{FormView, FormWindow};
use calcforms_calcvba_adapter::office::{self, WorkbookForm};
use calcforms_calcvba_adapter::sheet;
use calcforms_calcvba_adapter::surface::{SURFACE_PROG_ID, SurfaceFactory};
use calcvba_com::platform::portable::{PortableDispatch, PortableObjectFactory};
use calcvba_host_api::object::{DynamicMemberCall, DynamicMemberKind, HostObjectServices};
use calcvba_host_api::{HostObject, InterfaceId, TypedContext, TypedFault};
use calcvba_runtime::{ObjectRefExt, Variant};
use calc_func::value::SheetId;
use calc_object_model::{InvokeKind, Member, ObjectKey, ReportItem};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, VecDeque},
    rc::{Rc, Weak},
    sync::Arc,
};

pub use calcforms_calcvba_adapter::office::{ControlKind, PersistedControl, PersistedPage, SavedForm};
pub use calcforms_calcvba_adapter::session::{FormInput, Picking};
pub use sheet::{SheetControls, SheetState, read_control as read_sheet_control, new_control as new_sheet_control, write_control as write_sheet_control};
pub use calcforms_calcvba_adapter::surface::SharedShaper;
pub use calc_form_drawing::{LetterWidths, PageLetters};
use calc_form_drawing as drawing;
pub use message_link::{LETTERS_MARK, MessageLink};

pub(crate) use sheet::{SHEET_CONTROLS_MODULE, TURN_SHEET_CONTROLS};

/// Ends each line that a compile puts among a module's own lines. The VBA editor does not show these
/// lines, so line numbers leave them out.
pub const DECLARED_LINE: &str = " ' DNA Calc: a control of the form";

const PUMP_PROG_ID: &str = "CalcForms.Pump";
/// The module of CalcForms' procedures that the host calls between macros.
pub(crate) const LIFETIME_MODULE: &str = "CalcFormsWorkbookLifetime";
/// Its procedure that shows the form of the name it gets.
const SHOW: &str = "CalcFormsHostShowForm";
pub const SHOW_FORM: &str = "CalcFormsWorkbookLifetime.CalcFormsHostShowForm";
/// What loads and unloads a form that another project of the workbook made.
pub(crate) const LOAD_FORM: &str = "CalcFormsWorkbookLifetime.CalcFormsHostLoad";
pub(crate) const UNLOAD_FORM: &str = "CalcFormsWorkbookLifetime.CalcFormsHostUnload";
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
    static ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
    static NEXT_WINDOW: Cell<i32> = const { Cell::new(1) };
    /// The sheets whose controls run on CalcForms.
    static SHEETS: RefCell<Vec<ControlSheet>> = const { RefCell::new(Vec::new()) };
    static PROJECTS: RefCell<Vec<Weak<calcvba_host::OwnedSession>>> = const { RefCell::new(Vec::new()) };
}

fn live_projects() -> Vec<Rc<calcvba_host::OwnedSession>> {
    PROJECTS.with_borrow(|projects| projects.iter().filter_map(Weak::upgrade).collect())
}

/// The library procedures published by the live form projects and whether they came from
/// stored code. Ask only when measuring, so an ordinary session does no accounting.
pub fn jit_made() -> impl Iterator<Item = (String, bool)> {
    live_projects()
        .into_iter()
        .flat_map(|session| session.jit_made())
        .filter(|body| body.project == "MSForms")
        .map(|body| (body.procedure, body.stored))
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

/// A sheet object and the module of the project that holds its controls.
struct ControlSheet {
    space: usize,
    sheet: ObjectKey,
    session: Weak<calcvba_host::OwnedSession>,
    module: String,
}

struct Window {
    id: i32,
    view: Rc<dyn FormView>,
    /// An [`AnsweredWindow`].
    answered: bool,
    caption: String,
    frame: Option<u64>,
    /// The pictures that its page has.
    pictures: BTreeSet<u64>,
}

/// The window of a form in a run that nobody watches, whose caller said to close it
/// ([`crate::dialog::DialogAnswers::userform_close`])
/// or gave it [`FormStep`]s ([`play`]), after which it closes too.
struct AnsweredWindow {
    open: Cell<bool>,
    steps: RefCell<VecDeque<FormStep>>,
    /// The turns of the step under way.
    turns: RefCell<VecDeque<String>>,
    /// What the form last said of its controls.
    controls: RefCell<serde_json::Value>,
    /// How often it asked the form to close.
    closed: Cell<u8>,
}

/// What a run that nobody watches does in a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormStep {
    /// Press the control in its middle.
    Press(String),
    /// Press the control and type this text over what it holds.
    Type(String, String),
}

thread_local! {
    static PLAYED: RefCell<Option<(String, VecDeque<FormStep>)>> = const { RefCell::new(None) };
}

/// Do `run`. The first window of the form `name` in it takes `steps` and then closes.
pub fn play<R>(name: &str, steps: Vec<FormStep>, run: impl FnOnce() -> R) -> R {
    PLAYED.with(|played| *played.borrow_mut() = Some((name.to_owned(), steps.into())));
    let result = run();
    PLAYED.with(|played| played.borrow_mut().take());
    result
}

fn played(name: &str) -> Option<VecDeque<FormStep>> {
    PLAYED.with(|played| {
        let mut played = played.borrow_mut();
        played.take_if(|(form, _)| form.eq_ignore_ascii_case(name)).map(|(_, steps)| steps)
    })
}

impl AnsweredWindow {
    fn new(steps: VecDeque<FormStep>) -> Self {
        Self { open: Cell::new(true), steps: steps.into(), turns: RefCell::default(), controls: RefCell::default(), closed: Cell::new(0) }
    }

    fn next(&self) -> Result<Option<String>, String> {
        if let Some(turn) = self.turns.borrow_mut().pop_front() {
            return Ok(Some(turn));
        }
        let Some(step) = self.steps.borrow_mut().pop_front() else {
            // A form whose QueryClose sets Cancel would wait for ever.
            self.closed.set(self.closed.get() + 1);
            return if self.closed.get() > 3 { Err("The form refuses to close.".into()) } else { Ok(None) };
        };
        let (FormStep::Press(name) | FormStep::Type(name, _)) = &step;
        let controls = self.controls.borrow();
        let control = controls.as_array().into_iter().flatten()
            .find(|control| control["name"].as_str().is_some_and(|own| own.eq_ignore_ascii_case(name)))
            .ok_or_else(|| {
                let shown: Vec<_> = controls.as_array().into_iter().flatten().filter_map(|control| control["name"].as_str()).collect();
                format!("The form shows no control {name}, only {}.", shown.join(", "))
            })?;
        if control["enabled"] != true {
            return Err(format!("The control {name} is disabled."));
        }
        let [left, top, width, height] = [0, 1, 2, 3].map(|at| control["place"][at].as_f64().unwrap_or_default());
        let (x, y) = ((left + width / 2.0) as i32, (top + height / 2.0) as i32);
        let mut turns = self.turns.borrow_mut();
        turns.extend(["mousedown", "mouseup"].map(|kind| format!("mouse\t{kind}\t{x}\t{y}\t1\t0")));
        if let FormStep::Type(_, text) = &step {
            turns.push_back("key\tkeydown\t65\t2".into());
            turns.push_back(format!("char\t{text}"));
        }
        Ok(turns.pop_front())
    }
}

impl FormView for AnsweredWindow {
    fn visible(&self) -> bool {
        self.open.get()
    }
    fn close(&self) {
        self.open.set(false);
    }
    fn describe(&self, controls: &str) -> Result<(), String> {
        *self.controls.borrow_mut() = serde_json::from_str(controls).map_err(|error| error.to_string())?;
        Ok(())
    }
    fn set_caption(&self, _caption: &str) -> Result<(), String> {
        Ok(())
    }
    fn next_input(&self) -> Result<Option<String>, String> {
        self.next()
    }
    fn try_input(&self) -> Result<Option<String>, String> {
        Ok(Some(self.next()?.unwrap_or_else(|| FormInput::Close.turn())))
    }
}

/// A form as the designer saved it.
#[derive(Clone, Debug, PartialEq)]
pub struct FormDesign {
    /// The window's title: the form's name when empty.
    pub caption: String,
    /// The client area (the form's InsideWidth and InsideHeight), points.
    pub inside_width: f64,
    pub inside_height: f64,
    /// Where Show puts the form: 0 Manual, 1 CenterOwner, 2 CenterScreen, 3 Windows Default.
    pub start_up_position: i16,
    pub saved: SavedForm,
}

impl Default for FormDesign {
    /// A new form's (Excel 20625).
    fn default() -> Self {
        Self {
            caption: String::new(),
            inside_width: 228.0,
            inside_height: 150.75,
            start_up_position: 1,
            saved: SavedForm::default(),
        }
    }
}

impl FormDesign {
    /// The form that the storage of `module` holds in a VBA project's compound file. Of a form that
    /// can't be read only the names of its controls are kept: it opens empty, and its code compiles.
    pub fn read(project: &[u8], module: &str) -> Self {
        let at = format!("/{module}");
        let at = std::path::Path::new(&at);
        let saved = office::read_saved_form(project, at)
            .unwrap_or_else(|_| SavedForm { missing: office::saved_names(project, at), ..Default::default() });
        let mut design = Self { caption: saved.caption.clone(), saved, ..Default::default() };
        if let Some(size) = design.saved.size {
            (design.inside_width, design.inside_height) = size;
        }
        design
    }

    /// The names that the form's controls and pages give its class.
    pub fn members(&self) -> impl Iterator<Item = &str> {
        let own = self.saved.controls.iter().flat_map(|control| {
            let pages = if control.kind == ControlKind::MultiPage { &control.pages[..] } else { &[] };
            std::iter::once(&control.name).chain(pages.iter().map(|page| &page.name))
        });
        let is_name = |name: &&String| {
            name.starts_with(char::is_alphabetic) && name.chars().all(|letter| letter.is_alphanumeric() || letter == '_')
        };
        // They come from the file and go into the text of a module.
        own.chain(&self.saved.missing).filter(is_name).map(String::as_str)
    }
}

/// A form module on CalcForms, or why its design cannot run there.
pub fn compose(module: &ProjectModule, design: &FormDesign) -> Result<ProjectModule, String> {
    let caption = if design.caption.is_empty() { &module.name } else { &design.caption };
    let mut form = WorkbookForm::new(&module.name, design.inside_width, design.inside_height);
    form.caption = caption.clone();
    form.start_up_position = design.start_up_position;
    let saved = design.saved.clone();
    form.back_color = saved.back_color;
    form.picture = saved.picture;
    form.mouse_icon = saved.mouse_icon;
    form.properties = saved.properties;
    form.controls = saved.controls;
    form.missing = saved.missing;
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
    // The module's own lines keep their ends, for the editor that takes them back.
    let end = if module.source.contains("\r\n") { "\r\n" } else { "\n" };
    let mut source = String::with_capacity(unit.source.len() * 2);
    for (at, line) in unit.source.lines().enumerate() {
        if generated.contains(&at) {
            push_own_line(&mut source, line);
        } else {
            source.push_str(line);
            source.push_str(end);
        }
    }
    Ok(ProjectModule { name: module.name.clone(), source, kind: ModuleKind::Form })
}

/// Code that the VBA editor does not show.
pub(crate) fn own_lines(code: &str) -> String {
    let mut source = String::new();
    code.lines().for_each(|line| push_own_line(&mut source, line));
    source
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

/// The code of a form with a variable for each of its controls: what a compile that runs nothing needs
/// to know of the form.
pub fn declare_members(source: &str, design: &FormDesign) -> String {
    let mut seen = BTreeSet::new();
    let mut out = source[..declarations_start(source)].to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    for name in design.members().filter(|name| seen.insert(name.to_lowercase())) {
        push_own_line(&mut out, &format!("Public {name} As Object"));
    }
    out.push_str(&source[declarations_start(source)..]);
    out
}

/// Where a module's declarations can begin: after its `Option` statements and `Attribute` lines.
fn declarations_start(source: &str) -> usize {
    source
        .split_inclusive('\n')
        .take_while(|line| {
            let line = line.trim_start().to_ascii_lowercase();
            line.is_empty() || ["'", "option ", "attribute "].iter().any(|start| line.starts_with(start))
        })
        .map(str::len)
        .sum()
}

/// A worksheet's module with the controls on the sheet as its members.
pub fn compose_sheet(source: &str, controls: &SheetControls) -> Result<String, String> {
    let (declarations, procedures) = controls.members()?;
    let at = declarations_start(source);
    let mut out = String::with_capacity(source.len() + 2 * (declarations.len() + procedures.len()));
    out.push_str(&source[..at]);
    if at > 0 && !out.ends_with('\n') {
        out.push('\n');
    }
    declarations.lines().for_each(|line| push_own_line(&mut out, line));
    out.push_str(&source[at..]);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    procedures.lines().for_each(|line| push_own_line(&mut out, line));
    focus_events(source, controls).lines().for_each(|line| push_own_line(&mut out, line));
    Ok(out)
}

/// A control on a sheet has GotFocus and LostFocus where the same control on a form has Enter and Exit: the module's
/// handlers are called from those.
fn focus_events(source: &str, controls: &SheetControls) -> String {
    let source = source.to_ascii_lowercase();
    let has = |procedure: String| {
        let procedure = procedure.to_ascii_lowercase();
        source.lines().any(|line| {
            let mut words = line.split(|c: char| c.is_whitespace() || c == '(').filter(|word| !word.is_empty());
            let first = words.find(|word| !matches!(*word, "private" | "public" | "friend" | "static"));
            first == Some("sub") && words.next() == Some(procedure.as_str())
        })
    };
    let mut own = String::new();
    for PersistedControl { name, .. } in &controls.controls {
        for (event, parameters, handler) in [("Enter", "", "GotFocus"), ("Exit", "ByVal Cancel As MSForms.ReturnBoolean", "LostFocus")] {
            if has(format!("{name}_{handler}")) && !has(format!("{name}_{event}")) {
                own.push_str(&format!("Private Sub {name}_{event}({parameters})\n    {name}_{handler}\nEnd Sub\n"));
            }
        }
    }
    own
}

const OLE_MEMBER: &str = "CalcFormsHostOleMember";
/// Reads or sets a property of a sheet's control. `Member` "" gives the class, and "First" sets what Excel gives a new
/// control on a sheet: the font of the workbook's Normal style on whole pixels, and the colors of a window.
const OLE_MEMBER_SOURCE: &str = "\
Public Function CalcFormsHostOleMember(ByVal Sheet As String, ByVal Name As String, ByVal Member As String, ByVal Puts As Boolean, ByVal Value As Variant) As Variant
    Dim Control As Object
    Set Control = CalcFormsHostSheetControl(Sheet, Name)
    If Member = \"\" Then
        CalcFormsHostOleMember = TypeName(Control)
    ElseIf Puts And Member = \"Name\" Then
        Dim Own As MSForms.IOxControl
        Set Own = Control
        Own.Core.Name = Value
    ElseIf Puts And Member = \"First\" Then
        On Error Resume Next
        Control.Caption = Name
        With ThisWorkbook.Styles(\"Normal\").Font
            Control.Font.Name = .Name
            Control.Font.Size = Round(.Size * 4 / 3) * 0.75
        End With
        Select Case TypeName(Control)
        Case \"CheckBox\", \"OptionButton\"
            Control.BackColor = &H80000005
            Control.ForeColor = &H80000008
            Control.GroupName = Value
        Case \"Label\"
            Control.BackColor = &H80000005
            Control.ForeColor = &H80000008
        Case \"ScrollBar\"
            Control.Max = 32767
        Case \"Image\"
            Control.BorderStyle = 1
        End Select
        Err.Clear
    ElseIf Puts Then
        VBA.CallByName Control, Member, VBA.vbLet, Value
    Else
        CalcFormsHostOleMember = VBA.CallByName(Control, Member, VBA.vbGet)
    End If
End Function
";

/// The class whose objects hold the controls that a macro puts on sheets it made: their own modules come only when the
/// project starts anew.
const NEW_SHEETS_CLASS: &str = "CalcFormsNewSheets";
const TAKE_NEW_SHEET: &str = "CalcFormsHostTakeSheet";
const NEW_SHEETS_SOURCE: &str = "\
Public Function CalcFormsHostNewSheet(ByVal Sheet As String, Optional ByVal Own As Object = Nothing) As CalcFormsNewSheets
    Static Made As Collection
    Dim One As CalcFormsNewSheets
    If Made Is Nothing Then Set Made = New Collection
    If Not Own Is Nothing Then
        Set One = New CalcFormsNewSheets
        Set One.CalcFormsHostSheet = Own
        Made.Add One, Sheet
    End If
    Set CalcFormsHostNewSheet = Made(Sheet)
End Function
Public Sub CalcFormsHostTakeSheet(ByVal Sheet As String, ByVal Own As Object)
    CalcFormsHostNewSheet Sheet, Own
End Sub
";

/// The class module for the controls on sheets that a macro makes: what a sheet's own module gets, for the sheet it is told.
pub fn new_sheets_module() -> Result<ProjectModule, String> {
    let controls = SheetControls { module: NEW_SHEETS_CLASS.into(), controls: Vec::new() };
    let source = compose_sheet("Option Explicit\n", &controls)?
        .replace("Me.Range(", "CalcFormsHostSheet.Range(")
        .replace("Me.OLEObjects(", "CalcFormsHostSheet.OLEObjects(");
    let (options, rest) = source.split_at(declarations_start(&source));
    let mut source = options.to_owned();
    push_own_line(&mut source, "Public CalcFormsHostSheet As Object");
    source.push_str(rest);
    Ok(ProjectModule { name: NEW_SHEETS_CLASS.into(), source, kind: ModuleKind::Class })
}

/// The module that a project with controls on its sheets has beside them. One that `adds_controls` also finds those on the
/// sheets of [`new_sheets_module`].
pub fn sheet_controls_module(sheets: &[SheetControls], adds_controls: bool) -> ProjectModule {
    let of = |sheets: &[SheetControls]| sheet::sheet_controls_module(sheets);
    let mut unit = of(sheets);
    let mut source = String::new();
    if adds_controls {
        let new = SheetControls { module: NEW_SHEETS_CLASS.into(), controls: Vec::new() };
        let all: Vec<_> = sheets.iter().map(|own| SheetControls { module: own.module.clone(), controls: Vec::new() }).chain([new]).collect();
        // What no sheet's module answers for is on a new sheet. Those are built when a macro makes them.
        unit.source = of(&all)
            .source
            .replace(&format!("    {NEW_SHEETS_CLASS}.{}\n", "CalcFormsHostBuildControls"), "")
            .replace(&format!("Case LCase$(\"{NEW_SHEETS_CLASS}\"): "), "Case Else: ")
            .replace(&format!("{NEW_SHEETS_CLASS}."), "CalcFormsHostNewSheet(Sheet).");
    }
    let new_sheets = if adds_controls { NEW_SHEETS_SOURCE } else { "" };
    unit.source.lines().chain(OLE_MEMBER_SOURCE.lines()).chain(new_sheets.lines()).for_each(|line| push_own_line(&mut source, line));
    ProjectModule { name: unit.module_name, source, kind: ModuleKind::Standard }
}

/// The modules a project with CalcForms forms has beside them. `forms` are the names of its forms.
///
/// A project that `writes_forms` asks its changed self for a form it does not know.
pub fn support_modules<'f>(forms: impl IntoIterator<Item = &'f str>, writes_forms: bool) -> impl Iterator<Item = ProjectModule> {
    let forms: Vec<_> = forms.into_iter().collect();
    // [`play`] of a form that no macro shows.
    let mut show = format!("Public Sub {SHOW}(ByVal Name As String)\n    Select Case LCase$(Name)\n");
    for form in forms.iter().filter(|form| form.chars().all(|letter| letter == '_' || letter.is_alphanumeric())) {
        show.push_str(&format!("        Case \"{}\": {form}.Show\n", form.to_lowercase()));
    }
    show.push_str("        Case Else: Err.Raise 424\n    End Select\nEnd Sub\n");
    office::support_modules(forms).into_iter().map(move |mut unit| {
        if unit.module_name == LIFETIME_MODULE {
            unit.source.push_str(&show);
        }
        if writes_forms { with_written_forms(unit) } else { unit }
    }).map(|unit| ProjectModule {
        name: unit.module_name,
        source: own_lines(&unit.source),
        kind: match unit.module_kind {
            calcvba_symbol::manifest::ModuleKind::Procedural => ModuleKind::Standard,
            _ => ModuleKind::Class,
        },
    })
}

/// A project that a macro is changing goes on as it began, and what the macro wrote runs in the changed one. So the running
/// project asks that one for each form, which may be new or drawn again, and to load or unload a form of its. Where nothing
/// changed, `Application.Run` stays in this project.
fn with_written_forms(mut unit: calcvba_symbol::manifest::ModuleUnit) -> calcvba_symbol::manifest::ModuleUnit {
    let mut source = unit.source.replace("\r\n", "\n");
    if unit.module_name == "CalcFormsUserForms" {
        source = source
            .replace("    Set Add = NewForm(LCase$(Name))\n    Load Add\n", &format!(
                "    Set Add = Application.Run(\"{LIFETIME_MODULE}.CalcFormsHostMake\", Name)\n    \
                 If Not TypeOf Add Is ICalcFormsLifecycle Then Asked = True\n",
            ))
            .replace("    Count = Forms.Count\n", &format!("    Count = Forms.Count\n    If Asked Then Count = Count + Application.Run(\"{LIFETIME_MODULE}.CalcFormsHostCount\")\n"))
            .replace("    If Index < 0 Or Index >= Forms.Count Then Err.Raise 9\n", &format!(
                "    If Asked And Index >= Forms.Count Then\n        \
                 Set Item = Application.Run(\"{LIFETIME_MODULE}.CalcFormsHostItem\", Index - Forms.Count)\n        Exit Property\n    End If\n    \
                 If Index < 0 Or Index >= Forms.Count Then Err.Raise 9\n",
            ))
            .replace("Private Forms As Collection\n", "Private Forms As Collection\nPrivate Asked As Boolean\n");
        source.push_str("\
Public Function CalcFormsHostNew(ByVal Name As String) As Object
    Set CalcFormsHostNew = NewForm(LCase$(Name))
    Load CalcFormsHostNew
End Function
");
    } else if unit.module_name == LIFETIME_MODULE {
        for (member, call) in [("Load", "Load"), ("Unload", "Unload")] {
            let head = format!("Public Sub {member}(ByVal Form As Object)\n");
            source = source.replace(&head, &format!(
                "{head}    If Not Form Is Nothing Then\n        If Not TypeOf Form Is ICalcFormsLifecycle Then\n            \
                 Application.Run \"{LIFETIME_MODULE}.CalcFormsHost{call}\", Form\n            Exit Sub\n        End If\n    End If\n",
            ));
        }
        source.push_str("\
Public Function CalcFormsHostMake(ByVal Name As String) As Object
    Set CalcFormsHostMake = UserForms.CalcFormsHostNew(Name)
End Function
Public Function CalcFormsHostCount() As Long
    CalcFormsHostCount = UserForms.Count
End Function
Public Function CalcFormsHostItem(ByVal Index As Long) As Object
    Set CalcFormsHostItem = UserForms.Item(Index)
End Function
Public Sub CalcFormsHostLoad(ByVal Form As Object)
    Dim Lifecycle As ICalcFormsLifecycle
    If Not TypeOf Form Is ICalcFormsLifecycle Then Err.Raise 361
    Set Lifecycle = Form
    Load Form
End Sub
Public Sub CalcFormsHostUnload(ByVal Form As Object)
    If Not TypeOf Form Is ICalcFormsLifecycle Then Err.Raise 361
    Unload Form
End Sub
");
    }
    unit.source = source;
    unit
}

/// The modules of a project without forms whose macros make forms and show them.
pub fn written_forms_modules() -> impl Iterator<Item = ProjectModule> {
    support_modules([], true).map(|mut module| {
        // LoadPicture needs CalcForms itself.
        if let Some(from) = module.source.find("Public Function LoadPicture")
            && let Some(to) = module.source[from..].find("End Function")
        {
            module.source.replace_range(from..from + to + "End Function".len(), "");
        }
        module
    })
}

/// Whether macros with this code may show a form that they made: they reach the project's modules and `UserForms`.
pub fn writes_forms(source: &str) -> bool {
    let source = source.to_ascii_lowercase();
    source.contains("vbcomponents") && source.contains("userforms")
}

/// A form's design is an object of the object model, and the controls of a running form are classes of CalcForms. A module that
/// works on designs may hold either in a variable of a type of MSForms, so there these are plain object variables.
pub fn design_variables(source: &str) -> String {
    if !source.to_ascii_lowercase().contains(".designer") {
        return source.to_owned();
    }
    // Constants of MSForms are numbers.
    as_objects(source, " as msforms.", |name| !name.starts_with("fm"))
}

/// A variable of the type Control takes a control of any class, and its members are those of the control's own class. No
/// class of CalcForms stands for that, so it is a plain object variable, which also takes the variable's place where a
/// procedure asks for a `ByRef Control`.
pub fn control_variables(source: &str) -> String {
    let source = as_objects(source, " as msforms.", |name| name == "control");
    as_objects(&source, " as ", |name| name == "control")
}

/// `source` with `As Object` for the types that follow `marker` (in lower case) and that `takes` chooses by their
/// lower-case name. Variables with events keep their type, and text in quotes stays as it is.
fn as_objects(source: &str, marker: &str, takes: impl Fn(&str) -> bool) -> String {
    source.split_inclusive('\n').map(|line| {
        let lower = line.to_ascii_lowercase();
        let mut out = String::new();
        let mut from = 0;
        while let Some(at) = lower[from..].find(marker).map(|at| at + from) {
            let name = at + marker.len();
            let end = lower[name..].find(|c: char| !c.is_alphanumeric() && c != '_').map_or(line.len(), |end| end + name);
            let kept = line[..at].matches('"').count() % 2 == 1
                || lower[..at].contains("withevents ")
                || lower[end..].starts_with('.')
                || !takes(&lower[name..end]);
            out.push_str(&line[from..at]);
            out.push_str(if kept { &line[at..end] } else { " As Object" });
            from = end;
        }
        out + &line[from..]
    }).collect()
}

/// `VBA.UserForms` and the like name what a project with forms has in modules of its own. Text in quotes stays as it is.
pub fn own_operations(source: &str) -> String {
    source.split_inclusive('\n').map(|line| {
        let lower = line.to_ascii_lowercase();
        if !lower.contains("vba.") {
            return line.to_owned();
        }
        let mut out = line.to_owned();
        for name in ["vba.userforms", "vba.unload", "vba.load "] {
            let mut from = 0;
            while let Some(at) = lower[from..].find(name).map(|at| at + from) {
                from = at + name.len();
                let quoted = line[..at].matches('"').count() % 2 == 1;
                let inside = at > 0 && lower.as_bytes()[at - 1].is_ascii_alphanumeric();
                if !quoted && !inside {
                    out.replace_range(at..at + 4, "    ");
                }
            }
        }
        out
    }).collect()
}

/// The pages of the MultiPages in `designs`, by the lower-case name of the MultiPage. The type that Excel makes for a form's
/// MultiPage has a member for each page.
pub fn named_pages<'a>(designs: impl IntoIterator<Item = &'a FormDesign>) -> Vec<(String, String)> {
    let books = designs.into_iter().flat_map(|design| &design.saved.controls).filter(|own| own.kind == ControlKind::MultiPage);
    books.flat_map(|book| book.pages.iter().map(|page| (book.name.to_lowercase(), page.name.to_lowercase()))).collect()
}

/// `MultiPage1.Page1` as `MultiPage1.Pages("Page1")`, for the pages that [`named_pages`] gives. The class of a MultiPage is
/// one for all forms here, and the page's name would be no member of it.
pub fn pages_by_name(source: &str, pages: &[(String, String)]) -> String {
    let is_letter = |letter: char| letter.is_alphanumeric() || letter == '_';
    if pages.is_empty() {
        return source.to_owned();
    }
    source.split_inclusive('\n').map(|line| {
        let mut out = String::new();
        let mut from = 0;
        for (dot, _) in line.match_indices('.') {
            let before = line[..dot].trim_end_matches(is_letter).len();
            let end = line[dot + 1..].find(|letter| !is_letter(letter)).map_or(line.len(), |end| dot + 1 + end);
            let (book, page) = (line[before..dot].to_lowercase(), &line[dot + 1..end]);
            let own = !book.is_empty() && pages.iter().any(|(own, name)| *own == book && *name == page.to_lowercase());
            // Text in quotes, and a comment behind the last of them.
            let quoted = line[..dot].matches('"').count() % 2 == 1 || line[..dot].split('"').step_by(2).any(|code| code.contains('\''));
            if own && !quoted {
                out.push_str(&line[from..=dot]);
                out.push_str(&format!("Pages(\"{page}\")"));
                from = end;
            }
        }
        out + &line[from..]
    }).collect()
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
            let presenter = crate::forms::presenter();
            let steps = if presenter.is_some() { None } else { played(&text(0)) };
            let steps = steps.or_else(|| (presenter.is_none() && dialog::userform_close(&text(0))).then(VecDeque::new));
            let answered = steps.is_some();
            if presenter.is_none() && !answered {
                return Err("UserForm.Show requires a window or an explicit close answer (dc-0ayrx)".into());
            }
            let modal = args.get(4).and_then(Variant::as_bool).unwrap_or(true);
            let place = whole(5) as i16;
            let corner = |at| (!matches!(place, 1 | 2)).then(|| number(at) as f32);
            let window = FormWindow {
                caption: text(1),
                modal,
                geometry: [corner(6), corner(7), Some(number(2) as f32), Some(number(3) as f32)],
                start_up_position: place,
            };
            let view = match presenter {
                Some(presenter) => presenter.present(&window)?,
                None => Rc::new(AnsweredWindow::new(steps.unwrap_or_default())),
            };
            let id = NEXT_WINDOW.with(|next| next.replace(next.get() + 1));
            WINDOWS.with(|windows| {
                windows.borrow_mut().push(Window {
                    id,
                    view,
                    answered,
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
                view.describe(&drawing::controls(&text(1))?.to_string())?;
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
        "picks" => {
            if let Some(view) = view(whole(0)) {
                view.picks(&Picking::read(&text(1)).map_or(serde_json::Value::Null, |box_| serde_json::json!({
                    "name": box_.name, "folded": box_.folded, "selection": [box_.selection.0, box_.selection.1],
                    "place": box_.place, "text": box_.text,
                })))?;
            }
            Ok(Variant::empty())
        }
        "pointer" => {
            if let Some(view) = view(whole(0)) {
                view.show_pointer(whole(1), text(2).parse().ok().and_then(drawing::cursor))?;
            }
            Ok(Variant::empty())
        }
        "repeat" => {
            if let Some(view) = view(whole(0)) {
                view.repeat(whole(1))?;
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

/// Tell a window its caption, its size and its drawing, each where it changed. Gives whether the
/// drawing did: what a screen reader hears of the form then differs too.
fn changed(id: i32, caption: String, size: [f64; 2]) -> Result<bool, String> {
    let scene = if DRAWN.with(|drawn| drawn.replace(false)) { surface().scene()? } else { None };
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

/// The controls on `sheet`, an object of the model with the identity `space`, are members of
/// `module` ([`compose_sheet`]).
pub(crate) fn attach_sheet(session: Weak<calcvba_host::OwnedSession>, module: &str, space: usize, sheet: ObjectKey) {
    SHEETS.with(|sheets| {
        let mut sheets = sheets.borrow_mut();
        sheets.retain(|own| own.session.strong_count() > 0);
        sheets.push(ControlSheet { space, sheet, session, module: module.to_owned() });
    });
}

/// Make the controls of the project's sheets that are not there yet. A project without any has no
/// such procedure.
pub(crate) fn build_sheet_controls(session: Weak<calcvba_host::OwnedSession>) {
    let Some(session) = session.upgrade() else { return };
    // A control that can't be made is Nothing in the code that uses it.
    let _ = call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, sheet::BUILD_SHEET_CONTROLS, &[]);
}

/// The project whose controls are on `sheet`, and the sheet's module.
fn control_sheet(space: usize, sheet: &ObjectKey) -> Option<(Rc<calcvba_host::OwnedSession>, String)> {
    SHEETS.with(|sheets| {
        let sheets = sheets.borrow();
        let own = sheets.iter().rev().find(|own| own.space == space && own.sheet == *sheet)?;
        Some((own.session.upgrade()?, own.module.clone()))
    })
}

/// The member of an `OLEObject` that its running control answers for, or the error's number and text. `None` for any
/// other object and for the members that the workbook's model knows.
pub(crate) fn ole_member(space: usize, object: &ObjectKey, member: &Member, values: &[Variant]) -> Option<Result<Variant, (i32, String)>> {
    let ObjectKey::Report { workbook, sheet, item: ReportItem::OleObject(name) } = object else { return None };
    let own = match member.name.as_str() {
        "Object" | "progID" | "OLEType" | "Left" | "Top" | "Width" | "Height" | "Visible" | "Enabled" => member.name.as_str(),
        // The workbook keeps the cells of a control ([`put_ole_cells`]).
        _ => return None,
    };
    let sheet = ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet };
    let control = sheet_control(space, &sheet, name)?;
    match own {
        "Object" => return Some(Ok(control)),
        // xlOLEControl
        "OLEType" => return Some(Ok(Variant::from_i32(2))),
        _ => {}
    }
    let (session, module) = control_sheet(space, &sheet)?;
    let call = |member: &str, puts: bool, value: Variant| call_ole_member(&session, &module, name, member, puts, value);
    let puts = matches!(member.invoke, InvokeKind::Put | InvokeKind::Putref);
    let answer = match (own, puts) {
        ("progID", _) => {
            let class = call("", false, Variant::empty())?.ok()?.as_bstr()?.to_string();
            Ok(Variant::from_string(format!("Forms.{class}.1").as_str()))
        }
        (_, true) => call(own, true, values.last()?.clone())?.map(|_| Variant::empty()),
        // The workbook gives these as Doubles, the running control as Singles.
        ("Left" | "Top" | "Width" | "Height", false) => call(own, false, Variant::empty())?
            .map(|side| side.as_f32().map_or(side.clone(), |side| Variant::from_f64(side.into()))),
        (_, false) => call(own, false, Variant::empty())?,
    };
    Some(answer.map_err(|_| (1004, format!("Unable to {} the {} property of the OLEObject class", if puts { "set" } else { "get" }, member.name))))
}

/// Give the running control of an `OLEObject` the cells that the workbook keeps for it now.
pub(crate) fn put_ole_cells(space: usize, object: &ObjectKey, member: &str, cells: Variant) {
    let ObjectKey::Report { workbook, sheet, item: ReportItem::OleObject(name) } = object else { return };
    let sheet = ObjectKey::Worksheet { workbook: *workbook, sheet: *sheet };
    if let Some((session, module)) = control_sheet(space, &sheet) {
        let own = if member == "LinkedCell" { "ControlSource" } else { "RowSource" };
        let _ = call_ole_member(&session, &module, name, own, true, cells);
    }
}

/// Whether code runs beside the sheet that can have controls.
pub(crate) fn has_controls(space: usize, sheet: &ObjectKey) -> bool {
    control_sheet(space, sheet).is_some()
}

/// Whether code runs beside the sheet that can take a new control. A sheet that a macro made since the project started is
/// told to the project by `own`, the sheet as an object.
pub(crate) fn takes_controls(space: usize, sheet: &ObjectKey, own: impl FnOnce() -> Option<Variant>) -> bool {
    let has = |session: &calcvba_host::OwnedSession, procedure: &str| {
        session.procedures().any(|found| found.module == sheet::SHEET_CONTROLS_MODULE && found.name == procedure)
    };
    if let Some((session, _)) = control_sheet(space, sheet) {
        return has(&session, sheet::ADD_SHEET_CONTROL);
    }
    let ObjectKey::Worksheet { workbook, .. } = sheet else { return false };
    let beside = SHEETS.with_borrow(|sheets| {
        let of = |other: &ObjectKey| matches!(other, ObjectKey::Worksheet { workbook: other, .. } if other == workbook);
        sheets.iter().rev().filter(|other| other.space == space && of(&other.sheet)).find_map(|other| other.session.upgrade())
    });
    let Some(session) = beside.filter(|session| has(session, TAKE_NEW_SHEET)) else { return false };
    let Some(own) = own() else { return false };
    static TAKEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let module = format!("{NEW_SHEETS_CLASS} {}", TAKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let args = [Variant::from_string(module.as_str()), own];
    let taken = matches!(call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, TAKE_NEW_SHEET, &args), Some(Ok(_)));
    if taken {
        attach_sheet(Rc::downgrade(&session), &module, space, sheet.clone());
    }
    taken
}

/// The sheets that macros of the project made and put controls on, with the names that [`sheet_states`] knows them by.
pub(crate) fn new_control_sheets(session: Weak<calcvba_host::OwnedSession>) -> Vec<(SheetId, String)> {
    SHEETS.with_borrow(|sheets| {
        let own = sheets.iter().filter(|own| own.session.ptr_eq(&session) && own.module.starts_with(NEW_SHEETS_CLASS));
        own.filter_map(|own| match own.sheet {
            ObjectKey::Worksheet { sheet, .. } => Some((sheet, own.module.clone())),
            _ => None,
        })
        .collect()
    })
}

/// Make the running control for a new `OLEObject` of the workbook: its class as `Forms.CheckBox.1`, its name, and its left,
/// top, width and height in points. Whether that worked.
pub(crate) fn add_sheet_control(space: usize, sheet: &ObjectKey, sheet_name: &str, class: &str, name: &str, place: [f64; 4]) -> bool {
    let Some((session, module)) = control_sheet(space, sheet) else { return false };
    // The running form takes a name only once, also after a rename or a deletion. So a control gets its name when it is there.
    static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let own = |what: &str| format!("{what}_{}", MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    if sheet_control(space, sheet, name).is_some() {
        // Of a control that the sheet no longer has.
        let gone = own("Deleted");
        let _ = call_ole_member(&session, &module, name, "Name", true, Variant::from_string(gone.as_str()));
        let _ = call_ole_member(&session, &module, &gone, "Visible", true, Variant::from_bool(false));
    }
    let place = place.map(|side| side.to_string()).join(" ");
    let first = own("Made");
    let args = [module.as_str(), class, first.as_str(), place.as_str()].map(Variant::from_string);
    let made = matches!(call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, sheet::ADD_SHEET_CONTROL, &args), Some(Ok(_)));
    if made {
        rename_sheet_control(space, sheet, &first, name);
        let _ = call_ole_member(&session, &module, name, "First", true, Variant::from_string(sheet_name));
    }
    made
}

/// The control `from` of a sheet that a macro made is called `to` now.
pub(crate) fn rename_sheet_control(space: usize, sheet: &ObjectKey, from: &str, to: &str) {
    if let Some((session, module)) = control_sheet(space, sheet) {
        let _ = call_ole_member(&session, &module, from, "Name", true, Variant::from_string(to));
    }
}

fn call_ole_member(
    session: &Rc<calcvba_host::OwnedSession>,
    module: &str,
    name: &str,
    member: &str,
    puts: bool,
    value: Variant,
) -> Option<Result<Variant, calcvba_host::Error>> {
    let args = [Variant::from_string(module), Variant::from_string(name), Variant::from_string(member), Variant::from_bool(puts), value];
    call_procedure(session, sheet::SHEET_CONTROLS_MODULE, OLE_MEMBER, &args)
}

/// Tell the controls on the sheet of `module` where their cells are now ([`sheet::MOVE_SHEET_CELLS`]).
pub(crate) fn follow_cells(session: Weak<calcvba_host::OwnedSession>, module: &str, cells: &str) {
    let Some(session) = session.upgrade() else { return };
    let args = [Variant::from_string(module), Variant::from_string(cells)];
    let _ = call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, sheet::MOVE_SHEET_CELLS, &args);
}

/// The control `name` of a sheet, for code that has the sheet as an Object.
pub(crate) fn sheet_control(space: usize, sheet: &ObjectKey, name: &str) -> Option<Variant> {
    let (session, module) = control_sheet(space, sheet)?;
    let args = [Variant::from_string(module.as_str()), Variant::from_string(name)];
    let control = call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, sheet::FIND_SHEET_CONTROL, &args)?.ok()?;
    control.as_object_ref().is_some_and(|object| !object.is_nothing_placeholder()).then_some(control)
}

/// A control on a sheet as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlDrawing {
    pub name: String,
    /// Its place, in points from the sheet's corner.
    pub place: [f32; 4],
    pub visible: bool,
    /// Code gave it another place or size than the file's.
    pub moved: bool,
    /// An SVG picture of that size.
    pub picture: String,
}

/// The controls of a sheet as they are now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetDrawing {
    /// Tells this drawing from the ones before.
    scene: u64,
    pub controls: Vec<ControlDrawing>,
    /// The list that the control with the focus holds open: its place, in points from the sheet's corner,
    /// and its picture.
    pub list: Option<([f32; 4], String)>,
    /// The control that takes the keys, or nothing.
    pub focus: String,
    /// The mouse pointer over them, as MousePointer numbers them.
    pub pointer: i32,
    /// The CSS cursor of the picture that is the pointer where that is 99.
    pub pointer_picture: Option<String>,
    /// After how many ms the arrow that the mouse holds goes a step further.
    pub repeat: Option<u32>,
}

/// Draw the controls on the sheet of `module`, after `known`, their last drawing. Also gives the text that a
/// Ctrl+C in one of them took. `None` when they can't be made, or a macro of the project runs.
pub(crate) fn draw_sheet(
    session: Weak<calcvba_host::OwnedSession>,
    module: &str,
    known: Option<&SheetDrawing>,
) -> Option<(SheetDrawing, Option<String>)> {
    let session = session.upgrade()?;
    let call = |procedure: &str, args: &[Variant]| {
        let answer = call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, procedure, args)?.ok()?;
        answer.as_bstr().map(|text| text.to_string())
    };
    let module = Variant::from_string(module);
    let turn = |input: &str| sheet::SheetTurn::read(&call(sheet::TURN_SHEET_CONTROLS, &[module.clone(), Variant::from_string(input)])?);
    let mut now = turn("")?;
    let scene = if known.is_some_and(|known| known.scene == now.scene) {
        None
    } else {
        let mut scene = surface().scene().ok()?;
        if scene.as_ref().is_none_or(|scene| scene.frame_hash != now.scene) {
            // Another form drew since.
            now = turn("repaint")?;
            scene = surface().scene().ok()?;
        }
        scene
    };
    DRAWN.set(false);
    let mut drawing =
        SheetDrawing { scene: now.scene, focus: now.focus, pointer: now.pointer, repeat: now.repeat, ..SheetDrawing::default() };
    drawing.pointer_picture = now.pointer_picture.and_then(|picture| drawing::cursor(picture.0));
    match (scene, known) {
        (Some(scene), _) => {
            let places = sheet::SheetPlace::read(&call(sheet::PLACE_SHEET_CONTROLS, &[module.clone()])?)?;
            let picture = |node, [x, y, w, h]: [f32; 4]| drawing::svg(&scene, node, x, y, w, h);
            drawing.controls = places
                .into_iter()
                .filter_map(|own| {
                    let place = [own.left, own.top, own.width, own.height];
                    // A hidden control has no node.
                    let picture = if own.visible { picture(own.node, place)? } else { String::new() };
                    Some(ControlDrawing { name: own.name, place, visible: own.visible, moved: false, picture })
                })
                .collect();
            drawing.list = now.list.and_then(|node| {
                let place = drawing::place_of(&scene, node)?;
                Some((place, picture(node, place)?))
            });
        }
        (None, Some(known)) => {
            drawing.controls.clone_from(&known.controls);
            drawing.list.clone_from(&known.list);
        }
        (None, None) => return None,
    }
    Some((drawing, now.copied))
}

/// What the controls on the sheet of `module` have for the file. `None` where they were never made.
pub(crate) fn sheet_states(session: Weak<calcvba_host::OwnedSession>, module: &str) -> Option<Vec<SheetState>> {
    let session = session.upgrade()?;
    let args = [Variant::from_string(module)];
    let answer = call_procedure(&session, sheet::SHEET_CONTROLS_MODULE, sheet::SHEET_CONTROL_STATES, &args)?.ok()?;
    SheetState::read(&answer.as_bstr()?.to_string())
}

/// Call a procedure of a project whose own macro may be running. `None` without such a procedure.
fn call_procedure(
    session: &calcvba_host::OwnedSession,
    module: &str,
    procedure: &str,
    args: &[Variant],
) -> Option<Result<Variant, calcvba_host::Error>> {
    let found = session.procedures().find(|found| found.module == module && found.name == procedure)?.clone();
    Some(session.bind_procedure(&found).and_then(|bound| match session.call_bound(&bound, args, TURN_BLOCKS) {
        Err(calcvba_host::Error::Reentry) => session.call_bound_reentrant(&bound, args),
        other => other,
    }))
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
    let answered = WINDOWS.with(|windows| windows.borrow().iter().any(|window| window.answered));
    call_projects("CalcFormsHostSettle", &[Variant::from_bool(take_input || answered)])
}

/// Let the modeless forms take the input that came while no macro ran.
pub fn serve_modeless() -> Result<(), String> {
    settle(true).map_err(|fault| fault.description.to_string())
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
    for session in live_projects() {
        let Some(result) = call_procedure(&session, LIFETIME_MODULE, procedure, args) else {
            continue;
        };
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
