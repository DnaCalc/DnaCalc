//! UserForms with saved controls (dc-3ir9d): the controls are members of the form class, the
//! person's input runs the form's handlers, and the macro that showed the form goes on once it
//! closes. The window is a scripted presenter: the same route the browser page and the desktop
//! take, with the person's input written down in advance.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{ModuleSource, ModuleTarget};
use calc_vba::forms::{ControlDesign, ControlKind, FormDesign, FormPresenter, FormView, FormWindow};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    rc::Rc,
    sync::Arc,
};

/// A window that replays the person's input and records what the form sent it.
#[derive(Default)]
struct Script {
    inputs: RefCell<VecDeque<String>>,
    models: RefCell<Vec<String>>,
    posts: RefCell<Vec<String>>,
    open: Cell<bool>,
}

struct Presenter(Rc<Script>);
struct View(Rc<Script>);

impl FormPresenter for Presenter {
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
        self.0.models.borrow_mut().push(form.model.clone().unwrap_or_default());
        self.0.open.set(true);
        Ok(Rc::new(View(self.0.clone())))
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
    fn wait_until_closed(&self) -> Result<(), String> {
        Err("the scripted window takes input".into())
    }
    fn post(&self, state: &str) -> Result<(), String> {
        self.0.posts.borrow_mut().push(state.to_owned());
        Ok(())
    }
    fn next_input(&self) -> Result<Option<String>, String> {
        Ok(self.0.inputs.borrow_mut().pop_front())
    }
    fn try_input(&self) -> Result<Option<String>, String> {
        Ok(self.0.inputs.borrow_mut().pop_front())
    }
}

fn control(name: &str, kind: ControlKind, top: f32, caption: &str) -> ControlDesign {
    let mut control = ControlDesign::new(name, kind);
    control.left = 12.0;
    control.top = top;
    control.width = 120.0;
    control.caption = caption.into();
    control
}

pub(crate) fn order_form() -> FormDesign {
    let mut ok = control("OkButton", ControlKind::CommandButton, 150.0, "OK");
    ok.default = true;
    ok.accelerator = Some('O');
    let mut cancel = control("CancelButton", ControlKind::CommandButton, 150.0, "Cancel");
    cancel.left = 140.0;
    cancel.cancel = true;
    let mut list = control("ColourList", ControlKind::ListBox, 70.0, "");
    list.height = 60.0;
    FormDesign {
        caption: "Order".into(),
        inside_width: 270.0,
        inside_height: 180.0,
        controls: vec![
            control("NameLabel", ControlKind::Label, 6.0, "Name"),
            control("NameBox", ControlKind::TextBox, 22.0, ""),
            control("RushCheck", ControlKind::CheckBox, 46.0, "Rush"),
            list,
            ok,
            cancel,
        ],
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
    let modules = [
        ModuleSource {
            name: "ThisWorkbook".into(),
            target: ModuleTarget::Workbook,
            source: "Private Sub Workbook_Open()\n    OrderForm.Show\n    Me.Worksheets(1).Range(\"A5\").Value2 = \"after\"\nEnd Sub\n".into(),
        },
        ModuleSource { name: "OrderForm".into(), target: ModuleTarget::Form, source: FORM_CODE.into() },
    ];
    let script = Rc::new(Script::default());
    script.inputs.borrow_mut().extend(inputs.iter().map(|input| input.to_string()));
    calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
    let mut session = opened();
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let designs = BTreeMap::from([("OrderForm".to_owned(), order_form())]);
    let project = calc_host_vba::prepare_with_forms(
        &placement, session.host(), "Forms.xlsm", &modules, &designs, 1_000_000, Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    session.notify_workbook_open();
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
        let [model] = script.models.borrow().clone().try_into().unwrap();
        for name in ["NameLabel", "NameBox", "RushCheck", "ColourList", "OkButton", "CancelButton"] {
            assert!(model.contains(&format!("\"name\":\"{name}\"")), "{model}");
        }
        assert_eq!(
            (1..=5).map(|row| cell(&session, row)).collect::<Vec<_>>(),
            [Some("Ada"), Some("TRUE"), Some("Green"), Some("Hello Ada"), Some("after")]
                .map(|text| text.map(String::from)),
            "{backend:?}"
        );
        // The window saw Initialize's list and the label the Change handler wrote.
        let posts = script.posts.borrow();
        assert!(posts.iter().any(|post| post.contains("\"Hello Ada\"")), "{posts:?}");
        assert!(!script.open.get());
    }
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
