//! UserForms with saved controls (dc-3ir9d): the controls are members of the form class, the
//! person's input runs the form's handlers, and the macro that showed the form goes on once it
//! closes. The window is a scripted presenter: the same route the browser page and the desktop
//! take, with the person's input written down in advance.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{ModuleSource, ModuleTarget};
use calc_vba::calcforms::{ControlKind, FormDesign, PersistedControl, SavedForm};
use calc_vba::forms::{FormPresenter, FormView, FormWindow};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    rc::Rc,
    sync::Arc,
};

/// A window that replays the person's input and records what the form sent it.
#[derive(Default)]
pub(crate) struct Script {
    pub(crate) inputs: RefCell<VecDeque<String>>,
    pub(crate) posts: RefCell<Vec<String>>,
    /// The mouse pointers that the form asked for: MousePointer, or a picture as a CSS cursor.
    pub(crate) pointers: RefCell<Vec<(i32, Option<String>)>>,
    /// What the form said of its RefEdit.
    picks: RefCell<Vec<serde_json::Value>>,
    /// Each window's StartUpPosition, Left and Top as it opened.
    pub(crate) places: RefCell<Vec<(i16, Option<f32>, Option<f32>)>>,
    pub(crate) open: Cell<bool>,
    /// Where the window says it stands.
    pub(crate) corner: Cell<Option<[f32; 2]>>,
}

pub(crate) struct Presenter(pub(crate) Rc<Script>);
struct View(Rc<Script>, Person);

thread_local! {
    /// Where the controls are that the scripted person clicks, by name: middle, or a list's top.
    static PLACES: RefCell<BTreeMap<String, [i32; 2]>> = const { RefCell::new(BTreeMap::new()) };
}

/// [`calc_host_vba::prepare_with_forms`] on the forms under test.
fn prepare_with_forms(
    placement: &calc_host_vba::Placement,
    host: &calc_host::HostState,
    name: &str,
    modules: &[ModuleSource],
    designs: &BTreeMap<String, FormDesign>,
    max_steps: u64,
    backend: Option<calc_vba::Backend>,
) -> Result<Rc<calc_host_vba::WorkbookEvents>, String> {
    let controls = designs.values().flat_map(|design| &design.saved.controls);
    PLACES.with(|places| {
        *places.borrow_mut() = controls
            .map(|control| {
                let down = if control.kind == ControlKind::ListBox { 6.0 } else { control.height / 2.0 };
                (control.name.clone(), [control.left as i32 + 20, (control.top + down) as i32])
            })
            .collect()
    });
    // Guarded: the library needs no right that a workbook's macros lack.
    let context = calc_vba::LoadContext::default().with_policy(calc_vba::policy::PolicyMode::Safe);
    let placement = placement.clone().with_context(context);
    calc_host_vba::prepare_with_forms(&placement, host, name, modules, designs, max_steps, backend)
}

/// The scripted input as a person's mouse and keys, for a form that is only drawn.
#[derive(Default)]
struct Person {
    turns: RefCell<VecDeque<Turn>>,
    /// The row of a list that a click chose, for a double click there.
    row: Cell<i32>,
}

enum Turn {
    Input(String),
    /// Click the control unless the form answers that it has the focus.
    ClickUnlessFocused(String),
}

impl Person {
    fn next(&self, inputs: &RefCell<VecDeque<String>>) -> Option<String> {
        loop {
            match self.turns.borrow_mut().pop_front() {
                Some(Turn::Input(turn)) => return Some(turn),
                Some(Turn::ClickUnlessFocused(name)) => {
                    if calc_vba::calcforms::take_answer().as_deref() == Some(name.as_str()) {
                        continue;
                    }
                    let [x, y] = PLACES.with(|places| places.borrow()[&name]);
                    return Some(format!("mouse\tmousedown\t{x}\t{y}\t1\t0"));
                }
                None => {}
            }
            let input = inputs.borrow_mut().pop_front()?;
            if !input.starts_with('{') {
                return Some(input);
            }
            let input: serde_json::Value = serde_json::from_str(&input).unwrap();
            let text = |key: &str| input[key].as_str().unwrap_or_default().to_owned();
            let mouse = |kind: &str, name: &str, row: i32| {
                let [x, y] = PLACES.with(|places| places.borrow()[name]);
                Turn::Input(format!("mouse\t{kind}\t{x}\t{}\t1\t0", y + 10 * row))
            };
            let key = |code: i32, shift: i32| Turn::Input(format!("key\tkeydown\t{code}\t{shift}"));
            let name = text("control");
            self.turns.borrow_mut().extend(match text("event").as_str() {
                "change" => vec![
                    Turn::Input("focus".into()),
                    Turn::ClickUnlessFocused(name),
                    key(65, 2),
                    Turn::Input(format!("char\t{}", text("value"))),
                ],
                // The press moves the focus; the click that follows it in the script is another.
                "focus" => vec![mouse("mousedown", &text("focus"), 0)],
                "click" => vec![mouse("mousedown", &name, 0), mouse("mouseup", &name, 0)],
                "select" => {
                    self.row.set(input["index"].as_i64().unwrap() as i32);
                    vec![mouse("mousedown", &name, self.row.get()), mouse("mouseup", &name, self.row.get())]
                }
                "dblclick" => vec![mouse("dblclick", &name, self.row.get()), mouse("mouseup", &name, self.row.get())],
                "key" => vec![match text("key").as_str() {
                    "Escape" => key(27, 0),
                    "Enter" => key(13, 0),
                    "o" => key(79, if input["alt"] == true { 4 } else { 0 }),
                    other => panic!("no key code for {other}"),
                }],
                "close" => vec![Turn::Input("close".into())],
                other => panic!("no input for {other}"),
            });
        }
    }
}

impl FormPresenter for Presenter {
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
        self.0.places.borrow_mut().push((form.start_up_position, form.geometry[0], form.geometry[1]));
        self.0.open.set(true);
        Ok(Rc::new(View(self.0.clone(), Person::default())))
    }
}

impl FormView for View {
    fn visible(&self) -> bool {
        self.0.open.get()
    }
    fn close(&self) {
        self.0.open.set(false);
    }
    fn set_caption(&self, _caption: &str) -> Result<(), String> {
        Ok(())
    }
    fn post(&self, state: &str) -> Result<(), String> {
        self.0.posts.borrow_mut().push(state.to_owned());
        Ok(())
    }
    fn show_pointer(&self, pointer: i32, picture: Option<String>) -> Result<(), String> {
        self.0.pointers.borrow_mut().push((pointer, picture));
        Ok(())
    }
    fn picks(&self, told: &serde_json::Value) -> Result<(), String> {
        self.0.picks.borrow_mut().push(told.clone());
        Ok(())
    }
    fn corner(&self) -> Option<[f32; 2]> {
        self.0.corner.get()
    }
    fn next_input(&self) -> Result<Option<String>, String> {
        Ok(self.1.next(&self.0.inputs))
    }
    fn try_input(&self) -> Result<Option<String>, String> {
        Ok(self.1.next(&self.0.inputs))
    }
}

fn control(name: &str, kind: ControlKind, top: f64, caption: &str) -> PersistedControl {
    let mut control = PersistedControl::new(name.into(), kind);
    control.height = 18.0;
    control.left = 12.0;
    control.top = top;
    control.width = 120.0;
    control.caption = caption.into();
    control
}

pub(crate) fn order_form() -> FormDesign {
    let mut ok = control("OkButton", ControlKind::CommandButton, 150.0, "OK");
    ok.default_button = true;
    ok.accelerator = Some('O');
    let mut cancel = control("CancelButton", ControlKind::CommandButton, 150.0, "Cancel");
    cancel.left = 140.0;
    cancel.cancel_button = true;
    let mut list = control("ColourList", ControlKind::ListBox, 70.0, "");
    list.height = 60.0;
    FormDesign {
        caption: "Order".into(),
        inside_width: 270.0,
        inside_height: 180.0,
        saved: SavedForm { controls: vec![
            control("NameLabel", ControlKind::Label, 6.0, "Name"),
            control("NameBox", ControlKind::TextBox, 22.0, ""),
            control("RushCheck", ControlKind::CheckBox, 46.0, "Rush"),
            list,
            ok,
            cancel,
        ], ..Default::default() },
        ..Default::default()
    }
}

const FORM_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub UserForm_Initialize()
    ColourList.AddItem "Red"
    ColourList.AddItem "Green"
    ColourList.AddItem "Blue"
    NameLabel.Caption = "Your name"
End Sub
Private Sub NameBox_Change()
    NameLabel.Caption = "Hello " & NameBox.Text
End Sub
Private Sub OkButton_Click()
    With ThisWorkbook.Worksheets(1)
        .Range("A1").Value2 = NameBox.Text
        .Range("A2").Value2 = RushCheck.Value
        If Not IsNull(ColourList.Value) Then .Range("A3").Value2 = ColourList.Value
        .Range("A4").Value2 = NameLabel.Caption
    End With
    Me.Hide
End Sub
Private Sub CancelButton_Click()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = "cancelled"
    Me.Hide
End Sub
"#;

fn opened() -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package()).named("Forms.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

fn cell(session: &HostSession, row: u32) -> Option<String> {
    let sheet = session.host().sheets()[0].id();
    let at = calc_value::CellKey::new(sheet, row, 1).unwrap();
    match session.host().model().cell(at)? {
        calc_host::CellInput::Text(text) => Some(text.text().to_string_lossy()),
        calc_host::CellInput::Number(number) => Some(number.get().to_string()),
        calc_host::CellInput::Logical(value) => Some(value.to_string().to_uppercase()),
        other => Some(format!("{other:?}")),
    }
}

/// Opens the authored workbook, shows the form from `Workbook_Open` and replays `inputs`.
fn run(inputs: &[&str], backend: calc_vba::Backend) -> (HostSession, Rc<Script>) {
    run_from(inputs, backend, From::WorkbookOpen)
}

#[derive(Clone, Copy, PartialEq)]
enum From {
    WorkbookOpen,
    /// The person runs `Module1.ShowOrder` (a button, Alt+F8): the usual way a form is shown.
    Macro,
}

fn run_from(inputs: &[&str], backend: calc_vba::Backend, from: From) -> (HostSession, Rc<Script>) {
    let mut modules = vec![
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: FORM_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub ShowOrder()\n    OrderForm.Show\n    ThisWorkbook.Worksheets(1).Range(\"A5\").Value2 = \"after\"\nEnd Sub\n".into(),
        },
    ];
    if from == From::WorkbookOpen {
        modules.push(ModuleSource {
            name: "ThisWorkbook".into(),
            target: ModuleTarget::Workbook,
            source: "Private Sub Workbook_Open()\n    OrderForm.Show\n    Me.Worksheets(1).Range(\"A5\").Value2 = \"after\"\nEnd Sub\n".into(),
        });
    }
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend(inputs.iter().map(|input| input.to_string()));
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Forms.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    match from {
        From::WorkbookOpen => session.notify_workbook_open(),
        From::Macro => {
            let record = project.run_procedure(&mut session, "Module1.ShowOrder", &[]);
            assert!(
                matches!(record.outcome, calc_host_vba::Outcome::Success(_)),
                "{:?}",
                record.outcome
            );
        }
    }
    calc_vba::forms::set_form_presenter(None);
    (session, script)
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_typing_and_clicking_runs_the_form_handlers_and_the_macro_goes_on() {
    for backend in [calc_vba::Backend::Interpreter] {
        let (mut session, script) = run(
            &[
                r#"{"event":"change","control":"NameBox","value":"Ada"}"#,
                r#"{"event":"click","control":"RushCheck"}"#,
                r#"{"event":"select","control":"ColourList","index":1}"#,
                r#"{"event":"click","control":"OkButton"}"#,
            ],
            backend,
        );
        let failures = session.take_workbook_event_failures();
        assert!(failures.failures.is_empty(), "{backend:?}: {failures:?}");
        assert_eq!(
            (1..=5).map(|row| cell(&session, row)).collect::<Vec<_>>(),
            [Some("Ada"), Some("TRUE"), Some("Green"), Some("Hello Ada"), Some("after")]
                .map(|text| text.map(String::from)),
            "{backend:?}"
        );
        let posts = script.posts.borrow();
        assert!(posts.len() > 4 && posts.iter().all(|post| post.contains("\"steps\":[[\"save\"")), "{posts:?}");
        assert!(!script.open.get());
    }
}

/// `dnacalc run --show`: a form that no macro shows, what is typed and pressed in it, and its end when the steps do not close it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_run_that_nobody_watches_shows_a_form_and_presses_its_buttons() {
    use calc_vba::calcforms::FormStep::{Press, Type};
    let form = |name: &str, source: &str| ModuleSource { name: name.into(), target: ModuleTarget::Form, source: source.into() };
    let stubborn = "Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\n    Cancel = True\nEnd Sub\n";
    let modules = [form("OrderForm", FORM_CODE), form("Stubborn", stubborn)];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form()), ("Stubborn".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules, &designs, 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let mut show = |form: &str, steps| {
        let record = project.show_form(&mut session, form, steps, &calc_host_vba::DialogAnswers::default());
        let finished = matches!(record.outcome, calc_host_vba::Outcome::Success(_));
        (finished, format!("{:?}", record.outcome), cell(&session, 1), cell(&session, 2))
    };
    let steps = vec![Type("NameBox".into(), "Ada".into()), Press("rushcheck".into()), Press("OkButton".into())];
    let (finished, outcome, name, rush) = show("orderform", steps);
    assert!(finished, "{outcome}");
    assert_eq!((name.as_deref(), rush.as_deref()), (Some("Ada"), Some("TRUE")));
    // The same default instance again: the text typed over is the one it kept.
    let (finished, outcome, name, _) = show("OrderForm", vec![Type("NameBox".into(), "Bo".into()), Press("OkButton".into())]);
    assert!(finished, "{outcome}");
    assert_eq!(name.as_deref(), Some("Bo"));
    assert!(show("OrderForm", vec![]).0);
    let (finished, outcome, ..) = show("OrderForm", vec![Press("Nothing".into())]);
    assert!(!finished && outcome.contains("no control Nothing"), "{outcome}");
    assert!(show("OrderForm", vec![]).0, "the form shows again after a step that failed");
    assert!(!show("Other", vec![]).0);
    let (finished, outcome, ..) = show("Stubborn", vec![]);
    assert!(!finished && outcome.contains("refuses to close"), "{outcome}");
}

/// Forms of public workbooks name a frame "Font" and reach a control through a variable of a module that holds the form.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_control_hides_the_member_of_the_form_that_has_its_name() {
    let mut font = control("Font", ControlKind::Frame, 4.0, "Letters");
    font.height = 60.0;
    let mut bold = control("Bold", ControlKind::CommandButton, 4.0, "Bold");
    bold.parent = Some(0);
    let design = FormDesign {
        inside_width: 200.0,
        inside_height: 120.0,
        saved: SavedForm { controls: vec![font, bold, control("NumberBox", ControlKind::TextBox, 80.0, "")], ..Default::default() },
        ..Default::default()
    };
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("Letters", ModuleTarget::Form, "Private Sub Bold_Click()\n    Font.Caption = \"pressed\"\n    ThisWorkbook.Worksheets(1).Range(\"A4\").Value2 = Me.Font.Caption\nEnd Sub\n"),
        module("Module1", ModuleTarget::Standard, "\
Public Shown As Letters
Public Sub Report()
    Set Shown = New Letters
    Shown.NumberBox.Value = 12
    With ThisWorkbook.Worksheets(1)
        .Range(\"A1\").Value2 = Letters.Font.Caption
        .Range(\"A2\").Value2 = \"No \" & Shown.NumberBox.Value & \"_\" & Shown.Font.Caption
        .Range(\"A3\").Value2 = Letters.Controls(\"Font\").Controls.Count
    End With
End Sub
"),
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules,
        &BTreeMap::from([("Letters".to_owned(), design)]), 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let steps = vec![calc_vba::calcforms::FormStep::Press("Bold".into())];
    let shown = project.show_form(&mut session, "Letters", steps, &calc_host_vba::DialogAnswers::default());
    assert!(matches!(shown.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", shown.outcome);
    let record = project.run_procedure(&mut session, "Module1.Report", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!([1, 2, 3, 4].map(|row| cell(&session, row)), ["Letters", "No 12_Letters", "1", "pressed"].map(|text| Some(text.to_owned())));
}

/// A page is a member of its MultiPage too (Excel 16.0.20729, 28 Dec 2026: form-types Q08), in the form's code and outside.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_multipage_gives_its_pages_by_name() {
    let mut book = control("Book", ControlKind::MultiPage, 4.0, "");
    book.pages = ["First", "Second"].map(|name| calc_vba::calcforms::PersistedPage { name: name.into(), caption: name.into(), ..Default::default() }).into();
    let design = FormDesign { saved: SavedForm { controls: vec![book], ..Default::default() }, ..Default::default() };
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("Letters", ModuleTarget::Form, "Private Sub UserForm_Initialize()\n    Book.second.Caption = \"Book.Second\" 'Book.First\nEnd Sub\n"),
        module("Module1", ModuleTarget::Standard, "\
Public Sub Report()
    Letters.Book.First.Caption = \"changed\"
    ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = Letters.Book.Pages(0).Caption & \" \" & Letters.Book.Pages(1).Caption
End Sub
"),
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules,
        &BTreeMap::from([("Letters".to_owned(), design)]), 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Report", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!(cell(&session, 1).as_deref(), Some("changed Book.Second"));
}

/// A variable, a parameter or a member of a class can have the name of a MultiPage, and its class a member with the name of
/// a page. Only what leads to the form is the page.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn another_object_can_have_the_name_of_a_multipage() {
    let mut book = control("Report", ControlKind::MultiPage, 4.0, "");
    book.pages = ["Sales", "Costs"].map(|name| calc_vba::calcforms::PersistedPage { name: name.into(), caption: name.into(), ..Default::default() }).into();
    let design = FormDesign { saved: SavedForm { controls: vec![book], ..Default::default() }, ..Default::default() };
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("Picker", ModuleTarget::Form, "\
Public Function Own() As String
    Own = Me.Report.Sales.Caption & \" \" & Report.Costs.Caption
End Function
Public Function Hidden() As Long
    Dim Report As New Statement
    Hidden = Report.Sales
End Function
"),
        module("Statement", ModuleTarget::Class, "\
Public Property Get Sales() As Long
    Sales = 175
End Property
Public Function Pages(ByVal Section As String) As Long
    Pages = 2
End Function
"),
        module("Folder", ModuleTarget::Class, "\
Public Report As New Statement
Public Function Own() As Long
    Own = Report.Sales
End Function
"),
        module("Shared", ModuleTarget::Standard, "Public Report As New Statement, Desk As New Folder, Shown As New Picker\n"),
        module("Module1", ModuleTarget::Standard, "\
Private Function Given(ByVal Note As String, ByRef Report As Statement) As Long
    Given = Report.Sales
End Function
Private Function Taken() As Long
    Dim Count As Long, Report As Statement: Set Report = New Statement
    Taken = Report.Sales
End Function
Public Sub Run()
    Dim Own As New Folder, Form As Picker
    Set Form = New Picker
    With ThisWorkbook.Worksheets(1)
        .Range(\"A1\").Value2 = \"sold \" & Report.Sales & \" \" & Given(\"Report.Sales\", Report) & \" \" & Taken()
        .Range(\"A2\").Value2 = \"sold \" & Own.Report.Sales & \" \" & Desk.Report.Sales & \" \" & Own.Own() & \" \" & Picker.Hidden()
        .Range(\"A3\").Value2 = Picker.Own() & \" \" & Picker.Report.Sales.Caption & \" \" & Form.Report.Costs.Caption & \" \" & Shown.Report.Sales.Caption
    End With
    With Desk
        ThisWorkbook.Worksheets(1).Range(\"A4\").Value2 = .Report.Sales
    End With
    With Form
        ThisWorkbook.Worksheets(1).Range(\"A5\").Value2 = .Report.Sales.Caption
    End With
End Sub
"),
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules,
        &BTreeMap::from([("Picker".to_owned(), design)]), 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Run", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    let expected = ["sold 175 175 175", "sold 175 175 175 175", "Sales Costs Sales Costs Sales", "175", "Sales"];
    assert_eq!([1, 2, 3, 4, 5].map(|row| cell(&session, row)), expected.map(|text| Some(text.to_owned())));
}

/// `With MultiPage1` and then `.Page1` is the page too, and a class may have a public variable with the name of a form.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_page_is_a_member_of_a_multipage_in_a_with_block() {
    let mut book = control("Report", ControlKind::MultiPage, 4.0, "");
    book.pages = ["Sales", "\u{dc}bersicht"].map(|name| calc_vba::calcforms::PersistedPage { name: name.into(), caption: name.into(), ..Default::default() }).into();
    let design = FormDesign { saved: SavedForm { controls: vec![book], ..Default::default() }, ..Default::default() };
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("Picker", ModuleTarget::Form, "\
Public Function Own() As String
    With Me.Report
        Own = .Sales.Caption & Len(.\u{fc}bersicht.Caption)
    End With
    With Report: Own = Own & .Sales.Caption: End With
End Function
"),
        module("Statement", ModuleTarget::Class, "Public Sales As Long\n"),
        module("Folder", ModuleTarget::Class, "Public Picker As Collection, Report As New Statement\n"),
        module("Module1", ModuleTarget::Standard, "\
Public Sub Run()
    Dim Desk As New Folder
    With Picker.Report
        ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = .Sales.Caption & Picker.Report.Sales.Caption & Picker.Own()
        With Desk.Report
            .Sales = 175
            ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = \"sold \" & .Sales
        End With
    End With
End Sub
"),
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules,
        &BTreeMap::from([("Picker".to_owned(), design)]), 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Run", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!([1, 2].map(|row| cell(&session, row)), ["SalesSalesSales9Sales", "sold 175"].map(|text| Some(text.to_owned())));
}

/// Code that holds a form as an Object reaches its controls and pages by their names, as with the form's own type.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_form_held_as_an_object_gives_its_controls() {
    let mut book = control("Report", ControlKind::MultiPage, 4.0, "");
    book.pages = ["Sales", "Costs"].map(|name| calc_vba::calcforms::PersistedPage { name: name.into(), caption: name.into(), ..Default::default() }).into();
    let controls = vec![control("Amount", ControlKind::TextBox, 4.0, ""), control("Paid", ControlKind::CheckBox, 40.0, ""), book];
    let design = FormDesign { saved: SavedForm { controls, ..Default::default() }, ..Default::default() };
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("Picker", ModuleTarget::Form, "\
Public Total As Long
Public Function Own() As String
    Own = Amount.Text & Total
End Function
"),
        module("Module1", ModuleTarget::Standard, "\
Public Sub Run()
    Dim Form As Object, Value As Variant
    Set Form = New Picker
    Form.Total = 5
    ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = Form.Total
    Form.Amount.Text = \"seven\"
    Form.Paid.Value = True
    Form.Amount = Form.Amount & \"teen\"
    Set Value = Form
    With Value
        ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = .Own() & .Paid.Value & .Report.Value & .Report.Pages(1).Caption & Show(Form)
    End With
End Sub
Private Function Show(ByVal Which As Object) As String
    Dim Box As Object
    Set Box = Which.Amount
    Show = Box.Name & CallByName(Which, \"Amount\", VbGet).Text
End Function
"),
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules,
        &BTreeMap::from([("Picker".to_owned(), design)]), 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Run", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!(cell(&session, 1), Some("seventeen5True0CostsAmountseventeen".to_owned()));
}

/// A procedure asks for a `ByRef Control`, and a form gives it a control or a variable of the type Control. Excel's answers of
/// 28 December 2026 (form-types Q01).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_procedure_takes_a_control_of_any_class() {
    let design = FormDesign {
        saved: SavedForm { controls: vec![control("Amount", ControlKind::TextBox, 4.0, ""), control("Paid", ControlKind::CheckBox, 40.0, "")], ..Default::default() },
        ..Default::default()
    };
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("Letters", ModuleTarget::Form, "\
Private Sub UserForm_Initialize()
    Dim Each_One As MSForms.Control
    Mark Me.Amount
    For Each Each_One In Me.Controls
        Mark Each_One
    Next
End Sub
"),
        module("Module1", ModuleTarget::Standard, "\
Public Sub Mark(Ctl As Control)
    Ctl.Tag = Ctl.Tag & Ctl.Name & \" As Control\"
End Sub
Public Sub Report()
    ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = Letters.Amount.Tag & \", \" & Letters.Paid.Tag
End Sub
"),
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let project = prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime), session.host(), "Forms.xlsm", &modules,
        &BTreeMap::from([("Letters".to_owned(), design)]), 1_000_000, None,
    ).unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Report", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!(cell(&session, 1).as_deref(), Some("Amount As ControlAmount As Control, Paid As Control"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_enter_and_escape_press_the_default_and_cancel_buttons() {
    let (session, _) = run(&[r#"{"event":"key","key":"Escape","focus":"NameBox"}"#], calc_vba::Backend::Interpreter);
    assert_eq!(cell(&session, 1).as_deref(), Some("cancelled"));
    let (session, _) = run(
        &[r#"{"event":"change","control":"NameBox","value":"Bo"}"#, r#"{"event":"key","key":"Enter","focus":"NameBox"}"#],
        calc_vba::Backend::Interpreter,
    );
    assert_eq!(cell(&session, 1).as_deref(), Some("Bo"));
    let (mut session, _) = run(&[r#"{"event":"key","key":"o","alt":true}"#], calc_vba::Backend::Interpreter);
    let failures = session.take_workbook_event_failures();
    assert!(failures.failures.is_empty(), "{failures:?}");
    assert_eq!(cell(&session, 5).as_deref(), Some("after"));
    assert_eq!(cell(&session, 4).as_deref(), Some("Your name"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_a_macro_shows_a_form_with_initialize_and_goes_on_when_it_hides() {
    let (session, script) = run_from(
        &[
            r#"{"event":"change","control":"NameBox","value":"Cy"}"#,
            r#"{"event":"select","control":"ColourList","index":2}"#,
            r#"{"event":"click","control":"OkButton"}"#,
        ],
        calc_vba::Backend::Interpreter,
        From::Macro,
    );
    assert_eq!(
        (1..=5).map(|row| cell(&session, row)).collect::<Vec<_>>(),
        [Some("Cy"), Some("FALSE"), Some("Blue"), Some("Hello Cy"), Some("after")].map(|text| text.map(String::from)),
    );
    assert!(!script.open.get());
}

/// Excel 16.0 build 20625's events for values set from code in UserForm_Initialize
/// (frm1 windows-answers, frm1-answers.md section 2 and the f5/f6 extras).
const EVENTS_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Trail As String
Private Sub Note(ByVal what As String)
    Trail = Trail & what & " "
End Sub
Private Sub Mark(ByVal step As String)
    Trail = Trail & "| " & step & ": "
End Sub
Private Sub UserForm_Initialize()
    Mark "a": CheckBox1.Value = True: CheckBox1.Value = True
    Mark "b": OptionButton2.Value = True
    Mark "b2": OptionButton1.Value = True
    Mark "c": TextBox1.Text = "x": TextBox1.Text = "x": TextBox1.Value = "y"
    Mark "d": ListBox1.AddItem "a": ListBox1.AddItem "b": ListBox1.ListIndex = 1
    Mark "e": ComboBox1.AddItem "p": ComboBox1.Value = "p"
    Mark "e2": ComboBox1.Value = "zz"
    Mark "e3": ComboBox1.Value = "P"
    Mark "f": ListBox1.Value = "a"
    Mark "f2": ListBox1.ListIndex = -1
    Mark "g": ListBox1.ListIndex = 0: ListBox1.Clear
    Mark "g2": ComboBox1.Clear
    Mark "h": CheckBox1.Value = Null
    Mark "h2": CheckBox1.Value = False
    Mark "i": OptionButton1.Value = False
    Mark "j": CommandButton1.Value = True
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = Trail
    ThisWorkbook.Worksheets(1).Range("A2").Value2 = "[" & ComboBox1.Text & "] " & ComboBox1.ListIndex
End Sub
Private Sub CheckBox1_Change(): Note "CheckBox1_Change": End Sub
Private Sub CheckBox1_Click(): Note "CheckBox1_Click": End Sub
Private Sub OptionButton1_Change(): Note "OptionButton1_Change": End Sub
Private Sub OptionButton1_Click(): Note "OptionButton1_Click": End Sub
Private Sub OptionButton2_Change(): Note "OptionButton2_Change": End Sub
Private Sub OptionButton2_Click(): Note "OptionButton2_Click": End Sub
Private Sub TextBox1_Change(): Note "TextBox1_Change": End Sub
Private Sub ListBox1_Change(): Note "ListBox1_Change": End Sub
Private Sub ListBox1_Click(): Note "ListBox1_Click": End Sub
Private Sub ComboBox1_Change(): Note "ComboBox1_Change": End Sub
Private Sub ComboBox1_Click(): Note "ComboBox1_Click": End Sub
Private Sub CommandButton1_Click(): Note "CommandButton1_Click": End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_values_set_from_code_raise_change_and_click_as_excel_does() {
    let design = FormDesign {
        caption: "Events".into(),
        inside_width: 228.0,
        inside_height: 150.75,
        saved: SavedForm { controls: vec![
            control("CheckBox1", ControlKind::CheckBox, 0.0, "CheckBox1"),
            control("OptionButton1", ControlKind::OptionButton, 18.0, "OptionButton1"),
            control("OptionButton2", ControlKind::OptionButton, 36.0, "OptionButton2"),
            control("TextBox1", ControlKind::TextBox, 54.0, ""),
            control("ListBox1", ControlKind::ListBox, 72.0, ""),
            control("ComboBox1", ControlKind::ComboBox, 90.0, ""),
            control("CommandButton1", ControlKind::CommandButton, 108.0, "OK"),
        ], ..Default::default() },
        ..Default::default()
    };
    let modules = [
        ModuleSource { name: "UserForm1".into(), target: ModuleTarget::Form, source: EVENTS_CODE.into() },
        ModuleSource {
            name: "ThisWorkbook".into(),
            target: ModuleTarget::Workbook,
            source: "Private Sub Workbook_Open()\n    UserForm1.Show\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("UserForm1".to_owned(), design)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Events.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    session.notify_workbook_open();
    calc_vba::forms::set_form_presenter(None);
    let failures = session.take_workbook_event_failures();
    assert!(failures.failures.is_empty(), "{failures:?}");
    let expected = [
        "| a: CheckBox1_Change CheckBox1_Click",
        "| b: OptionButton2_Change OptionButton2_Click",
        "| b2: OptionButton2_Change OptionButton1_Change OptionButton1_Click",
        "| c: TextBox1_Change TextBox1_Change",
        "| d: ListBox1_Change ListBox1_Click",
        "| e: ComboBox1_Change ComboBox1_Click",
        "| e2: ComboBox1_Change",
        "| e3: ComboBox1_Change ComboBox1_Click",
        "| f: ListBox1_Change ListBox1_Click",
        "| f2: ListBox1_Change",
        "| g: ListBox1_Change ListBox1_Click ListBox1_Change",
        "| g2: ComboBox1_Change",
        "| h: CheckBox1_Change",
        "| h2: CheckBox1_Change CheckBox1_Click",
        "| i: OptionButton1_Change",
        "| j: CommandButton1_Click ",
    ]
    .join(" ");
    assert_eq!(cell(&session, 1).as_deref(), Some(expected.as_str()));
    assert_eq!(cell(&session, 2).as_deref(), Some("[] -1"));
}

/// The life of a form in Excel 20625 (frm1 windows-answers, "the life of a form"): the close box
/// unloads the form (Terminate), and the next Show runs Initialize again on a form whose controls
/// are as designed. Hide keeps the form loaded: the next Show runs Activate only. Setting Height
/// raises Resize at once. (QueryClose comes before Terminate in Excel; CalcVBA cannot yet run a
/// procedure with Integer parameters from a form, frm1 for-calcvba.md item 5.)
const LIFE_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub UserForm_Initialize()
    Note "Initialize(" & NameBox.Text & ")"
    NameBox.Text = "set"
End Sub
Private Sub UserForm_Activate()
    Note "Activate"
End Sub
Private Sub UserForm_Terminate()
    Note "Terminate"
End Sub
Private Sub UserForm_Resize()
    Note "Resize" & Me.InsideHeight
End Sub
Private Sub OkButton_Click()
    Me.Height = 200
    Me.Hide
End Sub
Private Sub CancelButton_Click()
    If True Then Unload Me: Note "after-unload(" & NameBox.Text & ")"
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_the_close_box_and_unload_me_end_the_form_and_hide_keeps_it() {
    the_close_box_and_unload_me_end_the_form_and_hide_keeps_it(calc_vba::Backend::Interpreter);
    #[cfg(not(target_arch = "wasm32"))]
    the_close_box_and_unload_me_end_the_form_and_hide_keeps_it(calc_vba::Backend::Jit);
}

fn the_close_box_and_unload_me_end_the_form_and_hide_keeps_it(backend: calc_vba::Backend) {
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: LIFE_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Twice()\n    OrderForm.Show\n    OrderForm.Show\n    OrderForm.Show\n    OrderForm.Show\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend(
        [
            // First Show: the close box.
            r#"{"event":"click","control":"RushCheck"}"#,
            r#"{"event":"close"}"#,
            // Second Show: a new form; OK hides it.
            r#"{"event":"click","control":"OkButton"}"#,
            // Third Show: the same form, still loaded; close it.
            r#"{"event":"close"}"#,
            // Fourth Show: Cancel runs Unload Me; the lines after it still run and read the
            // unloaded form's control as it was, with no reload (frm1 windows-answers-2 item 7).
            r#"{"event":"click","control":"CancelButton"}"#,
        ]
        .map(String::from),
    );
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Life.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Twice", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    assert_eq!(
        cell(&session, 1).as_deref(),
        Some(
            "Initialize() Activate Terminate \
             Initialize() Activate Resize171 \
             Activate Terminate \
             Initialize() Activate Terminate after-unload(set) "
        )
    );
}

/// RowSource and ControlSource bind controls to cells (Excel 20625, frm1 windows-answers f6-values
/// lines 120-180): the list is the range's rows and follows the cells; AddItem then raises 70 and
/// Clear -2147467259; a bad source raises 380 and keeps the old one. A ControlSource reads its cell
/// and follows it; a write from code does not reach the cell, the person's typing does.
const BOUND_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub UserForm_Initialize()
    Note "rows=" & ColourList.ListCount & ":" & ColourList.List(1, 0)
    On Error Resume Next
    ColourList.AddItem "x"
    Note "add=" & Err.Number
    Err.Clear
    ColourList.Clear
    Note "clear=" & Err.Number
    Err.Clear
    ColourList.RowSource = "Nope!A1"
    Note "bad=" & Err.Number & ":" & ColourList.RowSource
    On Error GoTo 0
    ThisWorkbook.Worksheets(1).Range("C11").Value2 = "Teal"
    Note "follow=" & ColourList.List(1, 0)
    Note "name=" & NameBox.Text
    NameBox.Text = "code"
    Note "cell=" & ThisWorkbook.Worksheets(1).Range("D10").Value2
End Sub
Private Sub OkButton_Click()
    Note "typed=" & ThisWorkbook.Worksheets(1).Range("D10").Value2
    Me.Hide
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_row_source_and_control_source_bind_controls_to_cells() {
    let mut design = order_form();
    for control in &mut design.saved.controls {
        match control.name.as_str() {
            "ColourList" => control.row_source = "Sheet1!C10:C12".into(),
            "NameBox" => control.control_source = "Sheet1!D10".into(),
            _ => {}
        }
    }
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: BOUND_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    With ThisWorkbook.Worksheets(1)\n        .Range(\"C10\").Value2 = \"Red\"\n        .Range(\"C11\").Value2 = \"Green\"\n        .Range(\"C12\").Value2 = \"Blue\"\n        .Range(\"D10\").Value2 = \"Ann\"\n    End With\n    OrderForm.Show\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend(
        [
            r#"{"event":"change","control":"NameBox","value":"Bea","focus":"NameBox"}"#,
            r#"{"event":"click","control":"OkButton","focus":"OkButton"}"#,
        ]
        .map(String::from),
    );
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), design)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Bound.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    assert_eq!(
        cell(&session, 1).as_deref(),
        Some(
            "rows=3:Green add=70 clear=-2147467259 bad=380:Sheet1!C10:C12 follow=Teal \
             name=Ann cell=Ann typed=Bea "
        )
    );
}

/// Using a member of the unloaded default instance loads it first: Initialize runs before the
/// member (Excel 20625, frm1 windows-answers "the life of a form": `UserForm1.Caption` after
/// Unload runs Initialize), and the later Show does not run it again.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_a_member_of_an_unloaded_form_loads_it_first() {
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: LIFE_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    OrderForm.Tag = \"t\"\n    With ThisWorkbook.Worksheets(1).Range(\"A1\")\n        .Value2 = .Value2 & \"tag(\" & OrderForm.NameBox.Text & \") \"\n    End With\n    OrderForm.Show\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().push_back(r#"{"event":"close"}"#.into());
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Load.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    assert_eq!(cell(&session, 1).as_deref(), Some("Initialize() tag(set) Activate Terminate "));
}

/// A form's control takes a value without `.Value` (`NameBox = "x"`), in the form's own code and
/// from outside it, as Excel's default property does. Corpus forms do this.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_control_takes_a_value_by_its_default_property() {
    let form = r#"Attribute VB_PredeclaredId = True
Option Explicit
Public Function Own() As String
    NameBox = "abc"
    NameBox = UCase(NameBox)
    Own = NameBox.Text
    Let NameBox = 5
    Own = Own & NameBox
    Me.NameBox = "d"
    Own = Own & NameBox
    RushCheck = True
    Own = Own & RushCheck
End Function
"#;
    let module = r#"Public Function Go() As String
    Go = OrderForm.Own()
    OrderForm.NameBox = "e"
    With OrderForm
        Go = Go & .NameBox
        .NameBox = "f"
    End With
    Go = Go & OrderForm.NameBox.Text
End Function
"#;
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: form.into() },
        ModuleSource { name: "Module1".into(), target: ModuleTarget::Standard, source: module.into() },
    ];
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let mut session = opened();
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
        let project = prepare_with_forms(
            &placement, session.host(), "Default.xlsm", &modules, &designs, 1_000_000, Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Go", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("ABC5dTrueef".into())),
            "{backend:?}"
        );
    }
}

/// A form or `ThisWorkbook`, named as an argument, is passed to a ByRef parameter `As UserForm`
/// or `As Workbook`. Corpus projects do this and were refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_form_and_this_workbook_are_passed_to_byref_parameters() {
    let form = r#"Attribute VB_PredeclaredId = True
Private Function Boxes(OrderForm As UserForm) As Long
    Boxes = OrderForm.Controls.Count
End Function
Public Function Own() As Long
    Own = Boxes(OrderForm)
End Function
"#;
    let module = r#"Private Function HasSheet(book As Workbook, name As String) As Boolean
    HasSheet = book.Worksheets(1).Name = name
End Function
Private Function Boxes(any As UserForm) As Long
    Boxes = any.Controls.Count
End Function
Private Sub Forget(book As Workbook)
    Set book = Nothing
End Sub
Public Function BookName() As String
    On Error Resume Next
    BookName = ThisWorkbook.Name
    If Err.Number <> 0 Then BookName = CStr(Err.Number)
End Function
Public Function Lose() As String
    Forget ThisWorkbook
    Lose = BookName()
End Function
Public Function Go() As String
    Dim first As String
    first = ThisWorkbook.Worksheets(1).Name
    Go = HasSheet(ThisWorkbook, first) & "|" & Boxes(OrderForm) & "|" & OrderForm.Own()
End Function
"#;
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: form.into() },
        ModuleSource { name: "Module1".into(), target: ModuleTarget::Standard, source: module.into() },
        ModuleSource { name: "ThisWorkbook".into(), target: ModuleTarget::Workbook, source: String::new() },
    ];
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let mut session = opened();
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
        let project = prepare_with_forms(
            &placement, session.host(), "ByRef.xlsm", &modules, &designs, 1_000_000, Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Go", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("True|6|6".into())),
            "{backend:?}"
        );
        // The parameter is the project's own ThisWorkbook variable: emptied, it stays empty, also
        // in the next macro (Excel, dc-1m71t).
        for macro_name in ["Module1.Lose", "Module1.BookName"] {
            assert_eq!(
                project.run_procedure(&mut session, macro_name, &[]).outcome,
                calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("91".into())),
                "{backend:?} {macro_name}"
            );
        }
    }
}

/// A form's own `Event` reaches a WithEvents variable of the form's type, and a control's events one
/// of the control's type. `For Each` goes over a form's controls and a MultiPage's pages.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_class_hears_a_forms_own_event_and_a_controls() {
    let form = r#"Attribute VB_PredeclaredId = True
Public Event Saved(ByVal Number As Long)
Public Sub Save(ByVal Number As Long)
    RaiseEvent Saved(Number)
End Sub
"#;
    let watcher = r#"Public WithEvents Source As OrderForm
Public WithEvents Box As MSForms.TextBox
Public Heard As String
Private Sub Source_Saved(ByVal Number As Long)
    Heard = Heard & "saved " & Number & ";"
End Sub
Private Sub Box_Change()
    Heard = Heard & "typed " & Box.Text & ";"
End Sub
"#;
    let module = r#"Public Function Go() As String
    Dim held As Watcher
    Set held = New Watcher
    Set held.Source = OrderForm
    Set held.Box = OrderForm.NameBox
    OrderForm.Save 3
    OrderForm.NameBox.Text = "Ada"
    Set held.Source = Nothing
    OrderForm.Save 4
    Go = held.Heard
End Function
Public Function Names() As String
    Dim item As Object
    For Each item In OrderForm.Controls
        Names = Names & item.Name & ","
    Next
    For Each item In OrderForm.Sheets.Pages
        Names = Names & item.Caption & ","
    Next
End Function
"#;
    let mut design = order_form();
    let mut sheets = control("Sheets", ControlKind::MultiPage, 90.0, "");
    sheets.pages = ["One", "Two"]
        .map(|name| calc_vba::calcforms::PersistedPage { name: name.into(), caption: name.into(), ..Default::default() })
        .into();
    design.saved.controls.push(sheets);
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: form.into() },
        ModuleSource { name: "Watcher".into(), target: ModuleTarget::Class, source: watcher.into() },
        ModuleSource { name: "Module1".into(), target: ModuleTarget::Standard, source: module.into() },
    ];
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let mut session = opened();
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let designs = BTreeMap::from([("OrderForm".to_owned(), design.clone())]);
        let project = prepare_with_forms(
            &placement, session.host(), "Heard.xlsm", &modules, &designs, 1_000_000, Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        for (name, expected) in [
            ("Module1.Go", "saved 3;typed Ada;"),
            ("Module1.Names", "NameLabel,NameBox,RushCheck,ColourList,OkButton,CancelButton,Sheets,One,Two,"),
        ] {
            assert_eq!(
                project.run_procedure(&mut session, name, &[]).outcome,
                calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(expected.into())),
                "{backend:?} {name}"
            );
        }
    }
}

/// A macro that shows a form modeless and then fails ends as Excel's End does: the form goes away
/// without QueryClose or Terminate (frm1 windows-answers, the life of a form), and its Activate
/// does not run later inside another run.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_a_failed_macro_ends_its_modeless_form() {
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: LIFE_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Fail()\n    OrderForm.Show vbModeless\n    Err.Raise 1234\nEnd Sub\nPublic Sub Other()\n    ThisWorkbook.Worksheets(1).Range(\"B1\").Value2 = \"other\"\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Fail.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let failed = project.run_procedure(&mut session, "Module1.Fail", &[]);
    let other = project.run_procedure(&mut session, "Module1.Other", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(failed.outcome, calc_host_vba::Outcome::RuntimeError { number: 1234, .. }), "{:?}", failed.outcome);
    assert!(matches!(other.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", other.outcome);
    assert!(!script.open.get(), "the failed macro's form is still up");
    assert_eq!(cell(&session, 1).as_deref(), Some("Initialize() "));
}

/// QueryClose takes `Cancel As Integer, CloseMode As Integer` (Excel's signature): the close box
/// asks it with CloseMode 0 and `Cancel = True` keeps the form up; the next close goes through.
/// (A helper of the form's own with an Integer parameter still stops the form attaching: CalcVBA,
/// frm1 for-calcvba.md item 5.)
const QUERY_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Asked As Long
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub UserForm_Activate()
    Note "Activate"
End Sub
Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)
    Asked = Asked + 1
    Note "QueryClose" & CloseMode
    If Asked = 1 Then Cancel = True
End Sub
Private Sub UserForm_Terminate()
    Note "Terminate"
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_query_close_can_keep_the_form_up() {
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: QUERY_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    OrderForm.Show\n    ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = \"after\"\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend([r#"{"event":"close"}"#, r#"{"event":"close"}"#].map(String::from));
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Query.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    assert_eq!(cell(&session, 1).as_deref(), Some("Activate QueryClose0 QueryClose0 Terminate "));
    assert_eq!(cell(&session, 2).as_deref(), Some("after"));
}

/// Focus moves as Excel 20625 moves it (frm1 windows-answers f5-events "f5 person"): Show enters the
/// first control in tab order before Activate; leaving a control the person changed asks
/// BeforeUpdate, whose `Cancel = True` keeps the focus there and drops the click that would have
/// moved it, then AfterUpdate and Exit; a check control updates after its Click; a double click
/// passes a ReturnBoolean too.
const FOCUS_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub UserForm_Activate()
    Note "Activate"
End Sub
Private Sub NameBox_Enter()
    Note "Enter"
End Sub
Private Sub NameBox_BeforeUpdate(ByVal Cancel As MSForms.ReturnBoolean)
    Note "BeforeUpdate"
    If NameBox.Text = "bad" Then Cancel = True
End Sub
Private Sub NameBox_AfterUpdate()
    Note "AfterUpdate"
End Sub
Private Sub NameBox_Exit(ByVal Cancel As MSForms.ReturnBoolean)
    Note "Exit"
End Sub
Private Sub RushCheck_Enter()
    Note "RushEnter"
End Sub
Private Sub RushCheck_Click()
    Note "RushClick"
End Sub
Private Sub RushCheck_AfterUpdate()
    Note "RushAfter"
End Sub
Private Sub ColourList_DblClick(ByVal Cancel As MSForms.ReturnBoolean)
    Note "Dbl" & ColourList.Value
    Me.Hide
End Sub
Private Sub UserForm_Initialize()
    ColourList.AddItem "Red"
    ColourList.AddItem "Green"
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_focus_runs_enter_exit_and_the_update_events_as_excel_does() {
    let mut design = order_form();
    for (tab, control) in design.saved.controls.iter_mut().enumerate() {
        control.tab_index = tab as i16;
    }
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: FOCUS_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    OrderForm.Show\n    ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = OrderForm.RushCheck.Value\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend(
        [
            r#"{"event":"change","control":"NameBox","value":"bad","focus":"NameBox"}"#,
            r#"{"event":"focus","focus":"RushCheck"}"#,
            r#"{"event":"click","control":"RushCheck","focus":"RushCheck"}"#,
            // The window put the focus back before the click went: the click still moves it first.
            r#"{"event":"click","control":"RushCheck","focus":"NameBox"}"#,
            r#"{"event":"change","control":"NameBox","value":"Ann","focus":"NameBox"}"#,
            r#"{"event":"focus","focus":"RushCheck"}"#,
            r#"{"event":"click","control":"RushCheck","focus":"RushCheck"}"#,
            r#"{"event":"select","control":"ColourList","index":1,"focus":"ColourList"}"#,
            r#"{"event":"dblclick","control":"ColourList","focus":"ColourList"}"#,
        ]
        .map(String::from),
    );
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), design)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Focus.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    assert_eq!(
        cell(&session, 1).as_deref(),
        Some(
            "Enter Activate BeforeUpdate BeforeUpdate BeforeUpdate BeforeUpdate AfterUpdate Exit RushEnter \
             RushClick RushAfter DblGreen "
        )
    );
    assert_eq!(cell(&session, 2).as_deref(), Some("TRUE"));
}

/// What Excel 20625 does after `Unload Me` inside a handler (frm1 windows-answers-2 item 7): the
/// handler goes on with the dead form, reading its controls as they were with no reload, while
/// the form's own members raise -2147418105; once the handler is done, naming the form loads a new
/// instance (Initialize, controls as designed).
const DEAD_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub UserForm_Initialize()
    Note "Initialize(" & NameBox.Text & ")"
End Sub
Private Sub UserForm_Terminate()
    Note "Terminate"
End Sub
Private Sub OkButton_Click()
    Unload Me
    Note "after(" & NameBox.Text & ")"
    NameBox.Text = "written after"
    Note "again(" & NameBox.Text & ")"
    On Error Resume Next
    Dim shown As Boolean
    shown = Me.Visible
    Note "visible=" & Err.Number
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_a_handler_goes_on_with_the_form_it_unloaded() {
    a_handler_goes_on_with_the_form_it_unloaded(calc_vba::Backend::Interpreter);
    #[cfg(not(target_arch = "wasm32"))]
    a_handler_goes_on_with_the_form_it_unloaded(calc_vba::Backend::Jit);
}

fn a_handler_goes_on_with_the_form_it_unloaded(backend: calc_vba::Backend) {
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: DEAD_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    OrderForm.NameBox.Text = \"set before Show\"\n    OrderForm.Show\n    Dim text As String\n    text = OrderForm.NameBox.Text\n    With ThisWorkbook.Worksheets(1).Range(\"A1\")\n        .Value2 = .Value2 & \"macro(\" & text & \")\"\n    End With\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().push_back(r#"{"event":"click","control":"OkButton","focus":"OkButton"}"#.into());
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Dead.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    assert_eq!(
        cell(&session, 1).as_deref(),
        Some(
            "Initialize() Terminate after(set before Show) again(written after) visible=-2147418105 \
             Initialize() macro()"
        )
    );
}

/// A ControlSource takes the typed text when the focus leaves the box, before its BeforeUpdate,
/// and at the close box after QueryClose; Escape leaves the cell alone; a cell changed under a
/// shown form raises the box's Change (frm1 windows-answers-2 item 9).
const SOURCE_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub NameBox_Change()
    Note "Change(" & NameBox.Text & ":" & ThisWorkbook.Worksheets(1).Range("D10").Value2 & ")"
End Sub
Private Sub NameBox_BeforeUpdate(ByVal Cancel As MSForms.ReturnBoolean)
    Note "BeforeUpdate(" & ThisWorkbook.Worksheets(1).Range("D10").Value2 & ")"
End Sub
Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)
    Note "QueryClose(" & ThisWorkbook.Worksheets(1).Range("D10").Value2 & ")"
End Sub
Private Sub RushCheck_Click()
    ThisWorkbook.Worksheets(1).Range("D10").Value2 = "cell"
End Sub
Private Sub CancelButton_Click()
    Note "Cancel(" & ThisWorkbook.Worksheets(1).Range("D10").Value2 & ")"
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_a_control_source_takes_the_text_when_the_focus_leaves() {
    let mut design = order_form();
    for (tab, control) in design.saved.controls.iter_mut().enumerate() {
        control.tab_index = tab as i16;
        if control.name == "NameBox" {
            control.control_source = "Sheet1!D10".into();
        }
    }
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: SOURCE_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    ThisWorkbook.Worksheets(1).Range(\"D10\").Value2 = \"5\"\n    OrderForm.Show\n    OrderForm.Show\nEnd Sub\n".into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend(
        [
            // First Show: typing leaves the cell alone, and so does Escape.
            r#"{"event":"change","control":"NameBox","value":"57","focus":"NameBox"}"#,
            r#"{"event":"key","key":"Escape","focus":"NameBox"}"#,
            // Code writes the cell: the box follows it and raises Change.
            r#"{"event":"click","control":"RushCheck","focus":"RushCheck"}"#,
            // Typing again, then the close box: QueryClose sees the old cell, BeforeUpdate the new.
            r#"{"event":"change","control":"NameBox","value":"77","focus":"NameBox"}"#,
            r#"{"event":"close"}"#,
            // Second Show: leaving the box writes the cell before BeforeUpdate.
            r#"{"event":"change","control":"NameBox","value":"88","focus":"NameBox"}"#,
            r#"{"event":"click","control":"OkButton","focus":"OkButton"}"#,
            r#"{"event":"close"}"#,
        ]
        .map(String::from),
    );
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), design)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Source.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    // Escape takes the typed text back, with a Change of its own (CalcForms' oxforms-jbjp.123).
    assert_eq!(
        cell(&session, 1).unwrap(),
        "Change(57:5) Change(5:5) Cancel(5) Change(cell:cell) Change(77:cell) QueryClose(cell) BeforeUpdate(77) \
         Change(88:77) BeforeUpdate(88) QueryClose(88) "
    );
}

/// The `Load` and `Unload` statements outside the form's code: QueryClose can keep the form.
const LOAD_CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub Note(ByVal what As String)
    Dim cell As Object
    Set cell = ThisWorkbook.Worksheets(1).Range("A1")
    cell.Value2 = cell.Value2 & what & " "
End Sub
Private Sub UserForm_Initialize()
    Note "Initialize"
End Sub
Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)
    Note "QueryClose" & CloseMode
    If NameBox.Text = "keep" Then Cancel = True
End Sub
Private Sub UserForm_Terminate()
    Note "Terminate"
End Sub
"#;

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_loads_and_unloads_a_form_it_never_shows() {
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: LOAD_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Go()\n    Load OrderForm\n    OrderForm.NameBox.Text = \"keep\"\n    Unload OrderForm\n    With ThisWorkbook.Worksheets(1).Range(\"A1\")\n        .Value2 = .Value2 & OrderForm.NameBox.Text & \" \"\n    End With\n    OrderForm.NameBox.Text = \"go\"\n    Unload OrderForm\n    Dim text As String\n    text = OrderForm.NameBox.Text\n    With ThisWorkbook.Worksheets(1).Range(\"A1\")\n        .Value2 = .Value2 & \"[\" & text & \"]\"\n    End With\nEnd Sub\n".into(),
        },
    ];
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Load.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {:?}", record.outcome, cell(&session, 1));
    let expected = "Initialize QueryClose1 keep QueryClose1 Terminate Initialize []";
    assert_eq!(cell(&session, 1).as_deref(), Some(expected));
}

/// The clipboard's object is of the same library as the forms, and ordinary macros use it in projects with and without them.
/// The place code in `UserForm_Initialize` that names the form itself: while another copy opens, the name makes the form's own.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_form_names_itself_while_it_initializes() {
    let form = r#"Attribute VB_PredeclaredId = True
Private Sub UserForm_Initialize()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = ThisWorkbook.Worksheets(1).Range("A1").Value2 & "I"
    With OrderForm
        .Top = Application.Top + 125
        .Left = Application.Left + 25
    End With
    Dim ws As Worksheet
    For Each ws In ActiveWorkbook.Sheets
        ColourList.AddItem ws.Name
    Next ws
End Sub
"#;
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        for (go, expected) in [
            ("Load OrderForm\n r = OrderForm.Top & \"/\" & OrderForm.ColourList.ListCount", "I125/1"),
            ("Dim a As New OrderForm\n r = a.ColourList.ListCount & \"/\" & OrderForm.Top", "II1/125"),
        ] {
            let go = format!("Public Sub Go()\n Dim r As String\n {go}\n With ThisWorkbook.Worksheets(1).Range(\"A1\")\n .Value2 = .Value2 & r\n End With\nEnd Sub\n");
            let modules = [module("OrderForm", ModuleTarget::Form, form), module("Module1", ModuleTarget::Standard, &go)];
            let mut session = opened();
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime);
            let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
            let project =
                prepare_with_forms(&placement, session.host(), "Self.xlsm", &modules, &designs, 1_000_000, Some(backend)).unwrap();
            project.clone().install(&mut session);
            let record = project.run_procedure(&mut session, "Module1.Go", &[]);
            assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{go}: {:?} {:?}", record.outcome, cell(&session, 1));
            assert_eq!(cell(&session, 1).as_deref(), Some(expected), "{go}");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_uses_the_clipboards_object_beside_a_form() {
    const GO: &str = r#"Public Sub Go()
    Dim out As MSForms.DataObject, box As MSForms.TextBox
    Set out = New MSForms.DataObject
    out.SetText "copied"
    out.PutInClipboard
    Dim back As New DataObject
    back.GetFromClipboard
    Set box = Nothing
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = back.GetText & back.GetFormat(1)
End Sub
"#;
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let go = module("Module1", ModuleTarget::Standard, GO);
    let form = module("OrderForm", ModuleTarget::Form, LOAD_CODE);
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        for modules in [vec![go.clone()], vec![form.clone(), go.clone()]] {
            let mut session = opened();
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime);
            let designs = if modules.len() > 1 { BTreeMap::from([("OrderForm".to_owned(), order_form())]) } else { BTreeMap::new() };
            let project =
                prepare_with_forms(&placement, session.host(), "Copy.xlsm", &modules, &designs, 1_000_000, Some(backend)).unwrap();
            project.clone().install(&mut session);
            let record = project.run_procedure(&mut session, "Module1.Go", &[]);
            assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{} modules: {:?}", modules.len(), record.outcome);
            assert_eq!(cell(&session, 1).as_deref(), Some("copiedTrue"));
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_5dhht_two_live_copies_have_their_own_controls_and_events() {
    two_orders(calc_vba::Backend::Interpreter);
    #[cfg(not(target_arch = "wasm32"))]
    two_orders(calc_vba::Backend::Jit);
}

fn two_orders(backend: calc_vba::Backend) {
    #[derive(Default)]
    struct Windows(RefCell<Vec<Rc<Script>>>);

    impl FormPresenter for Windows {
        fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
            let script = Rc::new(Script::default());
            self.0.borrow_mut().push(script.clone());
            Presenter(script).present(form)
        }
    }

    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: FORM_CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: r#"Public Sub Orders()
    Dim first As OrderForm, second As OrderForm
    Set first = New OrderForm
    Set second = New OrderForm
    first.Show vbModeless
    second.Show vbModeless
    first.NameBox.Text = "Ada"
    second.NameBox.Text = "Bo"
    With ThisWorkbook.Worksheets(1)
        .Range("A1").Value2 = first.NameLabel.Caption
        .Range("A2").Value2 = second.NameLabel.Caption
        .Range("A3").Value2 = first.Visible And second.Visible
        .Range("A6").Value2 = UserForms.Count
        Unload first
        .Range("A4").Value2 = second.Visible
        .Range("A7").Value2 = UserForms.Count
        second.NameBox.Text = "Cal"
        .Range("A5").Value2 = second.NameLabel.Caption
    End With
End Sub
"#.into(),
        },
    ];
    let windows = Rc::new(Windows::default());
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = prepare_with_forms(
        &placement, session.host(), "Forms.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    calc_vba::forms::set_form_presenter(Some(windows.clone()));
    let record = project.run_procedure(&mut session, "Module1.Orders", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?} {:?}", record.outcome);
    assert_eq!(
        (1..=7).map(|row| cell(&session, row)).collect::<Vec<_>>(),
        ["Hello Ada", "Hello Bo", "TRUE", "TRUE", "Hello Cal", "2", "1"].map(|text| Some(text.to_owned())),
        "{backend:?}"
    );
    let views = windows.0.borrow();
    assert_eq!(views.len(), 2);
    assert!(!views[0].open.get());
    assert!(views[1].open.get());
}

/// StartUpPosition as Excel 20625 answers it (frm1 windows-answers, mac1-answers-3 section 51 and
/// smc7-answers): an Integer, 1 in a new form, and 380 for a value outside 0 to 3. Every Show
/// centres the form when it is 1 or 2; Left and Top place it when it is 0 or 3 (cvmem1 place.csv).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_0bqi7_start_up_position_is_read_set_and_places_the_form() {
    start_up_position(calc_vba::Backend::Interpreter);
    #[cfg(not(target_arch = "wasm32"))]
    start_up_position(calc_vba::Backend::Jit);
}

fn start_up_position(backend: calc_vba::Backend) {
    let modules = [
        ModuleSource {
            name: "OrderForm".into(),
            target: ModuleTarget::Form,
            source: r#"Attribute VB_PredeclaredId = True
Private Sub UserForm_Initialize()
    Me.Left = 30
    Me.Top = 40
End Sub
Public Sub Place(ByVal where As Integer)
    StartUpPosition = where
End Sub
"#
            .into(),
        },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: r#"Private Function Put(ByVal value As Variant) As String
    On Error Resume Next
    OrderForm.StartUpPosition = value
    Put = Err.Number & ":" & OrderForm.StartUpPosition & " "
End Function
Public Sub Go()
    Dim said As String, places As String, where As Integer
    said = OrderForm.StartUpPosition & " " & TypeName(OrderForm.StartUpPosition) & " "
    said = said & Put(-1) & Put(0) & Put(1) & Put(2) & Put(3) & Put(4) & Put("3") & Put(70000)
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = said
    For where = 0 To 3
        Unload OrderForm
        OrderForm.Place where
        OrderForm.Show 0
        places = places & OrderForm.Left & "," & OrderForm.Top & " "
        OrderForm.Hide
        OrderForm.Left = 77
        OrderForm.Show 0
        places = places & OrderForm.Left & "," & OrderForm.Top & " "
        OrderForm.Hide
    Next
    ThisWorkbook.Worksheets(1).Range("A3").Value2 = "at " & places
    Unload OrderForm
    ThisWorkbook.Worksheets(1).Range("A2").Value2 = "" & OrderForm.StartUpPosition
End Sub
"#
            .into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.corner.set(Some([448.5, 298.5]));
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let mut design = order_form();
    design.start_up_position = 2;
    let designs = BTreeMap::from([("OrderForm".to_owned(), design)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Place.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?} {:?}", record.outcome);
    assert_eq!(
        cell(&session, 1).as_deref(),
        Some("2 Integer 380:2 0:0 0:1 0:2 0:3 380:3 0:3 6:3 "),
        "{backend:?}"
    );
    // A new instance starts from the design again.
    assert_eq!(cell(&session, 2).as_deref(), Some("2"), "{backend:?}");
    assert_eq!(
        cell(&session, 3).as_deref(),
        Some("at 30,40 77,40 448.5,298.5 448.5,298.5 448.5,298.5 448.5,298.5 30,40 77,40 "),
        "{backend:?}"
    );
    assert_eq!(
        *script.places.borrow(),
        [
            (0, Some(30.0), Some(40.0)),
            (0, Some(77.0), Some(40.0)),
            (1, None, None),
            (1, None, None),
            (2, None, None),
            (2, None, None),
            (3, Some(30.0), Some(40.0)),
            (3, Some(77.0), Some(40.0)),
        ],
        "{backend:?}"
    );
}

/// StartUpPosition, Left, Top, Width and Height of a form passed `As Object`, read in its own
/// Initialize and Activate and while it is hidden, and written late: the rows of Excel's
/// cvmem1 place.csv for StartUpPosition 1, 0 and 3, by the macro that asked them (dc-so7zp).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_so7zp_a_form_passed_as_object_answers_where_it_stands() {
    late_place(calc_vba::Backend::Interpreter);
    #[cfg(not(target_arch = "wasm32"))]
    late_place(calc_vba::Backend::Jit);
}

fn late_place(backend: calc_vba::Backend) {
    let modules = [
        ModuleSource {
            name: "PlaceForm".into(),
            target: ModuleTarget::Form,
            source: r#"Attribute VB_PredeclaredId = True
Private Sub UserForm_Initialize()
    If SetLeftTop Then Me.Left = 30: Me.Top = 40
    If SetPosition >= 0 Then Me.StartUpPosition = SetPosition
    Note "init", Me
End Sub
Private Sub UserForm_Activate()
    Note "shown", Me
    Me.Hide
End Sub
"#
            .into(),
        },
        ModuleSource {
            name: "PlaceProbe".into(),
            target: ModuleTarget::Standard,
            source: r#"Option Explicit
Public SetLeftTop As Boolean, SetPosition As Integer
Private row As Long
Public Sub Note(ByVal what As String, ByVal form As Object)
    row = row + 1
    With ThisWorkbook.Worksheets(1)
        .Cells(row, 1).Value = what
        .Cells(row, 2).Value = form.StartUpPosition
        .Cells(row, 3).Value = form.Left
        .Cells(row, 4).Value = form.Top
        .Cells(row, 5).Value = form.Width
        .Cells(row, 6).Value = form.Height
    End With
End Sub
Private Sub Move(ByVal form As Object)
    form.StartUpPosition = 0
    form.Left = 12
    form.Top = 13
    form.Width = 250
    form.Height = 200
    Note "written", form
End Sub
Public Sub PlaceAll()
    Dim position As Variant, given As Integer
    For given = 0 To 1
        For Each position In Array(-1, 0, 3)
            SetLeftTop = (given = 1): SetPosition = position
            PlaceForm.Show
            PlaceForm.Left = 77
            Note "hidden", PlaceForm
            PlaceForm.Show
            Unload PlaceForm
        Next
    Next
    Move PlaceForm
End Sub
"#
            .into(),
        },
    ];
    let script = Rc::new(Script::default());
    script.corner.set(Some([448.5, 298.5]));
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let design = FormDesign { start_up_position: 1, inside_width: 228.0, inside_height: 150.75, ..Default::default() };
    let designs = BTreeMap::from([("PlaceForm".to_owned(), design)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Place.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "PlaceProbe.PlaceAll", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?} {:?}", record.outcome);
    let sheet = session.host().sheets()[0].id();
    let rows: Vec<String> = (1..=25)
        .map(|row| {
            let cells = (1..=6).map(|column| {
                match session.host().model().cell(calc_value::CellKey::new(sheet, row, column).unwrap()) {
                    Some(calc_host::CellInput::Text(text)) => text.text().to_string_lossy(),
                    Some(calc_host::CellInput::Number(number)) => number.get().to_string(),
                    other => format!("{other:?}"),
                }
            });
            cells.collect::<Vec<_>>().join(",")
        })
        .collect();
    assert_eq!(
        rows,
        [
            "init,1,0,0,240,180",
            "shown,1,448.5,298.5,240,180",
            "hidden,1,77,298.5,240,180",
            "shown,1,448.5,298.5,240,180",
            "init,0,0,0,240,180",
            "shown,0,0,0,240,180",
            "hidden,0,77,0,240,180",
            "shown,0,77,0,240,180",
            "init,3,0,0,240,180",
            "shown,3,0,0,240,180",
            "hidden,3,77,0,240,180",
            "shown,3,77,0,240,180",
            "init,1,30,40,240,180",
            "shown,1,448.5,298.5,240,180",
            "hidden,1,77,298.5,240,180",
            "shown,1,448.5,298.5,240,180",
            "init,0,30,40,240,180",
            "shown,0,30,40,240,180",
            "hidden,0,77,40,240,180",
            "shown,0,77,40,240,180",
            "init,3,30,40,240,180",
            "shown,3,30,40,240,180",
            "hidden,3,77,40,240,180",
            "shown,3,77,40,240,180",
            "init,3,30,40,240,180",
        ],
        "{backend:?}"
    );
    assert_eq!(cell(&session, 26).as_deref(), Some("written"), "{backend:?}");
}

/// A form with Excel's RefEdit: the box tells its window when it has the focus, and takes what the person points at.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_refedit_takes_the_cells_that_the_person_points_at() {
    let modules = [
        ModuleSource {
            name: "PickForm".into(),
            target: ModuleTarget::Form,
            source: "Private Sub Source_Change()\n    ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = Source.Value\nEnd Sub\n\
                Private Sub OkButton_Click()\n    ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = TypeName(Source) & \" \" & Range(Source.Text).Rows.Count\n    Unload Me\nEnd Sub\n".into(),
        },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Pick()\n    PickForm.Show\nEnd Sub\n".into(),
        },
    ];
    let form = FormDesign {
        caption: "Pick".into(),
        inside_width: 200.0,
        inside_height: 90.0,
        saved: SavedForm { controls: vec![
            control("Source", ControlKind::RefEdit, 6.0, ""),
            control("OkButton", ControlKind::CommandButton, 50.0, "OK"),
        ], ..Default::default() },
        ..Default::default()
    };
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend([
        "pick\t4\t$B$2".to_owned(), "fold\t1".into(), "pick\t9\t$B$2:$B$4".into(), "fold\t0".into(),
        r#"{"event":"click","control":"OkButton"}"#.into(),
    ]);
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("PickForm".to_owned(), form)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Pick.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Pick", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!([1, 2].map(|row| cell(&session, row)), [Some("RefEdit 3".to_owned()), Some("$B$2:$B$4".to_owned())]);
    let told: Vec<_> = script.picks.borrow().iter()
        .map(|told| (told["text"].as_str().map(str::to_owned), told["folded"].as_bool())).collect();
    for expected in [(Some("".to_owned()), Some(false)), (Some("$B$2".into()), Some(true)), (Some("$B$2:$B$4".into()), Some(false))] {
        assert!(told.contains(&expected), "{expected:?} in {told:?}");
    }
    assert_eq!(told.last(), Some(&(None, None)), "the button has the focus");
}

/// A control with a picture for the mouse, saved in the form's file, and a RefEdit that the form's code adds.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_picture_is_the_mouse_pointer_and_code_adds_a_refedit() {
    let modules = [
        ModuleSource {
            name: "PickForm".into(),
            target: ModuleTarget::Form,
            source: "Private WithEvents Cells As RefEdit.RefEdit\nPrivate Sub UserForm_Initialize()\n    \
                Set Cells = Me.Controls.Add(\"RefEdit.Ctrl\", \"Source\")\n    \
                Cells.Move 12, 6, 120, 18\nEnd Sub\n\
                Private Sub Cells_Change()\n    ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = Cells.Value\nEnd Sub\n\
                Private Sub OkButton_Click()\n    ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = TypeName(Me.Controls(\"Source\"))\n    Unload Me\nEnd Sub\n".into(),
        },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: "Public Sub Pick()\n    PickForm.Show\nEnd Sub\n".into(),
        },
    ];
    let mut button = control("OkButton", ControlKind::CommandButton, 50.0, "OK");
    // A cursor of one black point, which points at 3, 4 of its picture.
    let mut cursor = vec![0, 0, 2, 0, 1, 0, 1, 1, 0, 0, 3, 0, 4, 0, 48, 0, 0, 0, 22, 0, 0, 0, 40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0];
    cursor.resize(22 + 40, 0);
    cursor.extend([0, 0, 0, 255, 0, 0, 0, 0]);
    button.mouse_icon = Some(cursor);
    button.properties.push(("MousePointer", "99".into()));
    let form = FormDesign {
        caption: "Pick".into(),
        inside_width: 200.0,
        inside_height: 90.0,
        saved: SavedForm { controls: vec![button], ..Default::default() },
        ..Default::default()
    };
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend([
        "focus".to_owned(), "mouse\tmousedown\t30\t14\t1\t0".into(), "mouse\tmouseup\t30\t14\t1\t0".into(), "pick\t9\t$B$2:$B$4".into(),
        "mouse\tmousemove\t30\t58\t0\t0".into(), "mouse\tmousemove\t190\t80\t0\t0".into(),
        r#"{"event":"click","control":"OkButton"}"#.into(),
    ]);
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("PickForm".to_owned(), form)]);
    let project = prepare_with_forms(
        &placement, session.host(), "Pick.xlsm", &modules, &designs, 1_000_000, Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    project.clone().install(&mut session);
    let record = project.run_procedure(&mut session, "Module1.Pick", &[]);
    calc_vba::forms::set_form_presenter(None);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!([1, 2].map(|row| cell(&session, row)), [Some("RefEdit".to_owned()), Some("$B$2:$B$4".to_owned())]);
    let pointers = script.pointers.borrow();
    let over = pointers.iter().position(|(pointer, _)| *pointer == 99).unwrap_or_else(|| panic!("{pointers:?}"));
    let picture = pointers[over].1.as_deref().unwrap();
    assert!(picture.starts_with("url(\"data:image/x-icon;base64,AAACAAEA") && picture.ends_with("\") 3 4, default"), "{picture}");
    assert!(pointers[over + 1].1.is_none(), "{pointers:?}");
}

/// A form whose own code calls it by its name while it is made: that is the form itself when it was called by its name
/// from outside, and another one, which is made then, for a form made with `New` (dc-3zb90).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3zb90_a_form_calls_itself_by_its_name_while_it_is_made() {
    const CODE: &str = r#"Attribute VB_PredeclaredId = True
Private Sub UserForm_Initialize()
    Dim Colours() As Variant
    Made = Made + 1
    If Halts Then End
    ReDim Colours(1)
    Colours(0) = "Red": Colours(1) = "Green"
    With OrderForm
        .Left = 25
        .NameLabel.Caption = "named"
    End With
    OrderForm.ColourList.List() = Colours
End Sub
"#;
    let modules = [
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: CODE.into() },
        ModuleSource {
            name: "Module1".into(),
            target: ModuleTarget::Standard,
            source: r#"Public Made As Long
Public Halts As Boolean
Public Sub Halted()
    Halts = True
    OrderForm.Show
    ThisWorkbook.Worksheets(1).Range("A1").Value = "went on"
End Sub
Public Function ByName() As String
    ByName = OrderForm.ColourList.ListCount & OrderForm.NameLabel.Caption & Made
End Function
Public Function WithNew() As String
    Dim Mine As New OrderForm
    WithNew = Mine.ColourList.ListCount & Mine.NameLabel.Caption
    WithNew = WithNew & Made & "|" & OrderForm.ColourList.ListCount & OrderForm.NameLabel.Caption & Made
End Function
Public Function Shown() As String
    Dim Mine As New OrderForm
    Mine.Show
    Shown = Mine.ColourList.ListCount & Mine.NameLabel.Caption & Made
End Function
"#.into(),
        },
    ];
    for backend in [calc_vba::Backend::Interpreter, #[cfg(not(target_arch = "wasm32"))] calc_vba::Backend::Jit] {
        for (entry, answer) in [("ByName", "2named1"), ("WithNew", "0Name2|2named2"), ("Shown", "0Name2")] {
            let mut session = opened();
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime);
            let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
            let project = prepare_with_forms(
                &placement, session.host(), "Named.xlsm", &modules, &designs, 1_000_000, Some(backend),
            )
            .unwrap();
            project.clone().install(&mut session);
            let script = Rc::new(Script::default());
            script.inputs.borrow_mut().push_back(r#"{"event":"close"}"#.into());
            calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script))));
            let record = project.run_procedure(&mut session, &format!("Module1.{entry}"), &[]);
            calc_vba::forms::set_form_presenter(None);
            let calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) = &record.outcome else {
                panic!("{backend:?} {entry}: {:?}", record.outcome)
            };
            assert_eq!(text, answer, "{backend:?} {entry}");
        }
        // End while the form is made stops the macro, and nothing says so.
        let mut session = opened();
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
        let project = prepare_with_forms(
            &placement, session.host(), "Named.xlsm", &modules, &designs, 1_000_000, Some(backend),
        )
        .unwrap();
        project.clone().install(&mut session);
        let record = project.run_procedure(&mut session, "Module1.Halted", &[]);
        assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{backend:?}: {:?}", record.outcome);
        assert_eq!(cell(&session, 1), None, "{backend:?}");
    }
}
