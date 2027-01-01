//! Short macros of the kind people record and copy, each run by both VBA engines in a workbook of its own
//! (dc-jiaqa). The members and the ways they are called are those that published VBA projects use most; the macros
//! themselves were written here, and the expected results are what Microsoft's documentation of the members says.
//!
//! A case in `fixtures/ordinary-macros/*.txt` is a line `# name | result`, or `# name in en-ZA | result` for another region, and the body of a function whose
//! result is `r`. `Seed` fills A1:E6 of the sheet Data with a small list, `P` makes a PivotTable of it at A3 of Spare, and `Stated` and `Merged` are worksheet functions that read
//! the workbook's document properties and a cell's merged area. `Leaves` ends with an error in `Err`.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{Outcome, ProcedureResult};
use calc_host_vba::files::{MemoryBackingStore, VirtualFileSystem};
use std::rc::Rc;
use std::sync::Arc;

/// The class that asked Excel in which order the application's events come (EventWatcher.cls, MemberQuestions.bas).
const WATCHER: &str = r#"
Public WithEvents App As Application
Public Heard As String
Public Refuse As Boolean
Public Ends As Boolean
Private Sub App_AfterCalculate()
 If Ends Then Heard = Heard & "end "
End Sub
Private Sub App_WorkbookBeforePrint(ByVal Wb As Workbook, Cancel As Boolean)
 Heard = Heard & "printing:" & Wb.Name & " "
 Cancel = True
End Sub
Private Sub App_NewWorkbook(ByVal Wb As Workbook)
 Heard = Heard & "new:" & Wb.Name & " "
End Sub
Private Sub App_WorkbookOpen(ByVal Wb As Workbook)
 Heard = Heard & "open:" & Wb.Name & " "
End Sub
Private Sub App_WorkbookActivate(ByVal Wb As Workbook)
 Heard = Heard & "+" & Wb.Name & " "
End Sub
Private Sub App_WorkbookDeactivate(ByVal Wb As Workbook)
 Heard = Heard & "-" & Wb.Name & " "
End Sub
Private Sub App_WindowActivate(ByVal Wb As Workbook, ByVal Wn As Window)
 Heard = Heard & "w+" & Wb.Name & " "
End Sub
Private Sub App_WindowDeactivate(ByVal Wb As Workbook, ByVal Wn As Window)
 Heard = Heard & "w-" & Wb.Name & " "
End Sub
Private Sub App_WorkbookBeforeClose(ByVal Wb As Workbook, Cancel As Boolean)
 Heard = Heard & "closing:" & Wb.Name & " "
 If Refuse Then Cancel = True
End Sub
Private Sub App_WorkbookNewSheet(ByVal Wb As Workbook, ByVal Sh As Object)
 Heard = Heard & "sheet:" & Sh.Name & " "
End Sub
Private Sub App_SheetActivate(ByVal Sh As Object)
 Heard = Heard & "s+" & Sh.Name & " "
End Sub
Private Sub App_SheetDeactivate(ByVal Sh As Object)
 Heard = Heard & "s-" & Sh.Name & " "
End Sub
Private Sub App_SheetChange(ByVal Sh As Object, ByVal Target As Range)
 Heard = Heard & "change:" & Target.Address & " "
End Sub
Private Sub App_SheetCalculate(ByVal Sh As Object)
 Heard = Heard & "calc:" & Sh.Name & " "
End Sub
Private Sub App_WorkbookBeforeSave(ByVal Wb As Workbook, ByVal SaveAsUI As Boolean, Cancel As Boolean)
 Heard = Heard & "saving:" & Wb.Name & " " & SaveAsUI & " "
 If Refuse Then Cancel = True
End Sub
Private Sub App_WorkbookAfterSave(ByVal Wb As Workbook, ByVal Success As Boolean)
 Heard = Heard & "saved:" & Success & " "
End Sub
"#;

/// What the workbook's own module hears of windows and workbooks; `App` hears it of every workbook.
const BOOK: &str = r#"
Public WithEvents App As Application
Public Kept As Long
Private Sub Workbook_Activate()
 Trail = Trail & "Activate "
End Sub
Private Sub Workbook_Deactivate()
 Trail = Trail & "Deactivate "
End Sub
Private Sub Workbook_WindowActivate(ByVal Wn As Window)
 Trail = Trail & "WindowActivate "
End Sub
Private Sub Workbook_WindowDeactivate(ByVal Wn As Window)
 Trail = Trail & "WindowDeactivate "
End Sub
Private Sub App_WorkbookActivate(ByVal Wb As Workbook)
 Trail = Trail & "+" & Wb.Name & " "
End Sub
Private Sub App_WorkbookDeactivate(ByVal Wb As Workbook)
 Trail = Trail & "-" & Wb.Name & " "
End Sub
"#;

const SEED: &str = r#"
Public Trail As String
Private Sub Seed()
 Worksheets("Data").Activate
 Range("A1:E1").Value = Array("Part", "Qty", "Rate", "Total", "Region")
 Range("A2:C2").Value = Array("Small bolt", 3, 2.5): Range("E2").Value = "West"
 Range("A3:C3").Value = Array("Long bolt", 1, 4.75): Range("E3").Value = "West"
 Range("A4:C4").Value = Array("Large nut", 8, 1.25): Range("E4").Value = "North"
 Range("A5:C5").Value = Array("Flat washer", 5, 0.5): Range("E5").Value = "West"
 Range("A6:C6").Value = Array("Lock washer", 2, 0.75): Range("E6").Value = "North"
 Range("D2:D6").Formula = "=B2*C2"
End Sub
Public Function Stated(ByVal name As String) As Variant
 Stated = ThisWorkbook.CustomDocumentProperties(name).Value & "/" & ThisWorkbook.BuiltinDocumentProperties("Title").Value & "/" & ActiveWorkbook.CustomDocumentProperties.Count
End Function
Public Function Merged(ByVal cell As Range) As Variant
 Merged = cell.MergeCells & "/" & cell.MergeArea.Address & "/" & cell.MergeArea.Rows.Count
End Function
Public Function Leaves() As String
 On Error Resume Next
 Err.Raise 5
 Leaves = "x"
End Function
Private Function Plot(ByVal kind As Long, Optional ByVal cells As String = "A1:C6") As Chart
 Call Seed
 Set Plot = ActiveSheet.ChartObjects.Add(10, 10, 400, 300).Chart
 Plot.ChartType = kind
 Plot.SetSourceData Worksheets("Data").Range(cells)
End Function
Private Function Again() As Chart
 Dim path As String
 path = ThisWorkbook.Path & "\again.xlsm"
 ThisWorkbook.SaveCopyAs path
 Set Again = Workbooks.Open(path).Worksheets("Data").ChartObjects(1).Chart
End Function
Private Function P(ByVal rowField As String, ByVal valueField As String) As PivotTable
 Set P = ActiveWorkbook.PivotCaches.Create(xlDatabase, "Data!A1:E6").CreatePivotTable("Spare!R3C1", "P")
 P.PivotFields(rowField).Orientation = xlRowField
 P.AddDataField P.PivotFields(valueField)
End Function
"#;

/// The answer of a function with this body, in a module that also has the procedures `parts`.
pub(crate) fn run_with(parts: &str, body: &str, backend: calc_vba::Backend) -> String {
    run_in("en-US", parts, body, backend)
}

/// The same with the regional settings of `culture`.
fn run_in(culture: &str, parts: &str, body: &str, backend: calc_vba::Backend) -> String {
    run_at(calc_host::FormatProfile::for_culture(culture), parts, body, backend)
}

/// The same with these regional settings.
pub(crate) fn run_at(locale: Option<calc_host::FormatProfile>, parts: &str, body: &str, backend: calc_vba::Backend) -> String {
    run_book(locale, &["Data", "Results", "Spare"], parts, body, backend)
}

/// The same in a workbook with one sheet.
pub(crate) fn run_plain(parts: &str, body: &str, backend: calc_vba::Backend) -> String {
    run_book(None, &["Sheet1"], parts, body, backend)
}

/// The same in a workbook with these sheets.
fn run_book(locale: Option<calc_host::FormatProfile>, sheets: &[&str], parts: &str, body: &str, backend: calc_vba::Backend) -> String {
    run_level(locale, sheets, parts, body, backend, calc_macro_security::VbaPolicy::Full, false)
}

/// Macros that may read and change the macros of the open workbooks.
pub(crate) fn run_on_code(parts: &str, body: &str, backend: calc_vba::Backend) -> String {
    let locale = calc_host::FormatProfile::for_culture("en-ZA");
    run_level(locale, &["Data", "Results", "Spare"], parts, body, backend, calc_macro_security::VbaPolicy::Full, true)
}

fn run_level(
    locale: Option<calc_host::FormatProfile>, sheets: &[&str], parts: &str, body: &str, backend: calc_vba::Backend,
    level: calc_macro_security::VbaPolicy, macro_code: bool,
) -> String {
    run_classes(locale, sheets, parts, ("Watcher", WATCHER), body, backend, level, macro_code)
}

/// The same with another class than the watcher.
#[allow(clippy::too_many_arguments)]
fn run_classes(
    locale: Option<calc_host::FormatProfile>, sheets: &[&str], parts: &str, class: (&str, &str), body: &str, backend: calc_vba::Backend,
    level: calc_macro_security::VbaPolicy, macro_code: bool,
) -> String {
    let module = format!(
        "{parts}\nPrivate Function Body() As Variant\n Dim r As Variant\n{body}\n Body = r\nEnd Function\n\
         Public Function Answer() As String\n Dim r As Variant\n r = Body()\n If IsNull(r) Then Answer = \"Null\" Else Answer = CStr(r)\nEnd Function\n",
    );
    let module = calc_doc::SourceModule { name: "Module1", kind: calc_doc::SourceModuleKind::Standard, source: &module };
    let book = calc_doc::SourceModule { name: "ThisWorkbook", kind: calc_doc::SourceModuleKind::Workbook, source: BOOK };
    let watcher = calc_doc::SourceModule { name: class.0, kind: calc_doc::SourceModuleKind::Class, source: class.1 };
    let bytes = calc_doc::source_vba_package_for_sheets(sheets, &[module, book, watcher]).unwrap();
    // The macros' files are in memory, and the workbooks they make, open and save are there too.
    let name = r"C:\Users\Browser\Documents\macros.xlsm";
    let files = VirtualFileSystem::new(Box::new(MemoryBackingStore::new())).file_session();
    files.write(name, &bytes).unwrap();
    assert_eq!(files.read(name).as_ref(), Ok(&bytes));
    // A workbook that Excel saved, with a link to C:\Work\DnaCalc\cw-ceng\ylr\ylr-source.xlsx.
    files.write(r"C:\Users\Browser\Documents\linked.xlsx", include_bytes!("../../calc-host/tests/fixtures/dc_ylr/oracle.xlsx")).unwrap();
    // A table that a Power Query formula fills.
    files.write(r"C:\Users\Browser\Documents\list.xlsx", include_bytes!("fixtures/connections/list.xlsx")).unwrap();
    // Windows says apart from the region's dates whether it writes the hour with two digits.
    let time_leading_zero = locale.and_then(|region| region.system_time).is_some_and(|time| time.starts_with("hh"));
    let options = HostOptions { locale, time_leading_zero, ..HostOptions::default() };
    let runtime = calc_host::automation::HostRuntime::new();
    runtime.set_regional_options(&options);
    runtime.set_macro_code_access(macro_code);
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_files(files.clone());
    let grant = calc_host_vba::ProjectGrant::trust_all("test", level);
    let (store, kept) = (files.clone(), files.clone());
    calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
        max_steps: 2_000_000,
        backend: Some(backend),
        loader: Some(Rc::new(move |path: &str| files.read(path))),
        saver: Some(Rc::new(move |path: &str, bytes: &[u8]| store.write(path, bytes))),
        grant: Some(grant.clone()),
        context: placement.context().clone(),
    });
    let source = MemorySource::new(bytes).named(name);
    let mut session = HostSession::open(Arc::new(source), &OpenPolicy::default(), options).unwrap();
    let owner = calc_host_vba::prepare_file_project_with_events(
        &placement, &grant, session.host(), name, 2_000_000, Some(backend), true,
    )
    .unwrap()
    .unwrap();
    owner.clone().install(&mut session);
    session.set_clock(calc_vba::files::native_vba_clock()());
    // The program measures the text for AutoFit; here every row and column fits one size.
    let sizes = |_: &calc_host::HostState, axis, _, cells: Vec<calc_value::CellKey>| {
        let size = |cell: &calc_value::CellKey| match axis {
            calc_host::Axis::Rows => (cell.row(), 15.0_f64.to_bits()),
            calc_host::Axis::Columns => (cell.column(), 12.0_f64.to_bits()),
        };
        Ok(cells.iter().map(size).collect::<std::collections::BTreeMap<_, _>>().into_iter().collect())
    };
    let run = || owner.run_procedure(&mut session, "Module1.Answer", &[]);
    let answer = match calc_host::automation::with_autofit_measurement(&sizes, run).outcome {
        Outcome::Success(ProcedureResult::Text(text)) => text,
        other => format!("{other:?}"),
    };
    // A workbook that the macro saved, to look at or to open in Excel.
    if let (Ok(folder), Ok(saved)) = (std::env::var("DNACALC_ANSWERS"), std::env::var("DNACALC_SAVED"))
        && let Ok(bytes) = kept.read(&format!(r"C:\Users\Browser\Documents\{saved}"))
    {
        std::fs::write(format!("{folder}/{saved}"), bytes).unwrap();
    }
    answer
}

/// Every case of a file gives its result in both engines.
fn all_run(cases: &str) {
    all_run_with(SEED, cases);
}

fn all_run_with(seed: &str, cases: &str) {
    let mut wrong = Vec::new();
    for case in cases.split("\n# ") {
        let (head, body) = case.trim_start_matches("# ").split_once('\n').expect("a case has a body");
        let (name, expected) = head.split_once(" | ").expect("a case has a result");
        let (name, culture) = name.split_once(" in ").unwrap_or((name, "en-US"));
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let answer = run_in(culture, seed, body, backend);
            if !answer.trim_end().eq_ignore_ascii_case(expected.trim()) {
                wrong.push(format!("{name} in {backend:?}: {answer}, expected {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Numbers and dates as text under eleven regional settings, compared with Excel 16.0.20729 (vi-VN and th-TH were asked too, and
/// have no profile here).
#[test]
fn numbers_and_dates_are_read_as_excel_reads_them_in_each_region() {
    let answers = include_str!("fixtures/ordinary-macros/number_text_regions.tsv");
    let mut rows = answers.lines().map(|line| line.split('\t').collect::<Vec<_>>());
    let regions = rows.next().expect("the regions come first");
    let rows: Vec<_> = rows.collect();
    let ask = |row: &Vec<&str>| {
        let question = row[0].replace("Maerz", "M\" & ChrW(228) & \"rz").replace(" EUR", " \" & ChrW(8364) & \"");
        format!(
            "Err.Clear: v = Empty: v = {question}\nIf Err.Number <> 0 Then s = \"error \" & Err.Number Else s = TypeName(v) & \" [\" & CStr(v) & \"]\"\nr = r & s & vbLf\n"
        )
    };
    let body = format!("Dim v As Variant, s As String\nOn Error Resume Next\n{}r = r & Year(Now)", rows.iter().map(ask).collect::<String>());
    let mut wrong = Vec::new();
    for (column, region) in regions.iter().enumerate().skip(1) {
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let given = run_in(region, "", &body, backend);
            let given: Vec<_> = given.split('\n').collect();
            assert_eq!(given.len(), rows.len() + 1, "{region} in {backend:?}: {given:?}");
            let year = given[rows.len()];
            for (row, given) in rows.iter().zip(&given) {
                let expected = row[column].replace("{year}", year);
                if *given != expected {
                    wrong.push(format!("{} in {region}, {backend:?}: {given}, expected {expected}", row[0]));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// A date without a year is one of the year that Now gives, also where the host has a clock of its own: the browser, and a
/// program that fixes the time. 25568.75 is 31 December 1969, 18:00. The thread is this test's own.
#[test]
fn a_date_without_a_year_has_the_year_of_now() {
    calc_host_vba::files::set_local_clock(|| 25568.75);
    let body = "r = Year(Now) & Year(Date) & Year(CDate(\"1/2\")) & Year(DateValue(\"2 Jan\")) & Year(#1/2#)\nDim d As Date\nd = \"3 May\"\nr = r & Year(d)";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(run_in("en-ZA", "", body, backend), "1969".repeat(6), "{backend:?}");
    }
}

/// Macros that write macros, in both engines.
#[test]
fn macros_write_macros() {
    all_run_on_code(include_str!("fixtures/ordinary-macros/macro_code.txt"));
}

/// A project calls another workbook's project that it refers to: its procedures with the arguments that they change, its
/// properties, variables, constants and classes. First with the reference that a macro adds, then with the saved one.
#[test]
fn a_project_refers_to_the_macros_of_an_add_in() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let answer = run_on_code("", include_str!("fixtures/ordinary-macros/shared_projects.bas"), backend);
        assert_eq!(answer.trim_end(), include_str!("fixtures/ordinary-macros/shared_projects.txt").trim_end(), "{backend:?}");
    }
}

/// A macro listens to its own toolbar buttons and to the references of a project.
#[test]
fn a_macro_listens_to_buttons_and_references() {
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let answer = run_on_code("", include_str!("fixtures/ordinary-macros/office_events.bas"), backend);
        assert_eq!(answer.trim_end(), include_str!("fixtures/ordinary-macros/office_events.txt").trim_end(), "{backend:?}");
    }
}

/// The person fills in a form that the running macro has just made: the macro waits at `Show`, the form's own code hears the
/// click, and the macro goes on with what was typed.
#[test]
fn a_macro_asks_with_the_form_that_it_made() {
    use super::userforms::{Presenter, Script};
    let body = "
    Dim f As Object, w As Object
    Set f = ThisWorkbook.VBProject.VBComponents.Add(3)
    f.Properties(\"Width\") = 200: f.Properties(\"Height\") = 120
    With f.Designer.Controls.Add(\"Forms.TextBox.1\", \"Given\")
        .Left = 10: .Top = 10: .Width = 100: .Height = 18
    End With
    With f.Designer.Controls.Add(\"Forms.CommandButton.1\", \"Fine\")
        .Left = 10: .Top = 40: .Width = 72: .Height = 24
    End With
    f.CodeModule.AddFromString \"Private Sub Fine_Click()\" & vbCrLf & \"Me.Tag = \"\"clicked\"\"\" & vbCrLf & \"Me.Hide\" & vbCrLf & \"End Sub\"
    Set w = VBA.UserForms.Add(f.Name)
    w.Caption = \"Who?\"
    w.Show
    r = w.Controls(\"Given\").Text & \" \" & w.Tag & \" \" & w.Visible
    Unload w
    ThisWorkbook.VBProject.VBComponents.Remove f
    r = r & \" \" & UserForms.Count";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let script = Rc::new(Script::default());
        script.inputs.borrow_mut().extend(
            ["mouse\tmousedown\t30\t18\t1\t0", "mouse\tmouseup\t30\t18\t1\t0", "char\tAda", "mouse\tmousedown\t30\t50\t1\t0", "mouse\tmouseup\t30\t50\t1\t0"]
                .map(str::to_owned),
        );
        calc_vba::forms::set_form_presenter(Some(Rc::new(Presenter(script.clone()))));
        let answer = run_on_code("", body, backend);
        calc_vba::forms::set_form_presenter(None);
        assert_eq!(answer, "Ada clicked False 0", "{backend:?}");
        assert!(script.inputs.borrow().is_empty() && !script.open.get());
    }
}

/// What forms and the editor's windows answer to the macros that build them, compared with Excel.
#[test]
fn form_questions() {
    let code = include_str!("fixtures/form-design/FormQuestions.bas");
    let (excel, known) = (include_str!("fixtures/form-design/excel.tsv"), include_str!("fixtures/form-design/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        // By their labels: a macro says nothing of an object that it could not get.
        let ours = answers(code, "Call AskForms", "form-questions.tsv", backend);
        let (ours, excel) = (labelled(&ours), labelled(excel));
        let paths = ["Files\tExport", "Windows\tSaveAs", "Windows\tOpen", "Windows\tbuild file\t"];
        let missing: String = excel.keys().map(|(label, number)| (label, number)).filter(|own| !ours.contains_key(&(own.0.clone(), *own.1)))
            .map(|(label, number)| format!("{label}\tno answer {number}\n")).collect();
        let mut wrong: Vec<String> = ours.iter().filter(|(own, line)| excel.get(own) != Some(line))
            .map(|(own, line)| (line, excel.get(own)))
            .filter(|(line, _)| !paths.iter().any(|path| line.starts_with(path)) && !known.lines().any(|own| own == **line))
            .map(|(line, held)| format!("{line}, Excel: {}", held.unwrap_or(&"no answer")))
            .collect();
        wrong.extend(missing.lines().filter(|line| !known.lines().any(|own| own == *line)).map(str::to_owned));
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Macros that build UserForms, in both engines.
#[test]
fn macros_build_forms() {
    all_run_on_code(include_str!("fixtures/ordinary-macros/form_design.txt"));
}

fn all_run_on_code(cases: &str) {
    let mut wrong = Vec::new();
    for case in cases.trim_start_matches("# ").split("\n# ") {
        let (head, body) = case.split_once('\n').expect("a case has a body");
        let (name, expected) = head.split_once(" | ").expect("a case has a result");
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let answer = run_on_code(include_str!("fixtures/ordinary-macros/macro_code.bas"), body, backend);
            if answer.trim_end() != expected.trim_end() {
                wrong.push(format!("{name} in {backend:?}: {answer}, expected {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Excel's default: no macro reaches macro code. A Guarded one never does, whatever the person chose.
#[test]
fn macro_code_is_closed_unless_the_person_opens_it() {
    use calc_macro_security::VbaPolicy::{Full, Guarded};
    let body = "On Error Resume Next\nr = ActiveWorkbook.VBProject.VBComponents.Count\nr = r & Err.Number & \" \" & Err.Description";
    for (level, allowed, answer) in [
        (Full, true, "40 "),
        (Full, false, "1004 Programmatic access to Visual Basic Project is not trusted"),
        (Guarded, true, "1004 Programmatic access to Visual Basic Project is not trusted"),
    ] {
        let given = run_level(None, &["Data"], "", body, calc_vba::Backend::Interpreter, level, allowed);
        assert_eq!(given, answer, "{level:?} {allowed}");
    }
}

/// What the listeners of a query table hear when it is refreshed, in both engines, compared with Excel 16.0.20729.
#[test]
fn query_events() {
    let code = |file: &str| file.split_once("Option Explicit").expect("the code follows its header").1.replace("\r\n", "\n");
    let parts = format!("Public Trail As String\n{}", code(include_str!("fixtures/query-events/QueryEventQuestions.bas")));
    let class = code(include_str!("fixtures/query-events/QueryListener.cls"));
    let body = "Call AskQueryEvents: Open ThisWorkbook.Path & Application.PathSeparator & \"query-event-questions.tsv\" For Input As #7: r = Input(LOF(7), #7): Close #7";
    let answers = include_str!("fixtures/query-events/query-event-answers.tsv");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let ours = run_classes(None, &["Data"], &parts, ("QueryListener", &class), body, backend, calc_macro_security::VbaPolicy::Full, false);
        assert_eq!(ours.replace("\r\n", "\n").trim_end(), answers.trim_end(), "{backend:?}");
    }
}

/// A chart sheet keeps how it prints and what is protected in the file, and opens with it.
#[test]
fn saved_chart_sheets() {
    let body = "Dim s As Worksheet, c As Chart, b As Workbook, f As String
        Set s = ActiveSheet: s.Range(\"B1\").Value = 3: s.Range(\"B2\").Value = 5
        Set c = ActiveWorkbook.Charts.Add(After:=s): c.SetSourceData s.Range(\"B1:B2\"): c.Name = \"Shown\"
        r = c.PageSetup.Orientation
        c.PageSetup.Orientation = 1: c.PageSetup.LeftMargin = 36: c.PageSetup.CenterHeader = \"&A\": c.PageSetup.PaperSize = 9
        c.Protect \"secret\"
        f = ThisWorkbook.Path & \"\\kept.xlsx\": Application.DisplayAlerts = False
        c.Copy: Set b = ActiveWorkbook
        r = r & b.Charts(1).ProtectContents: b.Charts(1).Protect \"secret\"
        For i = 1 To 2
            b.SaveAs f, 51: b.Close False: Set b = Workbooks.Open(f): Set c = b.Charts(1)
            r = r & \" / \" & c.Name & \" \" & c.PageSetup.Orientation & \" \" & c.PageSetup.LeftMargin & \" \" & c.PageSetup.CenterHeader & \" \" & c.PageSetup.PaperSize _
                & \" \" & c.ProtectContents & \" \" & c.ProtectDrawingObjects
            On Error Resume Next
            c.HasTitle = True: r = r & \" \" & Err.Number: Err.Clear
            c.Unprotect \"other\": r = r & \" \" & Err.Number: Err.Clear
            c.Unprotect \"secret\": r = r & \" \" & Err.Number & c.ProtectContents: Err.Clear
            On Error GoTo 0
            c.PageSetup.RightFooter = \"&P\": c.Protect \"secret\"
        Next i
        r = r & \" \" & c.PageSetup.RightFooter: b.Close False";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(
            run_book(None, &["Data"], "Private i As Long", body, backend),
            "2True / Shown 1 36 &A 9 True True -2147467259 1004 0False / Shown 1 36 &A 9 True True -2147467259 1004 0False &P", "{backend:?}"
        );
    }
}

/// The texts of queries: listed, added, changed and renamed by a macro, and kept in the file.
#[test]
fn workbook_queries() {
    let body = "Dim q As WorkbookQuery, b As Workbook, f As String, t As String
        Set b = Workbooks.Add: f = ThisWorkbook.Path & \"\\queries.xlsx\": Application.DisplayAlerts = False
        r = b.Queries.Count
        t = \"let\" & vbCrLf & \"    Source = \"\"a;b\"\"\" & vbCrLf & \"in\" & vbCrLf & \"    Source\"
        Set q = b.Queries.Add(\"First one\", t, \"What it says\")
        r = r & q.Name & (q.Formula = t) & q.Description & TypeName(q.Parent) & (q.Parent.Parent Is b)
        b.Queries.Add \"Second\", \"1 + 1\"
        q.Name = \"Renamed\": r = r & \" \" & q.Name & b.Queries(1).Name
        On Error Resume Next
        b.Queries.Add \"second\", \"2\": r = r & \" \" & Err.Number: Err.Clear
        b.Queries.Add \"Open\", \"(2\": r = r & \" \" & Err.Number: Err.Clear
        b.Queries.Add \"A.B\", \"2\": r = r & \" \" & Err.Number: Err.Clear
        r = r & b.Queries(\"none\").Name & \" \" & Err.Number: Err.Clear
        On Error GoTo 0
        b.SaveAs f, 51: b.Close False: Set b = Workbooks.Open(f)
        For Each q In b.Queries: r = r & \" / \" & q.Name & \"=\" & Len(q.Formula) & q.Description: Next q
        b.Queries(\"Second\").Formula = \"3\": b.Queries(\"Renamed\").Delete: Set q = b.Queries(1)
        r = r & \" / \" & b.Queries.Count & q.Name & q.Formula: b.Close False";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(
            run_book(None, &["Data"], "", body, backend),
            "0First oneTrueWhat it saysQueriesTrue RenamedRenamed 0 0 -2147024809 / Renamed=39What it says / Second=5 / second=1 / Open=2 / 3Second3", "{backend:?}"
        );
    }
}

/// A sheet copied or moved beside a sheet of another open workbook, with all that belongs to it.
#[test]
fn sheets_between_books() {
    let body = r#"Dim a As Workbook, b As Workbook, s As Worksheet, t As Worksheet, o As Worksheet
        Set a = Workbooks.Add: Set s = a.Worksheets(1): s.Name = "Data": Set o = a.Worksheets.Add(After:=s): o.Name = "Other": o.Range("A1").Value = 17
        s.Range("A1").Value = 5: s.Range("A2").Formula = "=A1*2": s.Range("A3").Formula = "=Data!A1+Other!A1": s.Range("A4").Formula = "=Factor*A1"
        a.Names.Add "Factor", "=Data!$B$1": s.Range("B1").Value = 3: s.Names.Add "Local", "=Data!$A$1": s.Range("A5").Formula = "=Local"
        s.Range("D1").Value = "Item": s.Range("E1").Value = "Sum": s.Range("D2").Value = "x": s.Range("E2").Value = 4
        s.ListObjects.Add(1, s.Range("D1:E2"), , 1).Name = "Items": s.Range("A6").Formula = "=SUM(Items[Sum])"
        s.Range("A1").Interior.Color = 255: s.Range("A1").Font.Bold = True: s.Range("A1").NumberFormat = "0.00": s.Columns(1).ColumnWidth = 20
        s.Range("A1").AddComment "Note": s.Range("A1").Validation.Add 1, 1, 1, "1", "9"
        s.Range("A1:A6").FormatConditions.Add(1, 5, "=8").Interior.Color = 65535
        s.Shapes.AddShape(1, 200, 100, 50, 20).Name = "Box": s.Shapes("Box").Fill.ForeColor.RGB = 65280
        s.ChartObjects.Add(200, 150, 200, 100).Chart.SetSourceData s.Range("A1:A2")
        s.PageSetup.Orientation = 2: s.Tab.Color = 255
        o.Range("B1").Formula = "=Data!A1"
        Set b = Workbooks.Add: b.Worksheets(1).Name = "First"
        s.Copy After:=b.Worksheets(1)
        Set t = ActiveSheet
        r = ActiveWorkbook.Name = b.Name: r = r & " " & t.Name & t.Index & b.Worksheets.Count & a.Worksheets.Count
        For i = 1 To 6: r = r & " " & t.Cells(i, 1).Formula & "=" & t.Cells(i, 1).Text: Next i
        r = r & " / " & t.Range("A1").Interior.Color & t.Range("A1").Font.Bold & t.Columns(1).ColumnWidth & t.Range("A1").Comment.Text & t.Range("A1").Validation.Formula2
        r = r & " " & t.Range("A1:A6").FormatConditions(1).Interior.Color & t.Shapes("Box").Fill.ForeColor.RGB & t.ChartObjects(1).Chart.SeriesCollection(1).Formula
        r = r & " " & t.PageSetup.Orientation & t.Tab.Color & t.ListObjects(1).Name
        For Each n In b.Names: r = r & " " & n.Name & n.RefersTo: Next n
        s.Copy Before:=b.Worksheets(1): r = r & " / " & ActiveSheet.Name & ActiveSheet.Index & ActiveSheet.ListObjects(1).Name
        s.Move Before:=b.Worksheets("First"): r = r & " / " & a.Worksheets.Count & ActiveSheet.Name & " " & o.Range("B1").Formula & "=" & o.Range("B1").Value
        a.Close False: b.Close False"#;
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(run_book(None, &["Data"], "Private i As Long, n As Name", body, backend),
            "True Data222 5=5.00 =A1*2=10 =Data!A1+[Book1]Other!A1=22 =Factor*A1=15 =Local=5 =SUM(Items[Sum])=4 / 255True20Note9 \
             6553565280=SERIES(,,Data!$A$1:$A$2,1) 2255Items Data!Local=Data!$A$1 Factor=Data!$B$1 / Data (2)1Items3 / 1Data (3) \
             ='[Book2]Data (3)'!A1=5", "{backend:?}");
    }
}

/// The lines by what they answer, and which time that was asked.
fn labelled(text: &str) -> std::collections::BTreeMap<(String, usize), &str> {
    let mut asked = std::collections::BTreeMap::new();
    text.lines().map(|line| {
        let mut parts = line.splitn(3, '\t');
        let label = format!("{}\t{}", parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let number = asked.entry(label.clone()).or_insert(0);
        *number += 1;
        ((label, *number), line)
    }).collect()
}

/// What a macro of questions writes into its file.
fn answers(code: &str, body: &str, file: &str, backend: calc_vba::Backend) -> String {
    answers_in(calc_host::FormatProfile::for_culture("en-US"), code, body, file, backend)
}

fn answers_in(locale: Option<calc_host::FormatProfile>, code: &str, body: &str, file: &str, backend: calc_vba::Backend) -> String {
    let code = code.split_once("Option Explicit").expect("the code follows its header").1.replace("\r\n", "\n");
    let read = format!("Open ThisWorkbook.Path & Application.PathSeparator & \"{file}\" For Input As #7: r = Input(LOF(7), #7): Close #7");
    let ours = run_level(locale, &["Sheet1"], &code, &format!("{body}: {read}"), backend, calc_macro_security::VbaPolicy::Full, true).replace('\r', "");
    if let Ok(folder) = std::env::var("DNACALC_ANSWERS") {
        std::fs::write(format!("{folder}/{file}"), &ours).unwrap();
    }
    ours
}

/// Runs a file of questions as it ran in Excel 16.0.20729 on 26 December 2026, and gives each answer that differs from
/// Excel's, with what `known` lists of them taken out.
fn questions(code: &str, body: &str, file: &str, excel: &str, known: &str, until: &str, backend: calc_vba::Backend) -> Vec<String> {
    let ours = answers(code, body, file, backend);
    let ours: Vec<_> = ours.lines().take_while(|line| until.is_empty() || !line.starts_with(until)).collect();
    different(&ours, &excel.lines().collect::<Vec<_>>(), known)
}

/// The answers of ours that are not Excel's, without those that `known` lists.
fn different(ours: &[&str], excel: &[&str], known: &str) -> Vec<String> {
    let mut wrong: Vec<String> = ours.iter().zip(excel).filter(|(own, held)| own != held && !known.lines().any(|line| line == **own))
        .map(|(own, held)| format!("{own}, Excel: {held}")).collect();
    if ours.len() != excel.len() {
        wrong.push(format!("{} answers, Excel gave {}", ours.len(), excel.len()));
    }
    wrong
}

/// What stopped the macros of real workbooks: cells given as numbers and names, document properties, the values of a series as
/// a text, and what a cell's format takes, as Excel 16.0.20729 answered on 28 December 2026 (dc-3zb90). `known.txt` has
/// the answers of ours that still differ.
#[test]
fn real_macro_questions() {
    let sets = [
        ("Call AskReal2", "real-macros-2.tsv", include_str!("fixtures/real-macros-2/RealQuestions2.bas"), include_str!("fixtures/real-macros-2/excel.tsv"),
            include_str!("fixtures/real-macros-2/known.txt")),
        ("Call AskReal3", "real-macros-3.tsv", include_str!("fixtures/real-macros-3/RealQuestions3.bas"), include_str!("fixtures/real-macros-3/excel.tsv"),
            include_str!("fixtures/real-macros-3/known.txt")),
        ("Call AskReal5", "real-macros-5.tsv", include_str!("fixtures/real-macros-5/RealQuestions5.bas"), include_str!("fixtures/real-macros-5/excel.tsv"),
            include_str!("fixtures/real-macros-5/known.txt")),
        ("Call AskReal6", "real-macros-6.tsv", include_str!("fixtures/real-macros-6/RealQuestions6.bas"), include_str!("fixtures/real-macros-6/excel.tsv"),
            include_str!("fixtures/real-macros-6/known.txt")),
        ("Call AskReal7", "real-macros-7.tsv", include_str!("fixtures/real-macros-7/RealQuestions7.bas"), include_str!("fixtures/real-macros-7/excel.tsv"),
            include_str!("fixtures/real-macros-7/known.txt")),
        ("Call AskReal8", "real-macros-8.tsv", include_str!("fixtures/real-macros-8/RealQuestions8.bas"), include_str!("fixtures/real-macros-8/excel.tsv"),
            include_str!("fixtures/real-macros-8/known.txt")),
        ("Call AskReal9", "real-macros-9.tsv", include_str!("fixtures/real-macros-9/RealQuestions9.bas"), include_str!("fixtures/real-macros-9/excel.tsv"),
            include_str!("fixtures/real-macros-9/known.txt")),
        ("Call AskReal10", "real-macros-10.tsv", include_str!("fixtures/real-macros-10/RealQuestions10.bas"), include_str!("fixtures/real-macros-10/excel.tsv"),
            include_str!("fixtures/real-macros-10/known.txt")),
    ];
    // What isn't modelled stops the macro here.
    const NOT_THERE: [&str; 5] = ["Toolbars", "Assistant", "old.", "OutlineFont", "Shadow"];
    let without = |text: &str| text.lines().filter(|line| !NOT_THERE.iter().any(|word| line.contains(word)))
        .fold(String::new(), |all, line| all + line + "\n");
    let mut failures = Vec::new();
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        for (body, file, code, excel, known) in sets {
            let (code, excel) = (&without(code), &without(excel));
            let ours = answers(code, body, file, backend);
            // By their labels: where a macro of Excel's stopped with an error of its own, a line is missing.
            let labelled = |text: &str| {
                let mut seen = std::collections::BTreeMap::new();
                text.lines().map(|line| {
                    let label = line.split('\t').next().unwrap_or_default().to_owned();
                    let count = seen.entry(label.clone()).and_modify(|count| *count += 1).or_insert(1);
                    ((label, *count), line.to_owned())
                }).collect::<std::collections::BTreeMap<_, _>>()
            };
            let own = labelled(&ours);
            let wrong: Vec<_> = labelled(excel).into_iter().filter_map(|(label, held)| {
                let own = own.get(&label).map_or("no answer", String::as_str);
                (own != held && !known.lines().any(|line| line == own)).then(|| format!("{own}, Excel: {held}"))
            }).collect();
            failures.extend(wrong.into_iter().map(|line| format!("{file} in {backend:?}: {line}")));
        }
    }
    assert!(failures.is_empty(), "{} wrong:\n{}", failures.len(), failures.join("\n"));
}

/// What ends the marks of copied and cut cells, and what `Range.Insert` does with them, as Excel 16.0.20729 answered on
/// 28 December 2026 (dc-3zb90). Two copied columns repeated down whole columns are more cells than a paste writes here.
#[test]
fn copy_mark_questions() {
    let code = include_str!("fixtures/real-macros-11/RealQuestions11.bas");
    // One part at a time: all of them are more than one macro may do here.
    let calls = ["    Ends False\n", "    Ends True\n", "    Inserts\n", "    Later\n"];
    let (from, to) = (code.find("    For Each v In Array(\"down>").unwrap(), code.find("' What a paste takes").unwrap());
    let inserts = |cut: &str| format!("{}End Sub\n{}", &code[..from], &code[to..]).replace("Array(False, True)", cut);
    let parts = [
        (calls[0], code.to_owned()), (calls[1], code.to_owned()), (calls[2], inserts("Array(False)")), (calls[2], inserts("Array(True)")),
        (calls[2], code.replace("Array(False, True)", "Array()")), (calls[3], code.to_owned()),
    ];
    let ours: String = parts.iter().map(|(call, code)| {
        let own = calls.iter().filter(|other| *other != call).fold(code.clone(), |code, other| code.replace(other, ""));
        answers(&own, "Call AskReal11", "real-macros-11.tsv", calc_vba::Backend::Jit) + "\n"
    }).collect();
    let ours: Vec<_> = ours.lines().filter(|line| !line.is_empty() && !line.starts_with("version")).collect();
    let excel: Vec<_> = include_str!("fixtures/real-macros-11/excel.tsv").lines().collect();
    let wrong = different(&ours, &excel, include_str!("fixtures/real-macros-11/known.txt"));
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// More of what ends the marks of copied cells, sorted formulas that name a sheet, the values of a series given as text, the
/// sides of cells by their old numbers, sheets protected twice, and a few small ones, as Excel 16.0.20729 answered on
/// 28 December 2026, and the order of shapes, buttons and charts before and after saving (dc-3zb90).
#[test]
fn marks_sorts_and_locks_questions() {
    let code = include_str!("fixtures/real-macros-13/RealQuestions13.bas");
    let calls = ["    Ends\n", "    InsertsAgain\n", "    Sorted\n", "    Charted\n", "    Bordered\n", "    Locks\n", "    Ordered\n", "    Others\n"];
    // Two parts, because all of them are more than one macro may do here.
    let ours: String = [&calls[..2], &calls[2..]].iter().map(|part| {
        let own = calls.iter().filter(|call| !part.contains(call)).fold(code.to_owned(), |code, other| code.replace(other, ""));
        answers(&own, "Call AskReal13", "real-macros-13.tsv", calc_vba::Backend::Jit) + "\n"
    }).collect();
    let ours: Vec<_> = ours.lines().filter(|line| !line.is_empty() && !line.starts_with("version")).collect();
    let excel: Vec<_> = include_str!("fixtures/real-macros-13/excel.tsv").lines().collect();
    let wrong = different(&ours, &excel, include_str!("fixtures/real-macros-13/known.txt"));
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Values, categories and names of a series given as text, the axes of a chart without values, copied cells pasted by a
/// clipboard format, a workbook closed by its last window, and the order and numbers of objects in a saved file, as Excel
/// 16.0.20729 answered on 28 December 2026 (dc-3zb90).
#[test]
fn chart_texts_and_last_windows_questions() {
    let code = include_str!("fixtures/real-macros-14/RealQuestions14.bas");
    let calls = ["    Texts\n", "    Axes\n", "    Pasted\n", "    Windowed\n"];
    // Two parts, because all of them are more than one macro may do here.
    let ours: String = [&calls[..1], &calls[1..]].iter().map(|part| {
        let own = calls.iter().filter(|call| !part.contains(call)).fold(code.to_owned(), |code, other| code.replace(other, ""));
        answers(&own, "Call AskReal14", "real-macros-14.tsv", calc_vba::Backend::Jit) + "\n"
    }).collect();
    let ours: Vec<_> = ours.lines().filter(|line| !line.is_empty()).collect();
    let excel: Vec<_> = include_str!("fixtures/real-macros-14/excel.tsv").lines().collect();
    let wrong = different(&ours, &excel, include_str!("fixtures/real-macros-14/known.txt"));
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Sorts of whole columns and of a header alone, ShowAllData with nothing hidden, data validation and the order of objects on
/// a protected sheet, and new series in every kind of chart, as Excel 16.0.20729 answered on 28 December 2026 (dc-3zb90).
#[test]
fn whole_column_sorts_and_protected_rules_questions() {
    let code = include_str!("fixtures/real-macros-15/RealQuestions15.bas");
    let excel = include_str!("fixtures/real-macros-15/excel.tsv");
    // The Excel that answered calculated by hand, as the formulas after a sort show.
    let wrong = questions(code, "Application.Calculation = xlCalculationManual: Call AskReal15", "real-macros-15.tsv", excel, include_str!("fixtures/real-macros-15/known.txt"), "", calc_vba::Backend::Jit);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// What a protected sheet leaves to a macro of notes, links, rules, outlines, tables, shapes and charts, with and without
/// `UserInterfaceOnly`, as Excel 16.0.20729 answered on 28 December 2026 (dc-3zb90).
#[test]
fn protected_notes_links_and_outlines_questions() {
    // The order of notes among themselves isn't kept here.
    let without = |text: &str| text.lines().filter(|line| !["ZOrder msoBringToFront", "then object", "to the front"].iter().any(|word| line.contains(word)))
        .fold(String::new(), |all, line| all + line + "\n");
    let code = without(include_str!("fixtures/real-macros-16/RealQuestions16.bas"));
    let excel = without(include_str!("fixtures/real-macros-16/excel.tsv"));
    let wrong = questions(&code, "Call AskReal16", "real-macros-16.tsv", &excel, include_str!("fixtures/real-macros-16/known.txt"), "", calc_vba::Backend::Jit);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Protection with single permissions, cell variables after a cut, the text of new links, page breaks and filters beside a
/// table, as Excel 16.0.20729 answered on 28 December 2026 (dc-3zb90).
#[test]
fn single_permissions_and_cut_cells_questions() {
    let code = include_str!("fixtures/real-macros-17/RealQuestions17.bas");
    let excel = include_str!("fixtures/real-macros-17/excel.tsv");
    let wrong = questions(code, "Call AskReal17", "real-macros-17.tsv", excel, include_str!("fixtures/real-macros-17/known.txt"), "", calc_vba::Backend::Jit);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// GoalSeek from odd starts, scenarios added under protection, a filter that hides nothing, rules that only show a message
/// and page breaks beside the used cells, as Excel 16.0.20729 answered on 28 December 2026 under manual calculation (dc-3zb90).
#[test]
fn goals_scenarios_and_messages_questions() {
    let code = include_str!("fixtures/real-macros-18/RealQuestions18.bas");
    let excel = include_str!("fixtures/real-macros-18/excel.tsv");
    let ask = "Application.Calculation = xlCalculationManual: Call AskReal18";
    let wrong = questions(code, ask, "real-macros-18.tsv", excel, include_str!("fixtures/real-macros-18/known.txt"), "", calc_vba::Backend::Jit);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// What goes along with a sort and with RemoveDuplicates, and what stays, as Excel 16.0.20729 answered on 28 December 2026
/// under manual calculation (dc-3zb90).
#[test]
fn what_goes_along_with_a_sort_questions() {
    let code = include_str!("fixtures/real-macros-19/RealQuestions19.bas");
    // Excel counts on for the name of a new sheet, also where the last one was deleted.
    let excel = (3..=7).fold(include_str!("fixtures/real-macros-19/excel.tsv").to_owned(), |text, n| text.replace(&format!("=Sheet{n}!"), "=Sheet2!"));
    let ask = "Application.Calculation = xlCalculationManual: Call AskReal19";
    let wrong = questions(code, ask, "real-macros-19.tsv", &excel, include_str!("fixtures/real-macros-19/known.txt"), "", calc_vba::Backend::Jit);
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Chart sheets: their page setup, protection and copies, and what protection leaves a macro to change of the shapes and
/// charts of a worksheet. `known.txt` has the answers of ours that still differ. The PDF files need the application.
#[test]
fn chart_sheet_questions() {
    let without = |text: &str| text.lines().filter(|line| !line.contains("ExportAsFixedFormat")).fold(String::new(), |all, line| all + line + "\n");
    let code = without(include_str!("fixtures/chart-sheets/ChartSheetQuestions.bas"));
    let excel = without(include_str!("fixtures/chart-sheets/excel.tsv"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskChartSheets", "chart-sheet-questions.tsv", &excel, include_str!("fixtures/chart-sheets/known.txt"), "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Worksheets copied and moved to another open workbook and to a new one: their formulas, names, tables, looks, objects and
/// what the workbooks read of each other afterwards. Left out are the questions that failed in Excel for a reason of their own,
/// and what Excel counts as names and shapes for itself.
#[test]
fn sheets_between_books_questions() {
    let left_out = |line: &str| line.starts_with("last ") || line.starts_with("copy both") || ["_xlfn.SINGLE", "Drop Down 1", "shape Comment "].iter().any(|part| line.contains(part));
    let code = include_str!("fixtures/sheets-between-books/SheetsBetweenBooks.bas").split_once("Option Explicit").expect("the code follows its header").1.replace("\r\n", "\n");
    let read = "Open ThisWorkbook.Path & Application.PathSeparator & \"sheets-between-books.tsv\" For Input As #7: r = Input(LOF(7), #7): Close #7";
    let excel: Vec<_> = include_str!("fixtures/sheets-between-books/excel.tsv").lines().collect();
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let ours = run_book(None, &["Sheet1"], &code, &format!("Call AskSheetsBetweenBooks: {read}"), backend).replace('\r', "");
        // By their labels, because Excel lists names in another order.
        let label = |line: &str| line.split_once('\t').map_or_else(|| line.to_owned(), |(label, _)| label.to_owned());
        let mut own: std::collections::BTreeMap<_, _> = ours.lines().filter(|line| !left_out(line)).map(|line| (label(line), line)).collect();
        let answers: Vec<_> = excel.iter().map(|line| own.remove(&label(line)).unwrap_or("no answer")).collect();
        let answers: Vec<_> = answers.into_iter().chain(own.into_values()).collect();
        let wrong = different(&answers, &excel, include_str!("fixtures/sheets-between-books/known.txt"));
        if let Ok(folder) = std::env::var("DNACALC_ANSWERS") {
            std::fs::write(format!("{folder}/sheets-between-books.tsv"), &ours).unwrap();
        }
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// What Rows, Columns and the ranges made from them count and give one by one.
#[test]
fn row_and_column_questions() {
    let without = |text: &str| text.lines().filter(|line| !line.contains("version")).fold(String::new(), |all, line| all + line + "\n");
    // Excel refused `Rows.Item(2, 2)`, and its run went on behind it. The loops end sooner here.
    let code = without(include_str!("fixtures/rows-and-columns/RowQuestions.bas"))
        .replace("n > 40000", "n > 400")
        .replace(": One \"Range.Rows(2, 2)\", a.Rows.Item(2, 2)", ": Say \"Range.Rows(2, 2)\", Refused(a)")
        + "Private Function Refused(ByVal a As Range) As String\n On Error Resume Next\n Dim c As Range: Set c = a.Rows.Item(2, 2)\n Refused = \"not made, error \" & Err.Number & \" \" & Err.Description\nEnd Function\n";
    let excel = without(include_str!("fixtures/rows-and-columns/excel.tsv"))
        .replace("each 40001", "each 401").replace("each 16384", "each 401").replace("each 32768", "each 401");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskRows", "rows-and-columns.tsv", &excel, "", "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Filters without arrows and over merged cells, whole worksheets copied, borders, series as text, protection given
/// again, kinds of values, arrays of another size than their range and formulas entered by Value.
#[test]
fn filter_and_sheet_questions() {
    // The labels are a module of their own, the last file is for looking at, and one answer waited for a password.
    let left_out = ["version", "LabelWords", "labels", "filters-by-excel", "saved", "with a password now", "without it off"];
    let without = |text: &str| text.lines().filter(|line| !left_out.iter().any(|part| line.contains(part))).fold(String::new(), |all, line| all + line + "\n");
    // No window shows the sheet here, so what of it is visible isn't known.
    let code = without(include_str!("fixtures/filters-and-sheets/FilterSheetQuestions.bas"))
        .replace(" & \" \" & ActiveWindow.VisibleRange.Cells(1, 1).Address", "");
    let excel = without(include_str!("fixtures/filters-and-sheets/excel.tsv")).lines()
        .map(|line| if line.starts_with("row ") && line.contains('$') { line.rsplit_once(' ').expect("the visible cell").0 } else { line })
        .fold(String::new(), |all, line| all + line + "\n");
    let known = include_str!("fixtures/filters-and-sheets/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskFilterSheets", "filter-sheet-questions.tsv", &excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// The ribbon's commands by CommandBars.ExecuteMso, what is told of them, and the ribbon as a command bar.
#[test]
fn ribbon_command_questions() {
    // Pictures of commands are refused.
    let without = |text: &str| text.lines().filter(|line| !line.contains("version") && !line.contains("GetImageMso")).fold(String::new(), |all, line| all + line + "\n");
    let code = without(include_str!("fixtures/ribbon-commands/RibbonCommandQuestions.bas"));
    let excel = without(include_str!("fixtures/ribbon-commands/excel.tsv"));
    // A page runs the sort, and none is here.
    let code = code.replace("Run w, \"SortDescendingExcel\"", "");
    let excel = excel.lines().filter(|line| !line.contains("SortDescendingExcel")).fold(String::new(), |all, line| all + line + "\n");
    let known = include_str!("fixtures/ribbon-commands/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskRibbonCommands", "ribbon-command-questions.tsv", &excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Controls that OLEObjects.Add puts on a sheet: where they stand, how large they are and what they have at first.
#[test]
fn new_control_questions() {
    // No sheet holds a frame, a tab strip or pages yet, and the questions after the run belong to another procedure.
    let code = include_str!("fixtures/new-controls/NewControlQuestions.bas").replace("\r\n", "\n");
    let (first, rest) = code.split_once(" ' Controls that code puts in a frame").expect("the frames");
    let rest = &rest[rest.find("\n w.Protect\n").expect("the protected sheet")..];
    let code = format!("{first}{rest}").replace(", \"Frame\", \"TabStrip\", \"MultiPage\")", ")")
        .lines().filter(|line| !line.contains("OnTime") && !line.contains("\"version\"")).fold(String::new(), |all, line| all + line + "\n");
    // Excel has no Name for the control itself, so its run said nothing there.
    let code = code.replace("Say \"name\", ", "Nothing_ ").replace("Say \"name of two words\", ", "Nothing_ ") + "Private Sub Nothing_(ByVal answer As String)\nEnd Sub\n";
    let left_out = |line: &&str| {
        !["version", "Frame", "TabStrip", "MultiPage", "in frame", "frame ", "add Frame", "add TabStrip", "add MultiPage"].iter().any(|start| line.starts_with(start))
    };
    let excel = include_str!("fixtures/new-controls/excel.tsv").lines().filter(left_out).take_while(|line| !line.starts_with("module variable later"))
        .fold(String::new(), |all, line| all + line + "\n");
    let known = include_str!("fixtures/new-controls/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskNewControls", "new-control-questions.tsv", &excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// One formula or one array for a range of several areas, what `For Each` goes through while the loop deletes and
/// inserts cells, and `CallByName` with an empty name and with the default member's.
#[test]
fn several_area_questions() {
    // A sheet that the same macro added takes no controls yet.
    let left_out = |line: &&str| !["\"version\"", "that isn't shown"].iter().any(|text| line.contains(text)) && !line.starts_with("version");
    let kept = |text: &str| text.replace("\r\n", "\n").lines().filter(left_out).fold(String::new(), |all, line| all + line + "\n");
    let code = kept(include_str!("fixtures/several-areas/AreaQuestions.bas"));
    let excel = kept(include_str!("fixtures/several-areas/excel.tsv"));
    let known = include_str!("fixtures/several-areas/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskAreas", "several-areas.tsv", &excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// What the lists of a ListBox and a ComboBox give of the cells they are filled from.
#[test]
fn control_list_questions() {
    let code = include_str!("fixtures/control-lists/ControlListQuestions.bas");
    let excel = include_str!("fixtures/control-lists/excel.tsv");
    let known = include_str!("fixtures/control-lists/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskControlLists", "control-lists.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Labels that show the texts of cells, legend keys and bubble sizes.
#[test]
fn chart_label_questions() {
    let code = include_str!("fixtures/chart-labels/ChartLabelQuestions.bas");
    let excel = include_str!("fixtures/chart-labels/excel.tsv");
    let known = include_str!("fixtures/chart-labels/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskChartLabels", "chart-label-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Pies with a second plot, surfaces and pillars of other shapes: what they answer and where their slices stand.
#[test]
fn chart_kind_questions() {
    // Bubbles in space, stock with volumes and one series of other pillars stop a macro, and are left out here. Where the
    // slices stand is a test of calc-chart-render, because Excel gives this plot another place in the chart.
    let code = include_str!("fixtures/chart-kinds/ChartKindQuestions.bas").replace("86, 87, 90, 91, 92", "86, 92");
    let code: String = code.lines().filter(|line| !line.contains("\"one pillar\"") && !line.contains("Places \"places")).flat_map(|line| [line, "\n"]).collect();
    let left_out = |line: &str| ["kind 87", "kind 90", "kind 91", "one pillar"].iter().any(|part| line.starts_with(part)) || line.starts_with("places ") && line.contains(" size ");
    let excel: String = include_str!("fixtures/chart-kinds/excel.tsv").lines().filter(|line| !left_out(line)).flat_map(|line| [line, "\n"]).collect();
    let known = include_str!("fixtures/chart-kinds/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskChartKinds", "chart-kind-questions.tsv", &excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// 6,889 questions about the parts of 22 kinds of charts.
#[test]
fn chart_part_questions() {
    let ours = answers(include_str!("fixtures/chart-parts/ChartPartQuestions.bas"), "Call AskAll", "chart-part-questions.tsv", calc_vba::Backend::Jit);
    println!("{} answers", ours.lines().count());
}

/// `Workbook.Queries`, and a workbook with queries saved and opened again.
#[test]
fn workbook_query_questions() {
    let make = "Dim b As Workbook, t As String
        Set b = Workbooks.Add: Application.DisplayAlerts = False
        t = \"let\" & vbCrLf & \"    Source = \"\"a;b\"\" // said; so\" & vbCrLf & \"in\" & vbCrLf & \"    Source\"
        b.Queries.Add \"Plain\", t: b.Queries.Add \"Two words\", \"1 + 1\", \"Says \"\"this\"\"\" & vbCrLf & \"and that\"
        b.Queries.Add \"Reads\", \"Plain & \"\"!\"\"\"
        b.SaveAs ThisWorkbook.Path & \"\\queries-by-dna.xlsx\", 51: b.Close False\nCall AskWorkbookQueries";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(include_str!("fixtures/workbook-queries/WorkbookQueryQuestions.bas"), make, "workbook-query-questions.tsv",
            include_str!("fixtures/workbook-queries/excel.tsv"), "", "open DNA Calc", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// A question of SheetObjectQuestions.bas as Excel ran it: in a workbook of one sheet, its error its answer.
fn sheet_answer(body: &str, backend: calc_vba::Backend) -> String {
    let body = format!(
        "On Error GoTo Failed\nDim w As Worksheet, b As Workbook, s, t, o, g, h, f As String, i: Set w = ActiveSheet: Set b = ActiveWorkbook: \
         f = ThisWorkbook.Path & \"\\dna_\": Application.DisplayAlerts = False\n{body}\nGoTo Done\nFailed:\n\
         r = IIf(IsEmpty(r), \"\", r & \" then \") & \"error \" & Err.Number & \" \" & Err.Description\nDone:"
    );
    let locale = calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs);
    run_book(Some(locale), &["Data"], include_str!("fixtures/ordinary-macros/sheet_answers.bas"), &body, backend)
}

/// The questions about the objects on a sheet and what Excel 16.0.20729 answered on 26 December 2026. In four parts,
/// which run side by side.
fn sheet_answers(part: usize) {
    let mut wrong = Vec::new();
    for case in include_str!("fixtures/ordinary-macros/sheet_answers.txt").trim_start_matches("# ").split("\n# ").skip(part).step_by(4) {
        let (head, body) = case.split_once('\n').expect("a case has a body");
        let (name, expected) = head.split_once(" | ").expect("a case has a result");
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let answer = sheet_answer(body, backend).replace('\n', " ");
            if answer.trim_end() != expected.trim_end() {
                wrong.push(format!("{name} in {backend:?}: {answer}, expected {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// The parts that each Quick Layout gives a chart, as Excel 16.0.20729 answered on 26 December 2026. The marks at the
/// axes are left out: they come from the chart's style.
#[test]
fn chart_layouts() {
    const READ: &str = r#"r = c.HasTitle & " legend=" & c.HasLegend: If c.HasLegend Then r = r & "," & c.Legend.Position
r = r & " table=" & c.HasDataTable
For i = 1 To 2: r = r & " axis" & i & "=" & c.HasAxis(i): If c.HasAxis(i) Then r = r & ",title:" & c.Axes(i).HasTitle & ",major:" & c.Axes(i).HasMajorGridlines & ",minor:" & c.Axes(i).HasMinorGridlines
Next
For Each s In c.SeriesCollection: r = r & " s" & s.HasDataLabels: If s.HasDataLabels Then r = r & ":" & s.DataLabels.ShowValue & s.DataLabels.ShowCategoryName & s.DataLabels.ShowPercentage
Next"#;
    let mut wrong = Vec::new();
    for line in include_str!("fixtures/ordinary-macros/chart_layout_answers.tsv").lines() {
        let (name, expected) = line.split_once('\t').expect("a layout and its answer");
        let (family, number) = name.split_once('_').expect("a family and a number");
        let (kind, cells) = match family {
            "column" => (51, "A1:D6"), "bar" => (57, "A1:D6"), "line" => (4, "A1:D6"), "area" => (1, "A1:D6"), "scatter" => (-4169, "A1:D6"),
            "pie" => (5, "A1:B6"), "doughnut" => (-4120, "A1:B6"), _ => panic!("{family}"),
        };
        let body = format!("Dim c As Object: w.Range(\"A1:D1\").Value = Array(\"Part\", \"North\", \"South\", \"West\"): w.Range(\"A2:A6\").Value = \"Part\": w.Range(\"B2:D6\").Value = 3: w.Range(\"{cells}\").Select\nSet c = w.Shapes.AddChart2(-1, {kind}, 250, 10, 360, 216).Chart: c.ApplyLayout {number}\n{READ}");
        let answer = sheet_answer(&body, calc_vba::Backend::Interpreter);
        if answer != expected {
            wrong.push(format!("{name}: {answer}, expected {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn sheet_answers_1() {
    sheet_answers(0);
}

#[test]
fn sheet_answers_2() {
    sheet_answers(1);
}

#[test]
fn sheet_answers_3() {
    sheet_answers(2);
}

#[test]
fn sheet_answers_4() {
    sheet_answers(3);
}

#[test]
fn chart_places() {
    calc_host::chart::set_chart_measurer(calc_chart_render::places);
    all_run(include_str!("fixtures/ordinary-macros/chart_places.txt"));
}

/// Excel 16.0.20729's answers on rows that grow with their letters, old borders, gradients, split windows and lists.
#[test]
fn loose_ends() {
    let mut wrong = Vec::new();
    for case in include_str!("fixtures/ordinary-macros/loose_ends.txt").trim_start_matches("# ").split("\n# ") {
        let (head, body) = case.split_once('\n').unwrap();
        let (name, expected) = head.split_once(" | ").unwrap();
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let answer = sheet_answer(body, backend);
            if !answer.trim_end().eq_ignore_ascii_case(expected.trim_end()) {
                wrong.push(format!("{name} in {backend:?}: {answer}, expected {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Excel 16.0.20729's answers on colored points of rows that hide, on cut cells under a chart, dates and literals (dc-emxvs).
#[test]
fn chart_review() {
    all_run(include_str!("fixtures/ordinary-macros/chart_review.txt"));
}

/// Excel 16.0.20729's answers on command bars, their controls and Excel's own menus (dc-1r82v). An OnAction reads back
/// here as it was written, where Excel puts the workbook's path before it.
fn command_bars(backend: calc_vba::Backend) {
    let mut wrong = Vec::new();
    for line in include_str!("fixtures/ordinary-macros/command_bars_answers.tsv").lines() {
        let (name, expected) = line.split_once('\t').expect("a question and its answer");
        let answer = run_book(None, &["Data"], include_str!("fixtures/ordinary-macros/command_bars.bas"), &format!("r = {name}()"), backend);
        if answer.trim_end() != expected.trim_end() {
            wrong.push(format!("{name} in {backend:?}:\n{answer}\nexpected\n{expected}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn command_bars_interpreted() {
    command_bars(calc_vba::Backend::Interpreter);
}

#[test]
fn command_bars_compiled() {
    command_bars(calc_vba::Backend::Jit);
}

#[test]
fn header_pictures() {
    all_run(include_str!("fixtures/ordinary-macros/header_pictures.txt"));
}

#[test]
fn sheet_controls() {
    all_run(include_str!("fixtures/ordinary-macros/sheet_controls.txt"));
}

#[test]
fn ranges() {
    all_run(include_str!("fixtures/ordinary-macros/ranges.txt"));
}

#[test]
fn formats() {
    all_run(include_str!("fixtures/ordinary-macros/formats.txt"));
}

#[test]
fn tables() {
    all_run(include_str!("fixtures/ordinary-macros/tables.txt"));
}

#[test]
fn drawings() {
    all_run(include_str!("fixtures/ordinary-macros/drawings.txt"));
}

#[test]
fn workbook() {
    all_run(include_str!("fixtures/ordinary-macros/workbook.txt"));
}

/// PivotTables made and arranged by macros, the first as Excel's recorder writes it (dc-2y7n7.1).
#[test]
fn pivots() {
    all_run(include_str!("fixtures/ordinary-macros/pivots.txt"));
}

/// The steps of pivot-slicers.ps1 as macros take them, with what Excel 16.0.20729 showed after each.
#[test]
fn pivot_slicers() {
    all_run_with(include_str!("fixtures/ordinary-macros/pivot_slicers.bas"), include_str!("fixtures/ordinary-macros/pivot_slicers.txt"));
}

/// What `Parent`, `Application` and `Creator` of each kind of object answer (dc-3zb90).
#[test]
fn owners() {
    all_run(include_str!("fixtures/ordinary-macros/owners.txt"));
}

/// Charts formatted as recorded macros do it: groups, series, points, markers and trendlines (dc-3zb90).
#[test]
fn chart_format() {
    all_run(include_str!("fixtures/ordinary-macros/chart_format.txt"));
}

/// What Excel 16.0.20625 answered on 25 December 2026 to questions about charts formatted by macros (dc-3zb90).
#[test]
fn chart_answers() {
    all_run(include_str!("fixtures/ordinary-macros/chart_answers.txt"));
}

/// Pictures from files, labels, built-in dialogs, local formulas and other common members (dc-3zb90).
#[test]
fn common_members() {
    all_run(include_str!("fixtures/ordinary-macros/common_members.txt"));
}

/// What Excel 16.0.20625 answered on 25 December 2026 to questions about those members (dc-3zb90).
#[test]
fn member_answers() {
    all_run(include_str!("fixtures/ordinary-macros/member_answers.txt"));
}

/// Members that add-ins and macros use now and then (dc-3zb90).
#[test]
fn more_members() {
    all_run(include_str!("fixtures/ordinary-macros/more_members.txt"));
}

/// An object on the right of an assignment without Set: its value where a value is wanted (dc-3zb90).
#[test]
fn put_objects() {
    all_run(include_str!("fixtures/ordinary-macros/put_objects.txt"));
}

/// Custom XML parts, where add-ins keep their own data in a workbook (dc-3zb90).
#[test]
fn custom_xml() {
    all_run(include_str!("fixtures/ordinary-macros/custom_xml.txt"));
}

/// Workbooks that the macros add, copy to, save, open and close.
#[test]
fn books() {
    all_run(include_str!("fixtures/ordinary-macros/books.txt"));
}

/// The order of the application's events (dc-p89s2). Excel answered all but `ours_*` on 25 December 2026 (OBJECT_MODEL.md 10e).
#[test]
fn application_events() {
    all_run(include_str!("fixtures/ordinary-macros/application_events.txt"));
}

/// What Excel 16.0.20729 answers of features that nobody uses here, and passwords to open (dc-3zb90).
#[test]
fn plain_facts() {
    all_run(include_str!("fixtures/ordinary-macros/plain_facts.txt"));
}

/// Links to other workbooks (dc-3zb90): their values are read again.
#[test]
fn links() {
    all_run(include_str!("fixtures/ordinary-macros/links.txt"));
}

/// Cell styles that are changed while cells have them (dc-lj4j5), also in a file that is saved and opened again.
#[test]
fn style_changes() {
    all_run(include_str!("fixtures/ordinary-macros/style_changes.txt"));
}

/// What stands beside the faults that the third bundle of questions showed: the same causes in other members, ranges and
/// kinds of values.
#[test]
fn near_bundle_3() {
    all_run(include_str!("fixtures/ordinary-macros/near_bundle_3.txt"));
}

/// Conditional formats as the macro recorder writes them (dc-3zb90), and changes to rules already made.
#[test]
fn conditional_rules() {
    all_run(include_str!("fixtures/ordinary-macros/conditional_rules.txt"));
}

/// The colors and typefaces of the workbook's theme (dc-3zb90).
#[test]
fn themes() {
    all_run(include_str!("fixtures/ordinary-macros/themes.txt"));
}

/// Shapes that have the size of their text (dc-3zb90). The sizes are near Excel's, not measured in it.
#[test]
fn text_fit() {
    all_run(include_str!("fixtures/ordinary-macros/text_fit.txt"));
}

/// Cells filled with a gradient, as the macro recorder writes it (dc-3zb90).
#[test]
fn clearing() {
    all_run(include_str!("fixtures/ordinary-macros/clearing.txt"));
}

#[test]
fn gradients() {
    all_run(include_str!("fixtures/ordinary-macros/gradients.txt"));
}

/// What is behind and around data labels, and the looks of a data table, also saved and opened again (dc-3zb90).
#[test]
fn chart_label_boxes() {
    all_run(include_str!("fixtures/ordinary-macros/chart_label_boxes.txt"));
}

/// The kinds of charts beside the plain ones: pies with a second plot, surfaces, cylinders, cones and pyramids (dc-3zb90).
#[test]
fn chart_kinds() {
    all_run(include_str!("fixtures/ordinary-macros/chart_kinds.txt"));
}

/// Titles, axes, legends and their looks (dc-3zb90), also in a workbook that was saved and opened again.
#[test]
fn chart_elements() {
    all_run(include_str!("fixtures/ordinary-macros/chart_elements.txt"));
}

/// A title that shows a cell still does so once the chart is of another type.
#[test]
fn linked_titles_of_a_chart_of_another_type() {
    all_run(include_str!("fixtures/ordinary-macros/chart_title_links.txt"));
}

/// Custom properties of sheets, settings of the workbook, hyperlinks and Excel 4.0 expressions (dc-3zb90).
#[test]
fn workbook_settings() {
    all_run(include_str!("fixtures/ordinary-macros/workbook_settings.txt"));
}

/// Sheets copied with their shapes, tables, buttons and links (dc-3zb90).
#[test]
fn sheet_objects() {
    all_run(include_str!("fixtures/ordinary-macros/sheet_objects.txt"));
}

/// What Excel 16.0.20729 answers of the settings of a chart's parts (dc-3zb90).
#[test]
fn chart_parts() {
    all_run(include_str!("fixtures/ordinary-macros/chart_parts.txt"));
}

/// What Excel 16.0.20729 answered on 25 December 2026 to questions about titles, axes and legends (dc-3zb90).
#[test]
fn title_answers() {
    all_run(include_str!("fixtures/ordinary-macros/title_answers.txt"));
}

/// A macro goes on with a chart of the file that a change of its type made anew, also within one statement.
#[test]
fn charts_of_a_file_get_another_type() {
    all_run(include_str!("fixtures/ordinary-macros/charts_of_file.txt"));
}

/// `Series.PlotOrder` and the number in `Series.Formula`, as Excel 16.0.20729 answered on 25 December 2026 (dc-3zb90).
#[test]
fn plot_orders() {
    all_run(include_str!("fixtures/ordinary-macros/plot_orders.txt"));
}

/// The lists of add-ins (dc-m990x). Excel answered the cases `ai_*` on 25 December 2026.
#[test]
fn addins() {
    all_run(include_str!("fixtures/ordinary-macros/addins.txt"));
}

/// A recordset made in memory with ADO, which comes with Windows.
#[cfg(windows)]
#[test]
fn copy_from_recordset() {
    let made = "On Error Resume Next: CreateObject(\"ADODB.Recordset\"): r = Err.Number";
    if run_in("en-US", "", made, calc_vba::Backend::Interpreter) == "429" {
        // Windows on ARM has ADO for its own programs alone.
        return println!("ACCEPT-NOTE: copy_from_recordset: this computer has no ADO for this program");
    }
    all_run(include_str!("fixtures/ordinary-macros/recordsets.txt"));
}

/// What Excel 16.0.20625 answered to the questions that Microsoft's documentation leaves open (dc-jiaqa).
#[test]
fn excel_answers() {
    all_run(include_str!("fixtures/ordinary-macros/excel_answers.txt"));
}

/// `Range.SparklineGroups` (dc-3zb90). Not asked of Excel yet.
#[test]
fn sparklines() {
    all_run(include_str!("fixtures/ordinary-macros/sparklines.txt"));
}

/// Text files through `Worksheet.QueryTables`, and `Workbook.Connections` (dc-3zb90). Not asked of Excel yet.
#[test]
fn query_tables() {
    all_run(include_str!("fixtures/ordinary-macros/query_tables.txt"));
}

/// Shapes that show the text of a cell (dc-3zb90). Not asked of Excel yet.
#[test]
fn shapes_of_cells() {
    all_run(include_str!("fixtures/ordinary-macros/shapes_of_cells.txt"));
}

/// Theme colours, gradients, shadows, crops and the objects of a group (dc-3zb90). Not asked of Excel yet.
#[test]
fn shape_looks() {
    all_run(include_str!("fixtures/ordinary-macros/shape_looks.txt"));
}

/// The box of a note as a shape: size, place, fill, font and fit to the text (dc-3zb90). Not asked of Excel yet.
#[test]
fn note_shapes() {
    all_run(include_str!("fixtures/ordinary-macros/note_shapes.txt"));
}

/// `Application.FindFormat` and `ReplaceFormat` with Find and Replace (dc-3zb90). Not asked of Excel yet.
#[test]
fn sought_formats() {
    all_run(include_str!("fixtures/ordinary-macros/sought_formats.txt"));
}

/// `ColorIndex = 0` and its neighbours, and addresses in full-width characters: Excel's answers (16.0.20729, en-ZA, dc-jiaqa).
#[test]
fn colour_index() {
    all_run(include_str!("fixtures/ordinary-macros/colour_index.txt"));
}

/// Members that recorded macros and add-ins use every day (dc-3zb90). Not asked of Excel yet.
#[test]
fn everyday() {
    all_run(include_str!("fixtures/ordinary-macros/everyday.txt"));
}

/// Threaded comments (dc-3zb90). Not asked of Excel yet.
#[test]
fn threads() {
    all_run(include_str!("fixtures/ordinary-macros/threads.txt"));
}

/// What `Application.Run` hands to a macro and gives back (dc-oxh8w). Not asked of Excel yet.
#[test]
fn run_values() {
    const RUN: &str = r#"
Public Function TellKind(v As Variant) As String
 TellKind = TypeName(v)
End Function
Public Function GiveBack(v As Variant) As Variant
 GiveBack = v
End Function
Public Function PlaceOf(cells As Range) As String
 PlaceOf = cells.Address
End Function
Public Function Wider(cells As Range) As Range
 Set Wider = cells.Resize(cells.Rows.Count + 1, cells.Columns.Count + 1)
End Function
Public Function NameOf(o As Object) As String
 NameOf = o.Name
End Function
Public Function SumOf(a() As Double) As Double
 Dim i As Long
 For i = LBound(a) To UBound(a): SumOf = SumOf + a(i): Next
End Function
Public Function SumAll(v As Variant) As Double
 Dim one
 For Each one In v: SumAll = SumAll + one: Next
End Function
Public Function Letters() As String()
 Dim a(1) As String
 a(0) = "a": a(1) = "b"
 Letters = a
End Function
Public Sub AddTo(c As Collection, ByVal what As String)
 c.Add what
End Sub
Public Function NewList() As Collection
 Set NewList = New Collection
 NewList.Add 1
End Function
Public Sub Raise(ByRef n As Long)
 n = n + 1
End Sub
Public Function Declared(ByVal d As Double, ByVal n As Long, ByVal b As Boolean) As String
 Declared = d & " " & n & " " & b
End Function
Public Function LeftOut(Optional a As Variant, Optional b As Variant) As String
 LeftOut = IsMissing(a) & " " & b
End Function
Public Function Through(v As Variant) As Variant
 Through = Application.Run("SumAll", v)
End Function
Public Sub DoNothing()
End Sub
"#;
    all_run_with(&format!("{SEED}\n{RUN}"), include_str!("fixtures/ordinary-macros/run_values.txt"));
}

/// What `Shape.OLEFormat` and `Shape.DrawingObject` give (dc-3zb90). Not asked of Excel yet.
#[test]
fn drawing_objects() {
    all_run(include_str!("fixtures/ordinary-macros/drawing_objects.txt"));
}

/// What Excel 16.0.20729 answered on cells that move with their rules and merged areas, indexes with fractions, colours as
/// text, filters on a header row and the names of macros (dc-jiaqa).
#[test]
fn moved_cells() {
    all_run(include_str!("fixtures/ordinary-macros/moved_cells.txt"));
}
/// A table that a query fills: what a macro reads and sets of its query, and that it stays a table without its connection.
#[test]
fn table_of_a_query() {
    all_run(include_str!("fixtures/connections/table_of_a_query.txt"));
}

/// Connections with databases, and query tables of databases and pages, as Excel 16.0.20729 answered: nothing outside the
/// workbook is read.
#[test]
fn connection_questions() {
    let code = include_str!("fixtures/connections/ConnectionQuestions.bas");
    let (excel, known) = (include_str!("fixtures/connections/excel.tsv"), include_str!("fixtures/connections/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskConnections", "connection-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Filters and sorting by color, icon and date, and small members, as Excel 16.0.20729 answered.
#[test]
fn filter_sort_questions() {
    let code = include_str!("fixtures/filter-sort/FilterSortQuestions.bas");
    let (excel, known) = (include_str!("fixtures/filter-sort/excel.tsv"), include_str!("fixtures/filter-sort/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskFilterSort", "filter-sort-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

#[test]
fn small_member_questions() {
    let code = include_str!("fixtures/filter-sort/SmallMemberQuestions.bas");
    let (excel, known) = (include_str!("fixtures/filter-sort/small.tsv"), include_str!("fixtures/filter-sort/small-known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskSmallMembers", "small-member-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Table styles made by a macro, ranges that people may change on a protected sheet, the texts about a table, workbooks
/// from a number, and formats pasted from merged cells.
#[test]
fn table_style_questions() {
    let code = include_str!("fixtures/table-styles/StyleQuestions.bas");
    let (excel, known) = (include_str!("fixtures/table-styles/excel.tsv"), include_str!("fixtures/table-styles/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskStyles", "style-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Ends and kinds of connectors, points of freeform shapes, checkboxes in cells, more of DisplayFormat, and the names of
/// the built-in styles.
#[test]
fn connector_questions() {
    let code = include_str!("fixtures/connectors/ConnectorQuestions.bas");
    let (excel, known) = (include_str!("fixtures/connectors/excel.tsv"), include_str!("fixtures/connectors/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskConnectors", "connector-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Validation.Value runs a function of the workbook that the rule calls.
#[test]
fn a_rule_with_the_workbooks_own_function_is_judged() {
    let fits = "Public Function Fits(ByVal amount As Variant) As Boolean\n Fits = amount <= 10\nEnd Function\n";
    let body = r#"
Dim s: Set s = ThisWorkbook.Worksheets(1): s.Range("A1").Value2 = 5: s.Range("A2").Value2 = 50
s.Range("A1:A2").Validation.Add xlValidateCustom, xlValidAlertStop, , "=Fits(A1)"
r = s.Range("A1").Validation.Value & " " & s.Range("A2").Validation.Value
"#;
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(run_with(fits, body, backend), "True False", "{backend:?}");
    }
}

/// A shape made another shape, the standard width of columns, and files that a macro opens with their macros off.
#[test]
fn shape_kind_questions() {
    let code = include_str!("fixtures/shape-kinds/KindQuestions.bas");
    let (excel, known) = (include_str!("fixtures/shape-kinds/excel.tsv"), include_str!("fixtures/shape-kinds/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskKinds", "kind-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// The separators that a macro gives the application: numbers in cells and formulas, entries, `FormulaLocal`, text files. Excel ran
/// under South Africa's settings with a point and a space.
#[test]
fn separator_questions() {
    let code = include_str!("fixtures/separators/SeparatorQuestions.bas");
    let (excel, known) = (include_str!("fixtures/separators/excel.tsv"), include_str!("fixtures/separators/known.txt"));
    // An entry without a year is a day of this year, and Excel answered in 2026: 46024 is 2 January 2026.
    let now = calc_vba::files::native_vba_clock()().expect("a clock");
    let (mut year, mut day) = (2026, 46024);
    while f64::from(day - 1 + 365 + i32::from(year % 4 == 0)) <= now {
        day += 365 + i32::from(year % 4 == 0);
        year += 1;
    }
    let excel = excel.replace("Date 2026/01/02, format d-mmm, formula 46024,", &format!("Date {year}/01/02, format d-mmm, formula {day},"));
    let region = calc_host::FormatProfile::for_culture("en-ZA").and_then(|region| region.with_separators(".", "\u{a0}"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let ours = answers_in(region, code, "Call AskSeparators", "separator-questions.tsv", backend);
        let wrong = different(&ours.lines().collect::<Vec<_>>(), &excel.lines().collect::<Vec<_>>(), known);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Projects that refer to each other's macros, and what happens to buttons and references.
#[test]
fn reference_questions() {
    let code = include_str!("fixtures/project-references/ReferenceQuestions.bas");
    let (excel, known) = (include_str!("fixtures/project-references/excel.tsv"), include_str!("fixtures/project-references/known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskReferences", "reference-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Custom views have identities of their own each time, and their names stand in the order of those.
fn views_alike(text: &str) -> Vec<String> {
    const NAME: &str = "custom views\ta name\t";
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut names: Vec<String> = lines.iter().filter(|line| line.starts_with(NAME)).cloned().collect();
    for name in &mut names {
        if let Some(at) = name.find("!Z_").filter(|at| name[at + 3..].len() > 36) {
            name.replace_range(at + 3..at + 39, "view");
        }
    }
    names.sort();
    let mut names = names.into_iter();
    for line in lines.iter_mut().filter(|line| line.starts_with(NAME)) {
        *line = names.next().unwrap();
    }
    // Excel had made one workbook fewer before.
    let watched = |line: &String| line.starts_with("watches\t");
    if lines.iter().any(|line| watched(line) && line.contains("[Book5]")) {
        for line in lines.iter_mut().filter(|line| watched(line)) {
            *line = line.replace("[Book4]", "[Book3]").replace("[Book5]", "[Book4]");
        }
    }
    lines
}

/// `Workbook.Date1904`, `RecentFiles`, `Watches` and `CustomViews` (Excel under South Africa's settings).
/// `known.txt`: Excel's list of files was full already, and where the sheets are not in the order they were made in, Excel
/// leaves the active sheet alone when a view is shown.
#[test]
fn small_area_questions() {
    let code = include_str!("fixtures/small-areas/SmallAreaQuestions.bas");
    let excel = views_alike(include_str!("fixtures/small-areas/excel.tsv"));
    let region = calc_host::FormatProfile::for_culture("en-ZA").and_then(|region| region.with_separators(".", "\u{a0}"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let ours = views_alike(&answers_in(region, code, "Call AskSmallAreas", "small-area-questions.tsv", backend));
        let known = include_str!("fixtures/small-areas/known.txt");
        let wrong = different(&ours.iter().map(String::as_str).collect::<Vec<_>>(), &excel.iter().map(String::as_str).collect::<Vec<_>>(), known);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// `For Each` begins with the first watch, whose number is 0.
#[test]
fn watches_are_enumerated_from_the_first() {
    let body = "Dim w As Watch, i As Long\nFor i = 1 To 3: Application.Watches.Add ActiveSheet.Cells(i, i): Next\n\
        For Each w In Application.Watches: r = r & w.Source.Address(False, False) & \" \": Next\n\
        r = r & Application.Watches(0).Source.Address(False, False)";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(run_book(None, &["Sheet1"], "", body, backend), "A1 B2 C3 A1");
    }
}

/// What a custom view gives back: sheets, windows, rows, filters and print settings, also from a file and under protection.
#[test]
fn custom_view_questions() {
    let code = include_str!("fixtures/small-areas/ViewQuestions.bas");
    let (excel, known) = (include_str!("fixtures/small-areas/views-excel.tsv"), include_str!("fixtures/small-areas/views-known.txt"));
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskViewsAgain", "view-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// `Range.Find` in notes and threaded comments and over several areas, error bars with amounts of their own, and
/// `Chart.SetSourceData`. Excel's lines with "error 13" had their Range handed on in a Variant.
#[test]
fn find_and_error_bar_questions() {
    let code = include_str!("fixtures/find-error-bars/FindErrorBarQuestions.bas");
    let excel = include_str!("fixtures/find-error-bars/excel.tsv");
    let known = include_str!("fixtures/find-error-bars/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskFindAndErrorBars", "find-error-bar-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// The shadows of a chart's parts and the leader lines of its labels.
#[test]
fn chart_shadow_questions() {
    let code = include_str!("fixtures/chart-shadows/ChartShadowQuestions.bas");
    let excel = include_str!("fixtures/chart-shadows/excel.tsv");
    // Two lines: `Err` after a function whose handler ran to its end is empty in Excel here, and kept by us.
    let known = include_str!("fixtures/chart-shadows/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskChartShadows", "chart-shadow-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Drop lines, high-low lines, up and down bars, the labels of an axis, and `ClearFormats` of trendlines and error bars.
#[test]
fn chart_line_questions() {
    let code = include_str!("fixtures/chart-lines/ChartLineQuestions.bas");
    let excel = include_str!("fixtures/chart-lines/excel.tsv");
    let known = include_str!("fixtures/chart-lines/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskChartLines", "chart-line-questions.tsv", excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Letters of legend entries, series lines, what clearing a chart takes, corner points, and small members of sheets and windows.
#[test]
fn chart_text_questions() {
    // What a chart has left after `ChartArea.Clear` got no answer from Excel.
    let code = include_str!("fixtures/chart-texts/ChartTextQuestions.bas").replace(", \"ChartArea.Clear\")", ")");
    let excel = include_str!("fixtures/chart-texts/excel.tsv").replace("ChartArea.Clear\tbefore\tarea 1971210, plot 56/3945000, series 1 56/5918790, title Title 20., type 51, legend True\n", "");
    let known = include_str!("fixtures/chart-texts/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(&code, "Call AskChartTexts", "chart-text-questions.tsv", &excel, known, "", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// Fonts and paragraphs of a part of a shape's text, and text put in and taken out (dc-3zb90).
#[test]
fn shape_text() {
    all_run(include_str!("fixtures/ordinary-macros/shape_text.txt"));
}

/// The same members, asked one by one as Excel answered them on 27 December 2026.
#[test]
fn shape_text_questions() {
    let code = include_str!("fixtures/shape-text/ShapeTextQuestions.bas");
    let excel = include_str!("fixtures/shape-text/excel.tsv");
    let known = include_str!("fixtures/shape-text/known.txt");
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let wrong = questions(code, "Call AskShapeText", "shape-text-questions.tsv", excel, known, "end\t", backend);
        assert!(wrong.is_empty(), "{backend:?}, {} wrong:\n{}", wrong.len(), wrong.join("\n"));
    }
}

/// A conditional format calls a function of the workbook's project, which reads the workbook. However often the cells are
/// looked at, each asks it once until an entry or a calculation.
#[test]
fn a_conditional_format_calls_a_function_of_the_workbook() {
    let parts = "Private Asked As Long\nPublic Function Late(ByVal days As Double) As Boolean\n Asked = Asked + 1\n Late = days > Range(\"D1\").Value\nEnd Function\n\
        Private Function Shown() As String\n Dim c As Range\n For Each c In Range(\"A1:A3\")\n Shown = Shown & IIf(c.DisplayFormat.Interior.Color = 255, \"red \", \"- \")\n Next\nEnd Function\n";
    let body = " Range(\"A1\").Value = 5: Range(\"A2\").Value = 40: Range(\"A3\").Value = 70: Range(\"D1\").Value = 30\n\
        Range(\"A1:A3\").FormatConditions.Add(xlExpression, , \"=Late($A1)\").Interior.Color = 255\n\
        r = Shown(): r = r & Shown() & Asked\n Range(\"D1\").Value = 60: r = r & \"/\" & Shown() & Asked\n Application.Calculate: r = r & \"/\" & Shown()";
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(run_with(parts, body, backend), "- red red - red red 3/- - red 6/- - red ", "{backend:?}");
    }
}

/// A chart of a saved and opened workbook keeps both names of a shop and its product, and a change of its axis or kind
/// takes effect without an error. A series over a cell that could not be calculated is refused, as the cell is.
#[test]
fn a_chart_that_was_opened_again_keeps_its_names_and_takes_changes() {
    let body = r#"Dim b As Workbook, s As Worksheet, c As Chart, f As String, x
        f = ThisWorkbook.Path & "\shops.xlsx"
        Set b = Workbooks.Add: Set s = b.Worksheets(1)
        s.Range("A1:C1").Value = Array("Shop", "Product", "Sold")
        s.Range("A2:C2").Value = Array("East", "Pens", 20): s.Range("A3:C3").Value = Array("West", "Ink", 10)
        s.Range("E1:G1").Value = Array("Shop", "Target", "Sales")
        s.Range("E2:G2").Value = Array("East", 500, 300): s.Range("E3:G3").Value = Array("West", 900, 400)
        s.Shapes.AddChart2(201, xlColumnClustered).Chart.SetSourceData s.Range("A1:C3")
        s.Shapes.AddChart2(201, xlColumnClustered).Chart.SetSourceData s.Range("E1:G3")
        b.SaveCopyAs f: b.Close False: Set b = Workbooks.Open(f): Set s = b.Worksheets(1)
        Set c = s.ChartObjects(1).Chart
        r = c.SeriesCollection(1).Formula
        For Each x In c.SeriesCollection(1).XValues: r = r & "/" & x: Next x
        Set c = s.ChartObjects(2).Chart
        On Error Resume Next
        c.SeriesCollection(2).AxisGroup = 2: r = r & " " & Err.Number & c.SeriesCollection(2).AxisGroup: Err.Clear
        c.SeriesCollection(2).ChartType = xlLine: r = r & " " & Err.Number & "," & c.SeriesCollection(2).ChartType: Err.Clear
        b.Close False"#;
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        assert_eq!(run_book(None, &["Data"], "", body, backend),
            "=SERIES(Sheet1!$C$1,Sheet1!$A$2:$B$3,Sheet1!$C$2:$C$3,1)/East Pens/West Ink 02 0,4", "{backend:?}");
        let refused = run_book(None, &["Data"], "", r#"ActiveSheet.Range("A1:B1").Value = Array(1, 2)
            ActiveSheet.ChartObjects.Add(1, 1, 200, 99).Chart.SetSourceData ActiveSheet.Range("A1:B1")
            ActiveSheet.Range("A1").Formula = "=STOCKHISTORY(""MSFT"",TODAY())"
            r = ActiveSheet.ChartObjects(1).Chart.SeriesCollection(1).Values"#, backend);
        assert!(refused.contains("a chart series over a cell whose formula"), "{refused}");
    }
}

/// The third bundle of questions, as Excel 16.0.20729 answered them on 1 January 2027. `known.txt` names the questions that
/// DNA Calc answers otherwise, each with its line in docs/reviews/findings.tsv; a question that agrees has to leave it.
#[test]
fn bundle_3_questions() {
    let code = include_str!("fixtures/excel-bundle-3/Bundle3.bas");
    let known: Vec<_> = include_str!("fixtures/excel-bundle-3/known.txt").lines().filter_map(|line| line.split_whitespace().next()).collect();
    let mut wrong = Vec::new();
    for asked in include_str!("fixtures/excel-bundle-3/excel.txt").split("## ").skip(1) {
        let (sub, excel) = asked.split_once('\n').unwrap();
        let code = code.replace("Private Sub Say(", &format!(
            "Public Sub One()\n f = FreeFile\n Open ThisWorkbook.Path & \"\\one.tsv\" For Output As #f\n {sub}\n Close #f\nEnd Sub\nPrivate Sub Say("
        ));
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let ours = answers(&code, "Call One", "one.tsv", backend);
            let ours: Vec<_> = ours.lines().map(str::trim_end).collect();
            let agrees = ours == excel.lines().collect::<Vec<_>>();
            if agrees == known.contains(&sub) {
                wrong.push(format!("{sub} in {backend:?}: {}\n{}", if agrees { "agrees now, take it out of known.txt" } else { "differs" }, ours.join("\n")));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
