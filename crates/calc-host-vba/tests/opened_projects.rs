//! Exercise the same composition used before the worker's first calculation.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
use std::sync::Arc;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[path = "../../calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
mod vba_project;
#[path = "support/form_stream.rs"]
mod form_stream;
#[path = "../../calc-doc/tests/xls_kit/mod.rs"]
#[allow(dead_code)]
mod xls_kit;

const LOCAL: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm");
const STATE: &str = "Public Opens As Long\nPublic Changes As Long\nPublic Calcs As Long\nPublic Saves As Long\nPublic Function Probe() As String\n Probe = CStr(Opens) & \":\" & CStr(Changes) & \":\" & CStr(Calcs) & \":\" & CStr(Saves)\nEnd Function\n";
const SHEET: &str = "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Changes = Changes + 1\nEnd Sub\nPrivate Sub Worksheet_Calculate()\n Calcs = Calcs + 1\nEnd Sub\n";
const BOOK: &str = "Private Sub Workbook_Open()\n Opens = Opens + 1\nEnd Sub\nPrivate Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\n Saves = Saves + 1\n Cancel = True\nEnd Sub\n";

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(windows, ignore = "there the query's path is one of the computer itself, and a macro's refresh reads that file, not this source")]
fn dc_op3is_worksheet_change_waits_for_a_text_query_refresh() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    use support::{RawEntry, build_zip, parse_zip, d1::part_text};

    #[derive(Debug)]
    struct CsvSource {
        bytes: &'static [u8],
        reads: std::cell::Cell<usize>,
    }
    impl calc_func::ImportRoute for CsvSource {
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            assert_eq!(path, r"C:\Evidence\query.csv");
            self.reads.set(self.reads.get() + 1);
            Some(self.bytes.to_vec())
        }
    }

    let package = source_vba_package(&[SourceModule {
        name: "Sheet1",
        kind: SourceModuleKind::Worksheet,
        source: r#"
Private Sub Worksheet_Change(ByVal Target As Range)
    If Target.Address <> "$B$1" Then Exit Sub
    Me.Range("H1").Value = Me.Range("E2").Value
    ThisWorkbook.RefreshAll
    Me.Range("H2").Value = Me.Range("E2").Value
End Sub
"#,
    }]).unwrap();
    let workbook = part_text(&package, "xl/workbook.xml").replace(
        "</workbook>",
        r#"<definedNames><definedName name="ExternalData_1">Sheet1!$D$1:$E$2</definedName></definedNames></workbook>"#,
    );
    let workbook_rels = part_text(&package, "xl/_rels/workbook.xml.rels").replace(
        "</Relationships>",
        r#"<Relationship Id="testConnection" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/connections" Target="connections.xml"/></Relationships>"#,
    );
    let sheet_rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="testQuery" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/queryTable" Target="../queryTables/queryTable1.xml"/></Relationships>"#;
    let query = r#"<queryTable xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" name="ExternalData_1" connectionId="1"/>"#;
    let zip = parse_zip(&package);
    let types = zip.entry("[Content_Types].xml");
    let content_types = if types.method == 0 {
        types.payload(&package).to_vec()
    } else {
        miniz_oxide::inflate::decompress_to_vec(types.payload(&package)).unwrap()
    };
    let content_types = String::from_utf8(content_types).unwrap().replace(
        "</Types>",
        r#"<Override PartName="/xl/connections.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.connections+xml"/><Override PartName="/xl/queryTables/queryTable1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.queryTable+xml"/></Types>"#,
    );
    for (background, csv, refreshed) in [
        (0, b"Subject,Value\r\nTest,19\r\n".as_slice(), Some(19.0)),
        (1, b"Subject,Value\r\nTest,31\r\n".as_slice(), Some(31.0)),
        (1, b"Subject,Value\r\nTest,31\r\n".as_slice(), None),
    ] {
        let connections = format!(
            r#"<connections xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><connection id="1" name="query" type="6" background="{background}" refreshedVersion="8" saveData="1"><textPr sourceFile="C:\Evidence\query.csv" comma="1" prompt="0"><textFields count="1"><textField/></textFields></textPr></connection></connections>"#,
        );
        let edited = [
            ("xl/workbook.xml", workbook.as_str()),
            ("xl/_rels/workbook.xml.rels", workbook_rels.as_str()),
            ("[Content_Types].xml", content_types.as_str()),
            ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels),
            ("xl/connections.xml", connections.as_str()),
            ("xl/queryTables/queryTable1.xml", query),
        ];
        let mut entries: Vec<_> = parse_zip(&package).entries.into_iter().filter_map(|entry| {
            if edited.iter().any(|(name, _)| *name == entry.name) {
                return None;
            }
            let payload = entry.payload(&package);
            Some(if entry.method == 0 {
                RawEntry::stored(&entry.name, payload)
            } else {
                RawEntry::deflated(&entry.name, payload, entry.size, entry.crc32)
            })
        }).collect();
        entries.extend(edited.into_iter().map(|(name, xml)| RawEntry::stored(name, xml.as_bytes())));
        let mut session = HostSession::open(
            Arc::new(MemorySource::new(build_zip(&entries)).named("Queries.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        ).unwrap();
        enter(&mut session, 2, 5, "7");
        let provider = std::rc::Rc::new(CsvSource { bytes: csv, reads: std::cell::Cell::new(0) });
        session.set_import_route(provider.clone());
        let grant = calc_host_vba::ProjectGrant::trust_all("authored text query control", calc_macro_security::VbaPolicy::Guarded);
        let owner = calc_host_vba::prepare_file_project_with_events(
            &calc_host_vba::Placement::thread_default(), &grant, session.host(),
            "Queries.xlsm", 100_000, None, true,
        ).unwrap().unwrap();
        owner.install(&mut session);
        let policy = calc_host::FormulaPolicy::guarded();
        session.set_formula_policy(if refreshed.is_some() {
            policy.with_grant(calc_object_model::descriptor::Capability::FsRead)
        } else {
            policy
        });
        let sheet = session.host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, 1, 2).unwrap();
        assert!(session.dispatch(SkinIntent::EnterCell { at, text: "next".into() }).accepted());
        drain(&mut session);
        let failures = session.take_workbook_event_failures();
        let number_at = |row, column| {
            let at = calc_value::CellKey::new(sheet, row, column).unwrap();
            match session.host().model().cell(at) {
                Some(calc_doc::model::CellInput::Number(value)) => Some(value.get()),
                _ => None,
            }
        };
        assert_eq!(number_at(1, 8), Some(7.0));
        if let Some(refreshed) = refreshed {
            assert!(failures.failures.is_empty(), "{failures:?}");
            assert_eq!(number_at(2, 5), Some(refreshed));
            assert_eq!(number_at(2, 8), Some(refreshed));
            assert_eq!(provider.reads.get(), 1);
        } else {
            let [failure] = failures.failures.as_slice() else { panic!("{failures:?}") };
            assert!(failure.reason.contains("lacks approval to read the text query"), "{failure:?}");
            assert_eq!(number_at(2, 5), Some(7.0));
            assert_eq!(number_at(2, 8), None);
            assert_eq!(provider.reads.get(), 0);
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zz1mw_worksheet_change_undo_only_reverts_the_current_grid_entry() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    use calc_host::{CellEdit, CellInput, SessionCommand};
    use calc_host_vba::{Outcome, ProcedureResult};
    use calc_value::CellKey;

    let bytes = source_vba_package(&[
        SourceModule {
            name: "Sheet1",
            kind: SourceModuleKind::Worksheet,
            source: r#"
Private Sub Worksheet_Change(ByVal Target As Range)
    If Target.Address <> "$B$2" Then Exit Sub
    Me.Range("H1").Value2 = Target.Value2
    Application.EnableEvents = False
    On Error Resume Next
    Application.Undo
    Dim status As Long
    status = Err.Number
    On Error GoTo 0
    Me.Range("H2").Value2 = Target.Value2
    Me.Range("H3").Value2 = status
    Application.EnableEvents = True
End Sub
"#,
        },
        SourceModule {
            name: "Module1",
            kind: SourceModuleKind::Standard,
            source: r#"
Public Function EnterValue() As Long
    Dim sheet As Worksheet
    Set sheet = ThisWorkbook.Worksheets(1)
    sheet.Range("B2").Value2 = "macro entry"
    EnterValue = sheet.Range("H3").Value2
End Function
"#,
        },
    ]).unwrap();
    for (route, entered, expected, status) in [
        ("grid", "next", "prior", 0.0),
        ("COM", "from outside", "from outside", 1004.0),
        ("VBA", "macro entry", "macro entry", 1004.0),
    ] {
        let name = "UndoEntry.xlsm";
        let mut session = opened(&bytes, name);
        enter(&mut session, 2, 2, "prior");
        let sheet = session.host().sheets()[0].id();
        let key = |row, col| CellKey::new(sheet, row, col).unwrap();
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(
            &placement, &grant(), &mut session, name,
            100_000, Some(calc_vba::Backend::Interpreter),
        ).unwrap().unwrap();
        assert!(session.dispatch(SkinIntent::EnterCell { at: key(5, 4), text: "first".into() }).accepted());
        if route == "COM" {
            let text = calc_value::ExcelText::from_utf16_code_units(entered.encode_utf16().collect());
            let edits = vec![CellEdit::Set {
                at: key(2, 2),
                input: CellInput::Text(calc_doc::model::CellText::new(text).unwrap()),
            }];
            assert!(session.execute(SessionCommand::Edit { edits }).accepted());
        } else if route == "grid" {
            assert!(session.dispatch(SkinIntent::EnterCell { at: key(2, 2), text: entered.into() }).accepted());
        } else {
            let invoked = project.run_procedure(&mut session, "Module1.EnterValue", &[]);
            assert_eq!(invoked.outcome, Outcome::Success(ProcedureResult::Number(status)));
        }
        drain(&mut session);
        let failures = session.take_workbook_event_failures();
        assert!(failures.failures.is_empty(), "{route}: {failures:?}");
        for (at, expected) in [(key(2, 2), expected), (key(1, 8), entered), (key(2, 8), expected), (key(5, 4), "first")] {
            assert!(matches!(session.host().model().cell(at), Some(CellInput::Text(actual)) if actual.text().to_string_lossy() == expected),
                "{route}: {at:?} expected {expected:?}, found {:?}", session.host().model().cell(at));
        }
        assert!(matches!(session.host().model().cell(key(3, 8)), Some(CellInput::Number(actual)) if actual.get() == status), "{route}");
        assert_eq!(session.history_depth(), (0, 0), "{route}");
    }
}

/// A workbook with a form has more procedures than its author wrote, `Load` among them. A button's macro of that name is
/// still the author's.
#[test]
fn a_macro_may_have_the_name_of_a_procedure_that_forms_bring() {
    use calc_host_vba::{ModuleSource, ModuleTarget};
    let module = |name: &str, target, source: &str| ModuleSource { name: name.into(), target, source: source.into() };
    let modules = [
        module("ProbeForm", ModuleTarget::Form, "Attribute VB_PredeclaredId = True\n"),
        module("Probe", ModuleTarget::Standard, "\
Private Sub Load()\n Range(\"A1\").Value = 5\nEnd Sub\n"),
    ];
    let name = "OwnLoad.xlsm";
    let mut session = opened(&calc_host::blank_package(), name);
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let project = calc_host_vba::prepare(&placement, session.host(), name, &modules, 100_000, None).unwrap();
    project.clone().install(&mut session);
    let sheet = session.host().sheets()[0].id();
    for (request, row, held) in [("Load", 1, 5.), ("Probe.Load", 1, 5.)] {
        let record = project.run_procedure(&mut session, request, &[]);
        assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{request}: {:?}", record.outcome);
        let at = calc_value::CellKey::new(sheet, row, 1).unwrap();
        assert!(matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(value)) if value.get() == held), "{request}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_0ayrx_default_form_show_requires_an_answer_and_raises_events_in_order() {
    use calc_host_vba::{DialogAnswer, DialogAnswers, ModuleSource, ModuleTarget};
    let modules = [
        ModuleSource {
            name: "ThisWorkbook".into(), target: ModuleTarget::Workbook,
            source: r#"
Private Sub Workbook_Open()
    ProbeForm.Show
    Me.Worksheets(1).Range("A3").Value2 = 23
End Sub
"#.into(),
        },
        ModuleSource {
            name: "ProbeForm".into(), target: ModuleTarget::Form,
            source: r#"
Attribute VB_PredeclaredId = True
Private Sub UserForm_Initialize()
    Me.Caption = "Probe form"
    Me.Tag = "probe"
    Me.Move 10, 20, 200, 150
    If Me.Tag = "probe" And Me.Left = 10 And Me.Width = 200 Then
        ThisWorkbook.Worksheets(1).Range("A1").Value2 = 17
    End If
End Sub
Private Sub UserForm_Activate()
    If Me.Visible And ThisWorkbook.Worksheets(1).Range("A1").Value2 = 17 Then
        ThisWorkbook.Worksheets(1).Range("A2").Value2 = 19
    End If
End Sub
"#.into(),
        },
    ];
    for (modeless, close, command) in [
        (false, true, None),
        (true, true, None),
        (false, false, None),
        (false, true, Some(false)),
        (false, true, Some(true)),
    ] {
        let mut modules = modules.to_vec();
        if let Some(handlers) = command {
            modules[0].source.clear();
            if !handlers {
                modules[1].source = "Attribute VB_PredeclaredId = True\n".into();
            }
            modules.push(ModuleSource {
                name: "Probe".into(), target: ModuleTarget::Standard,
                source: r#"
Public Sub RunForm()
    ProbeForm.Show
    ThisWorkbook.Worksheets(1).Range("A3").Value2 = 23
End Sub
"#.into(),
            });
        }
        if modeless {
            modules[0].source = r#"
Private Sub Workbook_Open()
    ProbeForm.Show vbModeless
    With Me.Worksheets(1)
        If IsEmpty(.Range("A2").Value2) And ProbeForm.Visible Then .Range("A3").Value2 = 23
    End With
End Sub
"#.into();
        }
        let name = "DefaultForm.xlsm";
        let mut session = opened(&calc_host::blank_package(), name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::prepare(&placement, session.host(), name, &modules, 100_000,
            Some(calc_vba::Backend::Interpreter)).unwrap();
        project.clone().install(&mut session);
        let mut answers = DialogAnswers::default();
        if close {
            answers.userform_close.insert("ProbeForm".into());
        }
        let calls = if let Some(handlers) = command {
            let record = project.run_procedure_with_dialog_answers(&mut session, "Probe.RunForm", &[], &answers);
            // With handlers, Initialize and Activate run on the macro's own run (CalcVBA 5dfceac87).
            assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
            record.dialogs
        } else {
            answers.capture(|| session.notify_workbook_open()).1
        };
        let failures = session.take_workbook_event_failures();
        let sheet = session.host().sheets()[0].id();
        let value = |row| {
            let at = calc_value::CellKey::new(sheet, row, 1).unwrap();
            match session.host().model().cell(at) {
                Some(calc_host::CellInput::Number(value)) => Some(value.get()),
                _ => None,
            }
        };
        if close {
            assert!(failures.failures.is_empty(), "{failures:?}");
            let expected = if command == Some(false) { [None, None, Some(23.)] } else { [Some(17.), Some(19.), Some(23.)] };
            assert_eq!([value(1), value(2), value(3)], expected);
        } else {
            assert!(matches!(failures.failures.as_slice(), [failure]
                if failure.reason.contains("UserForm.Show") && failure.reason.contains("dc-0ayrx")), "{failures:?}");
            assert!(value(3).is_none());
        }
        let [call] = calls.as_slice() else { panic!("{calls:?}") };
        assert_eq!(call.member, "UserForm.Show");
        assert_eq!(call.prompt.as_deref(), Some("ProbeForm"));
        assert_eq!(call.answer, close.then_some(DialogAnswer::CloseForm));
    }
}

/// The person enabled macros for these local test files.
fn grant() -> calc_host_vba::ProjectGrant {
    calc_host_vba::ProjectGrant::person_enabled(calc_host_vba::FileOrigin::Local).unwrap()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn application_event_subscription_from_an_installed_addin() {
    use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
    use calc_host::{Selection, automation::HostRuntime, value::{CellKey, GridArea}};
    use std::{cell::RefCell, rc::Rc};

    let bytes = calc_doc::source_vba_package(&[
        SourceModule {
            name: "Listener",
            kind: SourceModuleKind::Class,
            source: r#"
Public WithEvents App As Excel.Application

Private Sub App_WorkbookOpen(ByVal Book As Excel.Workbook)
    If Book.IsAddin Then Exit Sub
    Book.Worksheets(1).Range("B2").Value2 = ThisWorkbook.Name
End Sub

Private Sub App_SheetSelectionChange(ByVal Sheet As Object, ByVal Target As Excel.Range)
    Sheet.Range("B3").Value2 = Target.Address(False, False)
    Sheet.Range("B4").Value2 = Sheet.Range("B4").Value2 + 1
    If Target.Row = 3 Then Set App = Sheet.Application
    If Target.Row = 7 Then Set App = Nothing
End Sub

Private Sub App_WindowDeactivate(ByVal Book As Excel.Workbook, ByVal Wn As Excel.Window)
    Book.Worksheets(1).Range("B5").Value2 = CStr(Wn.WindowNumber) & ">" & CStr(App.ActiveWindow.WindowNumber)
End Sub

Private Sub App_WindowActivate(ByVal Book As Excel.Workbook, ByVal Wn As Excel.Window)
    Book.Worksheets(1).Range("B5").Value2 = Book.Worksheets(1).Range("B5").Value2 & ":" & CStr(Wn.WindowNumber)
End Sub
"#,
        },
        SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: r#"
Private Watcher As Listener

Private Sub Workbook_Open()
    Set Watcher = New Listener
    Set Watcher.App = Application
End Sub
"#,
        },
    ]).unwrap();
    let source = calc_doc::open(Arc::new(MemorySource::new(bytes.clone())), &OpenPolicy::default()).unwrap();
    let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
    let mut addin_bytes = Vec::new();
    calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut addin_bytes).unwrap();

    let runtime = HostRuntime::new();
    let install = || {
        let addin = calc_host_vba::VbaAddin::prepare(
            &calc_host_vba::Placement::new_book_in(&runtime), "Observer.xlam", "Observer.xlam", addin_bytes.clone(), &grant(), 100_000,
        ).unwrap();
        assert_eq!(addin.install(true), Vec::<String>::new());
        addin
    };
    let addin = install();

    let workbook = Rc::new(RefCell::new(opened(&calc_host::blank_package(), "Target.xlsx")));
    let workbook_id = runtime.adopt(workbook.clone());
    let placement = calc_host_vba::Placement::in_runtime(&runtime, workbook_id);
    let owner = calc_host_vba::prepare_plain_workbook(&placement, workbook.borrow().host(), "Target.xlsx", 100_000, None).unwrap();
    owner.adopt_shared(workbook.clone(), true);
    let read = |row| {
        let session = workbook.borrow();
        let at = CellKey::new(session.host().sheets()[0].id(), row, 2).unwrap();
        let page = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
        match page.cells()[0].value() {
            calc_host::ProjectedValue::Literal(value) => value.clone(),
            calc_host::ProjectedValue::Empty => calc_value::CalcValue::empty(),
            other => panic!("expected a written value or an empty cell at {at:?}: {other:?}"),
        }
    };
    let select = |row| {
        let mut session = workbook.borrow_mut();
        let at = CellKey::new(session.host().sheets()[0].id(), row, 3).unwrap();
        assert!(session.dispatch(SkinIntent::Select(Selection { active: Some(at), areas: vec![GridArea::cell(at)] })).accepted());
        assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
    };
    workbook.borrow_mut().notify_workbook_open();
    assert_eq!(read(2).as_text().unwrap().to_string_lossy(), "Observer.xlam");
    assert_eq!(runtime.open_window(workbook_id), Some(2));
    assert_eq!(read(5).as_text().unwrap().to_string_lossy(), "1>2:2");
    select(3);
    assert_eq!(read(3).as_text().unwrap().to_string_lossy(), "C3");
    assert_eq!(read(4).as_number(), Some(1.));

    workbook.borrow_mut().set_workbook_events_enabled(false);
    assert_eq!(runtime.open_window(workbook_id), Some(3));
    assert_eq!(read(5).as_text().unwrap().to_string_lossy(), "1>2:2");
    select(4);
    assert_eq!(read(4).as_number(), Some(1.));
    workbook.borrow_mut().set_workbook_events_enabled(true);
    select(5);
    assert_eq!(read(4).as_number(), Some(2.));

    select(7);
    assert_eq!(read(4).as_number(), Some(3.));
    select(8);
    assert_eq!(read(4).as_number(), Some(3.));
    addin.uninstall().unwrap();
    drop(addin);

    let addin = install();
    select(6);
    assert_eq!(read(4).as_number(), Some(4.));
    addin.uninstall().unwrap();
    drop(addin);
    select(9);
    assert_eq!(read(4).as_number(), Some(4.));
    assert_eq!(runtime.open_window(workbook_id), Some(4));
    assert_eq!(read(5).as_text().unwrap().to_string_lossy(), "1>2:2");

    let subscriber = Rc::new(RefCell::new(opened(&bytes, "Subscriber.xlsm")));
    let subscriber_id = runtime.adopt(subscriber.clone());
    let placement = calc_host_vba::Placement::in_runtime(&runtime, subscriber_id);
    let project = calc_host_vba::prepare_file_project(
        &placement, &grant(), subscriber.borrow().host(), "Subscriber.xlsm", 100_000, None,
    ).unwrap().unwrap();
    project.clone().install(&mut subscriber.borrow_mut());
    project.adopt_shared(subscriber.clone(), true);
    subscriber.borrow_mut().notify_workbook_open();
    select(10);
    assert_eq!(read(4).as_number(), Some(5.));
    subscriber.borrow_mut().set_workbook_event_handler(None);
    select(11);
    assert_eq!(read(4).as_number(), Some(5.));
}

/// `Application.AutomationSecurity` at 3: what a macro opens keeps its code and does not run it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_opens_a_workbook_with_its_macros_off() {
    use calc_doc::{SourceModule, SourceModuleKind};
    use calc_host::automation::HostRuntime;
    use std::{cell::RefCell, rc::Rc};

    let package = |code: &str| calc_doc::source_vba_package(&[SourceModule {
        name: "ThisWorkbook",
        kind: SourceModuleKind::Workbook,
        source: &format!("Private Sub Workbook_Open()\n{code}\nEnd Sub\n"),
    }]).unwrap();
    let opener = package(
        " Dim Book As Workbook\n Set Book = Workbooks.Open(\"On.xlsm\")\n Range(\"B1\").Formula = \"=A1&1\"\n \
         Application.AutomationSecurity = 3\n Set Book = Workbooks.Open(\"Off.xlsm\")\n Range(\"B1\").Formula = \"=A1&2\"\n \
         Application.AutomationSecurity = 1",
    );
    let other = package(" ThisWorkbook.Worksheets(1).Range(\"A1\").Value = \"ran\"");
    let opener = Rc::new(RefCell::new(HostSession::open(
        Arc::new(MemorySource::new(opener).named("Opener.xlsm")), &OpenPolicy::default(), HostOptions::default(),
    ).unwrap()));
    let runtime = HostRuntime::new();
    let id = runtime.adopt(opener.clone());
    calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
        max_steps: 100_000,
        backend: None,
        loader: Some(Rc::new(move |_: &str| Ok(other.clone()))),
        saver: None,
        grant: Some(grant()),
        context: Default::default(),
    });
    let project = calc_host_vba::prepare_file_project(
        &calc_host_vba::Placement::in_runtime(&runtime, id), &grant(), opener.borrow().host(), "Opener.xlsm", 100_000, None,
    ).unwrap().unwrap();
    project.clone().install(&mut opener.borrow_mut());
    project.adopt_shared(opener.clone(), true);
    opener.borrow_mut().notify_workbook_open();
    let failed = opener.borrow().workbook_event_failures();
    assert!(failed.failures.is_empty(), "{failed:?}");

    let off = runtime.active_workbook().unwrap();
    for (id, text, without) in [(off - 1, "ran1", false), (off, "2", true)] {
        let session = runtime.session_of(id).expect("an open workbook");
        full(&mut session.borrow_mut());
        let session = session.borrow();
        assert_eq!(value(&session, 1, 2).as_text().map(|text| text.to_string_lossy()), Some(text.to_owned()));
        assert!(session.host().loaded().has_vba_project());
        assert_eq!(runtime.was_opened_without_macros(id), without);
    }
}

/// `Application.Run` hands objects from one workbook to another and back, as add-ins give out theirs.
/// A title that shows a cell, in a file without the text it last saw there: a macro reads the cell, as the chart shows it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_reads_a_linked_title_without_a_saved_text() {
    use calc_host_vba::{ModuleSource, ModuleTarget, Outcome, Placement, ProcedureResult};
    use support::{RawEntry, build_zip, parse_zip, d1::part_text};
    const CHARTS: &[u8] = include_bytes!("../../calc-host/tests/fixtures/dc_6yw/charts.xlsx");
    const PART: &str = "xl/charts/chart1.xml";
    let source = r#"
Public Function Titles() As String
    Dim c As Chart: Set c = Worksheets(1).ChartObjects(1).Chart
    With c.ChartTitle
        Titles = .Formula & "|" & .Text & "|" & .Caption & "|" & .Characters.Text & "|" & .Characters.Count & "|" & .Characters(1, 2).Text & "|" & .Format.TextFrame2.TextRange.Text
    End With
End Function
Public Function Styled() As String
    Dim c As Chart: Set c = Worksheets(1).ChartObjects(1).Chart
    c.ChartTitle.Font.Bold = True
    Styled = c.HasTitle & "|" & c.ChartTitle.Text
End Function
"#;
    let xml = part_text(CHARTS, PART);
    let (start, end) = (xml.find("<c:tx>").unwrap(), xml.find("</c:tx>").unwrap() + "</c:tx>".len());
    for cache in ["", r#"<c:strCache><c:ptCount val="0"/></c:strCache>"#] {
        let linked = format!("{}<c:tx><c:strRef><c:f>Data!$H$1</c:f>{cache}</c:strRef></c:tx>{}", &xml[..start], &xml[end..]);
        let zip = parse_zip(CHARTS);
        let entries: Vec<_> = zip.entries.iter().map(|entry| {
            let payload = entry.payload(CHARTS);
            match (entry.name == PART, entry.method) {
                (true, _) => RawEntry::stored(&entry.name, linked.as_bytes()),
                (_, 0) => RawEntry::stored(&entry.name, payload),
                _ => RawEntry::deflated(&entry.name, payload, entry.size, entry.crc32),
            }
        }).collect();
        for backend in backends() {
            let mut bytes = build_zip(&entries);
            for heading in ["Sales", "Revenue"] {
                let mut book = HostSession::open(
                    Arc::new(MemorySource::new(bytes).named("Sales.xlsx")), &OpenPolicy::default(), HostOptions::default(),
                ).unwrap();
                let runtime = calc_host::automation::HostRuntime::new();
                let placement = Placement::new_book_in(&runtime);
                let module = ModuleSource { name: "Report".into(), source: source.into(), target: ModuleTarget::Standard };
                let project = calc_host_vba::prepare(&placement, book.host(), "Sales.xlsx", &[module], 100_000, Some(backend)).unwrap();
                project.clone().install(&mut book);
                let at = calc_host::value::CellKey::new(book.host().sheets()[0].id(), 1, 8).unwrap();
                assert!(book.dispatch(SkinIntent::EnterCell { at, text: heading.into() }).accepted());
                assert_eq!(book.host().charts(at.sheet()).0[0].title.as_deref(), Some(heading));
                let mut run = |name: &str| project.run_procedure(&mut book, name, &[]).outcome;
                let text = |text: String| Outcome::Success(ProcedureResult::Text(text));
                let start = &heading[..2];
                let count = heading.len();
                assert_eq!(
                    run("Report.Titles"),
                    text(format!("=Data!$H$1|{heading}|{heading}|{heading}|{count}|{start}|{heading}")),
                    "{backend:?}",
                );
                assert_eq!(run("Report.Styled"), text(format!("True|{heading}")), "{backend:?}");
                bytes = Vec::new();
                book.save_copy(&Default::default(), &mut bytes).unwrap();
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_works_with_objects_of_another_workbook() {
    use calc_doc::{SourceModule, SourceModuleKind};
    use calc_host::automation::HostRuntime;
    use std::{cell::RefCell, rc::Rc};

    let class = SourceModuleKind::Class;
    let addin = calc_doc::source_vba_package(&[
        SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: "Public Function Greets(ByVal Who As String) As String\n Greets = \"Hello \" & Who\nEnd Function\n" },
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: include_str!("fixtures/shared-objects/Addin.bas") },
        SourceModule { name: "Thing", kind: class, source: include_str!("fixtures/shared-objects/Thing.cls") },
    ]).unwrap();
    let caller = calc_doc::source_vba_package(&[
        SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: "Public Counted As Long\nPrivate Sub Workbook_Open()\n Ask\nEnd Sub\n" },
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: include_str!("fixtures/shared-objects/Caller.bas") },
        SourceModule { name: "Listener", kind: class, source: include_str!("fixtures/shared-objects/Listener.cls") },
        SourceModule { name: "Thing", kind: class, source: "Public Name As String\n" },
    ]).unwrap();
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        let addin = addin.clone();
        let session = Rc::new(RefCell::new(HostSession::open(
            Arc::new(MemorySource::new(caller.clone()).named("Caller.xlsm")), &OpenPolicy::default(), HostOptions::default(),
        ).unwrap()));
        let runtime = HostRuntime::new();
        let id = runtime.adopt(session.clone());
        calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
            max_steps: 1_000_000,
            backend: Some(backend),
            loader: Some(Rc::new(move |_: &str| Ok(addin.clone()))),
            saver: None,
            grant: Some(grant()),
            context: Default::default(),
        });
        let project = calc_host_vba::prepare_file_project(
            &calc_host_vba::Placement::in_runtime(&runtime, id), &grant(), session.borrow().host(), "Caller.xlsm", 1_000_000, Some(backend),
        ).unwrap().unwrap();
        project.clone().install(&mut session.borrow_mut());
        project.adopt_shared(session.clone(), true);
        session.borrow_mut().notify_workbook_open();
        let failed = session.borrow().workbook_event_failures();
        let session = session.borrow();
        let answers: Vec<String> = (1..)
            .map_while(|row| {
                let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, 1).unwrap();
                match session.host().model().cell(at) {
                    Some(calc_host::CellInput::Text(text)) => Some(text.text().to_string_lossy()),
                    _ => None,
                }
            })
            .collect();
        assert!(failed.failures.is_empty(), "{backend:?}: {failed:?} after {answers:#?}");
        // What makes this work is in no list of functions.
        let functions: Vec<_> = project.functions().registrations().filter(|(_, name)| name.starts_with("CalcVba")).map(|(_, name)| name.to_owned()).collect();
        assert_eq!(functions, Vec::<String>::new());
        let expected: Vec<&str> = include_str!("fixtures/shared-objects/answers.txt").lines().collect();
        assert_eq!(answers, expected, "{backend:?}");
    }
}

/// Excel has one set of regional settings for the application: a workbook a macro makes or opens,
/// and an add-in's own sheet, format and read text as the workbook that opened them does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_macro_workbook_and_an_addin_take_the_openers_regional_settings() {
    use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
    use calc_host::automation::HostRuntime;
    use std::{cell::RefCell, rc::Rc};

    for (culture, code, amount) in [("en-US", "#,##0.00", "1,234.50"), ("de-DE", "#.##0,00", "1.234,50")] {
        let text = format!("=TEXT(1234.5,\"{code}\")");
        let number = format!("=VALUE(\"{amount}\")");
        let quoted = |formula: &str| formula.replace('"', "\"\"");
        let fill = format!(
            "Private Sub Fill(ByVal Sheet As Worksheet)\n Sheet.Range(\"A1\").Formula = \"{}\"\n \
             Sheet.Range(\"A2\").Formula = \"{}\"\nEnd Sub\n",
            quoted(&text), quoted(&number),
        );
        let package = |open: &str| calc_doc::source_vba_package(&[SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: &format!("Private Sub Workbook_Open()\n{open}\nEnd Sub\n{fill}"),
        }]).unwrap();
        let macros = package(
            " Fill Workbooks.Add.Worksheets(1)\n Fill Workbooks.Open(\"Data.xlsx\").Worksheets(1)",
        );
        let addin = package(" Fill ThisWorkbook.Worksheets(1)");
        let source = calc_doc::open(Arc::new(MemorySource::new(addin)), &OpenPolicy::default()).unwrap();
        let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
        let mut addin = Vec::new();
        calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut addin).unwrap();

        let locale = calc_host::FormatProfile::for_culture(culture);
        let opener = Rc::new(RefCell::new(HostSession::open(
            Arc::new(MemorySource::new(macros).named("Opener.xlsm")),
            &OpenPolicy::default(),
            HostOptions { locale, time_leading_zero: true, ..HostOptions::default() },
        ).unwrap()));
        let runtime = HostRuntime::new();
        let opener_id = runtime.adopt(opener.clone());
        calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
            max_steps: 100_000,
            backend: None,
            loader: Some(Rc::new(|_: &str| Ok(calc_host::blank_package()))),
            saver: None,
            grant: None,
            context: Default::default(),
        });
        let project = calc_host_vba::prepare_file_project(
            &calc_host_vba::Placement::in_runtime(&runtime, opener_id), &grant(),
            opener.borrow().host(), "Opener.xlsm", 100_000, None,
        ).unwrap().unwrap();
        project.clone().install(&mut opener.borrow_mut());
        project.adopt_shared(opener.clone(), true);

        // The opener's own answers are what each of the others has to give.
        enter(&mut opener.borrow_mut(), 1, 1, &text);
        enter(&mut opener.borrow_mut(), 2, 1, &number);
        full(&mut opener.borrow_mut());
        opener.borrow_mut().notify_workbook_open();
        assert!(opener.borrow().workbook_event_failures().failures.is_empty(),
            "{culture}: {:?}", opener.borrow().workbook_event_failures());
        let made = runtime.active_workbook().unwrap();
        let addin = calc_host_vba::VbaAddin::prepare(
            &calc_host_vba::Placement::new_book_in(&runtime), "Tools.xlam", "Tools.xlam", addin, &grant(), 100_000,
        ).unwrap();
        assert_eq!(addin.install(false), Vec::<String>::new(), "{culture}");
        let addin_id = addin.editing_project().unwrap().0;
        for (what, id) in [("opener", opener_id), ("made", made - 1), ("opened", made), ("add-in", addin_id)] {
            let session = runtime.session_of(id).unwrap_or_else(|| panic!("{culture}: {what}"));
            full(&mut session.borrow_mut());
            let session = session.borrow();
            assert_eq!(value(&session, 1, 1).as_text().map(|t| t.to_string_lossy()), Some(amount.to_owned()), "{culture}: {what}");
            assert_eq!(value(&session, 2, 1).as_number(), Some(1234.5), "{culture}: {what}");
            assert!(session.host().options().time_leading_zero, "{culture}: {what}");
        }
    }
}

fn backends() -> Vec<calc_vba::Backend> {
    let mut backends = vec![calc_vba::Backend::Interpreter];
    #[cfg(not(target_arch = "wasm32"))]
    backends.push(calc_vba::Backend::Jit);
    backends
}

fn enter(session: &mut HostSession, row: u32, column: u32, text: &str) {
    let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
    // The Edit path leaves a formula uncalculated under Manual calculation, as a pasted formula is in Excel;
    // EnterCell calculates it (dc-hpng4), which would add a recalculation these tests count.
    let edits = session.prepare_cell_entry(at, text).unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
}

fn full(session: &mut HostSession) {
    assert!(
        session
            .dispatch(SkinIntent::Calculate {
                scope: calc_host::CalcScope::Workbook,
                selection: calc_host::EvalSelection::ForceAll,
            })
            .accepted()
    );
    drain(session);
}

fn drain(session: &mut HostSession) {
    for _ in 0..1000 {
        if !session.has_pending_calculation() {
            return;
        }
        let progress = session.advance_calculation();
        assert!(
            !matches!(
                progress,
                calc_host::HostProgress::Failed(_) | calc_host::HostProgress::Waiting { .. }
            ),
            "{progress:?}"
        );
    }
    panic!("file project did not complete");
}

fn value(session: &HostSession, row: u32, column: u32) -> calc_value::CalcValue {
    let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
    let page = calc_host::project(
        session.host(),
        &calc_host::ProjectionRequest { cells: vec![at] },
    )
    .unwrap();
    match page.cells()[0].value() {
        calc_host::ProjectedValue::Calculated { value, .. } => value.clone(),
        other => panic!("expected an engine calculation at {at:?}: {other:?}"),
    }
}

struct CallerOnlyContext(calc_value::CellKey);
impl calc_func::UserFunctionContext for CallerOnlyContext {
    fn caller(&self) -> Option<calc_value::CellKey> {
        Some(self.0)
    }
    fn reference_qualifier(&mut self, _: calc_value::SheetId) -> Result<String, String> {
        Ok("'[probe.xlsm]S'".into())
    }
    fn refuse(&mut self, reason: &'static str) -> String {
        panic!("an ordinary fresh-project source error needs no host capability: {reason}");
    }
    fn values_of(
        &mut self,
        _: &calc_value::ReferenceLike,
    ) -> Result<calc_value::CalcValue, String> {
        panic!("the original source must fail before a formula value read");
    }
    fn worksheet_function(
        &mut self,
        _: &str,
        _: &[calc_value::CalcValue],
    ) -> Result<calc_value::CalcValue, String> {
        panic!("the original source makes no worksheet callback before its error");
    }
}

fn opened(bytes: &[u8], name: &str) -> HostSession {
    HostSession::open(
        Arc::new(MemorySource::new(bytes.to_vec()).named(name)),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_view_locked_project_runs_and_its_source_stays_locked() {
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: "Public Sub Probe()\n ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = 17\nEnd Sub\n",
    }])
    .unwrap();
    // MS-OVBA 2.3.1.15 and 2.4.3.2, the published seed and key with fUserProtected set.
    let locked = vba_project::replace_project_declaration(
        &bytes,
        "VersionCompatible32=\"393222000\"",
        "VersionCompatible32=\"393222000\"\r\nCMG=\"0705D8E3D8EDDBF1DBF1DAF2DAF2\"",
    );
    let source_is_locked = |session: &HostSession| {
        matches!(
            calc_host_vba::file_module_source(session.host(), "Module1"),
            Err(calc_host_vba::FileProjectError::Project(reason)) if reason.contains("locked VBA project")
        )
    };
    let name = "view-locked.xlsm";
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let mut session = opened(&locked, name);
        assert!(source_is_locked(&session));
        let placement = calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 100_000, Some(backend))
            .unwrap()
            .unwrap();
        let run = project.run_procedure(&mut session, "Module1.Probe", &[]);
        assert_eq!(run.outcome, calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Empty));
        let at = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 1).unwrap();
        assert!(matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(number)) if number.get() == 17.0));
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        assert!(source_is_locked(&opened(&saved, name)));
    }
}

/// Excel compiles the called procedure before executing its body. A missing member
/// in another procedure does not prevent an independent public macro from running.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_file_admits_an_unrelated_procedure_beside_a_missing_member() {
    let source = r#"
Option Explicit
Public Sub Independent()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = 17
End Sub

Public Sub MissingMember()
    Dim ws As Excel.Worksheet
    Set ws = ThisWorkbook.Worksheets(1)
    ws.Range("B1").Value2 = 99
    ws.LaneMissingMember
End Sub
"#;
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source,
    }])
    .unwrap();
    let name = "deferred-missing-member.xlsm";
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(
            &placement, &grant, &mut session, name, 100_000, Some(backend),
        )
        .unwrap()
        .unwrap();
        let failed = project.run_procedure(&mut session, "Module1.MissingMember", &[]);
        assert!(
            matches!(&failed.outcome, calc_host_vba::Outcome::Failed(why)
                if why.contains("Method or data member not found") && why.contains("LaneMissingMember")),
            "{backend:?}: {:?}", failed.outcome
        );
        let ran = project.run_procedure(&mut session, "Module1.Independent", &[]);
        assert_eq!(ran.outcome, calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Empty));
        assert!(ran.denials.is_empty());
        let state = session.host().model();
        let sheet = state.sheets()[0].id();
        let ran_cell = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        let failed_cell = calc_value::CellKey::new(sheet, 1, 2).unwrap();
        assert!(matches!(state.cell(ran_cell), Some(calc_host::CellInput::Number(n)) if n.get() == 17.0));
        assert!(state.cell(failed_cell).is_none());
    }
}

/// A module edit the debug host hands over (dc-lgrtp) is the project the host reads at once and
/// what an XML or a binary save writes into the project part, with the module's attributes where
/// Excel wrote them; Undo of a workbook edit leaves it, and the reopened workbook runs it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_module_edit_taken_from_the_debugger_is_saved_in_the_workbooks_project() {
    let binary = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb");
    for (source, format) in [
        (LOCAL, calc_host::SaveFormat::Xml),
        (binary.as_slice(), calc_host::SaveFormat::Xlsb),
    ] {
        // Opened under one name, as above: B1:B4 call MyFunc through it.
        let name = "local.xlsm";
        let module = |session: &HostSession| {
            calc_host_vba::file_module_source(session.host(), "Module1")
                .unwrap()
                .expect("Module1")
        };
        let mut session = opened(source, name);
        let before = module(&session);
        assert!(
            before.contains("Attribute MyFunc.VB_Description"),
            "{format:?}: {before}"
        );
        let expected = before.replace("MyFunc = x + 100\r\n", "MyFunc = x + 150\r\n");
        assert_ne!(expected, before, "{format:?}");
        // The edited code as the VBE shows it.
        let code: String = expected
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("Attribute "))
            .collect();
        enter(&mut session, 60, 1, "5");
        calc_host_vba::take_debugger_edit(&mut session, "Module1", &code).unwrap();
        assert_eq!(module(&session), expected, "{format:?}");
        assert!(session.dispatch(SkinIntent::Undo).accepted());
        assert_eq!(
            module(&session),
            expected,
            "{format:?}: Undo leaves the project"
        );
        let mut saved = Vec::new();
        session
            .save(
                &calc_host::SavePolicy {
                    format,
                    ..Default::default()
                },
                &mut saved,
            )
            .unwrap();
        let mut reopened = opened(&saved, name);
        assert_eq!(module(&reopened), expected, "{format:?}");
        reopened.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        reopened.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(
            &calc_host_vba::Placement::thread_default(),
            &grant(),
            &mut reopened,
            name,
            100_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        full(&mut reopened);
        for row in [1, 2, 3, 4] {
            assert_eq!(
                value(&reopened, row, 2).as_number(),
                Some(152.0),
                "{format:?} B{row}"
            );
        }
    }
}

/// Excel's retained local workbook fixture calls MyFunc through its own workbook index.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn local_workbook_qualified_formulas_use_the_installed_vba_project() {
    for bytes in [
        LOCAL,
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb").as_slice(),
    ] {
        let mut session = opened(bytes, "local.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            "local.xlsm",
            100_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
        full(&mut session);
        for row in [1, 2, 3, 4] {
            assert_eq!(value(&session, row, 2).as_number(), Some(102.0), "B{row}");
        }
    }
}

/// Excel's fresh reopen of a measured book (`excel-observations.json`, scenario `scenario`): each
/// B cell's text as Excel showed an error, or its number, in row order (None for an empty cell).
fn excel_reopen(scenario: &str) -> Vec<Option<String>> {
    const OBSERVED: &str = concat!(
        include_str!("../../calc-doc/tests/fixtures/vba_udf_names/excel-observations.json"),
        include_str!("../../calc-doc/tests/fixtures/vba_udf_names/extra-observations.json"),
    );
    let start = OBSERVED
        .find(&format!("\"scenario\": \"{scenario}\""))
        .expect("the scenario");
    let block = &OBSERVED[start..];
    let block = &block[..block[1..].find("\"scenario\"").map_or(block.len(), |end| end + 1)];
    let field = |entry: &str, name: &str| -> Option<String> {
        let at = entry.find(&format!("\"{name}\": "))? + name.len() + 4;
        let rest = &entry[at..];
        let end = rest.find([',', '\n']).unwrap_or(rest.len());
        Some(rest[..end].trim().trim_matches('"').to_owned())
    };
    block
        .split("\"cell\": ")
        .skip(1)
        .map(|entry| {
            let text = field(entry, "text")?;
            if text.is_empty() {
                None
            } else if text.starts_with('#') {
                Some(text)
            } else {
                field(entry, "value")
            }
        })
        .collect()
}

/// The B cells of a session, as [`excel_reopen`] gives Excel's: an error's text, a number's
/// shortest decimal, a refusal as `refused`.
fn b_cells(session: &HostSession, rows: usize) -> Vec<Option<String>> {
    (1..=rows as u32)
        .map(|row| {
            let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), row, 2).unwrap();
            let page = calc_host::project(
                session.host(),
                &calc_host::ProjectionRequest { cells: vec![at] },
            )
            .unwrap();
            match page.cells()[0].value() {
                calc_host::ProjectedValue::Calculated { value, .. } => Some(
                    match (value.as_number(), value.as_error()) {
                        (Some(n), _) => format!("{n:?}"),
                        (_, Some(code)) => code.excel_spelling().to_owned(),
                        _ => format!("{value:?}"),
                    },
                ),
                calc_host::ProjectedValue::Empty => None,
                calc_host::ProjectedValue::NotModeled { .. } => Some("refused".to_owned()),
                other => Some(format!("{other:?}")),
            }
        })
        .collect()
}

/// Excel's fresh reopen of the measured local books (VBA_UDF_NAMES_IN_FILES.md sections 1 and 3),
/// cell by cell: a forced user-function call saved in XML (`_xludf.SUM(2)`, `_xludf.ACOT(2)`)
/// runs the VBA procedure (202, 302), never the built-in; with no VBA it is #NAME?; the binary
/// book's literal `_xludf.` names (typed, not procedures) bind nothing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn local_books_calculate_as_excel_reopened_them() {
    let mut all = Vec::new();
    // (book bytes, the name it is opened under, Excel's scenario, whether it has VBA, label)
    for (bytes, name, scenario, vba, label) in [
        (LOCAL, "local.xlsm", "fresh-reopen-local.xlsm", true, "local.xlsm"),
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb").as_slice(),
            "local.xlsb",
            "fresh-reopen-local.xlsb",
            true,
            "local.xlsb",
        ),
        // Excel's binary save of local.xlsm: its `_xludf.SUM` and `_xludf.ACOT` are VBA
        // procedure names (flags 0x0e), 202 and 302.
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/loaded-xml.xlsb").as_slice(),
            "local.xlsm",
            "xml-to-binary",
            true,
            "loaded-xml.xlsb",
        ),
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/stripped.xlsx").as_slice(),
            "stripped.xlsx",
            "fresh-reopen-stripped.xlsx",
            false,
            "stripped.xlsx",
        ),
    ] {
        let mut session = opened(bytes, name);
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        if vba {
            calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(),
                &grant(),
                &mut session,
                name,
                100_000,
                Some(calc_vba::Backend::Interpreter),
            )
            .unwrap();
        }
        full(&mut session);
        let excel = excel_reopen(scenario);
        let ours = b_cells(&session, excel.len());
        let differ: Vec<String> = excel
            .iter()
            .zip(&ours)
            .enumerate()
            .filter(|(_, (want, got))| {
                want != got
                    && !matches!((want, got), (Some(w), Some(g))
                        if w.parse::<f64>().ok().is_some_and(|w| g.parse::<f64>() == Ok(w)))
            })
            .map(|(row, (want, got))| format!("B{}: excel {want:?} ours {got:?}", row + 1))
            .collect();
        eprintln!("{label}: {} of {} B cells as Excel", excel.len() - differ.len(), excel.len());
        all.extend(differ.into_iter().map(|row| format!("{label} {row}")));
    }
    // Every B cell of the four books as Excel showed it (dc-ahd1e: unknown calls in a book whose
    // own VBA project is loaded are #NAME?, not refusals).
    assert_eq!(all, Vec::<String>::new());
}

/// A typed `=_xludf.SUM(2)` is a literal name, not the VBA procedure SUM: Excel shows it as typed
/// and gives #NAME? (local.xlsm B10 as entered), and its XML save writes `_xludf.SUM(2)`, which
/// the reopened book runs as VBA SUM, 202 (VBA_UDF_NAMES_IN_FILES.md section 3; ww4's XML resave
/// of the binary literal). DNA Calc keeps the call unbound (#NAME?), shows it as typed, and saves
/// it as Excel does.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_typed_forced_call_is_a_literal_name_until_saved_and_reopened() {
    let activate = |session: &mut HostSession| {
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(),
            &grant(),
            session,
            "local.xlsm",
            100_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap();
    };
    let formula = |session: &HostSession, at| match session.host().model().cell(at) {
        Some(calc_host::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
        other => panic!("{other:?}"),
    };
    let mut session = opened(LOCAL, "local.xlsm");
    activate(&mut session);
    let c1 = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 1, 3).unwrap();
    let edits = session.prepare_cell_entry(c1, "=_xludf.SUM(2)").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    full(&mut session);
    assert_eq!(formula(&session, c1), "_xludf._xludf.SUM(2)");
    // Excel: #NAME? (the book's own project is loaded, so the literal name is no function).
    assert_eq!(
        value(&session, 1, 3).as_error(),
        Some(calc_value::WorksheetErrorCode::Name)
    );
    let mut saved = Vec::new();
    session
        .save(&calc_host::SavePolicy::default(), &mut saved)
        .unwrap();
    let mut reopened = opened(&saved, "local.xlsm");
    activate(&mut reopened);
    full(&mut reopened);
    assert_eq!(formula(&reopened, c1), "_xludf.SUM(2)");
    assert_eq!(value(&reopened, 1, 3).as_number(), Some(202.0));
}

/// Excel's XML save of local.xlsb writes its literal `_xludf.` names (typed, BrtName flags 0) as
/// `_xludf.SUM(2)`, and the reopened book runs VBA SUM and ACOT, 202 and 302 (ww4,
/// research/xlsb-udf-retry: "#NAME? on binary reopen, then 202/302 after XML resave"). DNA Calc's
/// save of the converted book writes them the same way.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_binary_literal_name_saves_as_excel_saves_it() {
    let mut session = opened(
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb").as_slice(),
        "local.xlsb",
    );
    let at = |s: &HostSession, row| {
        calc_host::value::CellKey::new(s.host().sheets()[0].id(), row, 2).unwrap()
    };
    let formula = |s: &HostSession, row| match s.host().model().cell(at(s, row)) {
        Some(calc_host::CellInput::Formula(formula)) => formula.text().to_string_lossy(),
        other => panic!("{other:?}"),
    };
    assert_eq!(formula(&session, 10), "_xludf._xludf.SUM(2)");
    let mut saved = Vec::new();
    session
        .save(&calc_host::SavePolicy::default(), &mut saved)
        .unwrap();
    let mut reopened = opened(&saved, "local.xlsm");
    for (row, text) in [(6, "_xludf.NotThere(2)"), (10, "_xludf.SUM(2)"), (14, "_xludf.ACOT(2)")] {
        assert_eq!(formula(&reopened, row), text);
    }
    reopened.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
    reopened.set_workbook_events_enabled(false);
    calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(),
        &grant(),
        &mut reopened,
        "local.xlsm",
        100_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    full(&mut reopened);
    assert_eq!(value(&reopened, 10, 2).as_number(), Some(202.0));
    assert_eq!(value(&reopened, 14, 2).as_number(), Some(302.0));
}

/// dc-snz.14: an edited .xlsb saves as .xlsb. Replacing the label in A1 with a number, clearing A2
/// and adding C1 and A40 rewrites only the first worksheet part: those records (new ones in
/// column and row order) and the cached results of its formulas, written
/// from DNA Calc's VBA results; every formula keeps its parsed tokens (VBA calls through
/// PtgName, the literal `_xludf.` names), and every other part keeps its bytes. A formula edit is
/// still refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_edited_binary_book_saves_as_binary_keeping_its_vba_call_tokens() {
    const SOURCE: &[u8] = include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb");
    let mut session = opened(SOURCE, "local.xlsb");
    session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
    session.set_workbook_events_enabled(false);
    calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(),
        &grant(),
        &mut session,
        "local.xlsb",
        100_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let at = |row, column| calc_host::value::CellKey::new(sheet, row, column).unwrap();
    let edits = session.prepare_cell_entry(at(1, 1), "42").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    // A2's label cleared: written as a blank record.
    let clear = vec![calc_host::CellEdit::Clear {
        area: calc_value::GridArea::cell(at(2, 1)),
    }];
    assert!(session.dispatch(SkinIntent::Edit { edits: clear }).accepted());
    // New constants: C1 beside row 1's cells, and A40 in a row of its own.
    for (row, column, text) in [(1, 3, "new"), (40, 1, "7")] {
        let edits = session.prepare_cell_entry(at(row, column), text).unwrap();
        assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    }
    full(&mut session);
    let binary = calc_host::SavePolicy {
        format: calc_host::SaveFormat::Xlsb,
        ..Default::default()
    };
    let mut saved = Vec::new();
    let receipt = session.save(&binary, &mut saved).unwrap();
    // For Excel to open on Windows (RUN-ON-WINDOWS, dc-snz.14).
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(path) = std::env::var("DNACALC_SNZ14_SAVED") {
        std::fs::write(path, &saved).unwrap();
    }
    // Every formula has DNA Calc's result (none refused), so the workbook part is not asked
    // to calculate on open.
    assert_eq!(
        (receipt.values_written, receipt.values_left_to_excel),
        (33, 0),
        "{receipt:?}"
    );

    let (before, after) = (support::parse_zip(SOURCE), support::parse_zip(&saved));
    let names = |zip: &support::Zip| zip.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    // The sheet's binary index (row offsets the rewritten part no longer keeps) is left out,
    // with its relationship and content type.
    let index = "xl/worksheets/binaryIndex1.bin";
    let mut kept = names(&before);
    kept.retain(|name| name != index);
    assert_eq!(kept, names(&after));
    let rewritten = [
        "xl/worksheets/sheet1.bin",
        "xl/worksheets/_rels/sheet1.bin.rels",
        "[Content_Types].xml",
    ];
    for name in &kept {
        let same = before.entry(name).payload(SOURCE) == after.entry(name).payload(&saved);
        assert_eq!(same, !rewritten.contains(&name.as_str()), "{name}");
    }
    let text = |name: &str| {
        let entry = after.entry(name);
        let payload = entry.payload(&saved);
        String::from_utf8(if entry.method == 8 {
            miniz_oxide::inflate::decompress_to_vec(payload).unwrap()
        } else {
            payload.to_vec()
        })
        .unwrap()
    };
    assert!(!text("xl/worksheets/_rels/sheet1.bin.rels").contains("xlBinaryIndex"));
    let types = text("[Content_Types].xml");
    assert!(!types.contains("binaryIndex1.bin") && types.contains("calcChain.bin"), "{types}");
    let reopened = opened(&saved, "local.xlsb");
    let model = |s: &HostSession, key| s.host().model().cell(key).cloned();
    assert_eq!(
        model(&reopened, at(1, 1)),
        Some(calc_host::CellInput::Number(
            calc_host::FiniteNumber::new(42.0).unwrap()
        ))
    );
    assert_eq!(model(&reopened, at(2, 1)), None);
    assert_eq!(model(&reopened, at(1, 3)), model(&session, at(1, 3)));
    assert_eq!(
        model(&reopened, at(40, 1)),
        Some(calc_host::CellInput::Number(
            calc_host::FiniteNumber::new(7.0).unwrap()
        ))
    );
    let source = opened(SOURCE, "local.xlsb");
    let project = |s: &HostSession, key| {
        calc_host::project(s.host(), &calc_host::ProjectionRequest { cells: vec![key] })
            .unwrap()
            .cells()[0]
            .value()
            .clone()
    };
    for row in 1..=36 {
        assert_eq!(model(&reopened, at(row, 2)), model(&source, at(row, 2)), "B{row}");
        // The file now caches what DNA Calc calculated (B1 MyFunc(2) 102; refusals keep none).
        if let calc_host::ProjectedValue::Calculated { value, .. } = project(&session, at(row, 2)) {
            let cached = match project(&reopened, at(row, 2)) {
                calc_host::ProjectedValue::FileCached(cache) => cache.value().clone(),
                other => panic!("B{row}: {other:?}"),
            };
            assert_eq!(cached.to_value(), value, "B{row}");
        }
    }

    // A formula entered over a constant is written with the tokens Excel writes for it and DNA
    // Calc's result (calc-doc's encoder, dc-snz.14).
    let edits = session.prepare_cell_entry(at(1, 3), "=1+1").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    full(&mut session);
    let mut saved = Vec::new();
    session.save(&binary, &mut saved).unwrap();
    let reopened = opened(&saved, "local.xlsb");
    match model(&reopened, at(1, 3)) {
        Some(calc_host::CellInput::Formula(held)) => {
            assert_eq!(held.rendered().to_string_lossy(), "1+1")
        }
        other => panic!("C1: {other:?}"),
    }
    match project(&reopened, at(1, 3)) {
        calc_host::ProjectedValue::FileCached(cache) => {
            assert_eq!(cache.value().to_value(), calc_value::CalcValue::number(2.0))
        }
        other => panic!("C1: {other:?}"),
    }
    // An entered VBA call is written as Excel stores one: a single-cell array formula calling
    // the function's name record (local.xlsb B1: BrtCellMeta 1, BrtFmlaNum with PtgExp,
    // BrtArrFmla with PtgName to MyFunc and PtgFuncVar 255, the form of B1's own call copied),
    // its cached value DNA Calc's: MyFunc(3) = 103.
    let edits = session.prepare_cell_entry(at(1, 4), "=MyFunc(3)").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    full(&mut session);
    let mut saved = Vec::new();
    session.save(&binary, &mut saved).unwrap();
    let reopened = opened(&saved, "local.xlsb");
    match model(&reopened, at(1, 4)) {
        Some(calc_host::CellInput::Formula(held)) => {
            assert_eq!(held.rendered().to_string_lossy(), "MyFunc(3)")
        }
        other => panic!("D1: {other:?}"),
    }
    match project(&reopened, at(1, 4)) {
        calc_host::ProjectedValue::FileCached(cache) => {
            assert_eq!(cache.value().to_value(), calc_value::CalcValue::number(103.0))
        }
        other => panic!("D1: {other:?}"),
    }
    // An existing call re-entered (B1 =MyFunc(2) -> =MyFunc(5)) keeps its cell metadata; its
    // formula record takes the new result and its BrtArrFmla the new tokens.
    let edits = session.prepare_cell_entry(at(1, 2), "=MyFunc(5)").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    full(&mut session);
    let mut saved = Vec::new();
    session.save(&binary, &mut saved).unwrap();
    let reopened = opened(&saved, "local.xlsb");
    match model(&reopened, at(1, 2)) {
        Some(calc_host::CellInput::Formula(held)) => {
            assert_eq!(held.rendered().to_string_lossy(), "MyFunc(5)")
        }
        other => panic!("B1: {other:?}"),
    }
    match project(&reopened, at(1, 2)) {
        calc_host::ProjectedValue::FileCached(cache) => {
            assert_eq!(cache.value().to_value(), calc_value::CalcValue::number(105.0))
        }
        other => panic!("B1: {other:?}"),
    }
    // A call overwritten by a constant (B2) and one cleared (B3): the cell's metadata record and
    // its BrtArrFmla go, a constant record and a blank one stand in their place.
    let edits = session.prepare_cell_entry(at(2, 2), "9").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    let clear = vec![calc_host::CellEdit::Clear {
        area: calc_value::GridArea::cell(at(3, 2)),
    }];
    assert!(session.dispatch(SkinIntent::Edit { edits: clear }).accepted());
    full(&mut session);
    let mut saved = Vec::new();
    session.save(&binary, &mut saved).unwrap();
    let reopened = opened(&saved, "local.xlsb");
    assert_eq!(
        model(&reopened, at(2, 2)),
        Some(calc_host::CellInput::Number(calc_host::FiniteNumber::new(9.0).unwrap()))
    );
    assert_eq!(model(&reopened, at(3, 2)), None);
    // A call with a reference argument is beyond this writer: no Excel file showed its class.
    let edits = session.prepare_cell_entry(at(1, 5), "=MyFunc(A1)").unwrap();
    assert!(session.dispatch(SkinIntent::Edit { edits }).accepted());
    full(&mut session);
    let refused = session.save(&binary, &mut Vec::new()).unwrap_err();
    assert!(format!("{refused:?}").contains("BinaryChangesNotModelled"), "{refused:?}");
}

/// An already admitted provider can be bound under the consumer's retained link target.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linked_workbook_qualified_formulas_use_exact_provider_registrations() {
    let provider = opened(
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/provider.xlsm"),
        "provider.xlsm",
    );
    let project = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
        &grant(),
        provider.host(),
        "provider.xlsm",
        100_000,
        Some(calc_vba::Backend::Interpreter),
        false,
    )
    .unwrap()
    .unwrap();
    let exports = project.functions();
    for bytes in [
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/consumer.xlsx").as_slice(),
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/consumer.xlsb").as_slice(),
    ] {
        let mut consumer = opened(bytes, "consumer.xlsx");
        consumer.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let path = consumer
            .host()
            .model()
            .definitions()
            .external_book(1)
            .unwrap()
            .absolute_target
            .as_deref()
            .unwrap();
        let mut registry = calc_host::CallableTable::new();
        for procedure in ["OtherFunc", "Module1.OtherFunc", "HiddenOther", "PrivateOther"] {
            let function = exports.resolve(exports.bind(None, procedure).unwrap()).unwrap();
            registry
                .register_for(Some(path), procedure, function.clone())
                .unwrap();
        }
        consumer.set_user_functions(registry);
        full(&mut consumer);
        for (row, expected) in [(1, 2002.0), (2, 2002.0), (4, 2102.0), (5, 2202.0)] {
            assert_eq!(value(&consumer, row, 2).as_number(), Some(expected), "B{row}");
        }
    }
}

/// The route a desktop host takes: each open providing file publishes its functions under the
/// path it was opened from ([`calc_host::CallableTable::add_provided_by`]), and the consumer's
/// links (`file:///C:\...\provider.xlsm`, `...\probe.xlam`) bind them when they name that file.
/// Excel (VBA_UDF_NAMES_IN_FILES.md section 2): B1/B2/B4/B5 2002/2002/2102/2202 and B6:B8 3002
/// with both providers open where the links say; unqualified B3 #NAME?; the add-in calls #NAME?
/// with probe.xlam loaded from a moved folder. DNA Calc binds nothing there: the calls stay a
/// typed refusal, since it cannot yet tell an absent provider from one it does not publish.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn linked_workbook_qualified_formulas_bind_providers_published_under_their_open_paths() {
    let exports = |bytes: &[u8], name: &str| {
        let provider = opened(bytes, name);
        calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(),
            &grant(),
            provider.host(),
            name,
            100_000,
            Some(calc_vba::Backend::Interpreter),
            false,
        )
        .unwrap()
        .unwrap()
        .functions()
    };
    let workbook = exports(
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/provider.xlsm"),
        "provider.xlsm",
    );
    // An add-in is read as the desktop's add-in host reads one (`AddinHost::load_vba_addin`).
    let file = calc_host::read_vba_file(
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/probe.xlam").to_vec(),
    )
    .unwrap()
    .unwrap();
    let addin = calc_vba::events::load_office_project(
        &Default::default(),
        &calc_vba::read_office_project(&file.project).unwrap(),
        "probe.xlam",
        100_000,
        Some(calc_vba::Backend::Interpreter),
        calc_vba::Profile::Full,
    )
    .unwrap()
    .project
    .functions();
    let folder = r"C:\Work\DnaCalc\DnaCalc-cdoc\crates\calc-doc\tests\fixtures\vba_udf_names";
    let name = || Some(calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Name));
    let number = |n: f64| Some(calc_value::CalcValue::number(n));
    for bytes in [
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/consumer.xlsx").as_slice(),
        include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/consumer.xlsb").as_slice(),
    ] {
        for (addin_folder, addin_calls) in [
            (folder.to_owned(), number(3002.0)),
            (format!(r"{folder}\moved"), None),
        ] {
            let mut consumer = opened(bytes, "consumer.xlsx");
            consumer.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
            let mut registry = calc_host::CallableTable::new();
            registry
                .add_provided_by(&format!(r"{folder}\provider.xlsm"), &workbook)
                .unwrap();
            registry
                .add_provided_by(&format!(r"{addin_folder}\probe.xlam"), &addin)
                .unwrap();
            consumer.set_user_functions(registry);
            full(&mut consumer);
            // A calculated number or error; None for a refusal.
            let got: Vec<_> = (1..=8)
                .map(|row| {
                    let at = calc_host::value::CellKey::new(consumer.host().sheets()[0].id(), row, 2)
                        .unwrap();
                    let page = calc_host::project(
                        consumer.host(),
                        &calc_host::ProjectionRequest { cells: vec![at] },
                    )
                    .unwrap();
                    match page.cells()[0].value() {
                        calc_host::ProjectedValue::Calculated { value, .. } => Some(value.clone()),
                        calc_host::ProjectedValue::NotModeled { .. } => None,
                        other => panic!("B{row}: {other:?}"),
                    }
                })
                .collect();
            let want = vec![
                number(2002.0),
                number(2002.0),
                name(),
                number(2102.0),
                number(2202.0),
                addin_calls.clone(),
                addin_calls.clone(),
                addin_calls,
            ];
            assert_eq!(got, want, "add-in loaded from {addin_folder}");
        }
    }
}

const UDF_FOLDER: &str = r"C:\Work\DnaCalc\DnaCalc-cdoc\crates\calc-doc\tests\fixtures\vba_udf_names";

fn load_udf_book(path: &str) -> Result<Vec<u8>, String> {
    match path.strip_prefix(UDF_FOLDER).unwrap_or("") {
        r"\consumer.xlsx" => Ok(include_bytes!(
            "../../calc-doc/tests/fixtures/vba_udf_names/consumer.xlsx"
        )
        .to_vec()),
        r"\provider.xlsm" => Ok(include_bytes!(
            "../../calc-doc/tests/fixtures/vba_udf_names/provider.xlsm"
        )
        .to_vec()),
        _ => Err(format!("missing {path}")),
    }
}

/// The product route of a provider workbook (dc-snz.9): a macro opens consumer.xlsx, and later
/// provider.xlsm, with `Workbooks.Open` from the folder the consumer's links name, and closes the
/// provider again; between the macros the consumer is calculated in full, as F9 does. Excel
/// (VBA_UDF_NAMES_IN_FILES.md section 2, reopen table): with neither provider open every
/// qualified call is #NAME?; with only the original workbook open only its calls work
/// (B1/B2/B4/B5 2002/2002/2102/2202; the add-in's B6:B8 and the unqualified B3 #NAME?).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_provider_workbook_opened_beside_its_consumer_supplies_its_qualified_calls() {
    use std::rc::Rc;
    let driver_source = format!(
        r#"
Public Sub OpenConsumer()
 Workbooks.Open "{UDF_FOLDER}\consumer.xlsx", 0
End Sub

Public Sub OpenProvider()
 Workbooks.Open "{UDF_FOLDER}\provider.xlsm", 0
End Sub

Public Sub CloseProvider()
 Workbooks("provider.xlsm").Close False
End Sub
"#
    );
    let mut driver_session = opened(LOCAL, "Driver.xlsm");
    let driver = calc_host_vba::prepare(
        &calc_host_vba::Placement::thread_default(),
        driver_session.host(),
        "Driver.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Driver".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: driver_source,
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: Some(Rc::new(load_udf_book)),
        saver: None,
        grant: Some(grant()),
    });
    let mut run = |procedure: &str| {
        let record = driver.run_procedure(&mut driver_session, procedure, &[]);
        assert!(
            matches!(record.outcome, calc_host_vba::Outcome::Success(_)),
            "{procedure}: {:?}",
            record.outcome
        );
    };
    let runtime = calc_host::automation::HostRuntime::thread_default();
    // The consumer's B1:B8 after a full calculation: a calculated value, or None for a refusal.
    let calculated = || {
        let id = {
            let domain = runtime.calculation_domain();
            domain
                .workbook_ids()
                .find(|id| domain.session(*id).unwrap().file_full_name().ends_with("consumer.xlsx"))
                .expect("consumer.xlsx is open")
        };
        let session = runtime.session_of(id.get()).unwrap();
        let mut consumer = session.borrow_mut();
        full(&mut consumer);
        (1..=8)
            .map(|row| {
                let at = calc_host::value::CellKey::new(consumer.host().sheets()[0].id(), row, 2).unwrap();
                let page = calc_host::project(
                    consumer.host(),
                    &calc_host::ProjectionRequest { cells: vec![at] },
                )
                .unwrap();
                match page.cells()[0].value() {
                    calc_host::ProjectedValue::Calculated { value, .. } => Some(value.clone()),
                    calc_host::ProjectedValue::NotModeled { .. } => None,
                    other => panic!("B{row}: {other:?}"),
                }
            })
            .collect::<Vec<_>>()
    };
    let name = || Some(calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Name));
    let number = |n: f64| Some(calc_value::CalcValue::number(n));
    let absent = vec![name(); 8];
    run("Driver.OpenConsumer");
    assert_eq!(calculated(), absent, "neither provider open");
    run("Driver.OpenProvider");
    let open = vec![number(2002.0), number(2002.0), name(), number(2102.0), number(2202.0), name(), name(), name()];
    assert_eq!(calculated(), open, "provider.xlsm open where the links name it");
    run("Driver.CloseProvider");
    assert_eq!(calculated(), absent, "provider.xlsm closed");
    calc_host::automation::set_book_factory(None);
}

fn mutable_owner(
    session: &mut HostSession,
    sheet_source: &str,
    api_source: &str,
    max_steps: u64,
    backend: calc_vba::Backend,
) -> std::rc::Rc<calc_host_vba::WorkbookEvents> {
    use calc_host_vba::{ModuleSource, ModuleTarget};
    let sheet = session.host().sheets()[0].id();
    let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        session.host(),
        "owner.xlsm",
        &[
            ModuleSource {
                name: "Api".into(),
                source: api_source.into(),
                target: ModuleTarget::Standard,
            },
            ModuleSource {
                name: "Sheet1".into(),
                source: sheet_source.into(),
                target: ModuleTarget::Worksheet(sheet),
            },
        ],
        max_steps,
        Some(backend),
    )
    .unwrap();
    let events = session.workbook_events_enabled();
    project.clone().install(session);
    // EnableEvents belongs to the application (this thread's default runtime), so an earlier backend's False stays:
    // each backend starts from a fresh application with the switch it set up on the session.
    session.set_workbook_events_enabled(events);
    project
}

const OWNER_STATE: &str = "Public History As String\nPublic Entries As Long\nPublic Function Trace() As String\n Trace = History\nEnd Function\nPublic Function EntryCount() As Long\n EntryCount = Entries\nEnd Function\nPublic Function Twice(ByVal x As Double) As Double\n Twice = x * 2\nEnd Function\n";

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_bare_application_literal_members_and_cvar_use_the_real_owner() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 2, "=D1+1");
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n If Target.Column <> 1 Then Exit Sub\n Application.EnableEvents = False\n Application.Range(\"D1\").Value2 = 9&\n Application.Range(\"E1\").Value2 = CVar(\"text\")\n Application.CalculateFull\n History = CStr(Application.Range(\"D1\").Value2) & \":\" & CStr(Application.Range(\"E1\").Value2)\n Application.EnableEvents = True\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "7");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert!(session.workbook_events_enabled());
        assert_eq!(value(&session, 1, 2).as_number(), Some(10.0));
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "9:text"
        );
        let sheet = session.host().sheets()[0].id();
        assert!(
            matches!(session.host().model().cell(calc_value::CellKey::new(sheet, 1, 4).unwrap()),
            Some(calc_host::CellInput::Number(n)) if n.get() == 9.0)
        );
        assert!(
            matches!(session.host().model().cell(calc_value::CellKey::new(sheet, 1, 5).unwrap()),
            Some(calc_host::CellInput::Text(text)) if text.text().to_string_lossy() == "text")
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_nested_unhandled_fault_aborts_the_caller_and_releases_the_next_event() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n If Target.Column = 1 Then\n History = History & \"outer>\"\n On Error Resume Next\n app.Range(\"D1\").Value2 = Target.Value2\n History = History & \"after;\"\n ElseIf Target.Column = 4 Then\n Entries = Entries + 1\n Err.Raise 5\n Else\n History = History & \"clean;\"\n End If\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "outer>"
        );
        let failures = session.take_workbook_event_failures();
        assert_eq!(failures.failures.len(), 2, "{:?}", failures);
        assert!(
            failures
                .failures
                .iter()
                .all(|f| f.reason.contains("5:") && f.reason.contains("dc-hsa5.12"))
        );
        let at = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 4).unwrap();
        assert!(
            matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == 9.0)
        );
        enter(&mut session, 1, 2, "2");
        assert!(session.workbook_event_failures().failures.is_empty());
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "outer>clean;"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_before_save_commits_nested_writes_before_cancel_without_replaying_them() {
    use calc_host_vba::{ModuleSource, ModuleTarget};
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let sheet = session.host().sheets()[0].id();
        let api = format!(
            "{OWNER_STATE}Public SaveValue As Variant\nPublic Function SetSaveValue(ByVal x As Variant) As Long\n SaveValue = x\n SetSaveValue = 1\nEnd Function\n"
        );
        let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), session.host(), "owner.xlsm", &[
            ModuleSource { name: "Api".into(), source: api, target: ModuleTarget::Standard },
            ModuleSource { name: "Sheet1".into(), source: "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n History = History & CStr(Target.Value2) & \";\"\nEnd Sub\n".into(), target: ModuleTarget::Worksheet(sheet) },
            ModuleSource { name: "ThisWorkbook".into(), source: "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\n Dim app As Excel.Application\n Set app = Application\n Entries = Entries + 1\n app.Range(\"A1\").Value2 = SaveValue\n Cancel = True\nEnd Sub\n".into(), target: ModuleTarget::Workbook },
        ], 10000, Some(backend)).unwrap();
        project.clone().install(&mut session);
        project
            .functions()
            .call("SetSaveValue", &[calc_value::CalcValue::number(19.0)])
            .unwrap();
        let result = session.prepare_save_with_context(
            &Default::default(),
            calc_host::ExcelSaveContext {
                operation: calc_host::SaveOperation::Save,
                calculate_before_save: false,
                active_sheet: sheet,
                disabled_sheets: &[],
                before_save: None,
            },
        );
        assert!(matches!(result, Err(calc_host::SaveFailed::Cancelled)));
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "19;"
        );
        let at = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        assert!(
            matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == 19.0)
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_reentered_udf_cannot_write_a_saved_event_target_through_iferror() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 2, "=IFERROR(Bad(),0)");
        let api = format!(
            "{OWNER_STATE}Public Saved As Excel.Range\nPublic Function Bad() As Double\n On Error Resume Next\n Saved.Value2 = Saved.Value2 + 100\n Bad = 1\nEnd Function\n"
        );
        mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n Set Saved = Target\n app.Calculate\nEnd Sub\n",
            &api,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        let sheet = session.host().sheets()[0].id();
        let a = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        let b = calc_value::CellKey::new(sheet, 1, 2).unwrap();
        assert!(
            matches!(session.host().model().cell(a), Some(calc_host::CellInput::Number(n)) if n.get() == 9.0)
        );
        let page = calc_host::project(
            session.host(),
            &calc_host::ProjectionRequest { cells: vec![b] },
        )
        .unwrap();
        assert!(
            matches!(
                page.cells()[0].value(),
                calc_host::ProjectedValue::NotModeled { .. }
            ),
            "{:?}",
            page.cells()[0].value()
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_multicell_scalar_write_is_one_nested_change() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n If Target.Column = 1 Then\n History = \"outer>\"\n app.Range(\"D1:E2\").Value2 = Target.Value2\n History = History & \"returned;\"\n Else\n Entries = Entries + 1\n History = History & CStr(Target.Count) & \":\" & Target.Address & \";\"\n End If\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "outer>4:$D$1:$E$2;returned;"
        );
        for row in [1, 2] {
            for col in [4, 5] {
                let at =
                    calc_value::CellKey::new(session.host().sheets()[0].id(), row, col).unwrap();
                assert!(
                    matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == 9.0)
                );
            }
        }
        session.set_workbook_events_enabled(false);
        assert!(session.dispatch(SkinIntent::Undo).accepted());
        for row in [1, 2] {
            for col in [4, 5] {
                let at =
                    calc_value::CellKey::new(session.host().sheets()[0].id(), row, col).unwrap();
                assert!(
                    session.host().model().cell(at).is_none(),
                    "one Undo restores the whole rectangle"
                );
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn one_row_given_to_two_rows_fills_both_in_one_change() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 10, "1");
        enter(&mut session, 1, 11, "2");
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n If Target.Column = 1 Then app.Range(\"D1:E2\").Value2 = app.Range(\"J1:K1\").Value2 Else Entries = Entries + 1\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
        let sheet = session.host().sheets()[0].id();
        for (row, col, held) in [(1, 4, "Number(1.0)"), (1, 5, "Number(2.0)"), (2, 4, "Number(1.0)"), (2, 5, "Number(2.0)")] {
            let at = calc_value::CellKey::new(sheet, row, col).unwrap();
            let shown = calc_host::project(session.host(), &calc_host::ProjectionRequest { cells: vec![at] }).unwrap();
            let value = format!("{:?}", shown.cells()[0].value());
            assert!(value.contains(held), "{backend:?} {row} {col}: {value}");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_multicell_array_write_preserves_types_and_one_target() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        for (row, col, text) in [
            (1, 10, "3"),
            (1, 11, "'text"),
            (2, 10, "TRUE"),
            (2, 11, "#N/A"),
        ] {
            enter(&mut session, row, col, text);
        }
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n If Target.Column = 1 Then\n app.Range(\"D1:E2\").Value2 = app.Range(\"J1:K2\").Value2\n Else\n Entries = Entries + 1\n History = CStr(Target.Count) & \":\" & Target.Address\n End If\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "4:$D$1:$E$2"
        );
        let sheet = session.host().sheets()[0].id();
        for row in [1, 2] {
            for col in [4, 5] {
                let at = calc_value::CellKey::new(sheet, row, col).unwrap();
                let source = calc_value::CellKey::new(sheet, row, col + 6).unwrap();
                assert_eq!(
                    session.host().model().cell(at),
                    session.host().model().cell(source)
                );
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_multicell_empty_and_late_invalid_elements_keep_atomicity() {
    for backend in backends() {
        for invalid in [false, true] {
            let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
            session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
            for row in [1, 2] {
                for col in [4, 5] {
                    enter(&mut session, row, col, "31");
                }
            }
            let body = if invalid {
                format!(
                    " Dim text As String\n Dim i As Long\n text = \"{}\"\n For i = 1 To 7\n text = text & text\n Next i\n Payload(2,2) = text\n On Error Resume Next\n app.Range(\"D1:E2\").Value2 = Payload\n",
                    "x".repeat(256)
                )
            } else {
                " Dim emptyValue As Variant\n app.Range(\"D1:E2\").Value2 = emptyValue\n".into()
            };
            let source = format!(
                "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n If Target.Column = 1 Then\n{body} Entries = Entries + 1\n Else\n History = CStr(Target.Count)\n End If\nEnd Sub\n"
            );
            let api = format!(
                "{OWNER_STATE}Public Payload As Variant\nPublic Function SetPayload(ByVal x As Variant) As Long\n Payload = x\n SetPayload = 1\nEnd Function\n"
            );
            let project = mutable_owner(&mut session, &source, &api, 10000, backend);
            if invalid {
                let result = project
                    .functions()
                    .call(
                        "SetPayload",
                        &[calc_value::CalcValue::array(
                            calc_value::CalcArray::from_rows(vec![
                                vec![
                                    calc_value::CalcValue::number(1.0),
                                    calc_value::CalcValue::number(2.0),
                                ],
                                vec![
                                    calc_value::CalcValue::number(3.0),
                                    calc_value::CalcValue::empty(),
                                ],
                            ])
                            .unwrap(),
                        )],
                    )
                    .unwrap();
                assert_eq!(result.as_number(), Some(1.0));
            }
            let revision = session.host().revision().get();
            enter(&mut session, 1, 1, "9");
            assert_eq!(
                project
                    .functions()
                    .call("EntryCount", &[])
                    .unwrap()
                    .as_number(),
                Some(1.0)
            );
            if invalid {
                let failures = session.workbook_event_failures();
                assert_eq!(failures.failures.len(), 1);
                assert!(
                    failures.failures[0].reason.contains("text limit"),
                    "{failures:?}"
                );
                assert_eq!(
                    session.host().revision().get(),
                    revision + 1,
                    "no Automation transaction on invalid input"
                );
            } else {
                assert!(session.workbook_event_failures().failures.is_empty());
                assert_eq!(
                    project
                        .functions()
                        .call("Trace", &[])
                        .unwrap()
                        .as_text()
                        .unwrap()
                        .to_string_lossy(),
                    "4"
                );
                assert_eq!(
                    session.host().revision().get(),
                    revision + 2,
                    "one Automation transaction for the rectangle"
                );
            }
            for row in [1, 2] {
                for col in [4, 5] {
                    let at = calc_value::CellKey::new(session.host().sheets()[0].id(), row, col)
                        .unwrap();
                    if invalid {
                        assert!(
                            matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == 31.0)
                        );
                    } else {
                        assert!(session.host().model().cell(at).is_none());
                    }
                }
            }
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_multicell_auto_calculation_finishes_before_nested_change() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 7, "=SUM(D1:E2)");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Automatic));
        drain(&mut session);
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n If Target.Column = 1 Then\n app.Range(\"D1:E2\").Value2 = Target.Value2\n Else\n History = CStr(Target.Count) & \":\" & CStr(app.Range(\"G1\").Value2)\n End If\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        drain(&mut session);
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "4:36"
        );
        assert_eq!(value(&session, 1, 7).as_number(), Some(36.0));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_range_calculate_keeps_its_scope_and_manual_requirement() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 1, "1");
        enter(&mut session, 1, 2, "=BProbe(A1)");
        enter(&mut session, 1, 3, "=Counter(B1)");
        let api = format!(
            "{OWNER_STATE}Public BCalls As Long\nPublic Function BCount() As Long\n BCount = BCalls\nEnd Function\nPublic Function BProbe(ByVal x As Double) As Double\n BCalls = BCalls + 1\n BProbe = x + 1\nEnd Function\nPublic Function Counter(ByVal x As Double) As Double\n Entries = Entries + 1\n Counter = x + 1\nEnd Function\n"
        );
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n app.Range(\"B1\").Calculate\n History = CStr(app.Range(\"B1\").Value2) & \":\" & CStr(Target.Value2)\nEnd Sub\n",
            &api,
            10000,
            backend,
        );
        session.set_workbook_events_enabled(false);
        full(&mut session);
        session.set_workbook_events_enabled(true);
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "10:9"
        );
        let sheet = session.host().sheets()[0].id();
        let cells = [2, 3].map(|col| calc_value::CellKey::new(sheet, 1, col).unwrap());
        let page = calc_host::project(
            session.host(),
            &calc_host::ProjectionRequest {
                cells: cells.to_vec(),
            },
        )
        .unwrap();
        assert!(
            matches!(page.cells()[0].value(), calc_host::ProjectedValue::Calculated { value, .. } if value.as_number() == Some(10.0))
        );
        let calc_host::ProjectedValue::Stale(stale) = page.cells()[1].value() else {
            panic!("out-of-range C1 must remain stale");
        };
        assert_eq!(stale.last_value().and_then(|v| v.as_number()), Some(3.0));
        assert_eq!(
            project.functions().call("BCount", &[]).unwrap().as_number(),
            Some(2.0)
        );
        session.set_workbook_events_enabled(false);
        assert!(session.dispatch(SkinIntent::Recalculate).accepted());
        drain(&mut session);
        assert_eq!(
            project.functions().call("BCount", &[]).unwrap().as_number(),
            Some(3.0)
        );
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(2.0)
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_event_switch_persists_after_failure_and_suppresses_nested_changes() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n Entries = Entries + 1\n app.EnableEvents = False\n app.Range(\"D1\").Value2 = Target.Value2\n Err.Raise 5\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert!(!session.workbook_events_enabled());
        assert_eq!(session.workbook_event_failures().failures.len(), 1);
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        enter(&mut session, 1, 1, "10");
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(1.0)
        );
        assert_eq!(session.workbook_event_failures().failures.len(), 1);
        let at = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 4).unwrap();
        assert!(
            matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == 9.0)
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_full_and_rebuild_invoke_the_existing_evaluator_without_resetting_vba() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 2, "=Counter()");
        let api = format!(
            "{OWNER_STATE}Public Function Counter() As Long\n Entries = Entries + 1\n Counter = Entries\nEnd Function\n"
        );
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n app.CalculateFull\n History = History & \"full:\" & CStr(app.Range(\"B1\").Value2) & \";\"\n app.CalculateFullRebuild\n History = History & \"rebuild:\" & CStr(app.Range(\"B1\").Value2) & \";\"\nEnd Sub\n",
            &api,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(value(&session, 1, 2).as_number(), Some(2.0));
        assert_eq!(
            project
                .functions()
                .call("EntryCount", &[])
                .unwrap()
                .as_number(),
            Some(2.0)
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "full:1;rebuild:2;"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_calculate_write_completes_nested_calculate_and_change_before_return() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 1, "1");
        enter(&mut session, 1, 2, "=A1+1");
        session.set_workbook_events_enabled(false);
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n History = History & \"change:\" & CStr(Target.Value2) & \";\"\nEnd Sub\nPrivate Sub Worksheet_Calculate()\n Dim app As Excel.Application\n Set app = Application\n If Entries = 0 Then\n Entries = 1\n History = History & \"outer>\"\n app.Range(\"A1\").Value2 = app.Range(\"A1\").Value2 + 10\n History = History & \"returned:\" & CStr(app.Range(\"B1\").Value2) & \";\"\n Else\n History = History & \"inner;\"\n End If\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Automatic));
        drain(&mut session);
        session.set_workbook_events_enabled(true);
        enter(&mut session, 1, 1, "10");
        drain(&mut session);
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(value(&session, 1, 2).as_number(), Some(21.0));
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            // The person's A1 Change follows its calculation (Excel ww8 and ww13 E4,
            // dc-1nbp.3.1), so it sees the handler's write: 20.
            "outer>inner;change:20;returned:21;change:20;"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_recursive_target_writes_share_a_budget_and_release_the_next_event() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n If Target.Column = 1 Then\n Entries = Entries + 1\n Target.Value2 = Target.Value2 + 1\n Else\n History = History & \"clean;\"\n End If\nEnd Sub\n",
            OWNER_STATE,
            40,
            backend,
        );
        enter(&mut session, 1, 1, "1");
        let count = project
            .functions()
            .call("EntryCount", &[])
            .unwrap()
            .as_number()
            .unwrap();
        assert!(
            count > 1.0 && count < 40.0,
            "one shared 40-block budget: {count}"
        );
        let failures = session.take_workbook_event_failures();
        assert!(!failures.failures.is_empty());
        assert_eq!(failures.omitted, 0);
        enter(&mut session, 1, 2, "2");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "clean;"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_change_that_writes_its_own_cell_without_end_stops_with_an_error() {
    // As much stack as the Windows app has; a test's own thread has 2 MB.
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::Builder::new().stack_size(16 << 20).spawn(endless_changes).unwrap().join().unwrap();
    #[cfg(target_arch = "wasm32")]
    endless_changes();
}

fn endless_changes() {
    for backend in backends() {
        for write in ["Target.Value2 = Target.Value2 + 1", "Me.Range(\"A1:B1,D1\").Value2 = Array(1, 2)"] {
            let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
            session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
            let source = format!(
                "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n If Target.Column = 1 Then\n Entries = Entries + 1\n {write}\n Else\n History = History & \"clean;\"\n End If\nEnd Sub\n"
            );
            let project = mutable_owner(&mut session, &source, OWNER_STATE, 1_000_000, backend);
            enter(&mut session, 1, 1, "1");
            let count = project.functions().call("EntryCount", &[]).unwrap().as_number().unwrap();
            assert!(count > 10.0 && count < 200.0, "{backend:?} {write}: {count}");
            let failures = session.take_workbook_event_failures();
            assert!(failures.failures[0].reason.contains("Out of stack space"), "{backend:?} {write}: {failures:?}");
            // The next event starts anew.
            enter(&mut session, 1, 2, "2");
            assert!(session.workbook_event_failures().failures.is_empty(), "{:?}", session.workbook_event_failures());
            let heard = project.functions().call("Trace", &[]).unwrap();
            assert_eq!(heard.as_text().unwrap().to_string_lossy(), "clean;");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_nested_change_finishes_before_the_outer_write_returns() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.record_intents();
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let source = "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n History = History & CStr(Target.Column) & \">\"\n If Target.Column = 1 Then\n app.Range(\"D1\").Value2 = Target.Value2 + 10\n History = History & \"returned:\" & CStr(app.Range(\"D1\").Value2) & \":\" & CStr(Target.Value2) & \";\"\n End If\n History = History & \"<\" & CStr(Target.Column) & \";\"\nEnd Sub\n";
        let project = mutable_owner(&mut session, source, OWNER_STATE, 10000, backend);
        enter(&mut session, 1, 1, "7");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "1>4><4;returned:17:7;<1;"
        );
        let sheet = session.host().sheets()[0].id();
        let at = calc_value::CellKey::new(sheet, 1, 4).unwrap();
        assert!(
            matches!(session.host().model().cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == 17.0)
        );
        assert_eq!(
            session.intent_log().last().unwrap().ingress,
            calc_host::CommandIngress::UserInterface
        );
        assert!(
            session
                .intent_log()
                .iter()
                .any(|record| record.ingress == calc_host::CommandIngress::Automation)
        );
        let records = session.intent_log().to_vec();
        let parent = records.last().unwrap().seq;
        assert_eq!(
            records.iter().filter(|r| r.parent == Some(parent)).count(),
            1
        );
        let mut replayed = opened(&calc_host::blank_package(), "owner.xlsx");
        let replay_project = mutable_owner(&mut replayed, source, OWNER_STATE, 10000, backend);
        let outcome = calc_host::replay(&records, &mut replayed);
        assert_eq!(outcome.dispatched, records.len() - 1);
        assert!(outcome.mismatches.is_empty());
        assert!(replayed.workbook_event_failures().failures.is_empty());
        assert_eq!(
            replay_project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "1>4><4;returned:17:7;<1;"
        );
        let mut missing_owner = opened(&calc_host::blank_package(), "owner.xlsx");
        let missing = calc_host::replay(&records, &mut missing_owner);
        assert_eq!(
            missing.mismatches,
            vec![parent],
            "missing child commands must be detected"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn mutable_owner_calculate_reenters_the_same_project_and_preserves_the_outer_target() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 1, "1");
        enter(&mut session, 1, 2, "=Twice(A1)");
        let project = mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim app As Excel.Application\n Set app = Application\n History = History & \"change>\"\n app.Calculate\n History = History & \"returned:\" & CStr(app.Range(\"B1\").Value2) & \":\" & CStr(Target.Value2) & \";\"\nEnd Sub\nPrivate Sub Worksheet_Calculate()\n Dim app As Excel.Application\n Set app = Application\n History = History & \"calculate;\"\nEnd Sub\n",
            OWNER_STATE,
            10000,
            backend,
        );
        session.set_calculation_budget(calc_host::WorkBudget::evaluations(1));
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{:?}",
            session.workbook_event_failures()
        );
        assert!(!session.has_pending_calculation());
        assert_eq!(value(&session, 1, 2).as_number(), Some(18.0));
        assert_eq!(
            project
                .functions()
                .call("Trace", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "change>calculate;returned:18:9;"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn document_event_calculates_paramarray_functions_on_its_owning_session() {
    let examples = include_str!("../../calc-xll-reference/fixture/vba/DnaExamples.bas");
    let start = examples.find("Public Function DnaArgs(").unwrap();
    let end = examples.find("Public Function DnaCounted(").unwrap();
    let functions = &examples[start..end];
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 2, "=DnaArgs(1,,\"x\")");
        mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Application.Calculate\nEnd Sub\n",
            functions,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?}: {:?}",
            session.workbook_event_failures()
        );
        assert!(!session.has_pending_calculation());
        // Recorded in excel-reopen-dnaexamples-xlsm.json.
        assert_eq!(
            value(&session, 1, 2).as_text().unwrap().to_string_lossy(),
            "3:Double:missing:String",
            "{backend:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn document_event_calculates_date_and_currency_results_on_its_owning_session() {
    let simple = include_str!("../../calc-xll-reference/fixture/vba/DnaSimple.bas");
    let start = simple.find("Public Function SimpleDate(").unwrap();
    let end = simple.find("Public Function SimpleRound(").unwrap();
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 2, "=SimpleDate()");
        enter(&mut session, 1, 3, "=SimpleMoney()");
        mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Application.Calculate\nEnd Sub\n",
            &simple[start..end],
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?}: {:?}",
            session.workbook_event_failures()
        );
        assert!(!session.has_pending_calculation());
        // The original UDF results are recorded in simple-udf-cases.json.
        for (column, expected) in [(2, 0x40e6_a020_0000_0000), (3, 0x3ff3_c0eb_edfa_43fe)] {
            assert_eq!(
                value(&session, 1, column).as_number().map(f64::to_bits),
                Some(expected),
                "{backend:?}, column {column}"
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn document_event_calculates_range_functions_on_its_owning_session() {
    let examples = include_str!("../../calc-xll-reference/fixture/vba/DnaExamples.bas");
    let start = examples.find("Public Function DnaCells(").unwrap();
    let end = examples.find("Public Function DnaWsSum(").unwrap();
    let functions = &examples[start..end];
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsx");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        enter(&mut session, 1, 4, "=DnaCells(A1:B3)");
        enter(&mut session, 1, 5, "=DnaWhere(A1:B3)");
        mutable_owner(
            &mut session,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Application.Calculate\nEnd Sub\n",
            functions,
            10000,
            backend,
        );
        enter(&mut session, 1, 1, "9");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?}: {:?}",
            session.workbook_event_failures()
        );
        assert!(!session.has_pending_calculation());
        // Recorded in excel-reopen-dnaexamples-xlsm.json.
        assert_eq!(value(&session, 1, 4).as_number(), Some(6.0), "{backend:?}");
        assert_eq!(
            value(&session, 1, 5).as_text().unwrap().to_string_lossy(),
            "$A$1:$B$3",
            "{backend:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn original_recalculation_probe_project_is_admitted_without_source_removal() {
    let bytes = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    for backend in [None, Some(calc_vba::Backend::Interpreter)] {
        let mut session = opened(bytes, "probe.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let original = session
            .host()
            .loaded()
            .vba_project(&Default::default())
            .unwrap()
            .unwrap();
        assert_eq!(
            calc_vba::read_office_project(&original.bytes)
                .unwrap()
                .modules()
                .iter()
                .find(|m| m.name == "ProbeEvents")
                .unwrap()
                .kind,
            calc_vba::OfficeModuleKind::Class
        );
        let project = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "probe.xlsm",
            1_000_000,
            backend,
            false,
        )
        .unwrap()
        .unwrap();
        session.set_workbook_events_enabled(false);
        project.install(&mut session);
        enter(&mut session, 8, 4, "=SizeUdf()");
        enter(&mut session, 9, 4, "=OracleProbe.SizeUdf()");
        enter(&mut session, 10, 4, "=IFERROR(PlainProbe(52,3),999)");
        full(&mut session);
        // The retained workbook's unarmed SizeUdf body assigns v = 2.
        assert!(
            calc_vba::read_office_project(&original.bytes)
                .unwrap()
                .modules()
                .iter()
                .find(|m| m.name == "OracleProbe")
                .unwrap()
                .source
                .contains("v = 2")
        );
        assert_eq!(value(&session, 8, 4).as_number(), Some(2.));
        assert_eq!(value(&session, 9, 4).as_number(), Some(2.));
        assert_eq!(value(&session, 10, 4).as_number(), Some(3.));
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        let reopened = opened(&saved, "probe.xlsm");
        let retained = reopened
            .host()
            .loaded()
            .vba_project(&Default::default())
            .unwrap()
            .unwrap();
        assert_eq!(
            original, retained,
            "admission and calls must preserve all original source"
        );
        assert!(session.take_workbook_event_failures().failures.is_empty());
        session.set_workbook_events_enabled(true);
        full(&mut session);
        let failures = session.take_workbook_event_failures();
        assert!(!failures.failures.is_empty());
        assert!(
            failures
                .failures
                .iter()
                .all(|f| f.reason.contains("dc-snz"))
        );
        // The probe project's Workbook_Sheet* handlers are admitted (dc-d7cgp); a second
        // preparation of the same project succeeds.
        calc_host_vba::prepare_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "probe.xlsm",
            1_000_000,
            backend,
        )
        .unwrap();
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_classes_share_one_session_and_declared_unsupported_members_stay_refused() {
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    let expressions = [
        "Application.ExecuteExcel4Macro(\"1+1\")",
        "ThisWorkbook.Theme.ThemeColorScheme.Colors(1).RGB",
    ];
    let mut module = "Private instance As ProbeEvents\nPublic Function NextCount() As Long\n If instance Is Nothing Then Set instance = New ProbeEvents\n NextCount = instance.NextCount()\nEnd Function\n".to_owned();
    for (index, expression) in expressions.iter().enumerate() {
        module.push_str(&format!("Public Function Unsupported{index}() As Variant\n On Error Resume Next\n Unsupported{index} = {expression}\n Unsupported{index} = 999\nEnd Function\n"));
    }
    module.push_str("Public Function SaveInACell() As Long\n On Error Resume Next\n ThisWorkbook.Save\n SaveInACell = Err.Number\nEnd Function\n");
    // Descriptor-backed workbook members routed to WorkbookAutomation (dc-piw0.5).
    module.push_str(
        "Public Function BookName() As Variant\n BookName = ThisWorkbook.Name\nEnd Function\n\
         Public Function ActiveBookName() As Variant\n ActiveBookName = ActiveWorkbook.Name\nEnd Function\n\
         Public Function AppVersion() As Variant\n AppVersion = Application.Version\nEnd Function\n\
         Public Function SheetRangeAddr() As Variant\n SheetRangeAddr = Sheet1.Range(\"A1\").Address\nEnd Function\n",
    );
    let bytes = vba_project::replace_sources(
        original,
        &[
            ("OracleProbe", &module),
            (
                "ProbeEvents",
                "Private n As Long\nPublic Function NextCount() As Long\n n = n + 1\n NextCount = n\nEnd Function\n",
            ),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    for backend in backends() {
        let mut session = opened(&bytes, "class.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            "class.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap();
        enter(&mut session, 1, 4, "=NextCount()");
        full(&mut session);
        assert_eq!(value(&session, 1, 4).as_number(), Some(1.));
        full(&mut session);
        assert_eq!(value(&session, 1, 4).as_number(), Some(2.));
        enter(&mut session, 1, 6, "=BookName()");
        enter(&mut session, 2, 6, "=ActiveBookName()");
        enter(&mut session, 3, 6, "=AppVersion()");
        enter(&mut session, 4, 6, "=SheetRangeAddr()");
        full(&mut session);
        assert_eq!(
            value(&session, 1, 6).as_text().map(|t| t.to_string_lossy()),
            Some("class.xlsm".to_owned())
        );
        assert_eq!(
            value(&session, 2, 6).as_text().map(|t| t.to_string_lossy()),
            Some("class.xlsm".to_owned())
        );
        assert_eq!(
            value(&session, 3, 6).as_text().map(|t| t.to_string_lossy()),
            Some("16.0".to_owned())
        );
        assert_eq!(
            value(&session, 4, 6).as_text().map(|t| t.to_string_lossy()),
            Some("$A$1".to_owned())
        );
        for index in 0..expressions.len() {
            enter(
                &mut session,
                index as u32 + 2,
                4,
                &format!("=IFERROR(Unsupported{index}(),777)"),
            );
        }
        // A worksheet function cannot save; the error is one that On Error sees.
        enter(&mut session, 5, 6, "=SaveInACell()");
        full(&mut session);
        assert_eq!(value(&session, 5, 6).as_number(), Some(1004.0));
        for (index, expression) in expressions.iter().enumerate() {
            let at = calc_value::CellKey::new(session.host().sheets()[0].id(), index as u32 + 2, 4)
                .unwrap();
            let page = calc_host::project(
                session.host(),
                &calc_host::ProjectionRequest { cells: vec![at] },
            )
            .unwrap();
            assert!(
                matches!(
                    page.cells()[0].value(),
                    calc_host::ProjectedValue::NotModeled { .. }
                ),
                "{backend:?} {expression}: {:?}",
                page.cells()[0].value()
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn project_class_declarations_cannot_admit_conflicting_identities() {
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    for replacement in [
        "Class=ProbeEvents\r\nClass=ProbeEvents",
        "Class=ProbeEvents\r\nBaseClass=ProbeEvents",
        "Class=MissingClass",
        "Class=OracleProbe",
        "Class=Sheet1\r\nClass=ProbeEvents",
        "Document=ProbeEvents/&H00000000",
    ] {
        let bytes =
            vba_project::replace_project_declaration(original, "Class=ProbeEvents", replacement);
        let session = opened(&bytes, "invalid.xlsm");
        let error = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "invalid.xlsm",
            100_000,
            None,
            false,
        )
        .err()
        .expect("invalid module identity must refuse before compilation");
        assert!(
            error.to_string().contains("dc-snz"),
            "{replacement}: {error}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_subscription_the_host_refuses_ends_the_call_once_on_both_engines() {
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    let bytes = vba_project::replace_sources(
        original,
        &[
            (
                "OracleProbe",
                "Private entries As Long\nPublic Function BindSink() As Long\n On Error Resume Next\n entries = entries + 1\n Dim sink As ProbeEvents\n Set sink = New ProbeEvents\n Set sink.XL = Application\n BindSink = 999\nEnd Function\nPublic Function EntryCount() As Long\n EntryCount = entries\nEnd Function\n",
            ),
            (
                "ProbeEvents",
                "Public WithEvents XL As Application\nPrivate Sub XL_AfterCalculate()\nEnd Sub\n",
            ),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let backends = [
        None,
        Some(calc_vba::Backend::Interpreter),
        #[cfg(not(target_arch = "wasm32"))]
        Some(calc_vba::Backend::Jit),
    ];
    for backend in backends {
        let mut session = opened(&bytes, "sink.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), &grant(), &mut session, "sink.xlsm", 100_000, backend)
            .unwrap();
        enter(&mut session, 1, 4, "=IFERROR(BindSink(),777)");
        full(&mut session);
        let at = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 4).unwrap();
        let page = calc_host::project(
            session.host(),
            &calc_host::ProjectionRequest { cells: vec![at] },
        )
        .unwrap();
        assert!(
            matches!(
                page.cells()[0].value(),
                calc_host::ProjectedValue::NotModeled { .. }
            ),
            "{:?}",
            page.cells()[0].value()
        );
        enter(&mut session, 2, 4, "=EntryCount()");
        let at = calc_value::CellKey::new(session.host().sheets()[0].id(), 2, 4).unwrap();
        session.dispatch(SkinIntent::CalculateRange {
            areas: vec![calc_value::GridArea::new(at, at).unwrap()],
        });
        drain(&mut session);
        assert_eq!(value(&session, 2, 4).as_number(), Some(1.));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let session = opened(&bytes, "sink.xlsm");
        let report = calc_host_vba::JitReport::default();
        let placement = calc_host_vba::Placement::thread_default();
        let context = placement.context().clone().with_jit_report(report.clone());
        calc_host_vba::prepare_file_project_with_events(
            &placement.with_context(context), &grant(), session.host(), "sink.xlsm", 100_000, Some(calc_vba::Backend::Jit), false,
        )
        .unwrap();
        assert_eq!(report.declines().map(|declines| declines.len()), Some(0));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn events_off_admission_names_each_module_from_its_directory_entry_when_vb_name_disagrees() {
    // dc-0l66f (CalcVBA 6308bf3b8): Excel 16.0.20625.20174 opened modules whose source
    // `Attribute VB_Name` names another module, differs in case or is absent, and ran each under
    // its directory name (dc-711ye comment, 2026-12-08). The reader rewrites the attribute to the
    // directory name, so a class whose source claims "Renamed" is still ProbeEvents, and two
    // modules whose attributes swap names keep their directory names.
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    let class_source = "Attribute VB_Name = \"Renamed\"\nPublic Function Value() As Long\n Value = 42\nEnd Function\n";
    let renamed_class = vba_project::replace_sources(
        original,
        &[
            (
                "OracleProbe",
                "Public Function Probe() As Long\n Dim instance As Renamed\n Set instance = New Renamed\n Probe = instance.Value\nEnd Function\n",
            ),
            ("ProbeEvents", class_source),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let directory_class = vba_project::replace_sources(
        original,
        &[
            (
                "OracleProbe",
                "Public Function Probe() As Long\n Dim instance As ProbeEvents\n Set instance = New ProbeEvents\n Probe = instance.Value\nEnd Function\n",
            ),
            ("ProbeEvents", class_source),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let swapped = vba_project::replace_sources(
        LOCAL,
        &[
            (
                "Module1",
                "Attribute VB_Name = \"PrivateModule\"\nPublic Function A() As Long\n A = 1\nEnd Function\n",
            ),
            (
                "PrivateModule",
                "Attribute VB_Name = \"Module1\"\nPublic Function B() As Long\n B = 2\nEnd Function\n",
            ),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let prepare = |bytes: &[u8]| {
        let session = opened(bytes, "identity.xlsm");
        let prepared = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(),
            &grant(),
            session.host(),
            "identity.xlsm",
            100_000,
            None,
            false,
        );
        (session, prepared)
    };
    // The class is ProbeEvents, so `New Renamed` names no project class.
    // Excel compiles Probe when it is called, so the workbook loads and Probe refuses (dc-711ye).
    let (mut session, prepared) = prepare(&renamed_class);
    let owner = match prepared {
        Ok(Some(owner)) => owner,
        other => panic!("{:?}", other.err()),
    };
    owner.clone().install(&mut session);
    let refused = format!("{:?}", owner.run_procedure(&mut session, "OracleProbe.Probe", &[]));
    assert!(refused.to_lowercase().contains("new renamed"), "{refused}");
    for (bytes, runs) in [
        (directory_class, vec![("OracleProbe.Probe", 42.0)]),
        (swapped, vec![("Module1.A", 1.0), ("PrivateModule.B", 2.0)]),
    ] {
        let (mut session, prepared) = prepare(&bytes);
        let owner = match prepared {
            Ok(Some(owner)) => owner,
            other => panic!("{:?}", other.err()),
        };
        owner.clone().install(&mut session);
        for (procedure, expected) in runs {
            let record = owner.run_procedure(&mut session, procedure, &[]);
            assert_eq!(
                record.outcome,
                calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Number(expected)),
                "{procedure}"
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn original_probe_families_compile_as_complete_events_off_projects() {
    let sources: &[(&str, &[u8])] = &[
        (
            "P01",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P01/cold-app-01.xlsm"
            ),
        ),
        (
            "P02",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P02/auto-app-01.xlsm"
            ),
        ),
        (
            "P03",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P03/double-direct-01.xlsm"
            ),
        ),
        (
            "P05",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P05/child-scope-existing-child-growth-01.xlsm"
            ),
        ),
        (
            "P06",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P06/disabled-open-auto~manual-true-save-disabled-01-tested.xlsm-01.xlsm"
            ),
        ),
        (
            "P08",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P08/observer-cold-lower-chain-01.xlsm"
            ),
        ),
        (
            "P07",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P07/P07-ui-owned.xlsm"
            ),
        ),
        (
            "P09",
            include_bytes!("../../calc-engine/tests/fixtures/excel-calc-probes/P09/cse-01.xlsm"),
        ),
        (
            "P10",
            include_bytes!(
                "../../calc-engine/tests/fixtures/excel-calc-probes/P10/close-owner-01.xlsm"
            ),
        ),
    ];
    let mut failures = Vec::new();
    for (name, source) in sources {
        let session = opened(source, "probe.xlsm");
        if let Err(error) = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "probe.xlsm",
            100_000,
            Some(calc_vba::Backend::Interpreter),
            false,
        ) {
            failures.push(format!("{name}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn original_p01_p10_projects_keep_all_source_after_admission_and_save() {
    for source in [
        include_bytes!("../../calc-engine/tests/fixtures/excel-calc-probes/P01/cold-app-01.xlsm")
            .as_slice(),
        include_bytes!(
            "../../calc-engine/tests/fixtures/excel-calc-probes/P10/close-owner-01.xlsm"
        )
        .as_slice(),
    ] {
        let mut session = opened(source, "probe.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        let original = session
            .host()
            .loaded()
            .vba_project(&Default::default())
            .unwrap()
            .unwrap();
        let owner = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "probe.xlsm",
            100_000,
            Some(calc_vba::Backend::Interpreter),
            false,
        )
        .expect("temporary-array bounds and Input$ admit the complete original project")
        .unwrap();
        owner.install(&mut session);
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        let reopened = opened(&saved, "probe.xlsm");
        assert_eq!(
            original,
            reopened
                .host()
                .loaded()
                .vba_project(&Default::default())
                .unwrap()
                .unwrap()
        );
    }
}

/// RunCase assigned observedSheet in the Excel capture. Fresh file admission
/// must not restore that object from saved formula caches.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn original_p01_fresh_observer_keeps_its_uninitialized_object_error() {
    use calc_value::{CalcValue, WorksheetErrorCode};
    let bytes =
        include_bytes!("../../calc-engine/tests/fixtures/excel-calc-probes/P01/cold-app-01.xlsm");
    let mut session = opened(bytes, "probe.xlsm");
    session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
    session.set_workbook_events_enabled(false);
    let owner = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
        &grant(),
        session.host(),
        "probe.xlsm",
        100_000,
        Some(calc_vba::Backend::Interpreter),
        false,
    )
    .unwrap()
    .unwrap();
    let caller = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 3).unwrap();
    let error = owner
        .functions()
        .call_with_context("PeekB1", &[], &mut CallerOnlyContext(caller))
        .expect_err("the fresh project's observedSheet is Nothing");
    assert!(error.contains("VBA error 91:"), "{error}");
    owner.install(&mut session);
    enter(&mut session, 2, 11, "=IFERROR(PeekB1(),777)");
    full(&mut session);
    assert_eq!(
        value(&session, 1, 3),
        CalcValue::error(WorksheetErrorCode::Value)
    );
    assert_eq!(value(&session, 2, 11), CalcValue::number(777.));
    assert!(session.take_workbook_event_failures().failures.is_empty());
}

/// The saved value reflects RunCase's initialized logger state; a fresh project
/// cannot restore those runtime globals. Exercise the uninitialized original source.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn original_p02_fresh_logger_raises_error_nine_and_keeps_its_source() {
    use calc_value::{CalcValue, WorksheetErrorCode};
    let bytes =
        include_bytes!("../../calc-engine/tests/fixtures/excel-calc-probes/P02/auto-app-01.xlsm");
    for backend in [None, Some(calc_vba::Backend::Interpreter)] {
        let mut session = opened(bytes, "probe.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        let original = session
            .host()
            .loaded()
            .vba_project(&Default::default())
            .unwrap()
            .unwrap();
        let owner = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "probe.xlsm",
            100_000,
            backend,
            false,
        )
        .unwrap()
        .unwrap();
        let functions = owner.functions();
        let caller = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 11).unwrap();
        let error = functions
            .call_with_context(
                "PlainProbe",
                &[CalcValue::number(34.), CalcValue::number(1.)],
                &mut CallerOnlyContext(caller),
            )
            .expect_err("the original unallocated logger must fail after its caller-address read");
        assert!(error.contains("VBA error 9:"), "{backend:?}: {error}");
        owner.install(&mut session);
        enter(&mut session, 1, 11, "=PlainProbe(34,1)");
        enter(&mut session, 2, 11, "=IFERROR(PlainProbe(34,1),777)");
        full(&mut session);
        assert_eq!(
            value(&session, 1, 11),
            CalcValue::error(WorksheetErrorCode::Value)
        );
        assert_eq!(value(&session, 2, 11), CalcValue::number(777.));
        assert!(session.take_workbook_event_failures().failures.is_empty());
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        let reopened = opened(&saved, "probe.xlsm");
        assert_eq!(
            original,
            reopened
                .host()
                .loaded()
                .vba_project(&Default::default())
                .unwrap()
                .unwrap()
        );
    }
}

/// The saved P08 readings follow RunCase's assignment of observedSheet. Opening
/// the original project starts a new VBA session with that object set to Nothing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn original_p08_fresh_observers_raise_error_ninety_one_without_invented_setup() {
    use calc_value::{CalcValue, WorksheetErrorCode};
    let bytes = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P08/observer-cold-lower-chain-01.xlsm"
    );
    for backend in [None, Some(calc_vba::Backend::Interpreter)] {
        let mut session = opened(bytes, "probe.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        let original = session
            .host()
            .loaded()
            .vba_project(&Default::default())
            .unwrap()
            .unwrap();
        let read = calc_vba::read_office_project(&original.bytes).unwrap();
        let source = &read
            .modules()
            .iter()
            .find(|m| m.name == "OracleProbe")
            .unwrap()
            .source;
        assert!(source.contains("Private observedSheet As Worksheet"));
        assert!(source.contains("Set observedSheet = ThisWorkbook.Worksheets(1)"));
        let owner = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "probe.xlsm",
            1_000_000,
            backend,
            false,
        )
        .unwrap()
        .unwrap();
        let functions = owner.functions();
        let caller = calc_value::CellKey::new(session.host().sheets()[0].id(), 1, 3).unwrap();
        for name in ["PeekB1", "PeekSeveral"] {
            let error = functions
                .call_with_context(name, &[], &mut CallerOnlyContext(caller))
                .unwrap_err();
            assert!(
                error.contains("VBA error 91:"),
                "{backend:?}: {name}: {error}"
            );
        }
        owner.install(&mut session);
        enter(&mut session, 1, 3, "=PeekB1()");
        enter(&mut session, 1, 6, "=PeekSeveral()");
        enter(&mut session, 2, 6, "=IFERROR(PeekSeveral(),777)");
        full(&mut session);
        assert_eq!(
            value(&session, 1, 3),
            CalcValue::error(WorksheetErrorCode::Value)
        );
        assert_eq!(
            value(&session, 1, 6),
            CalcValue::error(WorksheetErrorCode::Value)
        );
        assert_eq!(value(&session, 2, 6), CalcValue::number(777.));
        assert!(session.workbook_event_failures().failures.is_empty());
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        let reopened = opened(&saved, "probe.xlsm");
        assert_eq!(
            original,
            reopened
                .host()
                .loaded()
                .vba_project(&Default::default())
                .unwrap()
                .unwrap()
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn events_off_file_range_arguments_keep_the_shared_projection_tokens() {
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            (
                "Module1",
                "Public Function InspectRange(x As Range) As String\n InspectRange = CStr(x.Count) & \":\" & CStr(x.Row) & \":\" & CStr(x.Column) & \":\" & x.Address\nEnd Function\n",
            ),
            ("PrivateModule", ""),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    for backend in backends() {
        let mut session = opened(&bytes, "range.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            "range.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap();
        enter(&mut session, 1, 4, "=InspectRange(A1:B2)");
        full(&mut session);
        assert_eq!(
            value(&session, 1, 4).as_text().unwrap().to_string_lossy(),
            "4:1:1:$A$1:$B$2"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_project_discovers_described_procedures_in_xml_and_binary() {
    for (bytes, name, description, category) in [
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/metadata-vba.xlsm").as_slice(),
            "metadata-vba.xlsm",
            "VBA-set description",
            "3",
        ),
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/metadata-custom-vba.xlsb")
                .as_slice(),
            "metadata-custom-vba.xlsb",
            "Custom category description",
            "20",
        ),
    ] {
        let mut session = opened(bytes, name);
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        let project = calc_host_vba::open_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            name,
            100_000,
            Some(calc_vba::Backend::Interpreter),
        )
        .unwrap()
        .unwrap();
        let functions = project.functions();
        for spelling in ["MetaFunc", "Module1.MetaFunc"] {
            let described = functions.descriptor(None, spelling).unwrap();
            assert_eq!(described.name, spelling);
            assert_eq!(described.origin, "VBA module Module1");
            assert_eq!(described.description, description);
            assert_eq!(described.category, category);
            assert_eq!(described.signature(), format!("{spelling}([x])"), "the code says Optional");
        }
        assert!(functions.bind(None, "SetMetadataViaVba").is_none());
        enter(&mut session, 1, 4, "=Module1.MetaFunc(2)");
        full(&mut session);
        assert_eq!(value(&session, 1, 2).as_number(), Some(4002.0));
        assert_eq!(value(&session, 1, 4).as_number(), Some(4002.0));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_vba_property_is_not_a_worksheet_function() {
    for option in ["", "Option Private Module\n"] {
        let source = format!(
            "{option}Option Explicit\n\
             Public Property Get RiffMasterVolume() As Double\n\
             RiffMasterVolume = 0\n\
             End Property\n\
             Public Property Get RiffBusVolume(ByVal bus As Long) As Double\n\
             RiffBusVolume = 0\n\
             End Property\n\
             Public Function RiffPlay(ByVal buffer As Long) As Long\n\
             RiffPlay = -1\n\
             End Function"
        );
        let bytes = calc_doc::source_vba_package_for_sheets(
            &["Probe"],
            &[
                calc_doc::SourceModule {
                    name: "Riff",
                    kind: calc_doc::SourceModuleKind::Standard,
                    source: &source,
                },
                calc_doc::SourceModule {
                    name: "Wrappers",
                    kind: calc_doc::SourceModuleKind::Standard,
                    source: "Option Explicit\nPublic Function WrapVolume() As Double\nWrapVolume = Riff.RiffMasterVolume\nEnd Function",
                },
            ],
        )
        .unwrap();
        for backend in backends() {
            let mut session = opened(&bytes, "riff-probe.xlsm");
            enter(&mut session, 1, 1, "=RiffMasterVolume()");
            drain(&mut session);
            calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
                &grant(),
                &mut session,
                "riff-probe.xlsm",
                100_000,
                Some(backend),
            )
            .unwrap();
            enter(&mut session, 2, 1, "=WrapVolume()");
            enter(&mut session, 3, 1, "=RiffPlay(0)");
            enter(&mut session, 4, 1, "=IFERROR(RiffBusVolume(3),19)");
            drain(&mut session);
            full(&mut session);
            assert_eq!(
                value(&session, 1, 1).as_error(),
                Some(calc_value::WorksheetErrorCode::Name)
            );
            assert_eq!(value(&session, 2, 1).as_number(), Some(0.));
            assert_eq!(value(&session, 3, 1).as_number(), Some(-1.));
            assert_eq!(value(&session, 4, 1).as_number(), Some(19.));
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_project_sources_compile_with_their_exported_attributes() {
    for (bytes, name) in [
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsm").as_slice(),
            "local.xlsm",
        ),
        (
            include_bytes!("../../calc-doc/tests/fixtures/vba_udf_names/local.xlsb").as_slice(),
            "local.xlsb",
        ),
    ] {
        for backend in backends() {
            let mut session = opened(bytes, name);
            calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
                &grant(),
                &mut session,
                name,
                100_000,
                Some(backend),
            )
            .unwrap();
            assert!(session.dispatch(SkinIntent::Recalculate).accepted());
            drain(&mut session);
            // Private worksheet lookup is recorded in excel-observations.json,
            // distinct from VBA-to-VBA visibility and module registration.
            for (row, expected) in [
                (1, 102.),
                (2, 102.),
                (3, 102.),
                (4, 102.),
                (22, 702.),
                (24, 802.),
                (26, 902.),
                (30, 1202.),
                (31, 1202.),
                (32, 1302.),
            ] {
                assert_eq!(
                    value(&session, row, 2).as_number(),
                    Some(expected),
                    "{backend:?}"
                );
            }
            // The retained Excel observations give #REF! for bare grid-cell
            // callees; the same VBA procedures remain callable by module name.
            for row in [21, 23, 25] {
                assert_eq!(
                    value(&session, row, 2).as_error(),
                    Some(calc_value::WorksheetErrorCode::Ref),
                    "{name} {backend:?} B{row}"
                );
            }
            enter(&mut session, 1, 4, "=PrivateModule.HiddenFunc(3)");
            session.dispatch(SkinIntent::Recalculate);
            drain(&mut session);
            assert_eq!(value(&session, 1, 4).as_number(), Some(1303.));
            let before = session
                .host()
                .loaded()
                .vba_project(&Default::default())
                .unwrap()
                .unwrap();
            let mut saved = Vec::new();
            session.save(&Default::default(), &mut saved).unwrap();
            let mut reopened = opened(&saved, name);
            let after = reopened
                .host()
                .loaded()
                .vba_project(&Default::default())
                .unwrap()
                .unwrap();
            let (before, after) = (
                calc_vba::read_office_project(&before.bytes).unwrap(),
                calc_vba::read_office_project(&after.bytes).unwrap(),
            );
            assert_eq!(before.modules().len(), after.modules().len());
            for (before, after) in before.modules().iter().zip(after.modules()) {
                assert_eq!(
                    before.source, after.source,
                    "internal worksheet entries must not alter saved VBA"
                );
            }
            calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
                &grant(),
                &mut reopened,
                name,
                100_000,
                Some(backend),
            )
            .unwrap();
            assert!(reopened.dispatch(SkinIntent::Recalculate).accepted());
            drain(&mut reopened);
            assert_eq!(value(&reopened, 30, 2).as_number(), Some(1202.));
            assert_eq!(value(&reopened, 31, 2).as_number(), Some(1202.));
            for row in [21, 23, 25] {
                assert_eq!(
                    value(&reopened, row, 2).as_error(),
                    Some(calc_value::WorksheetErrorCode::Ref)
                );
            }
            for (row, expected) in [(22, 702.), (24, 802.), (26, 902.)] {
                assert_eq!(value(&reopened, row, 2).as_number(), Some(expected));
            }
        }
    }
}

/// A cell may call a Private function of a standard module, with any of the types that a public one takes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn cells_call_private_functions_that_take_ranges_and_small_types() {
    let source = "Private Function Total(ByRef r As Range, n As Integer) As Double\n Dim c\n For Each c In r: Total = Total + c.Value * n: Next\nEnd Function\n\
        Private Function Cells_Of(ByVal r As Object) As Integer\n Cells_Of = r.Count\nEnd Function\n\
        Private Function Lower_One(r As Range) As Range\n Set Lower_One = r.Cells(2)\nEnd Function\n\
        Private Function Little(b As Byte, s As Single, d As Date, c As Currency) As Single\n Little = b + s + c + Day(d)\nEnd Function\n";
    let bytes = vba_project::replace_sources(LOCAL, &[("Module1", source), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", "")]);
    for backend in backends() {
        let mut session = opened(&bytes, "private-ranges.xlsm");
        assert!(session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual)).accepted());
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), &grant(), &mut session, "private-ranges.xlsm", 100_000, Some(backend)).unwrap();
        for (row, text) in [(1, "5"), (2, "7")] {
            enter(&mut session, row, 6, text);
        }
        for (row, text) in [(1, "=Total(F1:F2,2)"), (2, "=Cells_Of(F1:F2)"), (3, "=Lower_One(F1:F2)"), (4, "=Little(1,2.5,3,4)"), (5, "=IFERROR(Total(3,2),99)")] {
            enter(&mut session, row, 4, text);
        }
        full(&mut session);
        let held: Vec<_> = (1..=5).map(|row| value(&session, row, 4).as_number()).collect();
        assert_eq!(held, [Some(24.), Some(2.), Some(7.), Some(9.5), Some(99.)]);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unsupported_private_entries_refuse_only_their_calls_without_running_a_prefix() {
    for signature in [
        "ParamArray x() As Variant",
        "ByRef x() As Double",
        "ByVal x As Worksheet",
    ] {
        let source = format!(
            "Public Entries As Long\nPublic Function Good(ByVal x As Double) As Double\n Good = x + 7\nEnd Function\nPublic Function Probe() As Long\n Probe = Entries\nEnd Function\nPrivate Function Hidden({signature}) As Double\n Entries = Entries + 1\n Hidden = 23\nEnd Function\n"
        );
        let bytes = vba_project::replace_sources(
            LOCAL,
            &[
                ("Module1", source.as_str()),
                ("PrivateModule", "Option Private Module\n"),
                ("Sheet1", ""),
                ("ThisWorkbook", ""),
            ],
        );
        for backend in backends() {
            let mut session = opened(&bytes, "unsupported-private.xlsm");
            assert!(
                session
                    .dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual))
                    .accepted()
            );
            calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
                &grant(),
                &mut session,
                "unsupported-private.xlsm",
                100_000,
                Some(backend),
            )
            .unwrap();
            enter(&mut session, 1, 4, "=Good(2)");
            enter(&mut session, 2, 4, "=IFERROR(Module1.Hidden(1,2),999)");
            enter(&mut session, 3, 4, "=Probe()");
            full(&mut session);
            assert_eq!(value(&session, 1, 4).as_number(), Some(9.));
            // Demand Probe again after the unsupported invocation has completed,
            // so a cached earlier Probe result cannot hide a procedure prefix.
            let probe =
                calc_host::value::CellKey::new(session.host().sheets()[0].id(), 3, 4).unwrap();
            assert!(
                session
                    .dispatch(SkinIntent::CalculateRange {
                        areas: vec![calc_host::value::GridArea::new(probe, probe).unwrap()]
                    })
                    .accepted()
            );
            drain(&mut session);
            assert_eq!(
                value(&session, 3, 4).as_number(),
                Some(0.),
                "an unsupported entry cannot execute its prefix"
            );
            let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 2, 4).unwrap();
            let page = calc_host::project(
                session.host(),
                &calc_host::ProjectionRequest { cells: vec![at] },
            )
            .unwrap();
            let calc_host::ProjectedValue::NotModeled {
                refusal: calc_host::NotModeled::Evaluation(fault),
                ..
            } = page.cells()[0].value()
            else {
                panic!(
                    "a known unsupported signature cannot become a calculated #VALUE! or an IFERROR fallback: {:?}",
                    page.cells()[0].value()
                );
            };
            assert!(format!("{fault:?}").contains("dc-snz"), "{fault:?}");
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_project_events_share_state_and_reopen_starts_a_new_session() {
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", STATE),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", SHEET),
            ("ThisWorkbook", BOOK),
        ],
    );
    for backend in backends() {
        let mut session = opened(&bytes, "file.xlsm");
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            "file.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap();
        session.notify_workbook_open(); // Repeated owner delivery does not enter the handler again.
        enter(&mut session, 1, 4, "=Probe()");
        session.dispatch(SkinIntent::Recalculate);
        drain(&mut session);
        // The entry calculates before its own Change (Excel ww8, dc-1nbp.3.1).
        assert_eq!(
            value(&session, 1, 4).as_text().unwrap().to_string_lossy(),
            "1:0:0:0"
        );
        full(&mut session);
        assert_eq!(
            value(&session, 1, 4).as_text().unwrap().to_string_lossy(),
            "1:1:1:0"
        );
        let mut saved = Vec::new();
        assert!(matches!(
            session.save(&Default::default(), &mut saved),
            Err(calc_host::SaveFailed::Cancelled)
        ));
        assert!(saved.is_empty());
        full(&mut session);
        assert_eq!(
            value(&session, 1, 4).as_text().unwrap().to_string_lossy(),
            "1:1:2:1"
        );
        assert!(session.take_workbook_event_failures().failures.is_empty());
        let mut reopened = opened(&bytes, "file.xlsm");
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut reopened,
            "file.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap();
        enter(&mut reopened, 1, 4, "=Probe()");
        reopened.dispatch(SkinIntent::Recalculate);
        drain(&mut reopened);
        assert_eq!(
            value(&reopened, 1, 4).as_text().unwrap().to_string_lossy(),
            "1:0:0:0"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_bctq_save_as_keeps_project_state_and_refreshes_document_identity() {
    const MODULE: &str = "Public Seen As String\nPublic Saves As Long\nPublic Opens As Long\nPublic WasUI As Boolean\nPublic Function Probe() As String\n Probe = Seen & \":\" & CStr(Saves) & \":\" & CStr(WasUI) & \":\" & CStr(Opens)\nEnd Function\n";
    const EVENTS: &str = "Private Sub Workbook_Open()\n Opens = Opens + 1\nEnd Sub\nPrivate Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\n Seen = Me.Name\n Saves = Saves + 1\n WasUI = SaveAsUI\nEnd Sub\n";
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", MODULE),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", EVENTS),
        ],
    );
    for backend in backends() {
        let mut session = opened(&bytes, "Old.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            "Old.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap();
        enter(&mut session, 1, 4, "=Probe()");
        let save = |session: &mut HostSession, operation| {
            let active_sheet = session.host().sheets()[0].id();
            let prepared = session
                .prepare_save_with_context(
                    &Default::default(),
                    calc_host::ExcelSaveContext {
                        operation,
                        calculate_before_save: false,
                        active_sheet,
                        disabled_sheets: &[],
                        before_save: None,
                    },
                )
                .unwrap();
            let mut saved = Vec::new();
            prepared.write(&mut saved).unwrap();
            assert!(!saved.is_empty());
            full(session);
            value(session, 1, 4).as_text().unwrap().to_string_lossy()
        };
        assert_eq!(
            save(&mut session, calc_host::SaveOperation::SaveAsDialog),
            "Old.xlsm:1:True:1"
        );
        // Event delivery may be disabled during an identity update; the object still changes.
        session.set_workbook_events_enabled(false);
        session.set_file_identity("Budget.xltm", true);
        session.set_workbook_events_enabled(true);
        assert_eq!(
            save(&mut session, calc_host::SaveOperation::Save),
            "Budget.xltm:2:False:1"
        );
        assert_eq!(
            save(&mut session, calc_host::SaveOperation::SaveAs),
            "Budget.xltm:3:False:1"
        );
        assert!(session.take_workbook_event_failures().failures.is_empty());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_event_state_admits_stale_target_values_and_records_their_provenance() {
    const MODULE: &str = "Public Held As Double\nPublic Function MyFunc(ByVal x As Double) As Double\n MyFunc = x + 100\nEnd Function\nPublic Function Probe() As Double\n Probe = Held\nEnd Function\n";
    const CHANGE: &str = "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n On Error Resume Next\n Held = Target.Value2\nEnd Sub\n";
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", MODULE),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", CHANGE),
            ("ThisWorkbook", ""),
        ],
    );
    for backend in backends() {
        for file_project in [true, false] {
            let mut session = opened(&bytes, "file.xlsm");
            session.cancel_calculation();
            assert!(
                session
                    .dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual))
                    .accepted()
            );
            // Enter before installing the owner, so setup raises no Change callback.
            enter(&mut session, 1, 4, "=Probe()");
            if file_project {
                calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
                    &grant(),
                    &mut session,
                    "file.xlsm",
                    100_000,
                    Some(backend),
                )
                .unwrap();
            } else {
                // Preserve the explicit-source API's existing observation policy.
                let sheet = session.host().sheets()[0].id();
                let modules = [
                    calc_host_vba::ModuleSource {
                        name: "Module1".into(),
                        source: MODULE.into(),
                        target: calc_host_vba::ModuleTarget::Standard,
                    },
                    calc_host_vba::ModuleSource {
                        name: "Sheet1".into(),
                        source: CHANGE.into(),
                        target: calc_host_vba::ModuleTarget::Worksheet(sheet),
                    },
                ];
                calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
                    session.host(),
                    "file.xlsm",
                    &modules,
                    100_000,
                    Some(backend),
                )
                .unwrap()
                .install(&mut session);
            }
            full(&mut session);
            assert_eq!(value(&session, 1, 2).as_number(), Some(102.));
            assert_eq!(value(&session, 1, 4).as_number(), Some(0.));
            enter(&mut session, 1, 2, "=MyFunc(3)");
            full(&mut session);
            assert_eq!(value(&session, 1, 2).as_number(), Some(103.));
            assert_eq!(
                value(&session, 1, 4).as_number(),
                Some(102.),
                "{backend:?} file={file_project}"
            );
            // Excel returns the stale value; the host admits the read and records its provenance
            // (dc-oxh8w.38).
            let failures = session.take_workbook_event_failures();
            assert!(failures.failures.is_empty(), "{failures:?}");
            let observed = session.take_macro_observations();
            if file_project {
                assert!(
                    observed.iter().any(|o| o.provenance == calc_host::ObservedProvenance::Stale),
                    "{observed:?}"
                );
            } else {
                assert!(observed.is_empty(), "{observed:?}");
            }
            enter(&mut session, 1, 2, "7");
            full(&mut session);
            assert_eq!(value(&session, 1, 4).as_number(), Some(7.));
            assert!(session.take_workbook_event_failures().failures.is_empty());
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn caller_address_metadata_keeps_clean_f9_quiet_and_tracks_names() {
    const MODULE: &str = r#"Private entries As Long
Public Function Qualified() As String
 entries = entries + 1
 Qualified = Application.Caller.Address(External:=True) & ":" & CStr(entries)
End Function
Public Function TypedAddress() As String
 Dim r As Excel.Range
 Set r = Application.Caller
 TypedAddress = r.Address(True, True, 1, True)
End Function
Public Function ReorderedAddress() As String
 Dim r As Excel.Range
 Set r = Application.Caller
 ReorderedAddress = r.Address(External:=True, ColumnAbsolute:=True, RowAbsolute:=True)
End Function
Public Function LocalAddress() As String
 LocalAddress = Application.Caller.Address(External:=False)
End Function
Public Function RelativeRowAddress() As String
 RelativeRowAddress = Application.Caller.Address(RowAbsolute:=False)
End Function
Public Function R1C1Address() As String
 R1C1Address = Application.Caller.Address(ReferenceStyle:=-4150)
End Function
Public Function UnsupportedAddress() As String
 On Error Resume Next
 UnsupportedAddress = Application.Caller.Address(ReferenceStyle:=99)
 UnsupportedAddress = "caught"
End Function
"#;
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", MODULE),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    let control = vba_project::minimal_control(&bytes);
    assert_eq!(
        support::d1::part(&bytes, "xl/vbaProject.bin"),
        support::d1::part(&control, "xl/vbaProject.bin")
    );
    for backend in backends() {
        let mut host = calc_host::HostState::open(
            Arc::new(MemorySource::new(control.clone()).named("Old.xlsm")),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        host.set_file(Some(calc_func::WorkbookFile {
            folder: None,
            name: "Old.xlsm".into(),
        }));
        let mut session = HostSession::new(host);
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        session.set_workbook_events_enabled(false);
        calc_host_vba::activate_file_project(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            &mut session,
            "Old.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap();
        for (row, formula) in [
            (1, "=Qualified()"),
            (2, "=TypedAddress()"),
            (3, "=ReorderedAddress()"),
            (4, "=LocalAddress()"),
        ] {
            enter(&mut session, row, 4, formula);
        }
        full(&mut session);
        let text = |session: &HostSession, row| {
            value(session, row, 4).as_text().unwrap().to_string_lossy()
        };
        assert_eq!(text(&session, 1), "[Old.xlsm]Cases!$D$1:1", "{backend:?}");
        assert_eq!(text(&session, 2), "[Old.xlsm]Cases!$D$2");
        assert_eq!(text(&session, 3), "[Old.xlsm]Cases!$D$3");
        assert_eq!(text(&session, 4), "$D$4");
        session.dispatch(SkinIntent::Recalculate);
        drain(&mut session);
        assert_eq!(
            text(&session, 1),
            "[Old.xlsm]Cases!$D$1:1",
            "a clean F9 must not repeat the address observer"
        );
        let sheet = session.host().sheets()[0].id();
        let renamed = session.dispatch(SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
            sheet: Some(sheet),
            change: calc_host::SheetChange::Rename {
                name: "O'Brien data".into(),
            },
        }));
        assert!(renamed.accepted(), "{renamed:?}");
        session.dispatch(SkinIntent::Recalculate);
        drain(&mut session);
        assert_eq!(text(&session, 1), "'[Old.xlsm]O''Brien data'!$D$1:2");
        assert!(session.dispatch(SkinIntent::Undo).accepted());
        session.dispatch(SkinIntent::Recalculate);
        drain(&mut session);
        assert_eq!(text(&session, 1), "[Old.xlsm]Cases!$D$1:3");
        // A stale file-facts snapshot must not override the model's Save As identity.
        session.set_file_identity("Budget.xltm", true);
        session.dispatch(SkinIntent::Recalculate);
        drain(&mut session);
        assert_eq!(text(&session, 1), "[Budget.xltm]Cases!$D$1:4");
        session.dispatch(SkinIntent::Recalculate);
        drain(&mut session);
        assert_eq!(text(&session, 1), "[Budget.xltm]Cases!$D$1:4");
        enter(&mut session, 11, 4, "=RelativeRowAddress()");
        enter(&mut session, 12, 4, "=R1C1Address()");
        enter(&mut session, 13, 4, "=IFERROR(UnsupportedAddress(),999)");
        let area = calc_value::GridArea::new(
            calc_value::CellKey::new(sheet, 11, 4).unwrap(),
            calc_value::CellKey::new(sheet, 13, 4).unwrap(),
        )
        .unwrap();
        session.dispatch(SkinIntent::CalculateRange { areas: vec![area] });
        drain(&mut session);
        assert_eq!(text(&session, 11), "$D11", "{backend:?}");
        assert_eq!(text(&session, 12), "R12C4", "{backend:?}");
        let at = calc_value::CellKey::new(sheet, 13, 4).unwrap();
        let page = calc_host::project(
            session.host(),
            &calc_host::ProjectionRequest { cells: vec![at] },
        )
        .unwrap();
        assert!(
            matches!(
                page.cells()[0].value(),
                calc_host::ProjectedValue::NotModeled { .. }
            ),
            "{backend:?} ReferenceStyle:=99: {:?}",
            page.cells()[0].value()
        );
    }
}

/// A Guarded grant must bind the project's host in a Full placement and write the placement's audit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_guarded_grant_denies_native_com_in_a_full_context() {
    use calc_vba::{LoadContext, policy::{Capability, PolicyMode}};
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            (
                "Module1",
                "Public Function Probe() As Long\n On Error Resume Next\n Dim o As Object\n Set o = CreateObject(\"WinHttp.WinHttpRequest.5.1\")\n Probe = Err.Number\nEnd Function\n",
            ),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", ""),
        ],
    );
    for backend in backends() {
        let context = LoadContext::default().with_policy(PolicyMode::Full);
        let session = opened(&bytes, "guarded.xlsm");
        let grant =
            calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
        let owner = calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default().with_context(context.clone()), 
            &grant,
            session.host(),
            "guarded.xlsm",
            100_000,
            Some(backend),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(context.policy(), Some(PolicyMode::Full));
        let value = owner.functions().call("Probe", &[]).unwrap();
        assert_eq!(value.as_number(), Some(429.));
        assert!(
            context.audit().unwrap().drain()
                .denied_set()
                .contains(Capability::ComActivate)
        );
    }
}

/// dc-piw0.5: VBA binds Excel and Office references from calc-object-model's descriptor
/// (real IIDs, DISPIDs, cross-library Shape -> Office.TextFrame2 -> TextRange2,
/// ListObjects, ChartObjects, Range.Formula, For Each, TypeOf Me Is Excel.Worksheet,
/// and Me.Calculate alongside Worksheet_Calculate) and routes every call to WorkbookAutomation.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_piw0_5_excel_and_office_descriptor_binding_routes_tables_charts_shapes_and_iteration() {
    let sheet_source = "\
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
 If Target.Column <> 1 Or Target.Row <> 1 Then Exit Sub
 Application.EnableEvents = False
 Me.Range(\"A1\").Value2 = \"Item\"
 Me.Range(\"B1\").Value2 = \"Amount\"
 Me.Range(\"A2\").Value2 = \"Alpha\"
 Me.Range(\"B2\").Value2 = 10
 Me.Range(\"A3\").Value2 = \"Beta\"
 Me.Range(\"B3\").Value2 = 25
 Me.Range(\"C2\").Formula = \"=B2*2\"
 Dim lo As Excel.ListObject
 Set lo = Me.ListObjects.Add(xlSrcRange, Me.Range(\"A1:B3\"), , xlYes)
 lo.Name = \"SalesTbl\"
 Dim shp As Excel.Shape
 Dim tf As Office.TextFrame2
 Set shp = Me.Shapes.AddShape(msoShapeRectangle, 10, 20, 120, 40)
 Set tf = shp.TextFrame2
 tf.TextRange.Text = \"Report Title\"
 Dim co As Excel.ChartObject
 Set co = Me.ChartObjects.Add(10, 80, 200, 120)
 co.Chart.HasTitle = True
 co.Chart.ChartTitle.Text = \"Sales Chart\"
 co.Chart.SetSourceData Me.Range(\"A1:B3\")
 Dim total As Double
 Dim cell As Excel.Range
 For Each cell In Me.Range(\"B2:B3\")
  total = total + CDbl(cell.Value2)
 Next cell
 Dim isSheet As Boolean
 isSheet = (TypeOf Me Is Excel.Worksheet)
 Application.EnableEvents = True
 Me.Calculate
 History = lo.Name & \":\" & CStr(lo.ListColumns.Count) & \":\" & shp.TextFrame2.TextRange.Text & \":\" & co.Chart.ChartTitle.Text & \":\" & CStr(total) & \":\" & CStr(Me.Range(\"C2\").Value2) & \":\" & CStr(isSheet) & \":\" & CStr(Entries)
End Sub
Private Sub Worksheet_Calculate()
 Entries = Entries + 1
End Sub
";
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "report.xlsm");
        session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
        let project = mutable_owner(&mut session, sheet_source, OWNER_STATE, 50_000, backend);
        enter(&mut session, 1, 1, "go");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?}: {:?}",
            session.workbook_event_failures()
        );
        let trace = project
            .functions()
            .call("Trace", &[])
            .unwrap()
            .as_text()
            .unwrap()
            .to_string_lossy();
        assert_eq!(
            trace, "SalesTbl:2:Report Title:Sales Chart:35:20:True:1",
            "{backend:?}"
        );
        let sheet = session.host().sheets()[0].id();
        assert_eq!(
            session.host().model().definitions().tables().len(),
            1,
            "{backend:?}: table committed"
        );
        assert_eq!(
            session.host().model().definitions().shapes(sheet).len(),
            1,
            "{backend:?}: shape committed"
        );
        assert_eq!(
            session.host().model().definitions().charts(sheet).len(),
            1,
            "{backend:?}: chart committed"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_piw0_11_1_chart_series_arrays_have_one_dimension() {
    let sheet_source = r#"
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
 If Target.Column <> 1 Or Target.Row <> 1 Then Exit Sub
 Dim co As Excel.ChartObject
 Set co = Me.ChartObjects.Add(10, 80, 200, 120)
 co.Chart.SetSourceData Me.Range("A3:B5"), xlColumns
 Dim s As Excel.Series
 Set s = co.Chart.SeriesCollection(1)
 Dim y As Variant, x As Variant, second As Long
 y = s.Values
 x = s.XValues
 History = CStr(LBound(y)) & ":" & CStr(UBound(y)) & ":" & CStr(LBound(x)) & ":" & CStr(UBound(x))
 On Error Resume Next
 second = UBound(y, 2)
 History = History & ":" & CStr(Err.Number)
 Err.Clear
 On Error GoTo 0
 History = History & ":" & CStr(y(1)) & ":" & CStr(y(2)) & ":" & CStr(x(1)) & ":" & CStr(x(2))
End Sub
"#;
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "series-arrays.xlsm");
        for (row, left, right) in [(3, "Item", "Amount"), (4, "Alpha", "10"), (5, "Beta", "25")] {
            enter(&mut session, row, 1, left);
            enter(&mut session, row, 2, right);
        }
        let project = mutable_owner(&mut session, sheet_source, OWNER_STATE, 50_000, backend);
        enter(&mut session, 1, 1, "go");
        let trace = project.functions().call("Trace", &[]).unwrap();
        assert_eq!(
            trace.as_text().unwrap().to_string_lossy(),
            "1:2:1:2:9:10:25:Alpha:Beta",
            "{backend:?}: {:?}",
            session.workbook_event_failures()
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_oxh8w_2_vba_formats_a_report_total_through_the_descriptor() {
    let sheet_source = r#"
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
 If Target.Column <> 1 Then Exit Sub
 Dim totals As Excel.Range
 Set totals = Me.Range("D:D")
 totals.NumberFormat = "0.00"
 History = CStr(totals.NumberFormat) & ":" & CStr(Me.Range("D2").Text)
End Sub
"#;
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "format-report.xlsm");
        enter(&mut session, 2, 4, "=15+15");
        drain(&mut session);
        let project = mutable_owner(&mut session, sheet_source, OWNER_STATE, 10_000, backend);
        enter(&mut session, 1, 1, "go");
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?}: {:?}",
            session.workbook_event_failures()
        );
        let trace = project.functions().call("Trace", &[]).unwrap();
        assert_eq!(
            trace.as_text().unwrap().to_string_lossy(),
            "0.00:30.00",
            "{backend:?}"
        );
        assert_eq!(value(&session, 2, 4).as_number(), Some(30.0), "{backend:?}");
    }
}

/// Excel Q13: a late-bound Let through a read-only table member writes the returned
/// range's default value. An object assignment to the property itself raises 438.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn late_bound_table_range_let_writes_values_and_set_raises_438() {
    let sheet_source = r#"
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
 If Target.Column <> 1 Or Target.Row <> 1 Then Exit Sub
 Application.EnableEvents = False
 Me.Range("A1").Value2 = "H1"
 Me.Range("B1").Value2 = "H2"
 Me.Range("A2").Value2 = 1
 Me.Range("B2").Value2 = 2
 Me.Range("A3").Value2 = 3
 Me.Range("B3").Value2 = 4
 Dim lo As Object
 Set lo = Me.ListObjects.Add(xlSrcRange, Me.Range("A1:B3"), , xlYes)
 On Error Resume Next
 Set lo.Range = Me.Range("D1")
 History = CStr(Err.Number)
 Err.Clear
 On Error GoTo 0
 lo.DataBodyRange = 5
 lo.HeaderRowRange = "z"
 History = History & ":" & CStr(Me.Range("A2").Value2) & ":" & CStr(Me.Range("B3").Value2)
 History = History & ":" & CStr(Me.Range("A1").Value2) & ":" & CStr(Me.Range("B1").Value2)
 History = History & ":" & CStr(Me.ListObjects.Count)
 lo.Range = 9
 History = History & ":" & CStr(Me.Range("A1").Value2) & ":" & CStr(Me.Range("B3").Value2)
 History = History & ":" & CStr(Me.ListObjects.Count)
 Application.EnableEvents = True
End Sub
"#;
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "table-let.xlsm");
        let project = mutable_owner(&mut session, sheet_source, OWNER_STATE, 50_000, backend);
        enter(&mut session, 1, 1, "go");
        let trace = project.functions().call("Trace", &[]).unwrap();
        let trace = trace.as_text().unwrap().to_string_lossy();
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?} at {trace}: {:?}",
            session.workbook_event_failures()
        );
        assert_eq!(trace, "438:5:5:z:z2:1:9:9:0", "{backend:?}");
    }
}

/// dc-oxh8w.71: Excel's own enumeration constants resolve in a project (here the XlFilterAction, XlDirection,
/// XlLookAt, XlSortOrder, XlSheetVisibility and XlPasteType members), with the values Excel documents; a name
/// that does not resolve would read as Empty (0) in a module without Option Explicit.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn documented_excel_enum_constants_resolve_with_their_values() {
    let sheet_source = r#"
Option Explicit
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
 History = xlFilterInPlace & ":" & xlFilterCopy & ":" & xlDown & ":" & xlUp & ":" & xlToLeft & ":" & xlToRight
 History = History & ":" & xlWhole & ":" & xlPart & ":" & xlAscending & ":" & xlDescending
 History = History & ":" & xlSheetVisible & ":" & xlSheetHidden & ":" & xlSheetVeryHidden
 History = History & ":" & xlPasteAll & ":" & xlPasteValues & ":" & xlPasteFormulas & ":" & xlPasteFormats
 History = History & ":" & xlSparkColumn & ":" & msoPictureBlackAndWhite
End Sub
"#;
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "enums.xlsm");
        let project = mutable_owner(&mut session, sheet_source, OWNER_STATE, 50_000, backend);
        enter(&mut session, 1, 1, "go");
        let trace = project.functions().call("Trace", &[]).unwrap();
        let trace = trace.as_text().unwrap().to_string_lossy();
        assert!(
            session.workbook_event_failures().failures.is_empty(),
            "{backend:?} at {trace}: {:?}",
            session.workbook_event_failures()
        );
        assert_eq!(
            trace,
            "1:2:-4121:-4162:-4159:-4161:1:2:1:2:-1:0:2:-4104:-4163:-4123:-4122:2:3",
            "{backend:?}"
        );
    }
}

/// dc-1nbp.7: Worksheet and Workbook objects (`Me.Range`, `Worksheets("S").Range`,
/// `ThisWorkbook.Worksheets("S").Range`, `Range.Cells`, `Range.Value2` reads/writes,
/// including late-bound `Worksheets("S").Range(...).Cells(r, c)`) run over the existing
/// event session loan in both Automatic and Manual modes with exact values and handler order.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1nbp_7_worksheet_and_workbook_event_objects_over_session_loan_in_both_modes() {
    use calc_host::{SheetEdit, SheetKey, SheetName};
    use calc_host_vba::{ModuleSource, ModuleTarget};

    let sheet_source = "\
Private Sub Worksheet_Change(ByVal Target As Excel.Range)
 History = History & \"Chg:\" & Target.Address(False, False) & \";\"
 If Target.Column <> 1 Or Target.Row <> 1 Then Exit Sub
 Dim v As Double
 v = CDbl(Target.Value2)
 Me.Range(\"C1\").Value2 = v * 10
 Worksheets(\"S\").Range(\"D1\").Value2 = CDbl(Me.Range(\"C1\").Value2) + 1
 ThisWorkbook.Worksheets(\"S\").Range(\"E1\").Value2 = CDbl(Worksheets(\"S\").Range(\"D1\").Value2) + 2
 Me.Range(\"A1:B2\").Cells(2, 2).Value2 = v + 5
 Worksheets(\"S\").Range(\"A1:B2\").Cells(2, 2).Value2 = CDbl(Me.Range(\"A1:B2\").Cells(2, 2).Value2) + 100
 Worksheets(\"S\").Cells(3, 1) = 77
 Dim wb As Object
 Set wb = ThisWorkbook
 wb.Worksheets(\"S\").Cells(3, 2).Value2 = 88
End Sub
Private Sub Worksheet_Calculate()
 History = History & \"Calc;\"
End Sub
";
    for backend in backends() {
        for include_this_workbook in [false, true] {
            for manual in [false, true] {
                let mut session = opened(&calc_host::blank_package(), "p22.xlsm");
                assert!(
                    session
                        .dispatch(SkinIntent::Edit {
                            edits: vec![calc_host::CellEdit::Sheet(SheetEdit::Insert {
                                key: SheetKey::new(2),
                                name: SheetName::new(
                                    calc_value::ExcelText::from_interop_assignment("S")
                                )
                                .unwrap(),
                                position: std::num::NonZeroU32::new(2).unwrap(),
                            })],
                        })
                        .accepted()
                );
                let sheet1 = session.host().sheets()[0].id();
                let sheet_s = session.host().sheets()[1].id();
                // Install formulas before attaching event handlers, then calculate baseline.
                session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
                assert!(
                    session
                        .dispatch(SkinIntent::EnterCell {
                            at: calc_value::CellKey::new(sheet1, 1, 6).unwrap(),
                            text: "=C1+S!D1+S!E1+B2+S!B2".into(),
                        })
                        .accepted()
                );
                assert!(
                    session
                        .dispatch(SkinIntent::EnterCell {
                            at: calc_value::CellKey::new(sheet_s, 1, 6).unwrap(),
                            text: "=D1+E1+B2".into(),
                        })
                        .accepted()
                );
                session.dispatch(SkinIntent::Recalculate);
                drain(&mut session);
                if !manual {
                    session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Automatic));
                    drain(&mut session);
                }

                let mut modules = vec![
                    ModuleSource {
                        name: "Api".into(),
                        source: OWNER_STATE.into(),
                        target: ModuleTarget::Standard,
                    },
                    ModuleSource {
                        name: "Sheet1".into(),
                        source: sheet_source.into(),
                        target: ModuleTarget::Worksheet(sheet1),
                    },
                ];
                if include_this_workbook {
                    modules.push(ModuleSource {
                        name: "ThisWorkbook".into(),
                        source: String::new(),
                        target: ModuleTarget::Workbook,
                    });
                }
                let project = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
                    session.host(),
                    "p22.xlsm",
                    &modules,
                    50_000,
                    Some(backend),
                )
                .unwrap();
                project.clone().install(&mut session);

                enter(&mut session, 1, 1, "3");
                assert!(
                    session.workbook_event_failures().failures.is_empty(),
                    "{backend:?} wb={include_this_workbook} manual={manual}: {:?}",
                    session.workbook_event_failures()
                );

                let cell_num = |session: &HostSession, sheet: calc_value::SheetId, r, c| {
                    let at = calc_value::CellKey::new(sheet, r, c).unwrap();
                    let page = calc_host::project(
                        session.host(),
                        &calc_host::ProjectionRequest { cells: vec![at] },
                    )
                    .unwrap();
                    match page.cells()[0].value() {
                        calc_host::ProjectedValue::Literal(v)
                        | calc_host::ProjectedValue::Calculated { value: v, .. } => {
                            v.as_number().unwrap()
                        }
                        other => panic!("unexpected value at ({r},{c}): {other:?}"),
                    }
                };
                assert_eq!(cell_num(&session, sheet1, 1, 3), 30.0);
                assert_eq!(cell_num(&session, sheet_s, 1, 4), 31.0);
                assert_eq!(cell_num(&session, sheet_s, 1, 5), 33.0);
                assert_eq!(cell_num(&session, sheet1, 2, 2), 8.0);
                assert_eq!(cell_num(&session, sheet_s, 2, 2), 108.0);
                assert_eq!(cell_num(&session, sheet_s, 3, 1), 77.0);
                assert_eq!(cell_num(&session, sheet_s, 3, 2), 88.0);

                let stale_zero = |session: &HostSession, sheet: calc_value::SheetId, r, c| {
                    let at = calc_value::CellKey::new(sheet, r, c).unwrap();
                    let page = calc_host::project(
                        session.host(),
                        &calc_host::ProjectionRequest { cells: vec![at] },
                    )
                    .unwrap();
                    matches!(
                        page.cells()[0].value(),
                        calc_host::ProjectedValue::Stale(stale)
                            if stale.last_value().and_then(|v| v.as_number()) == Some(0.0)
                    )
                };
                let trace = || {
                    project
                        .functions()
                        .call("Trace", &[])
                        .unwrap()
                        .as_text()
                        .unwrap()
                        .to_string_lossy()
                };
                if manual {
                    assert_eq!(
                        trace(),
                        "Chg:A1;Chg:C1;Chg:B2;",
                        "{backend:?} wb={include_this_workbook} manual pre-recalc"
                    );
                    assert!(stale_zero(&session, sheet1, 1, 6));
                    assert!(stale_zero(&session, sheet_s, 1, 6));
                    session.dispatch(SkinIntent::Recalculate);
                    drain(&mut session);
                    assert_eq!(
                        trace(),
                        "Chg:A1;Chg:C1;Chg:B2;Calc;",
                        "{backend:?} wb={include_this_workbook} manual post-recalc"
                    );
                } else {
                    assert_eq!(
                        trace(),
                        "Chg:A1;Calc;Chg:C1;Calc;Calc;Calc;Chg:B2;Calc;",
                        "{backend:?} wb={include_this_workbook} automatic"
                    );
                }
                assert_eq!(cell_num(&session, sheet1, 1, 6), 210.0);
                assert_eq!(cell_num(&session, sheet_s, 1, 6), 172.0);
            }
        }
    }
}

/// A handler is compiled when its event first comes: what the compiler says is the reported reason (dc-jiaqa).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_handler_that_does_not_compile_reports_the_compilers_message() {
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsm");
        let source = "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n \
                      History = Excel.XlSheetVisibility.xlNoSuchState\nEnd Sub\n";
        let _project = mutable_owner(&mut session, source, OWNER_STATE, 10_000, backend);
        enter(&mut session, 1, 1, "7");
        let failures = session.take_workbook_event_failures().failures;
        assert_eq!(failures.len(), 1, "{backend:?}: {failures:?}");
        let reason = &failures[0].reason;
        assert!(reason.contains("does not compile") && reason.contains("xlNoSuchState"), "{backend:?}: {reason}");
    }
}

/// dc-1nbp.7: multi-area writes through Worksheet/Workbook objects keep the same typed
/// refusals (unmaskable by `On Error Resume Next`, atomic on the sheet) as Application.Range.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1nbp_7_typed_refusals_stay_through_error_handling() {
    use calc_host::{SheetEdit, SheetKey, SheetName};
    for backend in backends() {
        for (label, stmt) in [("spreadsheet_xml", "Dim Held: Held = Worksheets(\"S\").Range(\"D1\").Value(11)")] {
            let mut session = opened(&calc_host::blank_package(), "multi.xlsm");
            session.dispatch(SkinIntent::SetCalcMode(calc_host::CalcMode::Manual));
            assert!(
                session
                    .dispatch(SkinIntent::Edit {
                        edits: vec![calc_host::CellEdit::Sheet(SheetEdit::Insert {
                            key: SheetKey::new(2),
                            name: SheetName::new(calc_value::ExcelText::from_interop_assignment(
                                "S"
                            ))
                            .unwrap(),
                            position: std::num::NonZeroU32::new(2).unwrap(),
                        })],
                    })
                    .accepted()
            );
            let source = format!(
                "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n \
                 If Target.Column <> 1 Or Target.Row <> 1 Then Exit Sub\n \
                 On Error Resume Next\n \
                 {stmt}\n \
                 History = \"after:\" & CStr(Err.Number)\n\
                 End Sub\n"
            );
            let _project = mutable_owner(&mut session, &source, OWNER_STATE, 20_000, backend);
            enter(&mut session, 1, 1, "7");
            let failures = session.take_workbook_event_failures();
            assert_eq!(
                failures.failures.len(),
                1,
                "{backend:?} {label}: {failures:?}"
            );
            assert!(
                failures.failures[0].reason.contains("dc-1nbp.6"),
                "{backend:?} {label}: {:?}",
                failures.failures[0]
            );
            let sheet_s = session.host().sheets()[1].id();
            assert!(
                session
                    .host()
                    .model()
                    .cell(calc_value::CellKey::new(sheet_s, 1, 4).unwrap())
                    .is_none(),
                "{backend:?} {label}: S!D1 stayed clean"
            );
        }
    }
}

/// A designer (UserForm) module, loads as a
/// class (dc-oxh8w.73); neither refuses admission any more.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn project_designer_modules_are_admitted_as_classes() {
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    for replacement in ["BaseClass=ProbeEvents"] {
        let bytes =
            vba_project::replace_project_declaration(original, "Class=ProbeEvents", replacement);
        let session = opened(&bytes, "designer.xlsm");
        calc_host_vba::prepare_file_project_with_events(&calc_host_vba::Placement::thread_default(), 
            &grant(),
            session.host(),
            "designer.xlsm",
            100_000,
            None,
            false,
        )
        .unwrap_or_else(|error| panic!("{replacement}: {error}"));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_zd4cx_workbooks_open_activates_and_sets_read_only_before_workbook_open() {
    use std::rc::Rc;

    const OPEN_BOOK: &str = "Private Sub Workbook_Open()\n ThisWorkbook.Worksheets(1).Range(\"D1\").Value = ActiveWorkbook.Name & \"|\" & CStr(ThisWorkbook.ReadOnly) & \"|\" & CStr(Workbooks.Count) & \"|\" & ActiveSheet.Parent.Name & \"|\" & ActiveWindow.Caption\nEnd Sub\n";
    let target_bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", "Option Explicit\n"),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", ""),
            ("ThisWorkbook", OPEN_BOOK),
        ],
    );
    let mut caller_session = opened(LOCAL, "CallerBook.xlsm");
    let caller = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        caller_session.host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: r#"
Public Function OpenPair() As String
 Dim b1 As Workbook
 Set b1 = Workbooks.Open("OpenedRo.xlsm", 0, True)
 Dim r1 As String
 r1 = b1.Worksheets(1).Range("D1").Value
 Dim b2 As Workbook
 Set b2 = Workbooks.Open("OpenedRw.xlsm")
 Dim r2 As String
 r2 = b2.Worksheets(1).Range("D1").Value
 b2.Close False
 b1.Close False
 OpenPair = r1 & " ; " & r2
End Function
"#.into(),
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    let payload = Rc::new(target_bytes);
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: Some(Rc::new(move |path: &str| {
            if matches!(path, "OpenedRo.xlsm" | "OpenedRw.xlsm") {
                Ok((*payload).clone())
            } else {
                Err("missing".into())
            }
        })),
        saver: None,
        grant: Some(grant()),
    });
    let record = caller.run_procedure(&mut caller_session, "Module1.OpenPair", &[]);
    calc_host::automation::set_book_factory(None);
    let output = match record.outcome {
        calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) => text,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(
        output,
        "OpenedRo.xlsm|True|2|OpenedRo.xlsm|OpenedRo.xlsm ; OpenedRw.xlsm|False|3|OpenedRw.xlsm|OpenedRw.xlsm"
    );
}

/// dc-cmruz: Excel compiles an assignment to a default member of a returned object whose
/// source is a global function (`Range("B2") = 50`, `Cells(1, 1) = x`,
/// `Range("A1").Offset(1, 0) = y`); the corpus projects that use them must be admitted.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_cmruz_default_member_assignment_to_a_global_range_call_compiles() {
    use calc_host_vba::{ModuleSource, ModuleTarget};
    for body in [
        "Range(\"B2\") = 50",
        "Cells(2, 1) = 7",
        "Range(\"A3\").Offset(1, 0) = 9",
        "Range(\"B6\") = Range(\"B5\").Value",
        "ActiveSheet.Cells(1, 1) = 3",
        "Sheets(\"Sheet1\").Range(\"A1\") = 3",
    ] {
        let session = opened(&calc_host::blank_package(), "cmruz.xlsm");
        let source = format!("Public Sub Go()\n {body}\nEnd Sub\n");
        let modules = vec![ModuleSource {
            name: "Module1".into(),
            source,
            target: ModuleTarget::Standard,
        }];
        let prepared = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), session.host(), "cmruz.xlsm", &modules, 50_000, Some(calc_vba::Backend::Interpreter));
        assert!(prepared.is_ok(), "{body}: {:?}", prepared.err());
    }
}

/// dc-z34rd (rw13 finding 2): the same assignments must also RUN. A late-bound receiver
/// (`Sheets("Sheet1")`, `ActiveSheet`) reaches `Range("A1") = 3` as a Put on `Range`, whose getter
/// takes arguments; Excel indexes the getter with the leading arguments and assigns the last.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_z34rd_late_bound_range_assignment_runs() {
    use calc_host_vba::{ModuleSource, ModuleTarget};
    for body in [
        "Sheets(\"Sheet1\").Range(\"A1\") = 3",
        "ActiveSheet.Range(\"A1\") = 3",
        "ActiveSheet.Cells(1, 1) = 3",
        "ActiveSheet.Range(\"A1\").Offset(0, 0) = 3",
    ] {
        let mut session = opened(&calc_host::blank_package(), "z34rd.xlsm");
        let source = format!(
            "Public Function Go() As String\n {body}\n Go = CStr(Sheets(\"Sheet1\").Range(\"A1\").Value)\nEnd Function\n"
        );
        let modules = vec![ModuleSource { name: "Module1".into(), source, target: ModuleTarget::Standard }];
        let prepared =
            calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), session.host(), "z34rd.xlsm", &modules, 50_000, Some(calc_vba::Backend::Interpreter))
                .unwrap_or_else(|e| panic!("{body}: {e:?}"));
        let record = prepared.run_procedure(&mut session, "Module1.Go", &[]);
        match record.outcome {
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(t)) => {
                assert_eq!(t, "3", "{body}")
            }
            other => panic!("{body}: {other:?}"),
        }
    }
}

/// Excel 16.0.20625, mac1 Windows case 15. A renamed or missing worksheet code name
/// leaves the saved component behind and binds a new document to the worksheet.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn changed_worksheet_code_name_binds_a_new_document_and_preserves_the_old_source() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    use support::d1::{part_text, replace_part};

    let old_source = "Private Sub StoredMarker()\nEnd Sub\n";
    for (persisted, replacement) in [(Some("ProbeOther"), "ProbeOther"), (None, "Sheet2")] {
        let source = format!(
            r#"
Option Explicit
Public Sub NewBinding()
    {replacement}.Range("A1").Value2 = 17
End Sub

Public Sub OldBinding()
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = 23
    Sheet1.Range("B1").Value2 = 99
End Sub
"#
        );
        let bytes = source_vba_package(&[
            SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: &source },
            SourceModule { name: "Sheet1", kind: SourceModuleKind::Worksheet, source: old_source },
        ])
        .unwrap();
        let part = "xl/worksheets/sheet1.xml";
        let sheet = part_text(&bytes, part);
        assert!(sheet.contains(" codeName=\"Sheet1\""));
        let attr = persisted.map(|name| format!(" codeName=\"{name}\"")).unwrap_or_default();
        let changed = sheet.replace(" codeName=\"Sheet1\"", &attr);
        let bytes = replace_part(&bytes, part, changed.as_bytes());
        let name = "detached-sheet-document.xlsm";
        let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
        for backend in backends() {
            let mut session = opened(&bytes, name);
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime);
            let project = calc_host_vba::open_file_project(
                &placement, &grant, &mut session, name, 100_000, Some(backend),
            )
            .unwrap()
            .unwrap();
            let kept = calc_host_vba::file_module_source(session.host(), "Sheet1").unwrap().unwrap();
            assert!(kept.contains("Private Sub StoredMarker()"));
            let old = project.run_procedure(&mut session, "Module1.OldBinding", &[]);
            assert!(
                matches!(&old.outcome, calc_host_vba::Outcome::Failed(why)
                    if why.contains("Method or data member not found") && why.contains("Range")),
                "{replacement} {backend:?}: {:?}", old.outcome,
            );
            let new = project.run_procedure(&mut session, "Module1.NewBinding", &[]);
            assert_eq!(new.outcome, calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Empty));
            assert!(new.denials.is_empty());
            let state = session.host().model();
            let sheet = state.sheets()[0].id();
            let bound = calc_value::CellKey::new(sheet, 1, 1).unwrap();
            let detached = calc_value::CellKey::new(sheet, 1, 2).unwrap();
            assert!(matches!(state.cell(bound), Some(calc_host::CellInput::Number(n)) if n.get() == 17.0));
            assert!(state.cell(detached).is_none());
        }
    }
}

/// Excel 16.0.20625, CalcVBA dc-jz14k.19. A bare function target is still a call
/// that needs its required arguments before VBA can examine its default member.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_bare_vba_assignment_target_still_needs_its_argument() {
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: "Private Function NeedsArg(ByVal n As Long) As Variant\n\
                     NeedsArg = n\n\
                 End Function\n\
                 Public Sub Probe()\n\
                     ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = 99\n\
                     NeedsArg = 17\n\
                 End Sub\n",
    }])
    .unwrap();
    let name = "required-assignment-argument.xlsm";
    let mut session = opened(&bytes, name);
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    let project = calc_host_vba::open_file_project(
        &placement,
        &grant,
        &mut session,
        name,
        100_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap()
    .unwrap();
    let probe = project.run_procedure(&mut session, "Module1.Probe", &[]);
    assert!(
        matches!(&probe.outcome, calc_host_vba::Outcome::Failed(why) if why.contains("Argument not optional")),
        "{probe:?}"
    );
    let model = session.host().model();
    let a1 = calc_value::CellKey::new(model.sheets()[0].id(), 1, 1).unwrap();
    assert!(model.cell(a1).is_none());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn legacy_chart_sheet_binds_its_vba_document_code_name() {
    check_legacy_chart_document(false);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn legacy_chart_sheet_binds_its_document_when_the_plot_is_unavailable() {
    check_legacy_chart_document(true);
}

/// An .xls with a worksheet Data (A1 = 17) and a chart sheet Trend whose VBA document module ChartProbe holds
/// `chart_source`; Module1 has Probe, ProbeName (activates the worksheet, where a
/// session before this one may have left the chart sheet in front, then the chart sheet) and ReadMark (Data!B1).
fn legacy_chart_book(three_dimensional: bool, chart_source: &str) -> Vec<u8> {
    use calc_doc::{SourceModule, SourceModuleKind};
    use std::io::{Cursor, Read, Write};
    use std::path::Path;
    use xls_kit::{Sheet, art, ptg};

    let code_name = |name: &str| {
        let mut body = (name.len() as u16).to_le_bytes().to_vec();
        body.push(0);
        body.extend_from_slice(name.as_bytes());
        xls_kit::record(0x01BA, &body)
    };
    let globals = [
        xls_kit::supbook_self(2),
        xls_kit::extern_sheet(&[(0, 0, 0)]),
    ]
    .concat();
    let chart = art::chart(
        &[(
            "Values",
            ptg::area3d(0, (0, 1), (0, 0), 0),
            ptg::area3d(0, (0, 1), (1, 1), 0),
        )],
        0,
        "Trend",
    );
    let mut chart_records =
        chart[xls_kit::bof(0x0020).len()..chart.len() - xls_kit::eof().len()].to_vec();
    if three_dimensional {
        let bar = xls_kit::record(0x1017, &xls_kit::u16s(&[0, 150, 0]));
        let bar_start = chart_records
            .windows(bar.len())
            .position(|bytes| bytes == bar)
            .unwrap();
        let after_bar = bar_start + bar.len();
        // MS-XLS 2.4.46: rotation, elevation, perspective, height, depth, gap, flags.
        let chart3d = xls_kit::record(0x103A, &xls_kit::u16s(&[20, 15, 30, 100, 100, 150, 1]));
        chart_records.splice(after_bar..after_bar, chart3d);
    }
    chart_records.extend(code_name("ChartProbe"));
    let workbook = xls_kit::workbook_stream(
        false,
        &globals,
        &[
            Sheet::worksheet("Data", xls_kit::number(0, 1, 17.0)),
            Sheet {
                kind: 2,
                ..Sheet::worksheet("Trend", chart_records)
            },
        ],
    );

    let project_bytes = calc_doc::write_vba_project(&[
        SourceModule {
            name: "Module1",
            kind: SourceModuleKind::Standard,
            source: "Public Function Probe() As Long\n Probe = ChartProbe.ChartType\nEnd Function\n\
                     Public Function ProbeName() As String\n Worksheets(\"Data\").Activate\n ChartProbe.Activate\n ProbeName = ActiveChart.Name\nEnd Function\n\
                     Public Function ReadMark() As Variant\n ReadMark = Worksheets(\"Data\").Range(\"B1\").Value\nEnd Function\n",
        },
        SourceModule {
            name: "ChartProbe",
            kind: SourceModuleKind::Worksheet,
            source: chart_source,
        },
    ])
    .unwrap();
    // The test writer supplies the worksheet base class for document modules. The BIFF chart
    // document uses Excel's Chart coclass as its base.
    let project = calc_vba::read_office_project(&project_bytes).unwrap();
    let chart_module = project
        .modules()
        .iter()
        .find(|module| module.name == "ChartProbe")
        .unwrap();
    let chart_source = chart_module.source.replace(
        "00020820-0000-0000-C000-000000000046",
        "00020821-0000-0000-C000-000000000046",
    );
    assert_ne!(chart_source, chart_module.source);
    let chart_stream = calc_doc::compress_vba_stream(chart_source.as_bytes()).unwrap();

    let mut project_file = cfb::CompoundFile::open(Cursor::new(project_bytes)).unwrap();
    let streams: Vec<_> = project_file
        .walk()
        .filter(|entry| entry.is_stream())
        .map(|entry| entry.path().to_path_buf())
        .collect();
    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
    file.create_stream("/Workbook")
        .unwrap()
        .write_all(&workbook)
        .unwrap();
    for path in streams {
        let target = Path::new("/_VBA_PROJECT_CUR").join(path.strip_prefix("/").unwrap());
        file.create_storage_all(target.parent().unwrap()).unwrap();
        let mut stream = file.create_stream(target).unwrap();
        if path == Path::new("/VBA/ChartProbe") {
            stream.write_all(&chart_stream).unwrap();
        } else {
            let mut bytes = Vec::new();
            project_file
                .open_stream(path)
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            stream.write_all(&bytes).unwrap();
        }
    }
    let bytes = file.into_inner().into_inner();
    bytes
}

fn check_legacy_chart_document(three_dimensional: bool) {
    let bytes = legacy_chart_book(three_dimensional, "Option Explicit\n");
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let file_name = "chart-document.xls";
        let mut session = opened(&bytes, file_name);
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()),
            &grant,
            &mut session,
            file_name,
            100_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        let name = project.run_procedure(&mut session, "Module1.ProbeName", &[]);
        match name.outcome {
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) => {
                assert_eq!(text, "Trend");
            }
            other => panic!("{backend:?}: {other:?}"),
        }
        let chart_type = project.run_procedure(&mut session, "Module1.Probe", &[]).outcome;
        if three_dimensional {
            assert!(
                matches!(chart_type, calc_host_vba::Outcome::Refused { .. }),
                "{backend:?}: {chart_type:?}"
            );
        } else {
            assert_eq!(
                chart_type,
                calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Number(51.0)),
                "{backend:?}"
            );
        }
    }
}

/// mvr1 finding 5 (dc-u1il1): Excel runs a chart sheet module's `Chart_Activate` when the chart sheet is activated, and so
/// does DNA Calc on both backends. It must never admit a handler and skip it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn chart_sheet_activate_handler_runs() {
    let bytes = legacy_chart_book(
        false,
        "Private Sub Chart_Activate()\n Worksheets(\"Data\").Range(\"B1\").Value = 7\nEnd Sub\n",
    );
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let file_name = "chart-events.xls";
        let mut session = opened(&bytes, file_name);
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()),
            &grant,
            &mut session,
            file_name,
            100_000,
            Some(backend),
        );
        let project = project.unwrap_or_else(|refusal| panic!("{backend:?}: {refusal}")).expect("the file has a project");
        let shown = project.run_procedure(&mut session, "Module1.ProbeName", &[]).outcome;
        assert!(matches!(shown, calc_host_vba::Outcome::Success(_)), "{backend:?}: {shown:?}");
        let mark = project.run_procedure(&mut session, "Module1.ReadMark", &[]).outcome;
        assert_eq!(
            mark,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Number(7.0)),
            "{backend:?}: Chart_Activate did not run"
        );
    }
}

/// The fast route for event handlers can't take `Err` as an object, or a method with arguments by name on an object the
/// compiler doesn't know. Workbooks of the web lost all their macros to one such procedure that a handler calls.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_handler_that_the_fast_route_cannot_take_still_runs() {
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", "Public Seen As Long\nPublic Function Ask() As Long\n Sheets(1).Range(\"D1\").Value = 1\n Ask = Seen\nEnd Function\n"),
            ("PrivateModule", "Option Private Module\n"),
            (
                "Sheet1",
                "Private Sub Worksheet_Change(ByVal Target As Range)\n Note\nEnd Sub\nPrivate Sub Note()\n Dim e As Object, s As Object\n Set e = Err\n Set s = Sheets(1)\n s.Protect \"x\", UserInterfaceOnly:=True\n s.Unprotect \"x\"\n Seen = Seen + 1 + e.Number\nEnd Sub\n",
            ),
            ("ThisWorkbook", ""),
        ],
    );
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let file_name = "slow-handlers.xlsm";
        let mut session = opened(&bytes, file_name);
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()),
            &grant,
            &mut session,
            file_name,
            100_000,
            Some(backend),
        )
        .unwrap_or_else(|refusal| panic!("{backend:?}: {refusal}"))
        .expect("the file has a project");
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Ask", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Number(1.0)),
            "{backend:?}"
        );
    }
}

/// A document module may name a procedure of its own `Worksheet_` or `Workbook_` something: only the names of Excel's
/// events are handlers. A workbook of the web lost all its macros to a `Worksheet_Change_Handler`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_document_procedure_that_only_looks_like_an_event_is_an_ordinary_one() {
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[
            ("Module1", "Public Function Ask() As Long\n Ask = ThisWorkbook.Workbook_Total(3)\nEnd Function\n"),
            ("PrivateModule", "Option Private Module\n"),
            ("Sheet1", "Public Sub Worksheet_Change_Handler(ByVal Target As Range)\nEnd Sub\n"),
            ("ThisWorkbook", "Public Function Workbook_Total(ByVal n As Long) As Long\n Workbook_Total = n * 2\nEnd Function\n"),
        ],
    );
    let grant = calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let file_name = "looks-like-events.xlsm";
        let mut session = opened(&bytes, file_name);
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()),
            &grant,
            &mut session,
            file_name,
            100_000,
            Some(backend),
        )
        .unwrap_or_else(|refusal| panic!("{backend:?}: {refusal}"))
        .expect("the file has a project");
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Ask", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Number(6.0)),
            "{backend:?}"
        );
    }
}

/// `Range("[Book]Sheet!A1")` is that workbook's range, whichever workbook is active.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_address_that_names_a_workbook_is_in_that_workbook() {
    use std::{cell::RefCell, rc::Rc};
    const SOURCE: &str = "Public Function Ask() As String
 Dim a As Workbook, b As Workbook
 Set a = Workbooks.Add
 Set b = Workbooks.Add
 a.Worksheets(1).Range(\"B2\").Value = 5
 b.Activate
 Range(\"[\" & a.Name & \"]Sheet1!C3\").Value = 7
 Ask = Range(\"'[\" & a.Name & \"]Sheet1'!$B$2\").Value & \"/\" & a.Worksheets(1).Range(\"C3\").Value & \"/\" & (Range(\"[\" & a.Name & \"]Sheet1!B2\").Parent.Parent.Name = a.Name)
 Ask = Ask & \"/\" & (Range(\"[\" & b.Name & \"]Sheet1!B2\").Parent.Parent.Name = b.Name) & \"/\" & (ActiveWorkbook.Name = b.Name)
 On Error Resume Next
 Ask = Ask & \"/\" & Range(\"[no such book]Sheet1!B2\").Value
 Ask = Ask & Err.Number
End Function
";
    let runtime = calc_host::automation::HostRuntime::new();
    let session = Rc::new(RefCell::new(opened(LOCAL, "CallerBook.xlsm")));
    runtime.adopt(session.clone());
    calc_host_vba::install_application_in(&runtime, calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: None,
        loader: None,
        saver: None,
        grant: Some(grant()),
    });
    let caller = calc_host_vba::prepare(
        &calc_host_vba::Placement::new_book_in(&runtime),
        session.borrow().host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: SOURCE.into(),
        }],
        1_000_000,
        None,
    )
    .unwrap();
    let record = caller.run_procedure(&mut session.borrow_mut(), "Module1.Ask", &[]);
    assert_eq!(
        record.outcome,
        calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("5/7/True/True/True1004".into()))
    );
}

/// dc-9spk9 (rw13 finding 3): a template whose `Workbook_Open` itself calls
/// `Workbooks.Add(Template:=...)` re-enters the factory while it is naming the book; that
/// panicked with a RefCell `BorrowMutError`.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_9spk9__template_workbook_open_may_add_another_template_book() {
    use std::rc::Rc;

    // The nested add runs once: Workbooks.Count stops the recursion.
    const OPEN_BOOK: &str = "Private Sub Workbook_Open()\n If Workbooks.Count < 3 Then\n  Workbooks.Add Template:=\"Tpl.xlsm\"\n End If\nEnd Sub\n";
    let target_bytes = vba_project::replace_sources(
        LOCAL,
        &[("Module1", "Option Explicit\n"), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", OPEN_BOOK)],
    );
    let mut caller_session = opened(LOCAL, "CallerBook.xlsm");
    let caller = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        caller_session.host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: "Public Function AddIt() As String\n Dim b As Workbook\n Set b = Workbooks.Add(Template:=\"Tpl.xlsm\")\n AddIt = b.Name & \"|\" & CStr(Workbooks.Count)\nEnd Function\n".into(),
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    let payload = Rc::new(target_bytes);
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: Some(Rc::new(move |path: &str| if path == "Tpl.xlsm" { Ok((*payload).clone()) } else { Err("missing".into()) })),
        saver: None,
        grant: Some(grant()),
    });
    let record = caller.run_procedure(&mut caller_session, "Module1.AddIt", &[]);
    calc_host::automation::set_book_factory(None);
    let output = match record.outcome {
        calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) => text,
        other => panic!("unexpected outcome: {other:?}"),
    };
    // The outer add names its book first (Tpl1); the nested one inside its Workbook_Open is Tpl2.
    assert_eq!(output, "Tpl1|3");
}

/// dc-9spk9 (rw13 finding 11): `Workbook.Close(True)` raises `AfterSave` once the file is written, so a saver that
/// fails gives `AfterSave(False)` (it gave `True`: the event fired when the bytes were built, before the saver ran).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_9spk9__close_saving_raises_after_save_after_the_file_is_written() {
    use std::rc::Rc;

    const AFTER: &str = "Private Sub Workbook_AfterSave(ByVal Success As Boolean)\n Workbooks(\"CallerBook.xlsm\").Worksheets(1).Range(\"Z1\").Value = \"after:\" & CStr(Success)\nEnd Sub\n";
    let target_bytes = vba_project::replace_sources(
        LOCAL,
        &[("Module1", "Option Explicit\n"), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", AFTER)],
    );
    let mut caller_session = opened(LOCAL, "CallerBook.xlsm");
    let caller = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        caller_session.host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: "Public Function CloseIt() As String\n Dim b As Workbook\n Set b = Workbooks.Open(\"Target.xlsm\")\n b.Worksheets(1).Range(\"A1\").Value = 5\n On Error Resume Next\n b.Close True\n CloseIt = CStr(Err.Number) & \"|\" & CStr(ThisWorkbook.Worksheets(1).Range(\"Z1\").Value)\nEnd Function\n".into(),
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    let payload = Rc::new(target_bytes);
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: Some(Rc::new(move |path: &str| if path == "Target.xlsm" { Ok((*payload).clone()) } else { Err("missing".into()) })),
        saver: Some(Rc::new(|_: &str, _: &[u8]| Err("disk full".to_owned()))),
        grant: Some(grant()),
    });
    let record = caller.run_procedure(&mut caller_session, "Module1.CloseIt", &[]);
    calc_host::automation::set_book_factory(None);
    let output = match record.outcome {
        calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) => text,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(output, "1004|after:False");
}

/// `Workbook.Close(True, name)` writes the workbook's own format, and none under a name that says another, as `SaveAs`
/// without a format: Excel would refuse the file.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_1nzde__a_workbook_closes_into_a_file_of_its_own_format_only() {
    use std::{cell::RefCell, rc::Rc};

    let mut caller_session = opened(LOCAL, "CallerBook.xlsm");
    let caller = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(),
        caller_session.host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: "Public Function CloseAs(ByVal Name As String) As String\n Dim b As Workbook\n Set b = Workbooks.Open(\"Target.xlsm\")\n b.Worksheets(1).Range(\"A1\").Value = 5\n On Error Resume Next\n b.Close True, Name\n CloseAs = CStr(Err.Number)\n Err.Clear\n b.Close False\nEnd Function\n".into(),
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    let written = Rc::new(RefCell::new(Vec::new()));
    let saver = written.clone();
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: Some(Rc::new(|path: &str| if path == "Target.xlsm" { Ok(LOCAL.to_vec()) } else { Err("missing".into()) })),
        saver: Some(Rc::new(move |path: &str, _: &[u8]| { saver.borrow_mut().push(path.to_owned()); Ok(()) })),
        grant: Some(grant()),
    });
    let mut close = |name: &str| {
        let name = calc_host_vba::ProcedureArg::Text(name.into());
        match caller.run_procedure(&mut caller_session, "Module1.CloseAs", &[name]).outcome {
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) => text,
            other => panic!("unexpected outcome: {other:?}"),
        }
    };
    let answers = ["Copy.xlsx", "Copy.xlsb", "Copy.xlsm"].map(&mut close);
    calc_host::automation::set_book_factory(None);
    assert_eq!(answers, ["1004", "1004", "0"]);
    assert_eq!(*written.borrow(), ["Copy.xlsm"]);
}

/// dc-mkdhw (rw13 finding 10): `Application.EnableEvents = False` in the caller suppresses the `Workbook_Open`
/// of a workbook it opens (Excel's switch is application-wide), and the opened book starts with events off.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_mkdhw__enable_events_false_suppresses_workbook_open_of_an_opened_book() {
    use std::rc::Rc;

    const OPEN_BOOK: &str = "Private Sub Workbook_Open()\n ThisWorkbook.Worksheets(1).Range(\"D1\").Value = \"opened\"\nEnd Sub\n";
    let target_bytes = vba_project::replace_sources(
        LOCAL,
        &[("Module1", "Option Explicit\n"), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", OPEN_BOOK)],
    );
    let mut caller_session = opened(LOCAL, "CallerBook.xlsm");
    let caller = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        caller_session.host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: "Public Function OpenIt() As String\n Application.EnableEvents = False\n Dim b As Workbook\n Set b = Workbooks.Open(\"Target.xlsm\")\n Application.EnableEvents = True\n OpenIt = CStr(b.Worksheets(1).Range(\"D1\").Value) & \"|\" & CStr(Application.EnableEvents)\nEnd Function\n".into(),
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    let payload = Rc::new(target_bytes);
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: Some(Rc::new(move |path: &str| if path == "Target.xlsm" { Ok((*payload).clone()) } else { Err("missing".into()) })),
        saver: None,
        grant: Some(grant()),
    });
    let record = caller.run_procedure(&mut caller_session, "Module1.OpenIt", &[]);
    calc_host::automation::set_book_factory(None);
    let output = match record.outcome {
        calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(text)) => text,
        other => panic!("unexpected outcome: {other:?}"),
    };
    assert_eq!(output, "|True");
}

/// The controls a UserForm's designer storage names are members of the form: its own code and
/// the code of any module that shows it refer to them (`TextBox1.Text`, `UserForm1.lstInfo`)
/// (dc-1jia7). A form whose designer storage cannot be read declares none, so code that names a
/// control still fails to compile instead of guessing.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn designer_controls_are_members_of_the_form_and_of_the_code_that_shows_it() {
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    let form = "Option Explicit\r\nPrivate Sub CommandButton1_Click()\r\n TextBox1.Text = \"x\"\r\n lstInfo.AddItem \"y\"\r\nEnd Sub\r\nPublic Function Greeting() As String\r\n Dim control As Object\r\n Set control = TextBox1\r\n Set control = lstInfo\r\n Set control = CommandButton1\r\n Greeting = \"bound\"\r\nEnd Function\r\n";
    let controls = form_stream::form_stream(
        &[("TextBox1", true), ("lstInfo", true), ("CommandButton1", true)],
        form_stream::Font::TextProps,
    );
    let original = vba_project::replace_sources(
        original,
        &[("OracleProbe", "Public Function ReadControls() As String\n ReadControls = ProbeEvents.Greeting()\nEnd Function\n")],
    );
    // Both files open. Undefined control names in a called procedure are diagnosed at that call.
    let run = |bytes: &[u8], backend| {
        let name = "designer.xlsm";
        let mut session = opened(bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(
            &placement, &grant(), &mut session, name, 100_000, Some(backend),
        )
        .unwrap()
        .unwrap();
        project.run_procedure(&mut session, "OracleProbe.ReadControls", &[]).outcome
    };
    let with = vba_project::replace_with_designer(&original, "ProbeEvents", form, &controls);
    // The same form with a designer storage that is not a form stream declares no controls.
    let without = vba_project::replace_with_designer(&original, "ProbeEvents", form, &[0, 0]);
    for backend in backends() {
        assert_eq!(
            run(&with, backend),
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("bound".into())),
            "{backend:?}"
        );
        let refusal = run(&without, backend);
        assert!(
            matches!(&refusal, calc_host_vba::Outcome::Failed(why) if why.contains("TextBox1") && why.contains("Variable not defined")),
            "{backend:?}: {refusal:?}"
        );
    }
}

/// dc-gzua2: the portability report compiles a form's module with the controls the form declares, as
/// a run does, so it refuses exactly the procedures that a run refuses.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_portability_report_knows_the_controls_of_a_form() {
    let original = include_bytes!(
        "../../calc-engine/tests/fixtures/excel-calc-probes/P04/plain-settles-full-01.xlsm"
    );
    let form = "Option Explicit\r\nPublic Function Greeting() As String\r\n Dim fso As Object\r\n Set fso = CreateObject(\"Scripting.FileSystemObject\")\r\n TextBox1.Text = \"x\"\r\n Greeting = \"bound\"\r\nEnd Function\r\nPublic Sub Misspelt()\r\n TextBox9.Text = \"x\"\r\nEnd Sub\r\n";
    let controls = form_stream::form_stream(&[("TextBox1", true)], form_stream::Font::TextProps);
    let bytes = vba_project::replace_with_designer(original, "ProbeEvents", form, &controls);
    let session = opened(&bytes, "designer.xlsm");
    let report = calc_host_vba::file_portability(
        session.host(),
        &[calc_host::portability::HostKind::Linux],
    )
    .unwrap()
    .remove(0)
    .unwrap()
    .vba;
    let refused: Vec<_> = report
        .procedures
        .iter()
        .filter(|procedure| {
            procedure.must.iter().any(|effect| effect.feature == "Procedure the compiler refuses")
        })
        .map(|procedure| procedure.procedure.as_str())
        .collect();
    assert_eq!(refused, ["Misspelt"], "{:#?}", report.procedures);
    assert!(
        report.outside.iter().any(|found| {
            found.class.as_deref() == Some("Scripting.FileSystemObject")
                && found.sites.iter().any(|site| site.procedure.as_deref() == Some("Greeting"))
        }),
        "{:#?}",
        report.outside
    );
    // The line is the one the VBA editor shows, whatever declarations the compile adds.
    let lines: Vec<_> = report
        .outside
        .iter()
        .filter(|found| found.class.as_deref() == Some("Scripting.FileSystemObject"))
        .flat_map(|found| &found.sites)
        .map(|site| (site.procedure.as_deref(), site.line))
        .collect();
    assert_eq!(lines, [(Some("Greeting"), Some(4))]);
}

/// Only the members of Excel's `_Global` interface can be named without a qualifier. Another name of
/// `Application`, or a worksheet function's, is the project's own undeclared variable. Corpus
/// projects count with `Count` and keep a `Price` and were refused.
/// https://learn.microsoft.com/dotnet/api/microsoft.office.interop.excel._global
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_undeclared_name_is_a_variable_unless_excels_global_has_it() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    let source = r#"
Public Function Own() As String
    For Count = 1 To 3
        Price = Price + Count
    Next Count
    Value = "v"
    Own = Count & Price & Value & "|" & TypeName(Cells) & TypeName(WorksheetFunction) & WorksheetFunction.Max(1, 2)
End Function
"#;
    let explicit = "Option Explicit\nPublic Sub Undeclared()\n    ScreenUpdating = False\nEnd Sub\n";
    let bytes = source_vba_package(&[
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source },
        SourceModule { name: "Module2", kind: SourceModuleKind::Standard, source: explicit },
    ])
    .unwrap();
    for backend in backends() {
        let name = "global-names.xlsm";
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&runtime), &grant(), &mut session, name, 100_000, Some(backend),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Own", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("46v|RangeWorksheetFunction2".into())),
            "{backend:?}"
        );
        let refused = project.run_procedure(&mut session, "Module2.Undeclared", &[]).outcome;
        assert!(
            matches!(&refused, calc_host_vba::Outcome::Failed(why) if why.contains("Variable not defined")),
            "{backend:?}: {refused:?}"
        );
    }
}

/// dc-minol (HOST_LAYERS 1.3, 8.2 acceptance 3): a worksheet function reads `Selection` as Excel's
/// hidden session answers (fixture/vba/active-objects-measured.json, `same-sheet-selection-elsewhere`):
/// the user's whole selection (`$B$2:$C$3`), its active cell (`$B$2`) and its sheet, not the caller's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_vba_function_reads_the_users_whole_selection_as_hidden_excel_does() {
    use calc_host::{Selection, value::{CellKey, GridArea}};
    for backend in backends() {
        let mut session = opened(&calc_host::blank_package(), "owner.xlsm");
        let _project = mutable_owner(
            &mut session,
            "",
            "Public Function SelAddr() As String\n SelAddr = Selection.Address\nEnd Function\nPublic Function CellAddr() As String\n CellAddr = ActiveCell.Address\nEnd Function\n",
            10000,
            backend,
        );
        let sheet = session.host().sheets()[0].id();
        let cell = |r, c| CellKey::new(sheet, r, c).unwrap();
        let selection = Selection {
            active: Some(cell(2, 2)),
            areas: vec![GridArea::new(cell(2, 2), cell(3, 3)).unwrap()],
        };
        assert!(session.dispatch(SkinIntent::Select(selection)).accepted());
        enter(&mut session, 1, 8, "=SelAddr()");
        enter(&mut session, 1, 9, "=CellAddr()");
        full(&mut session);
        let text = |c| value(&session, 1, c).as_text().map(|t| t.to_string_lossy());
        assert_eq!(text(8).as_deref(), Some("$B$2:$C$3"), "{backend:?}");
        assert_eq!(text(9).as_deref(), Some("$B$2"), "{backend:?}");
    }
}

/// dc-9cbv9 (HOST_LAYERS 5.8): a workbook that `Workbooks.Add` makes is a member of the runtime's
/// calculation domain, in the same registry `Workbooks` lists; `Close` removes it.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_9cbv9__workbooks_add_joins_the_runtime_calculation_domain() {
    let mut caller_session = opened(LOCAL, "CallerBook.xlsm");
    let caller = calc_host_vba::prepare(&calc_host_vba::Placement::thread_default(), 
        caller_session.host(),
        "CallerBook.xlsm",
        &[calc_host_vba::ModuleSource {
            name: "Module1".into(),
            target: calc_host_vba::ModuleTarget::Standard,
            source: "Public Function AddOne() As String\n Dim b As Workbook\n Set b = Workbooks.Add\n AddOne = b.Name\nEnd Function\nPublic Function AddClose() As String\n Dim b As Workbook\n Set b = Workbooks.Add\n b.Close False\n AddClose = \"closed\"\nEnd Function\n".into(),
        }],
        1_000_000,
        Some(calc_vba::Backend::Interpreter),
    )
    .unwrap();
    calc_host_vba::install_application(calc_host_vba::ApplicationOptions {
        context: Default::default(),
        max_steps: 1_000_000,
        backend: Some(calc_vba::Backend::Interpreter),
        loader: None,
        saver: None,
        grant: None,
    });
    let members = || calc_host::automation::HostRuntime::thread_default().calculation_domain().workbook_ids().count();
    let before = members();
    let record = caller.run_procedure(&mut caller_session, "Module1.AddOne", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!(members(), before + 1, "the added workbook is a domain member");
    let record = caller.run_procedure(&mut caller_session, "Module1.AddClose", &[]);
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?}", record.outcome);
    assert_eq!(members(), before + 1, "a closed workbook leaves the domain");
    calc_host::automation::set_book_factory(None);
}

/// Excel 16.0.20625, mac1 Windows case 63. Only the Workbook component
/// named by workbookPr is attached. Orphans keep their source and their events stay dormant.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn only_the_named_workbook_document_receives_automatic_events() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package, write_vba_project};
    use support::d1::{part_text, replace_part};

    let primary =
        "Private Sub Workbook_Open()\n    Me.Worksheets(1).Range(\"C1\").Value2 = 31\nEnd Sub\n";
    let replacement =
        "Private Sub Workbook_Open()\n    Me.Worksheets(1).Range(\"C2\").Value2 = 47\nEnd Sub\n";
    let standard = r#"
Public Sub Probe()
    ActiveWorkbook.Worksheets(1).Range("A1").Value2 = 17
End Sub

Public Sub ProbeOrphan()
    Debug.Print ThisWorkbook.CodeName
    ActiveWorkbook.Worksheets(1).Range("B1").Value2 = 23
End Sub
"#;
    let modules = [
        SourceModule {
            name: "Module1",
            kind: SourceModuleKind::Standard,
            source: standard,
        },
        SourceModule {
            name: "ThisWorkbook",
            kind: SourceModuleKind::Workbook,
            source: primary,
        },
        SourceModule {
            name: "ThisWorkbook1",
            kind: SourceModuleKind::Workbook,
            source: replacement,
        },
        SourceModule {
            name: "Sheet1",
            kind: SourceModuleKind::Worksheet,
            source: "",
        },
    ];
    let bytes = source_vba_package(&[]).unwrap();
    let bytes = replace_part(
        &bytes,
        "xl/vbaProject.bin",
        &write_vba_project(&modules).unwrap(),
    );
    let part = "xl/workbook.xml";
    let xml = part_text(&bytes, part);
    assert!(xml.contains(" codeName=\"ThisWorkbook\""));
    let name = "multiple-workbook-documents.xlsm";
    let grant =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for (attribute, event) in [
        (" codeName=\"ThisWorkbook1\"", Some((2, 47.))),
        ("", None),
        (" codeName=\"ProbeOtherBook2\"", None),
        (" codeName=\"ThisWorkbook\"", Some((1, 31.))),
    ] {
        let xml = xml.replace(" codeName=\"ThisWorkbook\"", attribute);
        let package = replace_part(&bytes, part, xml.as_bytes());
        for backend in backends() {
            let mut session = opened(&package, name);
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime);
            let project = calc_host_vba::open_file_project(
                &placement,
                &grant,
                &mut session,
                name,
                100_000,
                Some(backend),
            )
            .unwrap()
            .unwrap();
            assert!(session.workbook_event_failures().failures.is_empty());
            for (name, marker) in [("ThisWorkbook", "31"), ("ThisWorkbook1", "47")] {
                let kept = calc_host_vba::file_module_source(session.host(), name)
                    .unwrap()
                    .unwrap();
                assert!(kept.contains(marker));
            }
            let probe = project.run_procedure(&mut session, "Module1.Probe", &[]);
            assert_eq!(
                probe.outcome,
                calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Empty)
            );
            assert!(probe.denials.is_empty());
            if event.is_none() {
                // Windows case 56. The saved name ThisWorkbook still resolves to its orphan.
                let orphan = project.run_procedure(&mut session, "Module1.ProbeOrphan", &[]);
                assert!(
                    matches!(orphan.outcome, calc_host_vba::Outcome::RuntimeError { number: 429, .. }),
                    "{orphan:?}"
                );
            }
            let state = session.host().model();
            let sheet = state.sheets()[0].id();
            let value =
                |row, col| match state.cell(calc_value::CellKey::new(sheet, row, col).unwrap()) {
                    Some(calc_host::CellInput::Number(value)) => Some(value.get()),
                    None => None,
                    other => panic!("expected a number or an empty cell: {other:?}"),
                };
            assert_eq!(value(1, 1), Some(17.));
            assert_eq!(value(1, 2), None);
            for row in [1, 2] {
                assert_eq!(
                    value(row, 3),
                    event
                        .filter(|(event_row, _)| *event_row == row)
                        .map(|(_, value)| value)
                );
            }
        }
    }
}

/// Excel 16.0.20625, mac1 Windows case 60. An undefined procedure is diagnosed
/// on the affected call, before any of its body runs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn hosted_compile_diagnostic_preserves_the_independent_entry() {
    let source = r#"
Option Explicit
Public Sub Independent()
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = 17
End Sub

Public Sub BadEntry()
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = 99
    Call Mac1UnknownProcedure()
End Sub
"#;
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source,
    }])
    .unwrap();
    let name = "deferred-procedure-diagnostic.xlsm";
    let grant =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(
            &placement,
            &grant,
            &mut session,
            name,
            100_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        let good = project.run_procedure(&mut session, "Module1.Independent", &[]);
        assert_eq!(
            good.outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Empty)
        );
        assert!(good.denials.is_empty());
        let bad = project.run_procedure(&mut session, "Module1.BadEntry", &[]);
        assert!(
            matches!(&bad.outcome, calc_host_vba::Outcome::Failed(why) if why.contains("Sub or Function not defined")),
            "{backend:?}: {bad:?}"
        );
        let state = session.host().model();
        let sheet = state.sheets()[0].id();
        let a1 = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        let b1 = calc_value::CellKey::new(sheet, 1, 2).unwrap();
        assert!(matches!(state.cell(a1), Some(calc_host::CellInput::Number(n)) if n.get() == 17.));
        assert!(state.cell(b1).is_none());
    }
}

/// Microsoft documents QueryClose and the mouse handlers as events of a live form.
/// A saved form with those handlers does not stop a workbook's independent macros from running.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dormant_userform_event_arguments_do_not_block_guarded_entries() {
    let original = include_bytes!("../../calc-doc/tests/fixtures/dc_4j0e/FormsWorkbook.xlsm");
    let form = r#"
Option Explicit
Private WithEvents TrackedLabel As MSForms.Label
Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)
    ThisWorkbook.Worksheets(1).Range("ZZ10").Value2 = 1
    Cancel = 1
End Sub
Private Sub UserForm_MouseDown(ByVal Button As Integer, ByVal Shift As Integer, ByVal X As Single, ByVal Y As Single)
    ThisWorkbook.Worksheets(1).Range("ZZ10").Value2 = 2
End Sub
Private Sub UserForm_MouseMove(ByVal Button As Integer, ByVal Shift As Integer, ByVal X As Single, ByVal Y As Single)
    ThisWorkbook.Worksheets(1).Range("ZZ10").Value2 = 3
End Sub
Private Sub TrackedLabel_MouseDown(ByVal Button As Integer, ByVal Shift As Integer, ByVal X As Single, ByVal Y As Single)
    ThisWorkbook.Worksheets(1).Range("ZZ10").Value2 = 4
End Sub
"#;
    let bytes = vba_project::replace_sources(
        original,
        &[
            ("Api", "Public Function Independent() As Long\n Independent = 17\nEnd Function\n"),
            ("ExampleForm", form),
        ],
    );
    let grant =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let name = "dormant-form-events.xlsm";
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let mut session = opened(&bytes, name);
        let project = calc_host_vba::open_file_project(
            &placement,
            &grant,
            &mut session,
            name,
            100_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        let receipt = project.run_procedure(&mut session, "Api.Independent", &[]);
        assert_eq!(
            receipt.outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Number(17.))
        );
        assert!(receipt.denials.is_empty());
        let state = session.host().model();
        let marker = calc_value::CellKey::new(state.sheets()[0].id(), 10, 702).unwrap();
        assert!(state.cell(marker).is_none());
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn sheet_activex_code_names_bind_on_the_owning_document_module() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package_for_sheets};
    use calc_host_vba::{Outcome, ProcedureResult};
    use support::{RawEntry, build_zip, d1::part_text, parse_zip};

    const SHEET_CODE: &str = r#"
Option Explicit
Private Sub RunButton_Click()
    Me.Range("A1").Value2 = 99
End Sub
Public Sub BareName()
    runbutton.Enabled = True
End Sub
Public Sub MeName()
    Me.RunButton.Caption = "Run"
End Sub
Public Sub BareDefault()
    Flag = True
End Sub
"#;
    let package = source_vba_package_for_sheets(
        &["Controls", "Other"],
        &[
            SourceModule {
                name: "Sheet1",
                kind: SourceModuleKind::Worksheet,
                source: SHEET_CODE,
            },
            SourceModule {
                name: "Api",
                kind: SourceModuleKind::Standard,
                source: r#"
Option Explicit
Public Sub BareName()
    Sheet1.BareName
End Sub
Public Sub MeName()
    Sheet1.MeName
End Sub
Public Sub QualifiedName()
    Sheet1.RunButton.Caption = "Run"
End Sub
Public Sub EmbeddedProperty()
    Dim cell As Range
    Set cell = Sheet1.RunButton.TopLeftCell
End Sub
Public Sub LateName()
    Dim sheet As Object
    Dim control As Object
    Set sheet = ThisWorkbook.Worksheets("Controls")
    Set control = VBA.CallByName(sheet, "runbutton", VBA.vbGet)
End Sub
Public Sub DefaultValue()
    Sheet1.BareDefault
End Sub
Public Sub QualifiedDefault()
    Sheet1.Flag = False
End Sub
Public Sub WrongSheet()
    Sheet2.RunButton.Caption = "Run"
End Sub
Public Function Independent() As Long
    Independent = 17
End Function
"#,
            },
        ],
    ).unwrap();
    let package = vba_project::replace_sources(&package, &[("Sheet1", &format!(
        "Attribute VB_Control = \"RunButton, 9, 1, MSForms, CommandButton\"\r\n{SHEET_CODE}",
    ))]);
    let sheet = part_text(&package, "xl/worksheets/sheet1.xml").replace(
        "</worksheet>",
        r#"<controls xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><control shapeId="1025" name="RunButton" r:id="ocx"/><control shapeId="1026" name="Flag" r:id="flag"/></controls></worksheet>"#,
    );
    let zip = parse_zip(&package);
    let types = String::from_utf8_lossy(zip.entry("[Content_Types].xml").payload(&package)).replace(
        "</Types>",
        concat!(
            r#"<Override PartName="/xl/activeX/activeX1.xml" ContentType="application/vnd.ms-office.activeX+xml"/>"#,
            r#"<Override PartName="/xl/activeX/activeX2.xml" ContentType="application/vnd.ms-office.activeX+xml"/>"#,
            "</Types>"
        ),
    );
    let edited = [
        ("[Content_Types].xml", types.as_str()),
        ("xl/worksheets/sheet1.xml", sheet.as_str()),
        ("xl/worksheets/_rels/sheet1.xml.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="ocx" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/control" Target="../activeX/activeX1.xml"/><Relationship Id="flag" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/control" Target="../activeX/activeX2.xml"/></Relationships>"#),
        ("xl/activeX/activeX1.xml", r#"<ax:ocx xmlns:ax="http://schemas.microsoft.com/office/2006/activeX" ax:classid="{D7053240-CE69-11CD-A777-00DD01143C57}" ax:persistence="persistPropertyBag"/>"#),
        ("xl/activeX/activeX2.xml", r#"<ax:ocx xmlns:ax="http://schemas.microsoft.com/office/2006/activeX" ax:classid="{8BD21D40-EC42-11CE-9E0D-00AA006002F3}" ax:persistence="persistPropertyBag"/>"#),
    ];
    let mut entries: Vec<_> = parse_zip(&package).entries.into_iter().filter_map(|entry| {
        if edited.iter().any(|(name, _)| *name == entry.name) {
            return None;
        }
        Some(RawEntry::stored(&entry.name, entry.payload(&package)))
    }).collect();
    entries.extend(edited.into_iter().map(|(name, xml)| RawEntry::stored(name, xml.as_bytes())));
    let bytes = build_zip(&entries);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let session = opened(&bytes, name);
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let project = calc_host_vba::prepare_file_project_for_debugging(
        &placement, &grant, session.host(), name, 100_000, true,
    ).unwrap().unwrap();
    let debugger = project.debugger().unwrap();
    let document = debugger.modules().iter().find(|module| module.name == "Sheet1").unwrap();
    assert!(document.text.contains("RunButton As MSForms.CommandButton"), "{}", document.text);
    let edited = document.code(&document.text.replace("= 99", "= 101"));
    assert!(edited.contains("= 101"));
    assert!(!edited.contains("RunButton As"), "{edited}");

    for backend in backends() {
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(
            &placement, &grant, &mut session, name, 100_000, Some(backend),
        ).unwrap().unwrap();
        assert_eq!(
            project.run_procedure(&mut session, "Api.Independent", &[]).outcome,
            Outcome::Success(ProcedureResult::Number(17.)),
        );
        for entry in ["BareName", "MeName", "QualifiedName", "LateName", "DefaultValue", "QualifiedDefault"] {
            let outcome = project.run_procedure(&mut session, &format!("Api.{entry}"), &[]).outcome;
            assert!(matches!(outcome, Outcome::Success(_)), "{backend:?}: {entry}: {outcome:?}");
        }
        // The file doesn't say where this control is.
        let place = project.run_procedure(&mut session, "Api.EmbeddedProperty", &[]).outcome;
        assert!(matches!(&place, Outcome::RuntimeError { number: 1004, .. }), "{place:?}");
        let wrong_sheet = project.run_procedure(&mut session, "Api.WrongSheet", &[]).outcome;
        assert!(matches!(&wrong_sheet, Outcome::Failed(reason) if reason.contains("RunButton"))
            || matches!(wrong_sheet, Outcome::RuntimeError { number: 438, .. }), "{wrong_sheet:?}");
        let model = session.host().model();
        let cell = calc_value::CellKey::new(model.sheets()[0].id(), 1, 1).unwrap();
        assert!(model.cell(cell).is_none());
    }
}

/// A workbook whose first sheet, `Sheet1` in VBA, holds the ActiveX `controls`: name, class ID, the state
/// that Excel keeps beside the class ID, and the `controlPr` attributes.
#[cfg(not(target_arch = "wasm32"))]
fn workbook_with_controls(sheet_code: &str, module: &str, cells: &str, controls: &[(&str, &str, &[u8], &str)]) -> Vec<u8> {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package_for_sheets};
    use support::{RawEntry, build_zip, d1::part_text, parse_zip};
    const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    let package = source_vba_package_for_sheets(
        &["Controls", "Other"],
        &[
            SourceModule { name: "Sheet1", kind: SourceModuleKind::Worksheet, source: sheet_code },
            SourceModule { name: "Api", kind: SourceModuleKind::Standard, source: module },
        ],
    )
    .unwrap();
    // Its parts are stored, not compressed.
    let package = vba_project::replace_sources(&package, &[("Sheet1", sheet_code)]);
    let (mut own, mut links, mut types) = (String::new(), String::new(), String::new());
    // As in Excel's files each control also has a shape in the legacy drawing and a hidden one in the drawing.
    let (mut legacy, mut hidden) = (String::new(), String::new());
    let mut parts = Vec::new();
    for (index, (name, class, state, properties)) in controls.iter().enumerate() {
        let n = index + 1;
        own.push_str(&format!(r#"<control shapeId="{}" name="{name}" r:id="ocx{n}"><controlPr {properties}><anchor moveWithCells="1"><from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{n}</xdr:row><xdr:rowOff>0</xdr:rowOff></from><to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></to></anchor></controlPr></control>"#, 1024 + n, n + 1));
        links.push_str(&format!(r#"<Relationship Id="ocx{n}" Type="{RELATIONSHIPS}/control" Target="../activeX/activeX{n}.xml"/>"#));
        types.push_str(&format!(r#"<Override PartName="/xl/activeX/activeX{n}.xml" ContentType="application/vnd.ms-office.activeX+xml"/><Override PartName="/xl/activeX/activeX{n}.bin" ContentType="application/vnd.ms-office.activeX"/>"#));
        parts.push((format!("xl/activeX/activeX{n}.xml"), format!(r#"<ax:ocx xmlns:ax="http://schemas.microsoft.com/office/2006/activeX" xmlns:r="{RELATIONSHIPS}" ax:classid="{{{class}}}" ax:persistence="persistStreamInit" r:id="rId1"/>"#).into_bytes()));
        parts.push((format!("xl/activeX/_rels/activeX{n}.xml.rels"), format!(r#"<Relationships xmlns="{PACKAGE}"><Relationship Id="rId1" Type="http://schemas.microsoft.com/office/2006/relationships/activeXControlBinary" Target="activeX{n}.bin"/></Relationships>"#).into_bytes()));
        legacy.push_str(&format!(r##"<v:shape id="{name}" o:spid="_x0000_s{}" type="#_x0000_t201" style='position:absolute;margin-left:48pt;margin-top:{}pt;width:96pt;height:15pt;z-index:{n}'><x:ClientData ObjectType="Pict"><x:SizeWithCells/><x:Anchor>
    1, 0, {n}, 0, 3, 0, {}, 0</x:Anchor><x:CF>Pict</x:CF><x:AutoPict/></x:ClientData></v:shape>"##, 1024 + n, 15 * n, n + 1));
        hidden.push_str(&format!(r#"<xdr:twoCellAnchor editAs="oneCell"><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{n}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>3</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="{}" name="{name}" hidden="1"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>"#, n + 1, 1024 + n));
        let digits = class.replace('-', "");
        let mut id: Vec<u8> = (0..16).map(|at| u8::from_str_radix(&digits[2 * at..2 * at + 2], 16).unwrap()).collect();
        id[..4].reverse();
        id[4..6].reverse();
        id[6..8].reverse();
        id.extend(*state);
        parts.push((format!("xl/activeX/activeX{n}.bin"), id));
    }
    let sheet = part_text(&package, "xl/worksheets/sheet1.xml").replace("<sheetData/>", &format!("<sheetData>{cells}</sheetData>")).replace(
        "</worksheet>",
        &format!(r#"<drawing xmlns:r="{RELATIONSHIPS}" r:id="drawing"/><legacyDrawing xmlns:r="{RELATIONSHIPS}" r:id="legacy"/><controls xmlns:r="{RELATIONSHIPS}" xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing">{own}</controls></worksheet>"#),
    );
    assert!(sheet.contains(cells));
    links.push_str(&format!(r#"<Relationship Id="drawing" Type="{RELATIONSHIPS}/drawing" Target="../drawings/drawing1.xml"/><Relationship Id="legacy" Type="{RELATIONSHIPS}/vmlDrawing" Target="../drawings/vmlDrawing1.vml"/>"#));
    types.push_str(r#"<Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/><Override PartName="/xl/drawings/vmlDrawing1.vml" ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>"#);
    parts.push(("xl/drawings/drawing1.xml".into(), format!(r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{hidden}</xdr:wsDr>"#).into_bytes()));
    parts.push(("xl/drawings/vmlDrawing1.vml".into(), format!(r#"<xml xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:x="urn:schemas-microsoft-com:office:excel"><o:shapelayout v:ext="edit"><o:idmap v:ext="edit" data="1"/></o:shapelayout>{legacy}</xml>"#).into_bytes()));
    let zip = parse_zip(&package);
    let types = String::from_utf8_lossy(zip.entry("[Content_Types].xml").payload(&package)).replace("</Types>", &format!("{types}</Types>"));
    parts.push(("[Content_Types].xml".into(), types.into_bytes()));
    parts.push(("xl/worksheets/sheet1.xml".into(), sheet.into_bytes()));
    parts.push(("xl/worksheets/_rels/sheet1.xml.rels".into(), format!(r#"<Relationships xmlns="{PACKAGE}">{links}</Relationships>"#).into_bytes()));
    let mut entries: Vec<_> = zip
        .entries
        .into_iter()
        .filter(|entry| parts.iter().all(|(name, _)| *name != entry.name))
        .map(|entry| RawEntry::stored(&entry.name, entry.payload(&package)))
        .collect();
    entries.extend(parts.iter().map(|(name, bytes)| RawEntry::stored(name, bytes)));
    build_zip(&entries)
}

/// The controls on a sheet are CalcForms controls: members of the sheet's module with their saved state,
/// their events and their linked cells (dc-etcxb).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn sheet_activex_controls_run_on_calcforms() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const SHEET_CODE: &str = r#"
Option Explicit
Private Clicks As Long
Private Sub RunButton_Click()
    Me.Range("A1").Value2 = Me.Range("A1").Value2 + 1
End Sub
Private Sub Flag_Click()
    Clicks = Clicks + 1
    Me.Range("B1").Value2 = Clicks
End Sub
Public Sub BareDefault()
    Flag = False
    runbutton.Caption = "Go"
End Sub
Public Sub OddName()
    Odd.Value = 1
End Sub
"#;
    const API: &str = r#"
Option Explicit
Public Function Saved() As String
    With Sheet1
        Saved = TypeName(.Flag) & "|" & .Flag.Caption & "|" & .Flag.Value & "|" & .Flag & "|" & .Pick.ListCount & "|" & .Pick.List(1) & "|" & .Pick.Value
    End With
End Function
Public Function LateBound() As String
    Dim Sheet As Object
    Set Sheet = ThisWorkbook.Worksheets("Controls")
    Sheet.flag.Caption = "Late"
    LateBound = Sheet.Flag.Caption & "|" & Sheet1.Flag.Caption & "|" & VBA.CallByName(Sheet, "Flag", VBA.vbGet).Value & "|" & (Sheet.Flag Is Sheet1.Flag)
End Function
Public Function Pressed() As String
    Sheet1.BareDefault
    Sheet1.RunButton.Value = True
    Sheet1.Flag.Value = True
    Pressed = Sheet1.RunButton.Caption & "|" & Sheet1.Flag & "|" & Sheet1.Range("A1").Value2 & "|" & Sheet1.Range("B1").Value2
End Function
Public Function Linked() As String
    Sheet1.Flag.Value = False
    Linked = Sheet1.Range("C1").Value2 & "|"
    Sheet1.Range("C1").Value2 = True
    Linked = Linked & Sheet1.Flag.Value & "|" & Sheet1.Range("B1").Value2 & "|"
    Sheet1.Pick.ListIndex = 2
    Linked = Linked & Sheet1.Range("E1").Value2 & "|"
    Sheet1.Range("D3").Value2 = "plum"
    Linked = Linked & Sheet1.Pick.List(2)
End Function
Public Function AsObjects() As String
    Dim Item As OLEObject, Own As OLEObjects, Box As MSForms.CheckBox
    Set Own = Sheet1.OLEObjects
    AsObjects = Own.Count & "|"
    For Each Item In Own
        AsObjects = AsObjects & Item.Index & Item.Name & " "
    Next
    Set Item = Sheet1.OLEObjects("flag")
    Set Box = Item.Object
    Box.Caption = "Found"
    AsObjects = AsObjects & "|" & Sheet1.Flag.Caption & "|" & Item.progID & "|" & Item.LinkedCell & "|" & Item.OLEType
    Item.Visible = False
    Item.Enabled = False
    AsObjects = AsObjects & "|" & Sheet1.Flag.Visible & "|" & Sheet1.Flag.Enabled & "|" & (Item.Width = Sheet1.Flag.Width)
    Item.Visible = True
    Item.Enabled = True
    AsObjects = AsObjects & "|" & Item.TopLeftCell.Address & "|" & Own.Item("Pick").ListFillRange
    Sheet1.OLEObjects("Flag").Object.Value = True
    AsObjects = AsObjects & "|" & Sheet1.Flag.Value & "|" & Own.Item(1).Name
    On Error Resume Next
    Set Item = Own.Item("None")
    AsObjects = AsObjects & "|" & Err.Number
End Function
Public Sub Stops()
    End
End Sub
Public Sub WrongSheet()
    Sheet2.RunButton.Caption = "Run"
End Sub
"#;
    // MS-OFORMS 2.2.5: DisplayStyle 4, a size, the value "1" and the caption "Ready", then TextProps.
    let mut flag = vec![0u8, 2, 40, 0];
    flag.extend((1u64 << 6 | 1 << 8 | 1 << 22 | 1 << 23 | 1 << 31).to_le_bytes());
    flag.extend([4, 0, 0, 0]);
    flag.extend(0x8000_0001u32.to_le_bytes());
    flag.extend(0x8000_0005u32.to_le_bytes());
    flag.extend(2540i32.to_le_bytes());
    flag.extend(847i32.to_le_bytes());
    flag.extend(b"1\0\0\0Ready\0\0\0");
    flag.extend([0, 2, 4, 0, 0, 0, 0, 0]);
    let cells = concat!(
        r#"<row r="1"><c r="C1" t="b"><v>1</v></c><c r="D1" t="inlineStr"><is><t>apple</t></is></c><c r="E1" t="inlineStr"><is><t>pear</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row><row r="3"><c r="D3" t="inlineStr"><is><t>fig</t></is></c></row>"#,
    );
    let bytes = workbook_with_controls(SHEET_CODE, API, cells, &[
        ("RunButton", "D7053240-CE69-11CD-A777-00DD01143C57", &[], ""),
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &flag, r#"linkedCell="C1""#),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"linkedCell="E1" listFillRange="Controls!D1:D3""#),
        ("Odd", "8E27C92B-1264-101C-8A2F-040224009C02", &[], ""),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    for backend in backends() {
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime)
            .with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, Some(backend))
            .unwrap()
            .unwrap();
        let mut told = Vec::new();
        for entry in ["Saved", "LateBound", "Pressed", "Linked", "AsObjects", "Stops", "Saved"] {
            told.push(match project.run_procedure(&mut session, &format!("Api.{entry}"), &[]).outcome {
                Outcome::Success(ProcedureResult::Text(text)) => format!("{entry}: {text}"),
                other => format!("{entry}: {other:?}"),
            });
        }
        assert_eq!(
            told,
            [
                "Saved: CheckBox|Ready|True|True|3|pear|pear",
                "LateBound: Late|Late|True|True",
                "Pressed: Go|True|1|2",
                "Linked: False|True|3|fig|plum",
                "AsObjects: 4|1RunButton 2Flag 3Pick 4Odd |Found|Forms.CheckBox.1|C1|2|False|False|True|$B$3|Controls!D1:D3|True|RunButton|1004",
                "Stops: Success(Empty)",
                "Saved: CheckBox|Ready|True|True|3|pear|fig",
            ],
            "{backend:?}",
        );
        // A control that CalcForms doesn't have.
        let outcome = project.run_procedure(&mut session, "Sheet1.OddName", &[]).outcome;
        assert!(matches!(&outcome, Outcome::Refused { reason, .. }
            if reason.contains("Odd") && reason.contains("dc-9zeyv")), "{backend:?}: {outcome:?}");
        let wrong_sheet = project.run_procedure(&mut session, "Api.WrongSheet", &[]).outcome;
        assert!(matches!(&wrong_sheet, Outcome::Failed(reason) if reason.contains("RunButton"))
            || matches!(wrong_sheet, Outcome::RuntimeError { number: 438, .. }), "{wrong_sheet:?}");
    }
}

/// What code and a person did to the controls on a sheet is in the saved file, and in a copy (dc-etcxb).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_save_keeps_the_controls_on_a_sheet() {
    use calc_host_vba::{Outcome, ProcedureResult};
    use support::parse_zip;
    const API: &str = r#"
Option Explicit
Public Sub Change()
    With Sheet1
        .RunButton.Caption = "Weiter " & ChrW(8364)
        .RunButton.Enabled = False
        .Words.Text = "one" & vbCrLf & "t\two" & vbTab & "."
        .Words.Locked = True
        .Flag.Value = Null
        .One.Value = True
        .Steps.Max = 40
        .Steps.Value = 30
        .Bar.Min = -10
        .Bar.Value = -5
        .Pick.Value = "fig"
        .Title.BackColor = vbRed
    End With
End Sub
Public Function Now() As String
    With Sheet1
        Now = .RunButton.Caption & "|" & .RunButton.Enabled & "|" & Replace(Replace(.Words.Text, vbCrLf, "/"), vbTab, "+") & "|" & .Words.Locked & "|" _
            & IsNull(.Flag.Value) & "|" & .One.Value & .Two.Value & "|" & .Steps.Max & " " & .Steps.Value & "|" & .Bar.Value & "|" & .Pick.Value & "|" & .Title.BackColor
    End With
End Function
Public Sub Back()
    Sheet1.Words.Text = ""
    Sheet1.Words.Locked = False
End Sub
"#;
    let cells = concat!(
        r#"<row r="1"><c r="D1" t="inlineStr"><is><t>apple</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row><row r="3"><c r="D3" t="inlineStr"><is><t>fig</t></is></c></row>"#,
    );
    let mut bytes = workbook_with_controls("Option Explicit\n", API, cells, &[
        ("RunButton", "D7053240-CE69-11CD-A777-00DD01143C57", &[], ""),
        ("Words", "8BD21D10-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("One", "8BD21D50-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Two", "8BD21D50-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Steps", "79176FB0-B7F2-11CE-97EF-00AA006D2776", &[], ""),
        ("Bar", "DFD181E0-5E2F-11CE-A449-00AA004A803D", &[], ""),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"listFillRange="Controls!D1:D3""#),
        ("Title", "978C9E23-D4B0-11CE-BF2D-00AA003F40D0", &[], ""),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let open = |bytes: &[u8]| {
        let mut session = opened(bytes, name);
        let placement = calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new())
            .with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        (session, project)
    };
    let states = |bytes: &[u8]| -> Vec<Vec<u8>> { 
        (1..=9).map(|n| support::d1::part(bytes, &format!("xl/activeX/activeX{n}.bin")).unwrap()).collect()
    };
    let changed = "Weiter €|False|one/t\\two+.|True|True|TrueFalse|40 30|-5|fig|255";

    let (mut session, project) = open(&bytes);
    let run = |project: &std::rc::Rc<calc_host_vba::WorkbookEvents>, session: &mut HostSession, entry: &str| {
        match project.run_procedure(session, &format!("Api.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        }
    };
    // Controls that nobody changed stay as the file has them.
    let mut untouched = Vec::new();
    run(&project, &mut session, "Now");
    session.save_copy(&Default::default(), &mut untouched).unwrap();
    assert_eq!(states(&untouched), states(&bytes));

    assert_eq!(run(&project, &mut session, "Change"), "");
    assert_eq!(run(&project, &mut session, "Now"), changed);
    for copy in [true, false] {
        // A save keeps them with events off too.
        session.set_workbook_events_enabled(!copy);
        let mut saved = Vec::new();
        if copy {
            session.save_copy(&Default::default(), &mut saved).unwrap();
        } else {
            session.save(&Default::default(), &mut saved).unwrap();
        }
        // The second option button never changed.
        assert_eq!(states(&saved)[4], states(&bytes)[4]);
        let (mut again, project) = open(&saved);
        assert_eq!(run(&project, &mut again, "Now"), changed, "copy: {copy}");
        // What the file has is written again as it is.
        let mut twice = Vec::new();
        again.save(&Default::default(), &mut twice).unwrap();
        assert_eq!(states(&twice), states(&saved));
        if !copy {
            bytes = saved;
        }
    }
    // A control that is again as it was made has its first state again.
    let mut saved = Vec::new();
    run(&project, &mut session, "Back");
    session.save(&Default::default(), &mut saved).unwrap();
    let (mut again, project) = open(&saved);
    assert_eq!(run(&project, &mut again, "Now"), changed.replace("one/t\\two+.|True", "|False"));
    assert_eq!(parse_zip(&saved).entries.len(), parse_zip(&bytes).entries.len());

    // An edit of the project's code makes the controls again, as they are.
    assert_eq!(run(&project, &mut again, "Change"), "");
    calc_host_vba::take_debugger_edit(&mut again, "Api", &format!("{API}Public Sub More()\nEnd Sub\n")).unwrap();
    let placement = calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new())
        .with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut again, name, 1_000_000, None).unwrap().unwrap();
    assert_eq!(run(&project, &mut again, "Now"), changed);
}

/// `workbook` of [`workbook_with_controls`] as Excel 2007 writes it: only the legacy drawing says where the controls stand
/// and which cells go with them.
#[cfg(not(target_arch = "wasm32"))]
fn as_excel_2007(workbook: &[u8]) -> Vec<u8> {
    use support::d1::{part_text, replace_part};
    let cut = |text: &str, from: &str, to: &str| {
        let mut parts = text.split(from);
        let first = parts.next().unwrap().to_owned();
        parts.fold(first, |kept, part| kept + part.split_once(to).unwrap().1)
    };
    let sheet = part_text(workbook, "xl/worksheets/sheet1.xml");
    let mut legacy = part_text(workbook, "xl/drawings/vmlDrawing1.vml");
    for control in sheet.split("<control ").skip(1) {
        let of = |name: &str| Some(control.split_once(&format!("{name}=\""))?.1.split_once('"')?.0.to_owned());
        let shape = format!("o:spid=\"_x0000_s{}\"", of("shapeId").unwrap());
        let (before, own) = legacy.split_once(&shape).unwrap();
        let cells = [("FmlaLink", of("linkedCell")), ("FmlaRange", of("listFillRange"))]
            .map(|(name, cells)| cells.map_or_else(String::new, |cells| format!("<x:{name}>{cells}</x:{name}>")))
            .concat();
        legacy = format!("{before}{shape}{}", own.replacen("</x:ClientData>", &format!("{cells}</x:ClientData>"), 1));
    }
    let drawing = part_text(workbook, "xl/drawings/drawing1.xml");
    let workbook = replace_part(workbook, "xl/worksheets/sheet1.xml", cut(&sheet, "<controlPr", "</controlPr>").as_bytes());
    let workbook = replace_part(&workbook, "xl/drawings/vmlDrawing1.vml", legacy.as_bytes());
    replace_part(&workbook, "xl/drawings/drawing1.xml", cut(&drawing, "<xdr:twoCellAnchor", "</xdr:twoCellAnchor>").as_bytes())
}

/// A cell takes the value of a control that is only known as an object, and of an object of a class with a default member
/// (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_cell_takes_the_value_of_an_object_of_the_project() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const API: &str = r#"
Option Explicit
Public Function Given() As String
    Dim Pick As Object
    Set Pick = Sheet1.OLEObjects("Pick").Object
    Pick.Value = "pear"
    Sheet1.Range("F1") = Sheet1.OLEObjects("Pick").Object
    Sheet1.Range("F2").Value = Pick
    Dim Many As Variant
    Set Many = New Collection
    On Error Resume Next
    Sheet1.Range("F3").Value = Many
    Given = Sheet1.Range("F1").Value & " " & Sheet1.Range("F2").Value & " " & IsEmpty(Sheet1.Range("F3").Value) & " " & (Err.Number <> 0)
End Function
"#;
    let cells = concat!(
        r#"<row r="1"><c r="D1" t="inlineStr"><is><t>apple</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row>"#,
    );
    let bytes = workbook_with_controls("Option Explicit\n", API, cells, &[
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"listFillRange="Controls!D1:D2""#),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let mut session = opened(&bytes, name);
    let placement = calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
    let outcome = project.run_procedure(&mut session, "Api.Given", &[]).outcome;
    assert!(matches!(&outcome, Outcome::Success(ProcedureResult::Text(text)) if text == "pear pear True True"), "{outcome:?}");
}

/// The cells under a control follow it when code moves or sizes it, by whichever name the code has for it, and they are
/// the same after the file is saved and opened.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_cells_under_a_control_follow_it_when_code_moves_it() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const API: &str = r#"
Option Explicit
Public Sub Move()
    Sheet1.OLEObjects("Go").Top = 150
    Sheet1.Flag.Left = 5
    Sheet1.Flag.Top = 100
    Sheet1.Shapes("Pick").Height = 40
    With Sheet1.OLEObjects.Add("Forms.CheckBox.1", Left:=100, Top:=200, Width:=40, Height:=12): .Name = "Made": .Top = 230: End With
End Sub
Public Sub Back()
    Sheet1.OLEObjects("Go").Top = 15
End Sub
Public Sub Insert()
    Sheet1.Rows(1).Insert
End Sub
Public Function Now() As String
    Dim Item As OLEObject
    For Each Item In Sheet1.OLEObjects
        Now = Now & Item.Name & " " & Item.TopLeftCell.Address(0, 0) & ":" & Item.BottomRightCell.Address(0, 0) & " "
        With Sheet1.Shapes(Item.Name): Now = Now & .TopLeftCell.Address(0, 0) & ":" & .BottomRightCell.Address(0, 0) & "|": End With
    Next
End Function
"#;
    let button = "D7053240-CE69-11CD-A777-00DD01143C57";
    let bytes = workbook_with_controls("Option Explicit\n", API, "", &[
        ("Go", button, &[], ""),
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Stays", button, &[], ""),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let told = |bytes: &[u8], entries: &[&str]| {
        let mut session = opened(bytes, name);
        let placement = calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()).with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        let mut told = String::new();
        for entry in entries {
            match project.run_procedure(&mut session, &format!("Api.{entry}"), &[]).outcome {
                Outcome::Success(ProcedureResult::Text(text)) => told = text,
                Outcome::Success(_) => {}
                other => panic!("{entry}: {other:?}"),
            }
        }
        let mut saved = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
        (told, saved)
    };
    let twice = |places: &[(&str, &str)]| places.iter().map(|(name, cells)| format!("{name} {cells} {cells}|")).collect::<String>();
    let stands = [("Go", "B2:C2"), ("Flag", "B3:C3"), ("Pick", "B4:C4"), ("Stays", "B5:C5")];
    assert_eq!(told(&bytes, &["Now"]).0, twice(&stands));
    // One that code left alone goes with its cells, as before.
    assert_eq!(told(&bytes, &["Insert", "Now"]).0, twice(&[("Go", "B3:C3"), ("Flag", "B4:C4"), ("Pick", "B5:C5"), ("Stays", "B6:C6")]));
    let moved = twice(&[("Go", "B11:C11"), ("Flag", "A7:C8"), ("Pick", "B4:C6"), ("Stays", "B5:C5"), ("Made", "C16:C17")]);
    let (now, saved) = told(&bytes, &["Move", "Now"]);
    assert_eq!(now, moved);
    assert_eq!(told(&saved, &["Now"]).0, moved, "after the file is opened again");
    assert_eq!(told(&bytes, &["Move", "Back", "Now"]).0, moved.replace("B11:C11", "B2:C2"));
}

/// A sheet's controls in a file that Excel 2007 wrote: they stand on the sheet, run, and what macros change of them is in
/// the saved file, also after a row is inserted (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn controls_of_an_excel_2007_file_work_and_are_saved() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const SHEET: &str = "Option Explicit\nPrivate Sub Go_Click()\n    Me.Range(\"A1\").Value = Me.Range(\"A1\").Value + 1\nEnd Sub\n";
    const API: &str = r#"
Option Explicit
Public Sub Change()
    Sheet1.Go.Value = True
    With Sheet1.OLEObjects("Flag")
        .LinkedCell = "C4": .PrintObject = False
    End With
    Sheet1.OLEObjects("Pick").ListFillRange = "D1:D2"
    Sheet1.Rows(1).Insert
    Sheet1.Flag.Value = True
End Sub
Public Function Now() As String
    Dim Item As OLEObject
    For Each Item In Sheet1.OLEObjects
        Now = Now & Item.Name & " "
        If Item.Name <> "Go" Then Now = Now & Item.LinkedCell
        Now = Now & " " & Item.PrintObject & " " & Item.TopLeftCell.Address(0, 0) & " " & Item.Left & "|"
    Next
    Now = Now & Sheet1.Pick.ListFillRange & " " & Sheet1.Pick.ListCount & "|" & Sheet1.Flag.Value & "|" & Sheet1.Range("A2").Value & "|" & Sheet1.Shapes.Count
End Function
"#;
    let cells = concat!(
        r#"<row r="1"><c r="D1" t="inlineStr"><is><t>apple</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row><row r="3"><c r="D3" t="inlineStr"><is><t>fig</t></is></c></row>"#,
    );
    let bytes = as_excel_2007(&workbook_with_controls(SHEET, API, cells, &[
        ("Go", "D7053240-CE69-11CD-A777-00DD01143C57", &[], ""),
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], r#"linkedCell="C1""#),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"listFillRange="Controls!D1:D3""#),
    ]));
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let runtime = calc_host::automation::HostRuntime::new();
    let told = |bytes: &[u8], entries: &[&str]| {
        let mut session = opened(bytes, name);
        let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        let mut told = Vec::new();
        for entry in entries {
            told.push(match project.run_procedure(&mut session, &format!("Api.{entry}"), &[]).outcome {
                Outcome::Success(ProcedureResult::Text(text)) => text,
                Outcome::Success(_) => String::new(),
                other => format!("{other:?}"),
            });
        }
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        (told, saved)
    };
    let changed = "Go  True B3 48|Flag C5 False B4 48|Pick  True B5 48|D2:D3 2|True|1|3";
    let (first, saved) = told(&bytes, &["Now", "Change", "Now"]);
    assert_eq!(first, ["Go  True B2 48|Flag C1 True B3 48|Pick  True B4 48|Controls!D1:D3 3|False||3", "", changed]);
    assert_eq!(told(&saved, &["Now"]).0, [changed]);
    let untouched = told(&bytes, &["Now"]).1;
    for part in ["xl/worksheets/sheet1.xml", "xl/drawings/vmlDrawing1.vml"] {
        assert_eq!(support::d1::part_text(&untouched, part), support::d1::part_text(&bytes, part), "{part}");
    }
}

/// The cells a control is linked to and takes its list from, and whether it prints, set by macro: they work at once, follow
/// a row that is inserted, and are in the saved file (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_save_keeps_the_cells_of_a_control() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const API: &str = r#"
Option Explicit
Public Sub Change()
    With Sheet1.OLEObjects("Flag")
        .LinkedCell = "C4": .PrintObject = False: .AutoLoad = True
    End With
    With Sheet1.OLEObjects("Pick")
        .ListFillRange = "D1:D2": .LinkedCell = "Controls!E1"
    End With
    Sheet1.Flag.Value = True
End Sub
Public Sub Insert()
    Sheet1.Rows(1).Insert
    Sheet1.Flag.Value = False
End Sub
Public Function Now() As String
    Dim Item As OLEObject
    For Each Item In Sheet1.OLEObjects
        Now = Now & Item.Name & " " & Item.LinkedCell & " "
        If Item.Name = "Pick" Then Now = Now & Item.ListFillRange
        Now = Now & " " & Item.PrintObject & Item.AutoLoad & "|"
    Next
    Now = Now & Sheet1.Pick.ListCount & Sheet1.Pick.List(1) & "|" & Sheet1.Flag.Value & "|" & Sheet1.Range("C4").Value & "|" & Sheet1.Range("C5").Value
End Function
"#;
    let cells = concat!(
        r#"<row r="1"><c r="D1" t="inlineStr"><is><t>apple</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row><row r="3"><c r="D3" t="inlineStr"><is><t>fig</t></is></c></row>"#,
    );
    let bytes = workbook_with_controls("Option Explicit\n", API, cells, &[
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], r#"linkedCell="C1""#),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"listFillRange="Controls!D1:D3""#),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let runtime = calc_host::automation::HostRuntime::new();
    let open = |bytes: &[u8]| {
        let mut session = opened(bytes, name);
        let placement = calc_host_vba::Placement::new_book_in(&runtime)
            .with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        (session, project)
    };
    let run = |project: &std::rc::Rc<calc_host_vba::WorkbookEvents>, session: &mut HostSession, entry: &str| {
        match project.run_procedure(session, &format!("Api.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        }
    };
    let (mut session, project) = open(&bytes);
    assert_eq!(run(&project, &mut session, "Now"), "Flag C1  TrueFalse|Pick  Controls!D1:D3 TrueFalse|3pear|False||");
    assert_eq!(run(&project, &mut session, "Change"), "");
    let changed = "Flag C4  FalseTrue|Pick Controls!E1 D1:D2 TrueFalse|2pear|True|True|";
    assert_eq!(run(&project, &mut session, "Now"), changed);
    let mut saved = Vec::new();
    session.save_copy(&Default::default(), &mut saved).unwrap();
    let (mut again, second) = open(&saved);
    assert_eq!(run(&second, &mut again, "Now"), changed);

    assert_eq!(run(&project, &mut session, "Insert"), "");
    let moved = "Flag C5  FalseTrue|Pick Controls!E2 D2:D3 TrueFalse|2pear|False||False";
    assert_eq!(run(&project, &mut session, "Now"), moved);
    let mut saved = Vec::new();
    session.save(&Default::default(), &mut saved).unwrap();
    let (mut again, third) = open(&saved);
    assert_eq!(run(&third, &mut again, "Now"), moved);
}

/// `Sheet1.CheckBox1.LinkedCell`: a control on a sheet has members of its OLEObject beside those of its class (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_control_on_a_sheet_answers_for_its_ole_object() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Change()
    Flag.LinkedCell = "C4": Me.Flag.PrintObject = False: Flag.Placement = xlMove
    Pick.ListFillRange = "D1:D2": Pick.AutoLoad = True
    Flag.Value = True
    Flag.BringToFront
End Sub
Public Function Now() As String
    Dim Late As Object
    Set Late = Me.OLEObjects("Flag").Object
    Now = Flag.LinkedCell & " " & Flag.PrintObject & Flag.AutoLoad & " " & Flag.Placement & " " & Flag.TopLeftCell.Address & "|" & Pick.ListFillRange & " " & Pick.ListCount & Pick.AutoLoad
    Now = Now & "|" & Me.Range("C4").Value & "|" & Late.LinkedCell & "|" & Me.OLEObjects("Flag").LinkedCell & Me.OLEObjects("Flag").Placement
    On Error Resume Next
    Flag.LinkedCell = "no cell"
    Now = Now & "|" & Err.Number & " " & Flag.LinkedCell
End Function
Public Function Kept() As String
    Dim Text As Variant, Flagged As OLEObject, Picked As OLEObject
    Set Flagged = Me.OLEObjects("Flag"): Set Picked = Me.OLEObjects("Pick")
    For Each Text In Array("H2", "$H$2", "Controls!H2", "'Controls'!$H$2", "h2", "H2:H3", "R2C8", "=H2", " H2", "nowhere", "Missing!A1", Chr(35) & "REF!", "")
        Flagged.LinkedCell = Text: Kept = Kept & Flagged.LinkedCell & ";"
    Next
    For Each Text In Array("J1:J3", "$J$1:$J$4", "Controls!J1:J2", "J1:J2,J4", "nowhere", "")
        Picked.ListFillRange = Text: Kept = Kept & Picked.ListFillRange & ";"
    Next
    On Error Resume Next
    Flagged.ListFillRange = "J1:J2": Kept = Kept & Err.Number: Err.Clear
    Text = Flagged.ListFillRange: Kept = Kept & Err.Number: Err.Clear
    Flagged.Placement = 4: Kept = Kept & Err.Number: Err.Clear
    Me.OLEObjects.PrintObject = False: Kept = Kept & Err.Number & Picked.PrintObject
    Text = Me.OLEObjects.PrintObject: Kept = Kept & Err.Number
End Function
"#;
    let cells = concat!(
        r#"<row r="1"><c r="D1" t="inlineStr"><is><t>apple</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row><row r="3"><c r="D3" t="inlineStr"><is><t>fig</t></is></c></row>"#,
    );
    let bytes = workbook_with_controls(CODE, "Option Explicit\n", cells, &[
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], r#"linkedCell="C1""#),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"listFillRange="Controls!D1:D3""#),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    for backend in backends() {
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, Some(backend)).unwrap().unwrap();
        let mut run = |entry: &str| match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        };
        assert_eq!(run("Now"), "C1 TrueFalse 2 $B$2|Controls!D1:D3 3False||C1|C12|0 ", "{backend:?}");
        assert_eq!(run("Change"), "", "{backend:?}");
        assert_eq!(run("Now"), "C4 FalseFalse 2 $B$2|D1:D2 2True|True|C4|C42|0 ", "{backend:?}");
        // As Excel answered (27 December 2026).
        let kept = "H2;$H$2;Controls!H2;Controls!$H$2;H2;H2:H3;;H2;;;;;;J1:J3;$J$1:$J$4;Controls!J1:J2;;;;44044010040False1004";
        assert_eq!(run("Kept"), kept, "{backend:?}");
    }
}

/// Code deletes controls: each leaves the file with its own part, and the last one takes the legacy drawing with it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_a_control_that_code_deletes_leaves_the_file() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub First()
    Me.Shapes("Flag").Delete
End Sub
Public Sub Second()
    Me.OLEObjects("Pick").Delete
End Sub
Public Function Now() As String
    Dim One As OLEObject
    For Each One In Me.OLEObjects: Now = Now & One.Name & " ": Next
    Now = Now & Me.Shapes.Count
End Function
"#;
    let bytes = workbook_with_controls(CODE, "Option Explicit\n", "", &[
        ("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], ""),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let mut file = bytes;
    for (entry, before, after, parts) in [("First", "Flag Pick 2", "Pick 1", 1), ("Second", "Pick 1", "0", 0)] {
        let mut session = opened(&file, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        let mut run = |entry: &str| match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        };
        assert_eq!(run("Now"), before);
        assert_eq!(run(entry), "");
        assert_eq!(run("Now"), after);
        let mut saved = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
        let archive = support::parse_zip(&saved);
        let named = |text: &str| archive.entries.iter().filter(|part| part.name.contains(text)).map(|part| part.name.clone()).collect::<Vec<_>>();
        // The control, its state and what ties the two.
        assert_eq!(named("/activeX").len(), 3 * parts, "{:?}", named("/activeX"));
        assert_eq!(named("vmlDrawing").len(), parts, "{:?}", named("vmlDrawing"));
        file = saved;
    }
}

/// A macro puts controls on sheets, with and without others: they run at once, and the file keeps them (dc-m2mm5).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_m2mm5_controls_that_a_macro_makes_run_and_stay_in_the_file() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Dim Made As OLEObject
    Set Made = Me.OLEObjects.Add(ClassType:="Forms.CheckBox.1", Link:=False, DisplayAsIcon:=False, Left:=30, Top:=60, Width:=90, Height:=18)
    Made.Name = "Agreed"
    With Made
        .Object.Caption = "I agree"
        .Object.Font.Bold = True
        .LinkedCell = "D5"
        .Object.Value = True
    End With
    With Me.OLEObjects.Add("forms.commandbutton.1", Left:=10, Top:=100, Width:=80, Height:=24).Object
        .Font.Size = 14
    End With
    Me.OLEObjects.Add "Forms.TextBox.1", Left:=10, Top:=140, Width:=80, Height:=24
    Me.OLEObjects("TextBox1").Delete
End Sub
Public Function Now() As String
    Dim One As OLEObject, Cell As String
    For Each One In Me.OLEObjects
        Cell = ""
        ' A button has no cell: Excel gives an error.
        If One.progID <> "Forms.CommandButton.1" Then Cell = One.LinkedCell
        Now = Now & One.Name & " " & One.progID & " " & One.Left & " " & One.Top & " " & One.Width & " " & One.Height & " " & Cell & " " & One.Object.Font.Size & One.Object.Font.Bold & " " & One.Object.Caption & "|"
    Next
    Now = Now & Me.Range("D5").Value
End Function
"#;
    let now = "Agreed Forms.CheckBox.1 30 60 90 18 D5 11.25True I agree|CommandButton1 Forms.CommandButton.1 9.75 99.75 80.25 24  14False CommandButton1|True";
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let with = workbook_with_controls(CODE, "Option Explicit\n", "", &[("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], "")]);
    let without = calc_doc::source_vba_package_for_sheets(
        &["Controls"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    for (file, before) in [(without, ""), (with, "Flag Forms.CheckBox.1 48 15 96 15  8.25False |")] {
        let (mut file, before) = (file, before.to_owned());
        for build in [true, false] {
            let mut session = opened(&file, name);
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
            let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
            let mut run = |entry: &str| match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
                Outcome::Success(ProcedureResult::Text(text)) => text,
                Outcome::Success(_) => String::new(),
                other => format!("{other:?}"),
            };
            if build {
                assert_eq!(run("Now"), before);
                assert_eq!(run("Build"), "");
            }
            assert_eq!(run("Now"), format!("{before}{now}"), "built now: {build}");
            let mut saved = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
            let archive = support::parse_zip(&saved);
            let named = |text: &str| archive.entries.iter().filter(|part| part.name.contains(text)).count();
            assert_eq!((named("/activeX"), named("vmlDrawing")), (6 + 3 * before.matches('|').count(), 1));
            file = saved;
        }
    }
}

/// A control and its copy stand in the saved file where they stood before the save, whatever went in or out above them.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_new_control_is_saved_where_it_stands_now() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Me.Rows("1:20").RowHeight = 15
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=100, Top:=45, Width:=72, Height:=15): .Placement = xlMove: End With
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=100, Top:=75, Width:=72, Height:=15): .Placement = xlFreeFloating: End With
End Sub
Public Sub Insert(): Me.Rows(1).Insert: End Sub
Public Sub Delete(): Me.Rows(1).Delete: End Sub
Public Sub Column(): Me.Columns(1).Insert: End Sub
Public Sub Move(): Me.OLEObjects(1).Top = 150: End Sub
Public Sub Copied(): Me.Copy After:=Me: End Sub
Public Sub Later(): Worksheets(2).Rows(1).Insert: End Sub
Public Function Now() As String
    Dim Sheet As Worksheet, One As Object
    For Each Sheet In ThisWorkbook.Worksheets
        For Each One In Sheet.OLEObjects: Now = Now & One.TopLeftCell.Address(False, False) & " ": Next
    Next
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let start = calc_doc::source_vba_package_for_sheets(
        &["Month"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let mut wrong = Vec::new();
    // The controls are the file's own, or made in the same session. One moves with its cells and one stays.
    for (steps, expected) in [
        (&["Insert"][..], "C5 C6"),
        (&["Insert", "Copied"], "C5 C6 C5 C6"),
        (&["Delete", "Copied"], "C3 C6 C3 C6"),
        (&["Column", "Copied"], "D4 C6 D4 C6"),
        (&["Copied", "Later"], "C4 C6 C5 C6"),
        (&["Insert", "Copied", "Later"], "C5 C6 C6 C6"),
        (&["Move", "Copied"], "C11 C6 C11 C6"),
        (&["Move", "Copied", "Later"], "C11 C6 C12 C6"),
        (&["Insert", "Move", "Copied"], "C11 C6 C11 C6"),
    ] {
        for of_the_file in [true, false] {
            let mut file = start.clone();
            let mut seen = Vec::new();
            let built = if of_the_file { vec![vec!["Build"], steps.to_vec()] } else { vec![[&["Build"], steps].concat()] };
            for stage in built.into_iter().chain([vec![]]) {
                let mut session = opened(&file, name);
                let runtime = calc_host::automation::HostRuntime::new();
                let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
                let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
                for entry in stage.into_iter().chain(["Now"]) {
                    match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
                        Outcome::Success(ProcedureResult::Text(text)) => seen.push(text.trim().to_owned()),
                        Outcome::Success(_) => {}
                        other => panic!("{entry}: {other:?}"),
                    }
                }
                let mut saved = Vec::new();
                session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
                file = saved;
            }
            // TopLeftCell doesn't follow a control that code moves until the file is opened again.
            let read = if steps.contains(&"Move") { 1 } else { 2 };
            for seen in seen.iter().rev().take(read) {
                wrong.extend((seen != expected).then(|| format!("{steps:?} of the file: {of_the_file}, {seen} for {expected}")));
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
}

/// A sheet with a button and an ActiveX control is copied with both, and the file keeps the copy's (dc-m2mm5).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_m2mm5_a_sheet_is_copied_with_its_controls() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Build()
    With Me.Buttons.Add(10, 10, 80, 20)
        .Caption = "Next month": .OnAction = "Sheet1.Copied"
    End With
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=10, Top:=60, Width:=80, Height:=20)
        .Object.Caption = "Paid"
    End With
    Me.Range("A1").AddComment "note"
End Sub
Public Sub Copied()
    Me.CheckBox1.Value = True
    Me.Copy After:=Worksheets(Worksheets.Count)
End Sub
Public Function Now() As String
    Dim Sheet As Worksheet, One As Object
    For Each Sheet In ThisWorkbook.Worksheets
        Now = Now & Sheet.Name & ":"
        For Each One In Sheet.Buttons: Now = Now & One.Name & " " & One.Caption & " " & Replace(One.OnAction, "Controls.xlsm!", "") & " " & One.Left & ";": Next
        For Each One In Sheet.OLEObjects: Now = Now & One.Name & " " & One.progID & " " & One.Left & " " & One.Width & ";": Next
        Now = Now & Sheet.Comments.Count & "|"
    Next
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let mut file = calc_doc::source_vba_package_for_sheets(
        &["Month"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let one = "Button 1 Next month Sheet1.Copied 10;CheckBox1 Forms.CheckBox.1 9.75 80.25;1|";
    let (first, both) = (format!("Month:{one}"), format!("Month:{one}Month (2):{one}"));
    for (entry, before, after) in [("Build", "Month:0|", first.as_str()), ("Copied", first.as_str(), both.as_str()), ("Now", both.as_str(), both.as_str())] {
        let mut session = opened(&file, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        let mut run = |entry: &str| match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        };
        assert_eq!(run("Now"), before);
        let ran = run(entry);
        assert!(ran.is_empty() || entry == "Now", "{entry}: {ran}");
        assert_eq!(run("Now"), after, "after {entry}");
        let mut saved = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
        file = saved;
    }
    // The control was checked when the sheet was copied, so the copy's is too.
    let archive = support::parse_zip(&file);
    let states: Vec<_> = archive.entries.iter().filter(|part| part.name.starts_with("xl/activeX/") && part.name.ends_with(".bin")).map(|part| part.payload(&file)).collect();
    assert_eq!(states.len(), 2);
    assert_eq!(states[0], states[1]);
    // The note, the button and the control of a sheet stand in one legacy drawing, each with its own number.
    let drawings: Vec<_> = archive.entries.iter().filter(|part| part.name.ends_with(".vml")).map(|part| support::d1::part_text(&file, &part.name)).collect();
    assert_eq!(drawings.len(), 2);
    for drawing in &drawings {
        let mut numbers: Vec<_> = drawing.split("\"_x0000_s").skip(1).filter_map(|rest| rest.split('"').next()).collect();
        numbers.sort_unstable();
        let count = numbers.len();
        numbers.dedup();
        assert_eq!((count, numbers.len()), (3, 3), "{drawing}");
    }
}

/// The cells of a control and of its copy move with the rows and columns that go in before and after the sheet is copied.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_copied_control_keeps_the_cells_of_the_control() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Build()
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=10, Top:=60, Width:=80, Height:=20): .LinkedCell = "Results!C5": End With
    With Me.OLEObjects.Add("Forms.ComboBox.1", Left:=10, Top:=90, Width:=80, Height:=20)
        .LinkedCell = "D5": .ListFillRange = "Results!C5:C7"
    End With
End Sub
Public Sub Rows1(): Worksheets("Results").Rows(1).Insert: Me.Rows(1).Insert: End Sub
Public Sub Column1(): Worksheets("Results").Columns(1).Delete: End Sub
Public Sub Copied(): Me.Copy After:=Me: End Sub
Public Function Now() As String
    Dim Sheet As Worksheet, One As Object
    For Each Sheet In ThisWorkbook.Worksheets
        For Each One In Sheet.OLEObjects
            Now = Now & One.LinkedCell & " "
            If One.progID = "Forms.ComboBox.1" Then Now = Now & One.ListFillRange & "|"
        Next
    Next
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let start = calc_doc::source_vba_package_for_sheets(
        &["Month", "Results"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    // The controls are the file's own, or made in the same session.
    for stages in [&[&["Build"][..], &["Rows1", "Copied", "Now", "Rows1", "Column1", "Now"], &["Now"]][..], &[&["Build", "Rows1", "Copied", "Now", "Rows1", "Column1", "Now"], &["Now"]]] {
        let mut file = start.clone();
        let mut seen = Vec::new();
        for stage in stages {
            let mut session = opened(&file, name);
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
            let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
            for entry in *stage {
                match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
                    Outcome::Success(ProcedureResult::Text(text)) => seen.push(text),
                    Outcome::Success(_) => {}
                    other => panic!("{entry}: {other:?}"),
                }
            }
            let mut saved = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
            file = saved;
        }
        let once = "Results!C6 D6 Results!C6:C8|".repeat(2);
        // The copy's own cell stays where it is: the later row went in on the first sheet.
        let later = "Results!B7 D7 Results!B7:B9|Results!B7 D6 Results!B7:B9|";
        assert_eq!(seen, [once.as_str(), later, later], "{stages:?}");
    }
}

/// A macro puts controls on sheets that it has just made, new and copied: they run at once, and in the saved file (dc-m2mm5).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_m2mm5_a_sheet_that_the_macro_made_takes_controls() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Dim Fresh As Worksheet, Made As OLEObject
    Set Fresh = Worksheets.Add(After:=Me)
    Fresh.Name = "Fresh"
    Set Made = Fresh.OLEObjects.Add(ClassType:="Forms.CheckBox.1", Left:=30, Top:=60, Width:=90, Height:=18)
    Made.Object.Caption = "I agree"
    Made.LinkedCell = "D5"
    Made.Object.Value = True
    With Fresh.OLEObjects.Add("Forms.ComboBox.1", Left:=30, Top:=90, Width:=90, Height:=18)
        .Name = "Pick"
        .Object.AddItem "one"
        .Object.AddItem "two"
        .Object.ListIndex = 1
    End With
    Me.Copy After:=Fresh
    ActiveSheet.Name = "Copied"
    ActiveSheet.OLEObjects.Add("Forms.CommandButton.1", Left:=9, Top:=9, Width:=90, Height:=24).Object.Caption = "Press"
    ActiveSheet.OLEObjects.Add("Forms.CommandButton.1", Left:=9, Top:=60, Width:=90, Height:=24).Delete
End Sub
Public Function Now() As String
    Dim Sheet As Worksheet, One As OLEObject
    For Each Sheet In ThisWorkbook.Worksheets
        Now = Now & Sheet.Name & ":"
        For Each One In Sheet.OLEObjects
            Now = Now & One.Name & " " & One.Left & " " & One.Width & " "
            If One.Name = "Pick" Then Now = Now & One.Object.Value Else Now = Now & One.Object.Caption
            Now = Now & ";"
        Next
        Now = Now & Sheet.Range("D5").Value & "|"
    Next
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let mut file = calc_doc::source_vba_package_for_sheets(
        &["First"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let after = "First:|Fresh:CheckBox1 30 90 I agree;Pick 30 90 two;True|Copied:CommandButton1 9 90 Press;|";
    for build in [true, false] {
        let mut session = opened(&file, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
        let mut run = |entry: &str| match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        };
        if build {
            assert_eq!(run("Build"), "");
        }
        assert_eq!(run("Now"), after, "built now: {build}");
        let mut saved = Vec::new();
        session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
        file = saved;
    }
}

/// Several shapes with an ActiveX control among them are placed and hidden together, a button keeps its proportions, and
/// shapes beside a control that has no place in the drawing part get another order (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_shapes_beside_a_control_are_ordered_and_hidden_with_it() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Sub Draw()
    Me.Shapes.AddShape(1, 10, 100, 40, 20).Name = "One"
    Me.Shapes.AddShape(1, 20, 100, 40, 20).Name = "Two"
    Me.Buttons.Add(200, 90, 60, 30).Name = "Press"
End Sub
Public Sub Order()
    Me.Shapes("Two").ZOrder msoSendToBack
    Me.Shapes.Range(Array("One", "Flag")).Visible = msoFalse
    With Me.Shapes("Press")
        ' A control keeps its proportions from here on, and says no all the same (Excel 16.0.20729).
        If .LockAspectRatio <> msoFalse Then Err.Raise 5
        .LockAspectRatio = msoTrue
        .Height = 60
        .Top = .Top + 15
    End With
End Sub
Public Sub Show()
    Me.Shapes.Range(Array("One", "Flag")).Visible = msoTrue
    Me.Shapes("Press").LockAspectRatio = msoFalse
    Me.Shapes("Press").Width = 60
End Sub
Public Function Now() As String
    Dim One As Shape
    For Each One In Me.Shapes
        Now = Now & One.Name & " " & One.Visible & " " & One.Width & " " & One.Height & " " & One.LockAspectRatio & "|"
    Next
    Now = Now & Me.Flag.Visible & " " & Me.Shapes.Range(Array("Flag")).Left
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    let mut file = workbook_with_controls(CODE, "Option Explicit\n", "", &[("Flag", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], "")]);
    for (entry, after) in [
        ("Draw", "One -1 40 20 0|Two -1 40 20 0|Flag -1 96 15 0|Press -1 60 30 0|True 48"),
        ("Order", "Two -1 40 20 0|One 0 40 20 0|Flag 0 96 15 0|Press -1 120 60 0|False 48"),
        ("Show", "Two -1 40 20 0|One -1 40 20 0|Flag -1 96 15 0|Press -1 60 60 0|True 48"),
    ] {
        for run_it in [true, false] {
            let mut session = opened(&file, name);
            let runtime = calc_host::automation::HostRuntime::new();
            let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
            let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, None).unwrap().unwrap();
            let mut run = |entry: &str| match project.run_procedure(&mut session, &format!("Sheet1.{entry}"), &[]).outcome {
                Outcome::Success(ProcedureResult::Text(text)) => text,
                Outcome::Success(_) => String::new(),
                other => format!("{other:?}"),
            };
            if run_it {
                assert_eq!(run(entry), "");
            }
            let mut now: Vec<_> = run("Now").split('|').map(str::to_owned).collect();
            // Where a control stands among the drawn shapes is not kept in the file.
            now[..4].sort_by_key(|line| line.starts_with("Press") as u8 * 2 + line.starts_with("Flag") as u8);
            assert_eq!(now.join("|"), after, "{entry}, run now: {run_it}");
            let mut saved = Vec::new();
            session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
            file = saved;
        }
    }
}

/// Whole rows pasted on hundreds of rows take cells, heights and each row's format to the last column (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_whole_rows_are_pasted_on_many_rows() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Private Function Look(ByVal Cell As Range) As String
    Look = Cell.Interior.ColorIndex & "/" & Cell.NumberFormat & "/" & Cell.RowHeight & "/" & Cell.Formula & " "
End Function
Public Function Paste(ByVal Kind As Long, ByVal Last As Long) As String
    Dim At As Variant
    With Worksheets.Add
        .Rows(1).Interior.ColorIndex = 6
        .Rows(2).NumberFormat = "0.00"
        .Rows(2).RowHeight = 30
        .Range("B1").Value = 1
        .Range("B2").Formula = "=B1+1"
        .Range("D8").Value = "old"
        If Kind = 0 Then
            .Rows("1:2").Copy .Rows("5:" & Last)
        Else
            .Rows("1:2").Copy
            .Rows("5:" & Last).PasteSpecial Kind
        End If
        For Each At In Array("D8", "B" & Last - 1, "B" & Last, "XFD" & Last - 1, "XFD" & Last, "XFD" & Last + 1)
            Paste = Paste & Look(.Range(At))
        Next
    End With
End Function
Public Function All() As String
    Dim Last As Variant
    For Each Last In Array(8, 404)
        All = All & Paste(0, Last) & vbLf & Paste(xlPasteFormats, Last) & vbLf & Paste(xlPasteValues, Last) & vbLf
    Next
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("whole rows", calc_macro_security::VbaPolicy::Guarded);
    let file = calc_doc::source_vba_package_for_sheets(
        &["First"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let mut session = opened(&file, "Rows.xlsm");
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, "Rows.xlsm", 1_000_000, None).unwrap().unwrap();
    let text = match project.run_procedure(&mut session, "Sheet1.All", &[]).outcome {
        Outcome::Success(ProcedureResult::Text(text)) => text,
        other => panic!("{other:?}"),
    };
    let lines: Vec<&str> = text.lines().collect();
    let past = "6/General/15/ -4142/0.00/30/ -4142/General/15/ ";
    for (last, lines) in [8, 404].into_iter().zip(lines.chunks(3)) {
        let all = format!("-4142/0.00/30/ 6/General/15/1 -4142/0.00/30/=B{}+1 {past}", last - 1);
        assert!(lines[0].starts_with(&all), "{last}: {}", lines[0]);
        assert!(lines[1].starts_with(&format!("-4142/0.00/30/old 6/General/15/ -4142/0.00/30/ {past}")), "{last}: {}", lines[1]);
        let plain = "-4142/General/15/ ";
        assert!(lines[2].starts_with(&format!("{plain}-4142/General/15/1 -4142/General/15/2 {plain}{plain}{plain}")), "{last}: {}", lines[2]);
    }
}

/// Numbers where a Boolean is wanted and the other way round, the font of a text box and a subtotal as the macro recorder
/// writes them, and more rules than 1,024 (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_recorded_subtotals_and_fonts_and_booleans_as_numbers() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Function Answers() As String
    Dim I As Long
    Range("A1:C1").Value = Array("kind", "first", "second")
    For I = 2 To 5
        Cells(I, 1).Value = "k" & I \ 4: Cells(I, 2).Value = I: Cells(I, 3).Value = 10 * I
    Next
    Range("A2").Select
    Selection.Subtotal GroupBy:=1, Function:=xlSum, TotalList:=Array(2, 3), Replace:=True, PageBreaks:=False, SummaryBelowData:=True
    Answers = Range("B4").Formula & "," & Range("C8").Value
    ActiveSheet.Shapes.AddTextbox(1, 200, 10, 100, 40).Select
    Selection.Characters.Text = "note"
    With Selection.Characters(Start:=1, Length:=4).Font
        .Name = "Arial"
        .FontStyle = "Bold"
        .Size = 10
        .Strikethrough = False
        .Superscript = False
        .Subscript = False
        .OutlineFont = False
        .Shadow = False
        .Underline = xlUnderlineStyleNone
        .ColorIndex = 3
    End With
    Answers = Answers & "|" & Selection.Font.ColorIndex & "," & Selection.Font.Color & "," & Selection.Font.Shadow
    ActiveSheet.Protect DrawingObjects:=1, Contents:=1, Scenarios:=0
    Answers = Answers & "|" & ActiveSheet.ProtectContents & ActiveSheet.ProtectScenarios
    ActiveSheet.Unprotect
    With Range("H1").FormatConditions.Add(xlCellValue, xlGreater, "1")
        .Interior.ColorIndex = 6
    End With
    For I = 0 To 10
        Range("H1").Resize(2 ^ I).Copy
        Range("H1").Offset(2 ^ I).PasteSpecial xlPasteFormats, SkipBlanks:=0
    Next
    Answers = Answers & "|" & Range("H2048").FormatConditions.Count
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("recorded", calc_macro_security::VbaPolicy::Guarded);
    let file = calc_doc::source_vba_package_for_sheets(
        &["First"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let mut session = opened(&file, "Recorded.xlsm");
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, "Recorded.xlsm", 5_000_000, None).unwrap().unwrap();
    match project.run_procedure(&mut session, "Sheet1.Answers", &[]).outcome {
        Outcome::Success(ProcedureResult::Text(text)) => {
            assert_eq!(text, "=SUBTOTAL(9,B2:B3),140|3,255,False|TrueFalse|1");
        }
        other => panic!("{other:?}"),
    }
}

/// The macro recorder's lines for icons chosen one by one: each is kept, shown and filtered by, and a sheet with them is
/// copied. Activating a hidden sheet does nothing (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_icons_chosen_one_by_one() {
    use calc_host_vba::{Outcome, ProcedureResult};
    const CODE: &str = r#"
Option Explicit
Public Function Answers() As String
    Dim I As Long, Rule As IconSetCondition
    Range("A1:A4").Value = Application.Transpose(Array(1, 5, 9, 9))
    Range("A1:A4").Select
    Selection.FormatConditions.AddIconSetCondition
    Selection.FormatConditions(Selection.FormatConditions.Count).SetFirstPriority
    With Selection.FormatConditions(1)
        .ReverseOrder = True
        .ShowIconOnly = False
        .IconSet = ActiveWorkbook.IconSets(xl3Symbols)
    End With
    Selection.FormatConditions(1).IconCriteria(1).Icon = xlIconNoCellIcon
    With Selection.FormatConditions(1).IconCriteria(2)
        .Type = xlConditionValueNumber
        .Value = 5
        .Operator = 7
        .Icon = xlIconYellowExclamationSymbol
    End With
    With Selection.FormatConditions(1).IconCriteria(3)
        .Type = xlConditionValueNumber
        .Value = 9
        .Operator = 7
        .Icon = xlIconGoldStar
    End With
    ActiveSheet.Copy After:=ActiveSheet
    Set Rule = ActiveSheet.Range("A1").FormatConditions(1)
    For I = 1 To 3
        Answers = Answers & Rule.IconCriteria(I).Icon & "," & Rule.IconCriteria(I).Value & ";"
    Next
    Rule.IconSet = ActiveWorkbook.IconSets(xl3Flags)
    Answers = Answers & Rule.IconCriteria(1).Icon
    Sheets("First").Visible = xlSheetHidden
    Sheets("First").Activate
    Answers = Answers & ";" & (ActiveSheet.Name = "First")
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("icons", calc_macro_security::VbaPolicy::Guarded);
    let file = calc_doc::source_vba_package_for_sheets(
        &["First"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let mut session = opened(&file, "Icons.xlsm");
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, "Icons.xlsm", 5_000_000, None).unwrap().unwrap();
    match project.run_procedure(&mut session, "Sheet1.Answers", &[]).outcome {
        Outcome::Success(ProcedureResult::Text(text)) => assert_eq!(text, "-1,0;20,5;42,9;9;False"),
        other => panic!("{other:?}"),
    }
}

/// A button runs a Sub whose arguments are all optional, and one that takes more than its text gives where the rest are
/// (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_buttons_run_subs_with_optional_arguments() {
    use calc_host_vba::Outcome;
    const CODE: &str = r#"
Option Explicit
Public Sub Buttons()
    Dim Macro As Variant
    For Each Macro In Array("Adds", "'Adds 2'", "[0]!'Adds 3, 4'", "Needs", "'Needs 6'")
        ActiveSheet.Shapes.AddShape(1, 10, 10, 50, 20).OnAction = Macro
    Next
End Sub
Public Sub Adds(Optional ByVal By As Long = 7, Optional ByVal More As Variant)
    Range("A1").Value = Range("A1").Value & By
    If Not IsMissing(More) Then Range("A1").Value = Range("A1").Value & "+" & More
    Range("A1").Value = Range("A1").Value & ";"
End Sub
Public Sub Needs(ByVal By As Long, Optional ByVal Word As String = "x")
    Range("A1").Value = Range("A1").Value & By & Word
End Sub
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("buttons", calc_macro_security::VbaPolicy::Guarded);
    let file = calc_doc::source_vba_package_for_sheets(
        &["First"],
        &[calc_doc::SourceModule { name: "Module1", kind: calc_doc::SourceModuleKind::Standard, source: CODE }],
    )
    .unwrap();
    let mut session = opened(&file, "Buttons.xlsm");
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, "Buttons.xlsm", 5_000_000, None).unwrap().unwrap();
    let made = project.run_procedure(&mut session, "Buttons", &[]).outcome;
    assert!(matches!(made, Outcome::Success(_)), "{made:?}");
    let sheet = session.host().sheets()[0].id();
    let buttons: Vec<u32> = session.host().shapes(sheet).iter().map(|shape| shape.id).collect();
    let ran: Vec<bool> = buttons.iter().map(|&id| matches!(project.click_shape(&mut session, sheet, id, None).unwrap().outcome, Outcome::Success(_))).collect();
    assert_eq!(ran, [true, true, true, false, true]);
    let Some(calc_host::CellInput::Text(shown)) = session.host().model().cell(calc_host::value::CellKey::new(sheet, 1, 1).unwrap()) else { panic!("no text") };
    assert_eq!(shown.text().to_string_lossy(), "7;2;3+4;6x");
}

/// A change of looks calculates no volatile formula, hiding and showing a sheet included, and an entry does. Evaluate, which
/// keeps the shown results from one call to the next, reads each new result (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_looks_leave_volatile_formulas_and_evaluate_reads_new_results() {
    use calc_host_vba::Outcome;
    const CODE: &str = r#"
Option Explicit
Private Drawn As Double
Private Function Same() As String
    Same = IIf(Sheets("First").Range("B1").Value = Drawn, "same;", "new;")
    Drawn = Sheets("First").Range("B1").Value
End Function
Public Sub Looks()
    Dim Told As String, I As Long
    Range("B1").Formula = "=RAND()"
    Drawn = Range("B1").Value
    Range("B1").Interior.Color = vbRed: Told = Told & Same()
    Range("D1").RowHeight = 30: Told = Told & Same()
    Sheets("Second").Visible = False: Told = Told & Same()
    Sheets("Second").Visible = True: Told = Told & Same()
    Range("D1").Value = 1: Told = Told & Same()
    Range("E1").Formula = "=D1*2"
    For I = 1 To 3
        Range("D1").Value = I
        Told = Told & Application.Evaluate("E1+0") & Application.Evaluate("SUM(D1:E1)") & ";"
    Next
    Application.Calculation = xlCalculationManual
    Range("D1").Value = 10
    Told = Told & Application.Evaluate("E1+0") & ";"
    Application.Calculate
    Told = Told & Application.Evaluate("E1+0")
    Range("A1").Value = Told
End Sub
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("looks", calc_macro_security::VbaPolicy::Guarded);
    let file = calc_doc::source_vba_package_for_sheets(
        &["First", "Second"],
        &[calc_doc::SourceModule { name: "Module1", kind: calc_doc::SourceModuleKind::Standard, source: CODE }],
    )
    .unwrap();
    let mut session = opened(&file, "Looks.xlsm");
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, "Looks.xlsm", 5_000_000, None).unwrap().unwrap();
    let made = project.run_procedure(&mut session, "Looks", &[]).outcome;
    assert!(matches!(made, Outcome::Success(_)), "{made:?}");
    let sheet = session.host().sheets()[0].id();
    let Some(calc_host::CellInput::Text(told)) = session.host().model().cell(calc_host::value::CellKey::new(sheet, 1, 1).unwrap()) else { panic!("no text") };
    assert_eq!(told.text().to_string_lossy(), "same;same;same;same;new;23;46;69;6;20");
}

/// Built-in cell styles go by their English names in a file of another Excel, and by the file's own. Page breaks are added
/// as the macro recorder writes it (dc-3zb90).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dc_3zb90_built_in_styles_of_a_german_file_and_recorded_page_breaks() {
    use calc_host_vba::{Outcome, ProcedureResult};
    use support::d1::{part_text, replace_part};
    const CODE: &str = r#"
Option Explicit
Public Function Answers() As String
    Dim Breaks As Long
    Answers = ActiveWorkbook.Styles("Normal").Name & "," & ActiveWorkbook.Styles("Standard").Name & "," & Range("A1").Style.Name & "," & ActiveWorkbook.Styles("Prozent").Name
    Range("A2").Style = "Percent"
    Range("A3").Style = "Input"
    ActiveWorkbook.Styles.Add "Mine"
    Range("A4").Style = "Mine"
    Answers = Answers & "|" & Range("A2").Style.Name & "," & Range("A2").NumberFormat & "," & Range("A3").Style.Name & "," & Range("A4").Style.Name
    Range("A5").Select
    ActiveWindow.SelectedSheets.HPageBreaks.Add Before:=ActiveCell
    ActiveWindow.SelectedSheets.VPageBreaks.Add Before:=Range("C1")
    ' Breaks count once something stands behind them.
    Answers = Answers & "|" & (ActiveSheet.HPageBreaks.Count + 1)
    Range("C5").Value = 1
    Answers = Answers & "," & ActiveSheet.HPageBreaks.Count & "," & ActiveSheet.VPageBreaks.Count
    On Error Resume Next
    Breaks = Worksheets.HPageBreaks.Count
    Answers = Answers & "," & Err.Number
End Function
"#;
    let grant = calc_host_vba::ProjectGrant::trust_all("german styles", calc_macro_security::VbaPolicy::Guarded);
    let file = calc_doc::source_vba_package_for_sheets(
        &["First"],
        &[calc_doc::SourceModule { name: "Sheet1", kind: calc_doc::SourceModuleKind::Worksheet, source: CODE }],
    )
    .unwrap();
    let styles = |file: &[u8]| part_text(file, "xl/styles.xml");
    let german = replace_part(&file, "xl/styles.xml", {
        let xf = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>"#;
        let text = styles(&file).replace(
            &format!(r#"<cellStyleXfs count="1">{xf}</cellStyleXfs>"#),
            &format!(r#"<cellStyleXfs count="2">{xf}{xf}</cellStyleXfs>"#),
        );
        assert!(text.contains(r#"<cellStyleXfs count="2">"#), "{text}");
        let start = text.find("<cellStyles").unwrap();
        let end = text.find("</cellStyles>").unwrap() + "</cellStyles>".len();
        format!(
            "{}{}{}",
            &text[..start],
            r#"<cellStyles count="2"><cellStyle name="Prozent" xfId="1" builtinId="5" customBuiltin="1"/><cellStyle name="Standard" xfId="0" builtinId="0"/></cellStyles>"#,
            &text[end..]
        )
    }.as_bytes());
    let mut session = opened(&german, "Stile.xlsm");
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(calc_vba::LoadContext::default());
    let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, "Stile.xlsm", 1_000_000, None).unwrap().unwrap();
    let text = match project.run_procedure(&mut session, "Sheet1.Answers", &[]).outcome {
        Outcome::Success(ProcedureResult::Text(text)) => text,
        other => panic!("{other:?}"),
    };
    assert_eq!(text, "Normal,Normal,Normal,Percent|Percent,General,Input,Mine|1,1,1,0");
    let mut saved = Vec::new();
    session.save(&calc_host::SavePolicy::default(), &mut saved).unwrap();
    let text = styles(&saved);
    assert!(text.contains(r#"name="Standard""#) && text.contains(r#"name="Prozent""#) && text.contains(r#"name="Input""#), "{text}");
}

/// Code gives controls another place, size and font, and hides and shows them: in the file they are so too, in
/// each of its places (dc-etcxb).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_save_keeps_where_the_controls_on_a_sheet_are() {
    use calc_host_vba::{Outcome, ProcedureResult};
    use support::d1::{part, part_text};
    const CODE: &str = r#"
Option Explicit
Public Sub Change()
    With CommandButton1
        .Left = 60: .Top = 30: .Width = 90: .Height = 24
        .Font.Name = "Segoe UI": .Font.Size = 14: .Font.Bold = True: .Font.Italic = True
    End With
    Label1.Visible = False
    TextBox1.Font.Size = 20
End Sub
Public Sub Again()
    ' Through their shapes, as macros written for other objects do.
    Me.Shapes("Label1").Visible = True
    With Me.Shapes("CommandButton1")
        .Left = 10: .Width = 100
        If TypeName(.Left) & .Left & TypeName(.Width) & .Width & .Visible <> "Single10Single100-1" Then Err.Raise 5, , TypeName(.Left) & .Left & " " & .Width & " " & .Visible
    End With
End Sub
Public Function Now() As String
    With CommandButton1
        Now = Round(.Left) & " " & Round(.Top) & " " & Round(.Width) & " " & Round(.Height) & "|" & .Font.Name & " " & .Font.Size & " " & .Font.Bold & .Font.Italic & .Font.Underline
    End With
    Now = Now & "|" & Label1.Visible & TextBox1.Visible & "|" & TextBox1.Font.Size & " " & TextBox1.Font.Name
End Function
"#;
    let bytes = workbook_with_controls(CODE, "Option Explicit\n", "", &[
        ("CommandButton1", "D7053240-CE69-11CD-A777-00DD01143C57", &[], ""),
        ("Label1", "978C9E23-D4B0-11CE-BF2D-00AA003F40D0", &[], ""),
        ("TextBox1", "8BD21D10-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("ListBox1", "8BD21D20-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("CheckBox1", "8BD21D40-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("ScrollBar1", "DFD181E0-5E2F-11CE-A449-00AA004A803D", &[], ""),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    // The program that the workbooks are open in: it stays while they do.
    let runtimes = std::cell::RefCell::new(Vec::new());
    let project_of = |session: &mut HostSession| {
        let runtime = calc_host::automation::HostRuntime::new();
        runtimes.borrow_mut().push(runtime.clone());
        let placement = calc_host_vba::Placement::new_book_in(&runtime)
            .with_context(calc_vba::LoadContext::default());
        calc_host_vba::open_file_project(&placement, &grant, session, name, 1_000_000, None).unwrap().unwrap()
    };
    let run = |project: &std::rc::Rc<calc_host_vba::WorkbookEvents>, session: &mut HostSession, entry: &str| {
        match project.run_procedure(session, &format!("Sheet1.{entry}"), &[]).outcome {
            Outcome::Success(ProcedureResult::Text(text)) => text,
            Outcome::Success(_) => String::new(),
            other => format!("{other:?}"),
        }
    };
    let saved = |session: &mut HostSession| {
        let mut saved = Vec::new();
        session.save(&Default::default(), &mut saved).unwrap();
        saved
    };
    let places = ["xl/worksheets/sheet1.xml", "xl/drawings/vmlDrawing1.vml", "xl/drawings/drawing1.xml"];

    let mut session = opened(&bytes, name);
    let project = project_of(&mut session);
    let first = run(&project, &mut session, "Now");
    let untouched = saved(&mut session);
    for name in places.iter().map(|name| (*name).to_owned()).chain((1..=6).map(|n| format!("xl/activeX/activeX{n}.bin"))) {
        assert_eq!(part(&untouched, &name), part(&bytes, &name), "{name}");
    }

    assert_eq!(run(&project, &mut session, "Change"), "");
    let changed = "60 30 90 24|Segoe UI 14 TrueTrueFalse|FalseTrue|20 Tahoma";
    assert_eq!(run(&project, &mut session, "Now"), changed);
    let after = saved(&mut session);
    // The columns are 48 points wide and the rows 15 points high.
    let [sheet, vml, drawing] = places.map(|name| part_text(&after, name));
    assert!(vml.contains("<x:Anchor>1, 16, 2, 0, 3, 8, 3, 12</x:Anchor>"), "{vml}");
    let corner = "<xdr:col>1</xdr:col><xdr:colOff>152400</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff>";
    assert!(sheet.contains(corner), "{sheet}");
    assert!(drawing.contains(corner), "{drawing}");
    assert_eq!(vml.matches("visibility:hidden").count(), 1, "{vml}");

    let mut again = opened(&after, name);
    let sheet = again.host().model().sheets()[0].id();
    let hidden: Vec<_> = again.host().shapes(sheet).iter().filter(|shape| shape.kept.is_some() && shape.hidden).map(|shape| shape.name.clone()).collect();
    assert_eq!(hidden, ["Label1"]);
    let project = project_of(&mut again);
    assert_eq!(run(&project, &mut again, "Now"), changed);
    assert_eq!(part(&saved(&mut again), places[1]), part(&after, places[1]));

    // Shown again, and moved once more, also after an edit of the code.
    assert_eq!(run(&project, &mut again, "Again"), "");
    calc_host_vba::take_debugger_edit(&mut again, "Sheet1", &format!("{CODE}Public Sub More()\nEnd Sub\n")).unwrap();
    let project = project_of(&mut again);
    let changed = "10 30 100 24|Segoe UI 14 TrueTrueFalse|TrueTrue|20 Tahoma";
    assert_eq!(run(&project, &mut again, "Now"), changed);
    let drawn = project.draw_sheet_controls(&mut again, sheet, None).unwrap().0;
    let moved: Vec<_> = drawn.controls.iter().filter(|control| control.moved).map(|control| control.name.as_str()).collect();
    assert_eq!(moved, ["CommandButton1"]);
    let last = saved(&mut again);
    assert_eq!(part_text(&last, places[1]).matches("visibility:hidden").count(), 0);
    let mut third = opened(&last, name);
    let project = project_of(&mut third);
    assert_eq!(run(&project, &mut third, "Now"), changed);
    assert_ne!(first, changed);
}

/// A person's clicks and keys on the controls of a sheet, and how the controls look then (dc-etcxb).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_person_uses_the_controls_on_a_sheet() {
    use calc_host_vba::calcforms::SheetDrawing;
    const SHEET_CODE: &str = r#"
Option Explicit
Private Sub RunButton_Click()
    RunButton.Caption = "Pressed"
    Me.Range("A1").Value2 = Me.Range("A1").Value2 + 1
End Sub
Private Sub Words_Change()
    Me.Range("A2").Value2 = Words.Text
End Sub
Private Sub Words_KeyDown(ByVal KeyCode As MSForms.ReturnInteger, ByVal Shift As Integer)
    If KeyCode = 9 Then Me.Range("A3").Value2 = "tab"
End Sub
Private Sub Words_GotFocus()
    Me.Range("A4").Value2 = Me.Range("A4").Value2 & "got "
End Sub
Private Sub Words_LostFocus()
    Me.Range("A4").Value2 = Me.Range("A4").Value2 & "lost "
End Sub
"#;
    let bytes = workbook_with_controls(SHEET_CODE, "Option Explicit\nPublic Sub Hides()\n Sheet1.Words.Visible = False\nEnd Sub\n", concat!(
        r#"<row r="1"><c r="D1" t="inlineStr"><is><t>apple</t></is></c><c r="E1" t="inlineStr"><is><t>pear</t></is></c></row>"#,
        r#"<row r="2"><c r="D2" t="inlineStr"><is><t>pear</t></is></c></row><row r="3"><c r="D3" t="inlineStr"><is><t>fig</t></is></c></row>"#,
    ), &[
        ("RunButton", "D7053240-CE69-11CD-A777-00DD01143C57", &[], ""),
        ("Words", "8BD21D10-EC42-11CE-9E0D-00AA006002F3", &[], ""),
        ("Pick", "8BD21D30-EC42-11CE-9E0D-00AA006002F3", &[], r#"linkedCell="E1" listFillRange="Controls!D1:D3""#),
    ]);
    let grant = calc_host_vba::ProjectGrant::trust_all("authored controls", calc_macro_security::VbaPolicy::Guarded);
    let name = "Controls.xlsm";
    for backend in backends() {
        let mut session = opened(&bytes, name);
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime)
            .with_context(calc_vba::LoadContext::default());
        let project = calc_host_vba::open_file_project(&placement, &grant, &mut session, name, 1_000_000, Some(backend))
            .unwrap()
            .unwrap();
        let sheet = project.control_sheets().next().unwrap();
        let mut known: Option<SheetDrawing> = None;
        let mut draw = |session: &mut _| {
            let drawing = project.draw_sheet_controls(session, sheet, known.as_ref()).expect("the controls draw").0;
            known = Some(drawing.clone());
            drawing
        };
        let shown = |drawing: &SheetDrawing, control: &str| {
            drawing.controls.iter().find(|own| own.name == control).map(|own| own.picture.clone()).unwrap()
        };
        let cell = |session: &calc_host::HostSession, row: u32, column: u32| {
            let at = calc_value::CellKey::new(sheet, row, column).unwrap();
            match session.host().model().cell(at) {
                Some(calc_host::CellInput::Text(actual)) => actual.text().to_string_lossy(),
                other => format!("{other:?}"),
            }
        };
        let first = draw(&mut session);
        assert_eq!(first.controls.len(), 3);
        assert_eq!((first.focus.as_str(), &first.list), ("", &None), "a sheet's controls wait for the person");
        assert!(shown(&first, "Pick").contains(">pear</text>"), "{}", shown(&first, "Pick"));
        assert_eq!(draw(&mut session), first, "nothing changed");
        let place = |control: &str| first.controls.iter().find(|own| own.name == control).unwrap().place;
        let mut send = |session: &mut _, input: String| project.sheet_controls_input(session, sheet, &input).unwrap();
        let press = |[x, y, w, h]: [f32; 4]| {
            ["mousedown", "mouseup"].map(|kind| format!("mouse\t{kind}\t{}\t{}\t1\t0", (x + w / 2.0).floor(), (y + h / 2.0).floor()))
        };

        for input in press(place("RunButton")) {
            send(&mut session, input);
        }
        let pressed = draw(&mut session);
        assert!(shown(&pressed, "RunButton").contains(">Pressed</text>"));
        assert_eq!(shown(&pressed, "Pick"), shown(&first, "Pick"));
        assert!(cell(&session, 1, 1).contains('1'), "{}", cell(&session, 1, 1));

        for input in press(place("Words")) {
            send(&mut session, input);
        }
        for input in ["char\ta", "char\tb", "key\tkeydown\t9\t0"] {
            send(&mut session, input.into());
        }
        let typed = draw(&mut session);
        assert_eq!(typed.focus, "Words", "Tab stays in the control");
        assert!(shown(&typed, "Words").contains(">ab</text>"));
        assert!(cell(&session, 2, 1).contains("ab"));
        assert!(cell(&session, 3, 1).contains("tab"));

        // Back to the button and to the text box once more, which loses the focus at the ComboBox.
        assert!(cell(&session, 4, 1).contains("got "), "{}", cell(&session, 4, 1));
        for input in press(place("RunButton")).into_iter().chain(press(place("Words"))) {
            send(&mut session, input);
        }
        assert!(cell(&session, 4, 1).contains("got lost got "), "{}", cell(&session, 4, 1));

        // The arrow of the ComboBox, then the third row of its list.
        let [x, y, w, h] = place("Pick");
        send(&mut session, format!("mouse\tmousedown\t{}\t{}\t1\t0", (x + w - 5.0).floor(), (y + h / 2.0).floor()));
        send(&mut session, format!("mouse\tmouseup\t{}\t{}\t1\t0", (x + w - 5.0).floor(), (y + h / 2.0).floor()));
        let open = draw(&mut session);
        let ([left, top, _, high], list) = open.list.clone().expect("the list is open");
        assert!(top >= y + h - 1.0 && list.contains(">fig</text>"), "{top} {list}");
        for input in press([left, top + high * 2.0 / 3.0, 20.0, high / 3.0]) {
            send(&mut session, input);
        }
        send(&mut session, "leave".into());
        let left = draw(&mut session);
        assert_eq!((left.list.is_none(), left.focus.as_str()), (true, ""));
        assert!(cell(&session, 1, 5).contains("fig"), "{}", cell(&session, 1, 5));
        assert!(cell(&session, 4, 1).contains("got lost got lost "), "{}", cell(&session, 4, 1));

        project.run_procedure(&mut session, "Api.Hides", &[]);
        assert!(!draw(&mut session).controls.iter().find(|own| own.name == "Words").unwrap().visible);
    }
}

/// Excel indexes a parameterless Variant result once and diagnoses indexing a Long before the procedure runs.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_entry_indexes_a_parameterless_variant_result() {
    let source = r#"
Option Explicit
Private Evaluations As Long

Private Function ValuesForProbe() As Variant
    Evaluations = Evaluations + 1
    ValuesForProbe = Array(3, 17, 29)
End Function

Private Function ScalarForProbe() As Long
    ScalarForProbe = 3
End Function

Public Sub ReadIndexed()
    With ThisWorkbook.Worksheets(1)
        .Range("A1").Value2 = ValuesForProbe(1)
        .Range("B1").Value2 = Evaluations
    End With
End Sub

Public Sub RejectScalarIndex()
    ThisWorkbook.Worksheets(1).Range("C1").Value2 = 42
    ScalarForProbe 1
End Sub
"#;
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source,
    }])
    .unwrap();
    let name = "parameterless-variant-result.xlsm";
    let grant =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let mut session = opened(&bytes, name);
        let project = calc_host_vba::open_file_project(
            &placement,
            &grant,
            &mut session,
            name,
            100_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        let receipt = project.run_procedure(&mut session, "Module1.ReadIndexed", &[]);
        assert_eq!(
            receipt.outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Empty)
        );
        assert!(receipt.denials.is_empty());
        let invalid = project.run_procedure(&mut session, "Module1.RejectScalarIndex", &[]);
        assert!(
            matches!(&invalid.outcome, calc_host_vba::Outcome::Failed(why)
                if why.contains("Wrong number of arguments or invalid property assignment")),
            "{backend:?}: {:?}",
            invalid.outcome
        );
        let state = session.host().model();
        let sheet = state.sheets()[0].id();
        let untouched = calc_value::CellKey::new(sheet, 1, 3).unwrap();
        assert!(state.cell(untouched).is_none());
        for (col, expected) in [(1, 17.), (2, 1.)] {
            let at = calc_value::CellKey::new(sheet, 1, col).unwrap();
            assert!(
                matches!(state.cell(at), Some(calc_host::CellInput::Number(n)) if n.get() == expected)
            );
        }
    }
}

/// mvr1 finding 6: when a person opens a workbook Excel raises Workbook_Open, then Workbook_Activate and
/// Workbook_WindowActivate, and then runs Auto_Open (Microsoft, Workbook.RunAutoMacros: Auto_Open runs when the user
/// opens the workbook, not when VBA opens it).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_persons_open_raises_activate_and_window_activate_then_runs_auto_open() {
    const BOOK: &str = "Private Sub Workbook_Open()\n Module1.Mark \"Open\"\nEnd Sub\n\
                        Private Sub Workbook_Activate()\n Module1.Mark \"Activate\"\nEnd Sub\n\
                        Private Sub Workbook_WindowActivate(ByVal Wn As Window)\n Module1.Mark \"WindowActivate\"\nEnd Sub\n";
    const MODULE: &str = "Public Sub Mark(ByVal s As String)\n Worksheets(1).Range(\"Z1\").Value = Worksheets(1).Range(\"Z1\").Value & s & \";\"\nEnd Sub\n\
                          Sub Auto_Open()\n Mark \"Auto_Open\"\nEnd Sub\n\
                          Public Function Trail() As String\n Trail = Worksheets(1).Range(\"Z1\").Value\nEnd Function\n";
    let bytes = vba_project::replace_sources(
        LOCAL,
        &[("Module1", MODULE), ("PrivateModule", "Option Private Module\n"), ("Sheet1", ""), ("ThisWorkbook", BOOK)],
    );
    for backend in backends() {
        let mut session = opened(&bytes, "AutoOpen.xlsm");
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()),
            &grant(),
            &mut session,
            "AutoOpen.xlsm",
            1_000_000,
            Some(backend),
        )
        .unwrap()
        .expect("the file has a project");
        let failures = session.workbook_event_failures().failures;
        assert!(failures.is_empty(), "{backend:?}: {failures:?}");
        let trail = project.run_procedure(&mut session, "Module1.Trail", &[]).outcome;
        assert_eq!(
            trail,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(
                "Open;Activate;WindowActivate;Auto_Open;".into()
            )),
            "{backend:?}"
        );
    }
}

/// A recordset and its field as VBA classes, with the attributes that name a default member.
#[cfg(not(target_arch = "wasm32"))]
const BANG_RECORDS: &str = "Attribute VB_Name = \"Records\"\nPrivate one As New Collection\n\
                   Public Property Get Fields(ByVal key As String) As Field\nAttribute Fields.VB_UserMemId = 0\n \
                   Dim f As Field\n For Each f In one\n  If f.Name = key Then Set Fields = f: Exit Property\n Next\n \
                   Set f = New Field: f.Name = key: one.Add f: Set Fields = f\nEnd Property\n\
                   Public Sub AddNew()\nEnd Sub\nPublic Sub Update()\nEnd Sub\n";
#[cfg(not(target_arch = "wasm32"))]
const BANG_FIELD: &str = "Attribute VB_Name = \"Field\"\nPublic Name As String\nPrivate held As Variant\n\
                 Public Property Get Value() As Variant\nAttribute Value.VB_UserMemId = 0\n Value = held\nEnd Property\n\
                 Public Property Let Value(ByVal v As Variant)\n held = v\nEnd Property\n";

/// dc-z07hc: an add-in's Auto_Open that stores a record as `!Code = x` inside `With rs`, whose default member gives
/// the field as DAO's does, compiles and runs, and the portability report finds no parse error in it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_auto_open_writes_fields_with_a_bang_inside_a_with_block() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    let main = "Private rs As New Records\nSub Auto_Open()\n Dim ZacCode As String: ZacCode = \"ZAC\"\n With rs\n  .AddNew\n  \
                !Code = ZacCode\n  !Date = 5: !Count = !Date + 1\n  If !Count = 6 Then ![Two Words] = !Code & \"!\"\n  \
                !\u{c9}lan = 7\n  .Update\n End With\nEnd Sub\n\
                Public Function Trail() As String\n Trail = rs!Code & rs!Date & rs!Count & rs![Two Words] & rs!\u{c9}lan\nEnd Function\n";
    let bytes = source_vba_package(&[
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: main },
        SourceModule { name: "Records", kind: SourceModuleKind::Class, source: "" },
        SourceModule { name: "Field", kind: SourceModuleKind::Class, source: "" },
    ])
    .unwrap();
    let bytes = vba_project::replace_sources(&bytes, &[("Records", BANG_RECORDS), ("Field", BANG_FIELD)]);
    assert_trail(&bytes, "ZAC56ZAC!7");
    let session = opened(&bytes, "bang.xlsm");
    let hosts = [calc_host::portability::HostKind::Windows, calc_host::portability::HostKind::Linux];
    for report in calc_host_vba::file_portability(session.host(), &hosts).unwrap() {
        let vba = report.unwrap().vba;
        assert!(vba.parse_errors.is_empty(), "{:?}", vba.parse_errors);
        assert!(vba.analysis_complete);
    }
}

/// dc-hgdyh: an Auto_Open that waits a second goes on and writes its cells. Nobody takes the run on later here, so the
/// call holds the thread. Native-only: a browser's worker cannot.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_auto_open_waits_a_second_and_then_writes_a_cell() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    // Now has whole seconds, so a second from Now is up to a second away; the wait begins at the start of one. A first
    // wait goes there, as a loop of up to a second can use up the run's steps; the loop only covers the clock's rounding.
    let main = "Private seconds As Double, arrived As Variant\nSub Auto_Open()\n Dim start As Date, began As Double\n \
                start = Now\n Application.Wait start + TimeValue(\"0:00:01\")\n \
                Do While Now = start: Loop\n began = Timer\n \
                arrived = Application.Wait(Now() + TimeValue(\"0:00:01\"))\n seconds = Timer - began\n \
                If seconds < 0 Then seconds = seconds + 86400\n Range(\"A1\").Value = \"written\"\nEnd Sub\n\
                Public Function Trail() As String\n \
                Trail = Range(\"A1\").Value & TypeName(arrived) & arrived & (seconds > 0.9)\nEnd Function\n";
    let bytes =
        source_vba_package(&[SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: main }]).unwrap();
    assert_trail(&bytes, "writtenBooleanTrueTrue");
}

/// dc-hgdyh: where the call holds the thread, the application's window is served meanwhile and can stop the wait.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_wait_that_holds_the_thread_can_be_stopped() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    use std::{cell::Cell, rc::Rc};
    let main = "Public Function Waited() As String\n On Error Resume Next\n \
                Waited = \"none\"\n Waited = Application.Wait(Now() + 1)\n Waited = Waited & Err.Number\nEnd Function\n";
    let bytes =
        source_vba_package(&[SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: main }]).unwrap();
    for backend in backends() {
        let (runtime, served) = (calc_host::automation::HostRuntime::new(), Rc::new(Cell::new(0)));
        let turns = served.clone();
        runtime.set_wait_pump(move || {
            turns.set(turns.get() + 1);
            turns.get() == 3
        });
        let mut session = opened(&bytes, "held.xlsm");
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project =
            calc_host_vba::open_file_project(&placement, &grant(), &mut session, "held.xlsm", 1_000_000, Some(backend))
                .unwrap()
                .expect("the file has a project");
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Waited", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text("none18".into())),
            "{backend:?}"
        );
        assert_eq!(served.get(), 3, "{backend:?}");
    }
}

/// dc-z07hc: asked about a cell, IsError, IsNull, IsEmpty, IsNumeric, IsDate and VarType answer for its value, and TypeName
/// for the Range. Excel 16.0 build 20625, 2026-12-22 (the bang1 Windows lane's answers and iserror.xlsm).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn is_error_is_empty_and_their_kind_test_the_value_of_a_cell() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    let main = "Private Function Ask(ByVal formula As String) As String\n \
                Dim MyCell As Range, v As Variant, o As Object, C As Long\n C = 3\n \
                Range(\"D5\").ClearContents\n If formula <> \"\" Then Range(\"D5\").Formula = formula\n \
                Set MyCell = Range(\"A5\"): Set v = MyCell.Offset(0, C): Set o = v\n \
                Ask = IsError(MyCell.Offset(0, C)) & IsError(MyCell.Offset(0, C).Value) & IsError(v) & IsError(o) & \
                IsError(Cells(5, 4)) & \"|\" & IsEmpty(o) & IsNumeric(o) & VarType(o) & \"|\" & \
                IsNull(v) & IsDate(v) & TypeName(v) & \";\"\nEnd Function\n\
                Public Function Trail() As String\n Trail = Ask(\"=NA()\") & Ask(\"5\") & Ask(\"\")\nEnd Function\n";
    let bytes =
        source_vba_package(&[SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: main }]).unwrap();
    assert_trail(
        &bytes,
        "TrueTrueTrueTrueTrue|FalseFalse10|FalseFalseRange;\
         FalseFalseFalseFalseFalse|FalseTrue5|FalseFalseRange;\
         FalseFalseFalseFalseFalse|TrueTrue0|FalseFalseRange;",
    );
}

/// dc-z07hc: a bare field compared with a String variable, and a value given to a variable declared as the field's class.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_bare_field_compares_and_takes_a_value_through_its_default_member() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};
    let main = "Private Ts As New Records\nPrivate Function Same(ByVal YahooCode As String) As String\n \
                If Ts!Code = YahooCode Then Same = \"same;\" Else Same = \"other;\"\nEnd Function\n\
                Public Function Trail() As String\n Dim Fld As Field\n Ts!Code = \"ZAC\"\n \
                Trail = Same(\"ZAC\") & Same(\"ABC\")\n Ts!Code = Null\n Trail = Trail & Same(\"ZAC\")\n \
                Set Fld = Ts!Code\n Fld = 0\n Trail = Trail & Ts!Code.Value & TypeName(Fld)\nEnd Function\n";
    let bytes = source_vba_package(&[
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: main },
        SourceModule { name: "Records", kind: SourceModuleKind::Class, source: "" },
        SourceModule { name: "Field", kind: SourceModuleKind::Class, source: "" },
    ])
    .unwrap();
    let bytes = vba_project::replace_sources(&bytes, &[("Records", BANG_RECORDS), ("Field", BANG_FIELD)]);
    assert_trail(&bytes, "same;other;other;0Field");
}

/// Open `bytes` on every backend and compare what `Module1.Trail` returns.
#[cfg(not(target_arch = "wasm32"))]
fn assert_trail(bytes: &[u8], want: &str) {
    for backend in backends() {
        let mut session = opened(bytes, "bang.xlsm");
        let project = calc_host_vba::open_file_project(
            &calc_host_vba::Placement::new_book_in(&calc_host::automation::HostRuntime::new()),
            &grant(),
            &mut session,
            "bang.xlsm",
            1_000_000,
            Some(backend),
        )
        .unwrap()
        .expect("the file has a project");
        let failures = session.workbook_event_failures().failures;
        assert!(failures.is_empty(), "{backend:?}: {failures:?}");
        assert_eq!(
            project.run_procedure(&mut session, "Module1.Trail", &[]).outcome,
            calc_host_vba::Outcome::Success(calc_host_vba::ProcedureResult::Text(want.into())),
            "{backend:?}"
        );
    }
}

/// MultiPage pages, TabStrip tabs and a SpinButton as Excel 16.0 build 20625 saved them (the frm1
/// Windows lane's f5 form `Ev`, all-controls.xlsm): the window gets each page with its caption and
/// each control on its page; picking a page raises Change with the page selected, and a spin arrow
/// moves the value and raises SpinUp.
const PAGES_CODE: &str = "Option Explicit
Private Sub UserForm_Initialize()
    ThisWorkbook.Worksheets(1).Range(\"A1\").Value2 = MultiPage1.Pages.Count & \":\" & MultiPage1.Pages(1).Caption _
        & \":\" & MultiPage1.Value & \":\" & TabStrip1.Tabs.Count & \":\" & TabStrip1.Tabs(0).Caption & \":\" & SpinButton1.Max
End Sub
Private Sub MultiPage1_Change()
    ThisWorkbook.Worksheets(1).Range(\"A2\").Value2 = \"page \" & MultiPage1.Value & \" \" & MultiPage1.SelectedItem.Name
End Sub
Private Sub SpinButton1_SpinUp()
    ThisWorkbook.Worksheets(1).Range(\"A3\").Value2 = \"up \" & SpinButton1.Value
End Sub
";

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_3ir9d_multipage_tabstrip_and_spin_button_from_a_saved_form() {
    let original = include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/all-controls.xlsm");
    let bytes = vba_project::replace_sources(
        original,
        &[
            ("Ev", PAGES_CODE),
            ("Module1", "Public Sub Go()\n    Ev.Show\nEnd Sub\n"),
            ("ThisWorkbook", ""),
            ("Sheet1", ""),
        ],
    );
    let script = std::rc::Rc::new(crate::userforms::Script::default());
    script.inputs.borrow_mut().extend(
        [
            // The second tab of the MultiPage, then the upper arrow of the SpinButton.
            "mouse\tmousedown\t56\t164\t1\t0",
            "mouse\tmouseup\t56\t164\t1\t0",
            "mouse\tmousedown\t307\t78\t1\t0",
            "mouse\tmouseup\t307\t78\t1\t0",
            "close",
        ]
        .map(String::from),
    );
    calc_vba::forms::set_form_presenter(Some(std::rc::Rc::new(crate::userforms::Presenter(script.clone()))));
    let name = "all-controls.xlsm";
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let mut session = opened(&bytes, name);
    let project = calc_host_vba::open_file_project(&placement, &grant(), &mut session, name, 1_000_000, Some(calc_vba::Backend::Interpreter))
        .unwrap()
        .unwrap();
    let record = project.run_procedure(&mut session, "Module1.Go", &[]);
    calc_vba::forms::set_form_presenter(None);
    let text = |row: u32| {
        let at = calc_value::CellKey::new(session.host().model().sheets()[0].id(), row, 1).unwrap();
        match session.host().model().cell(at) {
            Some(calc_host::CellInput::Text(text)) => text.text().to_string_lossy(),
            other => format!("{other:?}"),
        }
    };
    assert!(matches!(record.outcome, calc_host_vba::Outcome::Success(_)), "{:?} {}", record.outcome, text(1));
    assert_eq!(text(1), "2:Page2:0:2:Tab1:100");
    assert_eq!(text(2), "page 1 Page2");
    assert_eq!(text(3), "up 1");
}

/// A workbook whose form `Ev` holds Excel's RefEdit, as the bytes of MS-OFORMS 3.4's example save one. Its value is
/// `A1:B2`, and it stands 48 by 60 points into the form. The form has a picture for the mouse: a black square of 16 by 16
/// that points at 3, 4.
fn workbook_with_refedit(code: &str) -> Vec<u8> {
    let bytes = |text: &str| -> Vec<u8> { text.split_whitespace().map(|pair| u8::from_str_radix(pair, 16).unwrap()).collect() };
    let mut form = bytes(
        "00 04 28 00 08 8D 10 0C 01 00 00 00 63 00 FF FF FF FF 00 00 01 00 00 00 00 7D 00 00 \
         F2 16 00 00 31 12 00 00 9C 13 01 00 CE 89 00 00 \
         04 52 E3 0B 91 8F CE 11 9D E3 00 AA 00 4B B8 51 6C 74 00 00 7E 04 00 00 \
         00 00 02 00 01 00 10 10 00 00 03 00 04 00 68 04 00 00 16 00 00 00 \
         28 00 00 00 10 00 00 00 20 00 00 00 01 00 20 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
    );
    form.extend([0, 0, 0, 255].repeat(16 * 16));
    form.extend([0; 64]);
    form.extend(bytes(
        "03 52 E3 0B 91 8F CE 11 9D E3 00 AA 00 4B B8 51 01 00 00 00 90 01 44 42 01 00 07 56 65 72 64 61 6E 61 \
         01 00 00 00 38 00 4B 00 00 00 00 00 00 00 \
         12 45 02 00 00 00 00 00 C0 00 00 00 00 00 00 46 12 1D D2 8B 42 EC CE 11 9E 0D 00 AA 00 60 02 F3 \
         18 45 02 00 00 00 00 00 C0 00 00 00 00 00 00 46 \
         01 00 00 00 2C 00 00 00 00 01 9D 9D 00 00 24 00 E5 01 00 00 08 00 00 80 01 00 00 00 44 00 00 00 \
         00 00 00 80 52 65 66 45 64 69 74 31 9D 06 00 00 45 08 00 00",
    ));
    // The box, then its font.
    let object = bytes(
        "00 02 24 00 01 01 54 80 00 00 00 00 1B 48 80 2C 02 03 9D 9D 05 00 00 80 \
         EC 09 00 00 7B 02 00 00 41 31 3A 42 32 9D 9D 9D \
         00 02 18 00 35 00 00 00 06 00 00 80 A5 00 00 00 00 02 00 00 54 61 68 6F 6D 61 00 00",
    );
    vba_project::replace_with_streams(
        include_bytes!("../../../apps/dnacalc/tests/fixtures/userforms/all-controls.xlsm"),
        &[
            ("Ev", code),
            ("Module1", ""),
            ("ThisWorkbook", include_str!("../../../apps/dnacalc/tests/fixtures/userforms/PagesWorkbook.bas")),
            ("Sheet1", ""),
        ],
        &[("Ev/f", &form), ("Ev/o", &object)],
    )
}

/// The form of apps/dnacalc/tests/fixtures/userforms/refedit.xlsm, which `DNACALC_WRITE_FIXTURE=<file>` makes this test
/// write again.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_p1ef1__a_saved_form_with_a_refedit_opens_and_takes_cells() {
    let bytes = workbook_with_refedit(include_str!("../../../apps/dnacalc/tests/fixtures/userforms/RefEdit.bas"));
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(file) = std::env::var_os("DNACALC_WRITE_FIXTURE") {
        std::fs::write(file, &bytes).unwrap();
    }
    let script = std::rc::Rc::new(crate::userforms::Script::default());
    script.inputs.borrow_mut().extend(["mouse\tmousemove\t20\t20\t0\t0", "pick\t9\t$A$2:$B$3", "close"].map(String::from));
    calc_vba::forms::set_form_presenter(Some(std::rc::Rc::new(crate::userforms::Presenter(script.clone()))));
    let name = "refedit.xlsm";
    let runtime = calc_host::automation::HostRuntime::new();
    let placement = calc_host_vba::Placement::new_book_in(&runtime);
    let mut session = opened(&bytes, name);
    let project = calc_host_vba::open_file_project(&placement, &grant(), &mut session, name, 1_000_000, Some(calc_vba::Backend::Interpreter))
        .unwrap()
        .unwrap();
    project.clone().install(&mut session);
    session.notify_workbook_open();
    calc_vba::forms::set_form_presenter(None);
    let text = |row: u32, column: u32| {
        let at = calc_value::CellKey::new(session.host().model().sheets()[0].id(), row, column).unwrap();
        match session.host().model().cell(at) {
            Some(calc_host::CellInput::Text(text)) => text.text().to_string_lossy(),
            other => format!("{other:?}"),
        }
    };
    assert_eq!([text(1, 1), text(2, 1), text(1, 2)], ["RefEdit A1:B2", "$A$2:$B$3 has 4 cells", "after"]);
    let pointers = script.pointers.borrow();
    let picture = pointers.iter().find_map(|(_, picture)| picture.as_deref()).unwrap_or_else(|| panic!("{pointers:?}"));
    assert!(picture.starts_with("url(\"data:image/x-icon;base64,AAACAAEA") && picture.ends_with("\") 3 4, default"), "{picture}");
}

/// An assignment to a project's object-valued getter uses the returned Range's default Value.
/// https://learn.microsoft.com/en-us/office/vba/api/excel.range.value
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_assignment_uses_the_default_property_of_a_read_only_getter() {
    use calc_doc::{SourceModule, SourceModuleKind, source_vba_package};

    let bytes = source_vba_package(&[
        SourceModule {
            name: "Module1",
            kind: SourceModuleKind::Standard,
            source: r#"
Public Sub WriteThroughGetter()
    Dim panel As NoticePanel
    Set panel = New NoticePanel
    panel.Notice = 17
    With panel
        .Notice = .Notice.Value + 12
    End With
End Sub
"#,
        },
        SourceModule {
            name: "NoticePanel",
            kind: SourceModuleKind::Class,
            source: r#"
Public Property Get Notice() As Object
    Set Notice = ThisWorkbook.Worksheets(1).Range("A1")
End Property
"#,
        },
    ])
    .unwrap();
    let name = "default-property-getter.xlsm";
    let guard =
        calc_host_vba::ProjectGrant::trust_all("test", calc_macro_security::VbaPolicy::Guarded);
    for backend in backends() {
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let mut session = opened(&bytes, name);
        let project = calc_host_vba::open_file_project(
            &placement,
            &guard,
            &mut session,
            name,
            100_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        let result = project.run_procedure(&mut session, "Module1.WriteThroughGetter", &[]);
        assert!(
            matches!(result.outcome, calc_host_vba::Outcome::Success(_)),
            "{backend:?}: {:?}",
            result.outcome
        );
        let host = session.host();
        let cell = calc_value::CellKey::new(host.sheets()[0].id(), 1, 1).unwrap();
        assert!(
            matches!(host.model().cell(cell), Some(calc_host::CellInput::Number(n)) if n.get() == 29.0)
        );
    }
}

/// Excel 16.0.20527 (dc-4ddgt) reads a Double 4 before the macro returns.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_file_macro_recalculates_its_own_worksheet_function() {
    use calc_host_vba::{Outcome, ProcedureResult};
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: r#"
Public Function Twice(ByVal n As Double) As Double
    Twice = n * 2
End Function
Public Function LocalReentry() As String
    Dim sheet As Worksheet
    Set sheet = ThisWorkbook.Worksheets(1)
    sheet.Range("Z1").Formula = "=Twice(2)"
    Application.CalculateFullRebuild
    LocalReentry = TypeName(sheet.Range("Z1").Value2) & "|" & sheet.Range("Z1").Text
End Function
"#,
    }])
    .unwrap();
    for backend in backends() {
        let mut session = opened(&bytes, "Local.xlsm");
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(
            &placement,
            &grant(),
            &mut session,
            "Local.xlsm",
            100_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        let run = project.run_procedure(&mut session, "Module1.LocalReentry", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Text("Double|4".into())), "{backend:?}");
    }
}

/// A worksheet function searches cells, and calculates again when one of them changes.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_worksheet_function_finds_cells() {
    use calc_host_vba::{Outcome, ProcedureResult};
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: r#"
Public Function Place(ByVal Cells As Range, ByVal What As String, ByVal LookIn As Long) As String
    Dim Found As Range
    Set Found = Cells.Find(What, After:=Cells.Cells(Cells.Cells.Count), LookIn:=LookIn, LookAt:=xlWhole, SearchDirection:=xlNext)
    If Found Is Nothing Then Place = "none" Else Place = Found.Address(False, False) & Found.Offset(0, 1).Value
End Function
Public Function Run() As String
    Dim w As Worksheet
    Set w = ThisWorkbook.Worksheets(1)
    w.Range("A1").Value = 5: w.Range("A2").Formula = "=A1+2": w.Range("A3").Value = "seven": w.Range("B2").Value = "x": w.Range("B3").Value = "y"
    w.Range("D1").Formula = "=Place(A1:A9,""7"",-4163)"
    w.Range("D2").Formula = "=Place(A1:A9,""=A1+2"",-4123)"
    w.Range("D3").Formula = "=Place(A1:A9,""SEVEN"",-4163)"
    Run = w.Range("D1").Value & "|" & w.Range("D2").Value & "|" & w.Range("D3").Value
    w.Range("A1").Value = 6
    Run = Run & "|" & w.Range("D1").Value
    w.Range("A1").Value = 5
    Run = Run & "|" & w.Range("D1").Value
End Function
"#,
    }])
    .unwrap();
    for backend in backends() {
        let mut session = opened(&bytes, "Local.xlsm");
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let project = calc_host_vba::open_file_project(&placement, &grant(), &mut session, "Local.xlsm", 100_000, Some(backend)).unwrap().unwrap();
        let run = project.run_procedure(&mut session, "Module1.Run", &[]);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Text("A2x|A2x|A3y|none|A2x".into())), "{backend:?}");
    }
}

/// Excel 16.0.20527 (dc-4ddgt) also evaluates the qualified function
/// of another open file project during the macro's rebuild.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_file_macro_recalculates_an_open_providers_worksheet_function() {
    use calc_host_vba::{Outcome, ProcedureResult};
    use std::rc::Rc;
    let source = format!(
        r#"
Public Function ExternalReentry() As String
    Dim consumer As Workbook
    Workbooks.Open "{UDF_FOLDER}\provider.xlsm", 0
    Set consumer = Workbooks.Open("{UDF_FOLDER}\consumer.xlsx", 0)
    Application.CalculateFullRebuild
    ExternalReentry = consumer.Worksheets(1).Range("B1").Text
End Function
"#
    );
    let bytes = calc_doc::source_vba_package(&[calc_doc::SourceModule {
        name: "Module1",
        kind: calc_doc::SourceModuleKind::Standard,
        source: &source,
    }])
    .unwrap();
    for (backend, waiting) in backends().into_iter().flat_map(|b| [(b, false), (b, true)]) {
        let runtime = calc_host::automation::HostRuntime::new();
        let placement = calc_host_vba::Placement::new_book_in(&runtime);
        let mut session = opened(&bytes, "Driver.xlsm");
        let project = calc_host_vba::open_file_project(
            &placement,
            &grant(),
            &mut session,
            "Driver.xlsm",
            1_000_000,
            Some(backend),
        )
        .unwrap()
        .unwrap();
        calc_host_vba::install_application_in(
            &runtime,
            calc_host_vba::ApplicationOptions {
                context: Default::default(),
                max_steps: 1_000_000,
                backend: Some(backend),
                loader: Some(Rc::new(load_udf_book)),
                saver: None,
                grant: Some(grant()),
            },
        );
        let entry = "Module1.ExternalReentry";
        let run = if waiting {
            let calc_host_vba::MacroProgress::Finished(run, _) = project.run_procedure_waiting(&mut session, entry) else {
                panic!("unexpected prompt");
            };
            run
        } else {
            project.run_procedure(&mut session, entry, &[])
        };
        runtime.set_book_factory(None);
        assert_eq!(run.outcome, Outcome::Success(ProcedureResult::Text("2002".into())), "{backend:?}");
    }
}
