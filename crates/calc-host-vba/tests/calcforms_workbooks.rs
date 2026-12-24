//! CalcForms' own Excel workbooks, run inside DNA Calc on CalcForms (dc-etcxb). Their forms open
//! beside the sheet, build controls in `UserForm_Initialize` and keep a trace of their events.
//! `fixtures/calcforms/excel.json` has what Excel 16 answered at each step, taken from CalcForms'
//! `docs/evidence/W010_complete_msforms_object_model_parity`.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{
    Outcome, Placement, ProcedureResult, ProjectGrant, VbaPolicy, WorkbookEvents, prepare_file_project,
};
use calc_vba::forms::{FormPresenter, FormView, FormWindow};
use calc_vba::policy::PolicyMode;
use calc_vba::{Backend, LoadContext, OfficeModuleKind};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    sync::Arc,
};

/// The one window, whose input the test puts in `turns`.
#[derive(Default)]
struct Window {
    turns: RefCell<VecDeque<String>>,
    caption: RefCell<String>,
    open: Cell<bool>,
    /// What the form said last about the press that is held.
    repeat: Cell<Option<i32>>,
}
struct Presenter(Rc<Window>);
struct View(Rc<Window>);

impl FormPresenter for Presenter {
    fn present(&self, form: &FormWindow) -> Result<Rc<dyn FormView>, String> {
        assert!(form.drawn && !form.modal);
        self.0.open.set(true);
        self.0.caption.replace(form.caption.clone());
        Ok(Rc::new(View(self.0.clone())))
    }
}

impl FormView for View {
    fn visible(&self) -> bool {
        self.0.open.get()
    }
    fn close(&self) {
        // The key that closed it comes up over a window that is gone.
        self.0.turns.borrow_mut().clear();
        self.0.open.set(false);
    }
    fn set_caption(&self, _caption: &str) -> Result<(), String> {
        Ok(())
    }
    fn wait_until_closed(&self) -> Result<(), String> {
        Err("no macro waits for a modeless form".into())
    }
    fn repeat(&self, delay: i32) -> Result<(), String> {
        self.0.repeat.set(Some(delay));
        Ok(())
    }
    fn try_input(&self) -> Result<Option<String>, String> {
        Ok(self.0.turns.borrow_mut().pop_front())
    }
}

struct Book {
    session: HostSession,
    project: Rc<WorkbookEvents>,
    window: Rc<Window>,
}

impl Book {
    /// The saved workbook with `steps`, a module of the test's own, beside its modules.
    fn open(file: &[u8], steps: &str, backend: Backend) -> Self {
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(file.to_vec()).named("Book.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let saved = session.host().vba_project(&Default::default()).unwrap().unwrap();
        let project = calc_vba::read_office_project(&saved.bytes)
            .and_then(|project| project.with_module("Steps", OfficeModuleKind::Standard, steps))
            .and_then(|project| project.to_blob())
            .unwrap();
        session.set_vba_project(project);
        let window = Rc::new(Window::default());
        calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(window.clone()))));
        let placement = Placement::new_book_in(&calc_host::automation::HostRuntime::new())
            .with_context(LoadContext::default().with_policy(PolicyMode::Safe).with_calcforms());
        let grant = ProjectGrant::trust_all("test", VbaPolicy::Guarded);
        let project =
            prepare_file_project(&placement, &grant, session.host(), "Book.xlsm", 10_000_000, Some(backend))
                .unwrap()
                .unwrap();
        let mut book = Self { session, project, window };
        book.project.clone().install(&mut book.session);
        book
    }

    fn run(&mut self, procedure: &str) -> ProcedureResult {
        match self.project.run_procedure(&mut self.session, procedure, &[]).outcome {
            Outcome::Success(result) => result,
            other => panic!("{procedure}: {other:?}"),
        }
    }

    fn text(&mut self, function: &str) -> String {
        match self.run(function) {
            ProcedureResult::Text(text) => text.to_string(),
            other => panic!("{function}: {other:?}"),
        }
    }

    /// The person's input, taken while no macro runs.
    fn input(&mut self, turns: &[&str]) {
        let was = turns.join(" | ");
        self.window.turns.borrow_mut().extend(turns.iter().map(|turn| turn.to_string()));
        calc_vba::forms::pump_modeless().unwrap();
        assert!(self.window.turns.borrow().is_empty(), "{was} left {:?}", self.window.turns.borrow());
    }

    fn focus(&mut self) -> String {
        self.input(&["focus"]);
        calc_vba::calcforms::take_answer().unwrap()
    }
}

impl Drop for Book {
    fn drop(&mut self) {
        calc_vba::forms::set_form_presenter(None);
    }
}

enum Do {
    Nothing,
    /// A line of VBA, whose error number is Excel's `error`.
    Line(&'static str),
    Turns(&'static [&'static str]),
}
use Do::{Line, Nothing, Turns};

const ENTER: Do = Turns(&["key\tkeydown\t13\t0", "key\tkeyup\t13\t0"]);
const ESCAPE: Do = Turns(&["key\tkeydown\t27\t0", "key\tkeyup\t27\t0"]);
const PAGE_DOWN: Do = Turns(&["key\tkeydown\t34\t0", "key\tkeyup\t34\t0"]);

/// Run `steps` in the workbook and compare each with Excel's answer: the state, and the trace, the
/// error number and the focus where Excel's record has them.
fn agrees(name: &str, file: &[u8], caption: &str, show: &str, [state, trace]: [&str; 2], steps: &[(&str, Do)]) {
    let excel: Value = serde_json::from_str(include_str!("fixtures/calcforms/excel.json")).unwrap();
    let answers = excel[name].as_array().unwrap();
    assert_eq!(
        steps.iter().map(|(step, _)| *step).collect::<Vec<_>>(),
        answers.iter().map(|answer| answer["step"].as_str().unwrap()).collect::<Vec<_>>(),
    );
    let module: String = steps
        .iter()
        .enumerate()
        .filter_map(|(at, (_, step))| match step {
            Line(line) => Some(format!(
                "Public Function Step{at}() As Long\n    On Error Resume Next\n    {line}\n    Step{at} = Err.Number\nEnd Function\n"
            )),
            _ => None,
        })
        .collect();
    for backend in [Backend::Interpreter, Backend::Jit] {
        let mut book = Book::open(file, &module, backend);
        book.run(show);
        assert_eq!(*book.window.caption.borrow(), caption, "{name}");
        for (at, ((step, action), answer)) in steps.iter().zip(answers).enumerate() {
            let place = format!("{name}, {step}, {backend:?}");
            match action {
                Nothing => {}
                Turns(turns) => book.input(turns),
                Line(_) => {
                    let error = answer["error"].as_f64().unwrap_or(0.0);
                    assert_eq!(book.run(&format!("Steps.Step{at}")), ProcedureResult::Number(error), "{place}");
                }
            }
            assert_eq!(book.text(state), answer["state"].as_str().unwrap(), "{place}");
            if let Some(expected) = answer["trace"].as_str() {
                assert_eq!(book.text(trace), expected, "{place}");
            }
            // A hidden form has no window to ask. The next show tells where the focus stayed.
            if let Some(expected) = answer["focus"].as_str().filter(|_| book.window.open.get()) {
                assert_eq!(book.focus(), expected, "{place}");
            }
        }
    }
}

#[test]
fn the_order_entry_workbook_answers_as_excel() {
    agrees(
        "order-entry",
        include_bytes!("fixtures/calcforms/order-entry.xlsm"),
        "CalcForms order entry",
        "OpenOrderEntry",
        ["OrderEntryState", "OrderEntryTrace"],
        &[
            ("initial", Nothing),
            ("invalid_save", ENTER),
            ("name", Line("OrderEntryForm.SetName \"Ada\"")),
            ("team", Line("OrderEntryForm.SetTeam 1")),
            ("product", Line("OrderEntryForm.SetProduct 2")),
            ("shipping", Line("OrderEntryForm.ChoosePriority")),
            ("payment", Line("OrderEntryForm.ChoosePrepaid")),
            ("review_page", Line("OrderEntryForm.SelectPage 1")),
            ("valid_save", ENTER),
            ("cancel", ESCAPE),
        ],
    );
}

#[test]
fn the_inventory_workbook_answers_as_excel() {
    let quantity = |text| Line(match text {
        "0" => "InventoryForm.QtyInput.Text = \"0\"",
        "3" => "InventoryForm.QtyInput.Text = \"3\"",
        "12a" => "InventoryForm.QtyInput.Text = \"12a\"",
        _ => "InventoryForm.QtyInput.Text = \"2\"",
    });
    const LAST: Do = Line("InventoryForm.Controls(\"PickList\").ListIndex = 22");
    agrees(
        "inventory",
        include_bytes!("fixtures/calcforms/inventory.xlsm"),
        "CalcForms inventory",
        "OpenInventory",
        ["InventoryState", "InventoryTrace"],
        &[
            ("initial", Nothing),
            ("initial_submit", ENTER),
            // A click on the first row, which is the chosen one, moves the focus there.
            ("page_down_1", Turns(&[
                "mouse\tmousedown\t24\t30\t1\t0", "mouse\tmouseup\t24\t30\t1\t0",
                "key\tkeydown\t34\t0", "key\tkeyup\t34\t0",
            ])),
            ("page_down_2", PAGE_DOWN),
            ("zero_quantity", quantity("0")),
            ("reject_zero", ENTER),
            ("quantity_three", quantity("3")),
            ("submit_three", ENTER),
            ("last_part", LAST),
            ("repeat_last", LAST),
            ("invalid_text", quantity("12a")),
            ("reject_text", ENTER),
            ("quantity_two", quantity("2")),
            ("submit_two", ENTER),
            ("cancel", ESCAPE),
            ("reshow", Line("InventoryForm.Show vbModeless")),
        ],
    );
}

#[test]
fn the_planner_workbook_answers_as_excel() {
    agrees(
        "planner",
        include_bytes!("fixtures/calcforms/planner.xlsm"),
        "CalcForms planner",
        "OpenPlanner",
        ["PlannerState", "PlannerTrace"],
        &[
            ("initial", Nothing),
            ("day-five", Line("PlannerForm.Controls(\"DayPicker\").Value = 5")),
            ("same-day", Line("PlannerForm.Controls(\"DayPicker\").Value = 5")),
            ("hour-fourteen", Line("PlannerForm.Controls(\"HourPicker\").Value = 14")),
            ("all-day", Line("PlannerForm.Controls(\"AllDay\").Value = True")),
            ("same-all-day", Line("PlannerForm.Controls(\"AllDay\").Value = True")),
            ("week", Line("PlannerForm.Controls(\"ViewTabs\").Value = 1")),
            ("timed", Line("PlannerForm.Controls(\"AllDay\").Value = False")),
            ("last-day", Line("PlannerForm.Controls(\"DayPicker\").Value = 30")),
            ("last-hour", Line("PlannerForm.Controls(\"HourPicker\").Value = 23")),
            ("day-view", Line("PlannerForm.Controls(\"ViewTabs\").Value = 0")),
            ("day-out-of-range", Line("PlannerForm.Controls(\"DayPicker\").Value = 31")),
            ("hour-out-of-range", Line("PlannerForm.Controls(\"HourPicker\").Value = 24")),
        ],
    );
}

#[test]
fn the_greeter_workbook_answers_as_excel() {
    agrees(
        "workbook-greeter",
        include_bytes!("fixtures/calcforms/workbook-greeter.xlsm"),
        "CalcForms workbook greeter",
        "ShowGreeter",
        ["GreeterState", ""],
        &[
            ("Prompt caption", Line("WorkbookGreeter.Prompt.Caption = \"Name updated:\"")),
            ("Output caption", Line("WorkbookGreeter.Output.Caption = \"(changed)\"")),
            ("InputName text", Line("WorkbookGreeter.InputName.Text = \"Lin\"")),
            ("InputName select", Line(
                "WorkbookGreeter.InputName.SelStart = 1\n    WorkbookGreeter.InputName.SelLength = 1\n    If WorkbookGreeter.InputName.SelText <> \"i\" Then Err.Raise 5",
            )),
            ("InputName replace", Line(
                "WorkbookGreeter.InputName.SelText = \"a\"\n    If WorkbookGreeter.InputName.SelStart <> 2 Or WorkbookGreeter.InputName.SelLength <> 0 Then Err.Raise 5",
            )),
            ("Loud value", Line("WorkbookGreeter.Loud.Value = True")),
            ("Loud same-value", Line("WorkbookGreeter.Loud.Value = True")),
            ("Greet invoke", Turns(&["mouse\tmousedown\t220\t45\t1\t0", "mouse\tmouseup\t220\t45\t1\t0"])),
        ],
    );
}

/// The workbook of a form's life: load, show, hide, a refused close, unload with a reference still
/// held, and a second instance. No answer of Excel is recorded for it. DNA Calc's own forms give
/// this same trace, and Excel's rule that a modeless form activates only after the macro ends
/// (frm1 windows-answers) explains why no Activate is in it.
#[test]
fn the_lifecycle_workbook_keeps_a_forms_life() {
    let steps = include_str!("fixtures/calcforms/lifecycle.bas");
    for backend in [Backend::Interpreter, Backend::Jit] {
        let mut book = Book::open(include_bytes!("fixtures/calcforms/lifecycle.xlsm"), steps, backend);
        let trace = book.text("Steps.ProbeSequence");
        assert_eq!(
            trace.split('|').collect::<Vec<_>>(),
            [
                "Initialize:1", "loaded:1:False", "same:True", "shown:1:Lin", "hidden:1:Lin:False",
                "QueryClose:1:1", "veto:True", "QueryClose:1:1", "Terminate:1", "unloaded:0", "held-generation:1",
                "Initialize:2", "reload-same:False", "reloaded:2:Ada", "QueryClose:2:1", "Terminate:2",
                "Initialize:3", "new:3:Ada", "QueryClose:3:1", "Terminate:3",
            ],
            "{backend:?}",
        );
    }
}

/// Code as people write it around their forms, and an arrow that the person holds down. The host has the
/// clock of the repeats, and the form tells it after each turn whether the press still repeats.
#[test]
fn a_form_is_used_as_people_write_it() {
    let steps = r#"
Public Function Idioms() As String
    Dim Second As Object, Box As Object
    WorkbookGreeter("InputName").Text = "Lin"
    WorkbookGreeter!InputName.Text = WorkbookGreeter!InputName.Text & "a"
    Idioms = WorkbookGreeter.Controls("InputName").Text
    Set Second = UserForms.Add("WorkbookGreeter")
    Idioms = Idioms & " " & UserForms.Count & " " & (Second Is WorkbookGreeter)
    Unload Second
    On Error Resume Next
    Set Box = WorkbookGreeter.Controls("None")
    Idioms = Idioms & " " & Err.Number
End Function
Public Sub AddSpin()
    With WorkbookGreeter.Controls.Add("Forms.SpinButton.1", "Spin")
        .Move 0, 0, 15, 30
        .Delay = 40
    End With
End Sub
Public Function Spun() As Long
    Spun = WorkbookGreeter!Spin.Value
End Function
"#;
    for backend in [Backend::Interpreter, Backend::Jit] {
        let mut book = Book::open(include_bytes!("fixtures/calcforms/workbook-greeter.xlsm"), steps, backend);
        book.run("ShowGreeter");
        assert_eq!(book.text("Steps.Idioms"), "Lina 2 False -2147024809", "{backend:?}");
        book.run("Steps.AddSpin");
        for (kind, delay) in [("mousedown", Some(40)), ("repeat", Some(40)), ("mouseup", None)] {
            book.window.repeat.set(None);
            book.input(&[&format!("mouse\t{kind}\t5\t5\t1\t0")]);
            assert_eq!(book.window.repeat.get(), delay, "{kind}, {backend:?}");
        }
        assert_eq!(book.run("Steps.Spun"), ProcedureResult::Number(2.0), "{backend:?}");
    }
}
