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
    let options = HostOptions { locale, ..HostOptions::default() };
    let runtime = calc_host::automation::HostRuntime::new();
    runtime.set_regional_options(&options);
    runtime.set_macro_code_access(macro_code);
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_files(files.clone());
    let grant = calc_host_vba::ProjectGrant::trust_all("test", level);
    let store = files.clone();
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
    // The program measures the text for AutoFit; here every row and column fits one size.
    let sizes = |_: &calc_host::HostState, axis, _, cells: Vec<calc_value::CellKey>| {
        let size = |cell: &calc_value::CellKey| match axis {
            calc_host::Axis::Rows => (cell.row(), 15.0_f64.to_bits()),
            calc_host::Axis::Columns => (cell.column(), 12.0_f64.to_bits()),
        };
        Ok(cells.iter().map(size).collect::<std::collections::BTreeMap<_, _>>().into_iter().collect())
    };
    let run = || owner.run_procedure(&mut session, "Module1.Answer", &[]);
    match calc_host::automation::with_autofit_measurement(&sizes, run).outcome {
        Outcome::Success(ProcedureResult::Text(text)) => text,
        other => format!("{other:?}"),
    }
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

/// Macros that write macros, in both engines.
#[test]
fn macros_write_macros() {
    let mut wrong = Vec::new();
    for case in include_str!("fixtures/ordinary-macros/macro_code.txt").trim_start_matches("# ").split("\n# ") {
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

/// Titles, axes, legends and their looks (dc-3zb90), also in a workbook that was saved and opened again.
#[test]
fn chart_elements() {
    all_run(include_str!("fixtures/ordinary-macros/chart_elements.txt"));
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
