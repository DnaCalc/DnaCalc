use super::*;
use calc_func::value::{CalcValue, CellKey, IdAllocator, ReferenceLike, SheetId};
fn backends() -> Vec<Backend> {
    let mut v = vec![Backend::Interpreter];
    #[cfg(not(target_arch = "wasm32"))]
    v.push(Backend::Jit);
    v
}
struct Read;
impl EventReadContext for Read {
    fn read_reference(&self, _: &ReferenceLike) -> Result<CalcValue, String> {
        Ok(CalcValue::number(41.0))
    }
}
fn target() -> ReferenceLike {
    let s = IdAllocator::<SheetId>::new().issue().unwrap();
    ReferenceLike::cell(CellKey::new(s, 1, 1).unwrap())
}
fn module(name: &str, kind: ModuleKind, source: &str) -> ProjectModule {
    ProjectModule {
        name: name.into(),
        kind,
        source: source.into(),
    }
}

fn type_library(name: &str, guid: &str, import: &str) -> calcvba_symbol::manifest::ProjectReference {
    calcvba_symbol::manifest::ProjectReference::TypeLibrary {
        name: name.into(),
        guid: Some(guid.into()),
        version_major: Some(2),
        version_minor: Some(0),
        lcid: Some(0),
        import_lib: Some(import.into()),
    }
}

/// Compile a one-function file project against `compiler` under Guarded and return what the policy
/// audited, with whether the project loaded.
fn guarded_compile_audit(
    compiler: Vec<calcvba_symbol::manifest::ProjectReference>,
    backend: Backend,
) -> (bool, crate::policy::AuditSnapshot) {
    // CalcVBA keeps `PolicyMode::Safe` for DNA Calc's Guarded until the post-vx1 rename (dc-8ovd).
    let context = LoadContext::default().with_policy(crate::policy::PolicyMode::Safe);
    let libraries = vec!["stdole".into()];
    let references = ProjectReferences {
        compiler,
        libraries,
        unavailable: vec![],
        msforms: false,
        worksheet_controls: Default::default(),
        types_only: Default::default(),
        projects: vec![],
        shared: false,
    };
    let loaded = load_file_project_with(
        &context,
        &[module(
            "Api",
            ModuleKind::Standard,
            "Public Function F() As Long\n F = 42\nEnd Function\n",
        )],
        &references,
        1000,
        Some(backend),
        DocumentEvents::Workbook,
    );
    (loaded.is_ok(), context.audit().unwrap().drain())
}

// A Windows file lists OLE Automation, Office and Scripting even when its procedures use no COM.
// Their compile-time metadata is a lookup of a standard library, so Guarded neither denies nor
// audits it: before this every case of such a workbook was refused (dc-tey4.1).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_file_compilation_allows_the_standard_libraries_a_file_lists() {
    for backend in backends() {
        let compiler = vec![
            type_library("stdole", crate::office::STDOLE_LIBRARY, "stdole2.tlb"),
            type_library("Office", "{2DF8D04C-5BFA-101B-BDE5-00AA0044DE52}", "MSO.DLL"),
        ];
        let (loaded, audit) = guarded_compile_audit(compiler, backend);
        assert!(loaded, "{backend:?}");
        assert!(audit.denied_set().is_empty(), "{backend:?}: {:?}", audit.records);
        assert!(!audit.records.iter().any(|r| r.op.starts_with("typelib.")));
    }
}

// Any other library is still a native metadata load: Guarded audits and denies it, and a project
// that lists one beside the standard libraries gets no exemption.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn guarded_file_compilation_still_denies_a_library_that_is_not_standard() {
    for backend in backends() {
        let compiler = vec![
            type_library("stdole", crate::office::STDOLE_LIBRARY, "stdole2.tlb"),
            type_library(
                "IWshRuntimeLibrary",
                "{F935DC20-1CF0-11D0-ADB9-00C04FD58A0B}",
                "wshom.ocx",
            ),
        ];
        let (_, audit) = guarded_compile_audit(compiler, backend);
        assert!(
            audit.denied_set().contains(crate::policy::Capability::ComActivate),
            "{backend:?}: {:?}",
            audit.records
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn file_private_worksheet_entries_keep_defaults_byref_state_and_vba_visibility() {
    let modules = [module(
        "Api",
        ModuleKind::Standard,
        "Private Count As Long\nPrivate Function Secret(Optional ByRef x As Double = 3) As Double\n Count = Count + 1\n x = x + 10\n Secret = x + Count\nEnd Function\nPublic Function Internal() As Double\n Internal = Secret(1)\nEnd Function\nPublic Function DnaCalcWorksheetPrivate0() As Long\n DnaCalcWorksheetPrivate0 = 71\nEnd Function\nPrivate Function MissingArgument(Optional x As Variant) As Boolean\n MissingArgument = IsMissing(x)\nEnd Function\n",
    )];
    for backend in backends() {
        let explicit = load_project(&modules, 10000, Some(backend)).unwrap();
        assert!(!explicit.functions().contains("Secret"));
        let project = load_file_project(&modules, 10000, Some(backend)).unwrap();
        let functions = project.functions();
        assert_eq!(
            functions
                .call("DnaCalcWorksheetPrivate0", &[])
                .unwrap()
                .as_number(),
            Some(71.)
        );
        assert!(!functions.contains("DnaCalcWorksheetPrivate1"));
        assert_eq!(
            functions.call("Secret", &[]).unwrap().as_number(),
            Some(14.)
        );
        assert_eq!(
            functions
                .call("Api.Secret", &[CalcValue::number(2.)])
                .unwrap()
                .as_number(),
            Some(14.)
        );
        assert_eq!(
            functions.call("Internal", &[]).unwrap().as_number(),
            Some(14.)
        );
        assert_eq!(
            functions.call("MissingArgument", &[]).unwrap().as_logical(),
            Some(true)
        );
        assert_eq!(
            functions
                .call("MissingArgument", &[CalcValue::number(1.)])
                .unwrap()
                .as_logical(),
            Some(false)
        );
        project.reset().unwrap();
        assert_eq!(
            functions.call("Secret", &[]).unwrap().as_number(),
            Some(14.)
        );
        // A second project gets fresh state even when immutable code is reused.
        let other = load_file_project(&modules, 10000, Some(backend)).unwrap();
        assert_eq!(
            other.functions().call("Secret", &[]).unwrap().as_number(),
            Some(14.)
        );
    }
    let invisible = [
        modules[0].clone(),
        module(
            "Other",
            ModuleKind::Standard,
            "Public Function Bad() As Double\n Bad = Api.Secret(2)\nEnd Function\n",
        ),
    ];
    assert!(
        load_file_project(&invisible, 10000, Some(Backend::Interpreter)).is_err(),
        "worksheet admission cannot make a private procedure visible to another VBA module"
    );
    let unsupported = [module(
        "Api",
        ModuleKind::Standard,
        "Private Function Secret(ParamArray x() As Variant) As Double\n Secret = 1\nEnd Function\n",
    )];
    let project = load_file_project(&unsupported, 10000, Some(Backend::Interpreter)).unwrap();
    assert!(project.functions().contains("Secret") && project.functions().contains("Api.Secret"));
    let refusal = project.functions().call("Secret", &[]).unwrap_err();
    assert!(
        refusal.contains("private worksheet entry") && refusal.contains("dc-snz"),
        "{refusal}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unsupported_document_events_refuse_admission_and_inactive_source_stays_inactive() {
    // Every Excel event whose arguments the callback carries is admitted (dc-d7cgp): one the host
    // never raises (Activate, a sheet's SelectionChange) simply does not fire. An event with a
    // Long, String or enumeration argument is still refused.
    for (kind, name) in [
        (ModuleKind::Workbook, "Workbook_Activate"),
        (ModuleKind::Workbook, "Workbook_AfterSave"),
        (ModuleKind::Worksheet, "Worksheet_SelectionChange"),
    ] {
        let source = match name {
            "Workbook_AfterSave" => format!("Private Sub {name}(ByVal Success As Boolean)\nEnd Sub\n"),
            "Worksheet_SelectionChange" => {
                format!("Private Sub {name}(ByVal Target As Excel.Range)\nEnd Sub\n")
            }
            _ => format!("Private Sub {name}()\nEnd Sub\n"),
        };
        load_project(
            &[module("Doc", kind, &source)],
            10000,
            Some(Backend::Interpreter),
        )
        .unwrap_or_else(|refusal| panic!("{name} is an Excel event: {refusal}"));
    }
    let (kind, name) = (ModuleKind::Workbook, "Workbook_Sync");
    {
        let source = format!("Private Sub {name}(ByVal SyncEventType As Long)\nEnd Sub\n");
        let refusal = load_project(
            &[module("Doc", kind, &source)],
            10000,
            Some(Backend::Interpreter),
        )
        .err()
        .unwrap();
        assert!(
            refusal.contains(name) && refusal.contains("dc-hsa5.12"),
            "{refusal}"
        );
        let inactive = format!("#Const IncludeEvent = 0\n#If IncludeEvent Then\n{source}#End If\n");
        assert!(
            load_project(
                &[module("Doc", kind, &inactive)],
                10000,
                Some(Backend::Interpreter)
            )
            .is_ok()
        );
    }
    let renamed = module(
        "Doc",
        ModuleKind::Workbook,
        "Attribute VB_Name = \"Other\"\nPrivate Sub Workbook_Open()\nEnd Sub\n",
    );
    let refusal = load_project(&[renamed], 10000, Some(Backend::Interpreter))
        .err()
        .unwrap();
    assert!(
        refusal.contains("directory identity") && refusal.contains("dc-snz"),
        "{refusal}"
    );
}
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn automatic_private_handlers_share_udf_state_reset_sources_and_unsubscribe_on_drop() {
    let modules = [
        module(
            "Api",
            ModuleKind::Standard,
            "Public Changes As Long\nPublic Calcs As Long\nPublic Last As String\nPublic Function Probe() As String\n Probe = CStr(Changes) & \":\" & CStr(Calcs) & \":\" & Last\nEnd Function\n",
        ),
        module(
            "Sheet1",
            ModuleKind::Worksheet,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Changes = Changes + 1\n Last = Target.Address & \":\" & CStr(Target.Row) & \":\" & CStr(Target.Column) & \":\" & CStr(Target.Count) & \":\" & CStr(Target.Value2)\nEnd Sub\nPrivate Sub Worksheet_Calculate()\n Calcs = Calcs + 1\nEnd Sub\n",
        ),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let functions = project.functions();
        assert!(
            !functions
                .names()
                .any(|name| name.to_ascii_lowercase().contains("worksheet_"))
        );
        let source = EventSource::worksheet("S");
        project.attach_document("Sheet1", &source).unwrap();
        assert_eq!(source.subscription_count(), 2);
        assert!(
            project
                .attach_document("Sheet1", &EventSource::worksheet("other"))
                .is_err()
        );
        source.change(target(), &Read, 10000).unwrap();
        source.calculate(&Read, 10000).unwrap();
        assert_eq!(
            functions
                .call("Probe", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "1:1:$A$1:1:1:1:41",
            "{backend:?}"
        );
        project.reset().unwrap();
        assert_eq!(source.subscription_count(), 2);
        source.change(target(), &Read, 10000).unwrap();
        assert_eq!(
            functions
                .call("Probe", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "1:0:$A$1:1:1:1:41"
        );
        drop(functions);
        drop(project);
        assert_eq!(
            source.subscription_count(),
            0,
            "source callbacks cannot retain a dead project"
        );
    }
}
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn event_budget_exhaustion_does_not_retry_the_handler_prefix() {
    let modules = [
        module(
            "Api",
            ModuleKind::Standard,
            "Public Entries As Long\nPublic Function Probe() As Long\n Probe = Entries\nEnd Function\n",
        ),
        module(
            "Sheet1",
            ModuleKind::Worksheet,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim i As Long\n Entries = Entries + 1\n For i = 1 To 100000\n  i = i\n Next i\nEnd Sub\n",
        ),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let source = EventSource::worksheet("S");
        project.attach_document("Sheet1", &source).unwrap();
        assert!(source.change(target(), &Read, 5).is_err());
        assert_eq!(
            project.functions().call("Probe", &[]).unwrap().as_number(),
            Some(1.0)
        );
    }
}
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn automatic_before_save_keeps_boolean_arguments_shared_state_and_reset_subscriptions() {
    let modules = [
        module(
            "Api",
            ModuleKind::Standard,
            "Public Entries As Long\nPublic Last As Boolean\nPublic Function SaveState() As String\n SaveState = CStr(Entries) & \":\" & CStr(Last)\nEnd Function\n",
        ),
        module(
            "ThisWorkbook",
            ModuleKind::Workbook,
            "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\n Entries = Entries + 1\n Last = SaveAsUI\n Cancel = SaveAsUI\nEnd Sub\n",
        ),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let functions = project.functions();
        assert!(
            !functions
                .names()
                .any(|name| name.eq_ignore_ascii_case("Workbook_BeforeSave"))
        );
        let source = EventSource::workbook("Book");
        project.attach_document("ThisWorkbook", &source).unwrap();
        assert_eq!(source.subscription_count(), 1);
        assert_eq!(source.before_save(false, &Read, 10000), Ok(false));
        assert_eq!(source.before_save(true, &Read, 10000), Ok(true));
        assert_eq!(
            functions
                .call("SaveState", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "2:True"
        );
        project.reset().unwrap();
        assert_eq!(source.subscription_count(), 1);
        assert_eq!(source.before_save(false, &Read, 10000), Ok(false));
        assert_eq!(
            functions
                .call("SaveState", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "1:False"
        );
        drop(functions);
        drop(project);
        assert_eq!(source.subscription_count(), 0);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn automatic_before_save_rejects_a_non_boolean_handler_before_attachment() {
    let modules = [module(
        "ThisWorkbook",
        ModuleKind::Workbook,
        "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Double, Cancel As Boolean)\n Cancel = True\nEnd Sub\n",
    )];
    let error = load_project(&modules, 1000, Some(Backend::Interpreter))
        .err()
        .expect("mismatched event signature");
    assert!(
        error.contains("event handler")
            && error.contains("signature does not match")
            && error.contains("BeforeSave")
            && error.contains("dc-hsa5.12"),
        "{error}"
    );
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn automatic_before_save_drains_unhandled_and_budget_faults_without_repeating_entries() {
    for backend in backends() {
        for (failure, number) in [
            ("Err.Raise 5", "5"),
            ("For i = 1 To 100000\n i = i\nNext i", "-1"),
        ] {
            let modules = [
                module(
                    "Api",
                    ModuleKind::Standard,
                    "Public Entries As Long\nPublic Function EntryCount() As Long\n EntryCount = Entries\nEnd Function\n",
                ),
                module(
                    "ThisWorkbook",
                    ModuleKind::Workbook,
                    &format!(
                        "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\n Dim i As Long\n Entries = Entries + 1\n Cancel = True\n If Entries = 1 Then\n {failure}\n End If\nEnd Sub\n"
                    ),
                ),
            ];
            let project = load_project(&modules, 10000, Some(backend)).unwrap();
            let source = EventSource::workbook("Book");
            project.attach_document("ThisWorkbook", &source).unwrap();
            // Keep the same event callsite; no UDF probe/reset may clear a leaked fault.
            let outcomes: Vec<_> = (0..2)
                .map(|_| source.before_save(false, &Read, 1000))
                .collect();
            let error = outcomes[0].as_ref().unwrap_err();
            assert!(
                error.contains("BeforeSave") && error.contains(&format!("({number}:")),
                "{backend:?}: {error}"
            );
            assert_eq!(outcomes[1], Ok(true), "{backend:?}: {failure}");
            assert_eq!(
                project
                    .functions()
                    .call("EntryCount", &[])
                    .unwrap()
                    .as_number(),
                Some(2.0)
            );

            // Acknowledgement can resume an ordinary runtime error only. Cancel
            // was set before the error and the handler must never be replayed.
            let project = load_project(&modules, 10000, Some(backend)).unwrap();
            let source = EventSource::workbook("Book");
            project.attach_document("ThisWorkbook", &source).unwrap();
            let mut asked = false;
            let outcome = source.before_save_with_confirmation(false, &Read, 1000, |_| {
                asked = true;
                true
            });
            assert_eq!(asked, number == "5", "{backend:?}: {failure}");
            if asked {
                assert_eq!(outcome, Ok(true));
            } else {
                assert!(outcome.unwrap_err().contains("(-1:"));
            }
            assert_eq!(
                project
                    .functions()
                    .call("EntryCount", &[])
                    .unwrap()
                    .as_number(),
                Some(1.0)
            );
        }
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn automatic_before_save_allows_a_caught_ordinary_error_to_cancel() {
    let modules = [module(
        "ThisWorkbook",
        ModuleKind::Workbook,
        "Private Sub Workbook_BeforeSave(ByVal SaveAsUI As Boolean, Cancel As Boolean)\n On Error Resume Next\n Err.Raise 5\n Cancel = True\nEnd Sub\n",
    )];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let source = EventSource::workbook("Book");
        project.attach_document("ThisWorkbook", &source).unwrap();
        assert_eq!(source.before_save(false, &Read, 10000), Ok(true));
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn document_sources_validate_the_interface_before_exposing_self_members() {
    let modules = [
        module(
            "Api",
            ModuleKind::Standard,
            "Public Entries As Long\nPublic Last As String\nPublic Function Probe() As Long\n Probe = Entries\nEnd Function\nPublic Function LastName() As String\n LastName = Last\nEnd Function\n",
        ),
        module(
            "Sheet1",
            ModuleKind::Worksheet,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Entries = Entries + 1\n Last = Me.Name\nEnd Sub\n",
        ),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let wrong = EventSource::workbook("other");
        let error = project.attach_document("Sheet1", &wrong).unwrap_err();
        assert!(
            error.contains("automatic document attachment")
                && error.contains("procedure argument count/type mismatch")
                && error.contains("dc-hsa5.12"),
            "{error}"
        );
        assert_eq!(wrong.subscription_count(), 0);
        assert_eq!(
            project.functions().call("Probe", &[]).unwrap().as_number(),
            Some(0.0)
        );
        let source = EventSource::worksheet("S");
        project.attach_document("Sheet1", &source).unwrap();
        assert_eq!(source.subscription_count(), 1);
        source.change(target(), &Read, 10000).unwrap();
        assert_eq!(
            project.functions().call("Probe", &[]).unwrap().as_number(),
            Some(1.0)
        );
        assert_eq!(
            project
                .functions()
                .call("LastName", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "S"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn event_read_refusals_and_expired_targets_cannot_be_hidden_by_vba_error_handlers() {
    struct Refused;
    impl EventReadContext for Refused {
        fn read_reference(&self, _: &ReferenceLike) -> Result<CalcValue, String> {
            Err("fixture read not modelled".into())
        }
    }
    struct ValueRead(CalcValue);
    impl EventReadContext for ValueRead {
        fn read_reference(&self, _: &ReferenceLike) -> Result<CalcValue, String> {
            Ok(self.0.clone())
        }
    }
    let modules = [
        module(
            "Api",
            ModuleKind::Standard,
            "Public Held As Excel.Range\nPublic Function ReadHeld() As Double\n On Error Resume Next\n ReadHeld = Held.Value2 + 7#\nEnd Function\n",
        ),
        module(
            "Sheet1",
            ModuleKind::Worksheet,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n Dim v As Variant\n On Error Resume Next\n Set Held = Target\n v = Target.Value2\nEnd Sub\n",
        ),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let source = EventSource::worksheet("S");
        project.attach_document("Sheet1", &source).unwrap();
        let error = source.change(target(), &Refused, 10000).unwrap_err();
        assert!(
            error.contains("fixture read not modelled") && error.contains("dc-hsa5.12"),
            "{error}"
        );
        for value in [
            CalcValue::error(calc_func::value::WorksheetErrorCode::Busy),
            CalcValue::text(calc_func::value::ExcelText::from_utf16_code_units(vec![
                0xd800,
            ])),
        ] {
            let error = source
                .change(target(), &ValueRead(value), 10000)
                .unwrap_err();
            assert!(
                error.contains("dc-hsa5.12"),
                "a conversion refusal must survive On Error: {error}"
            );
        }
        source.change(target(), &Read, 10000).unwrap();
        let error = project.functions().call("ReadHeld", &[]).unwrap_err();
        assert!(error.contains("admitted event view"), "{error}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn document_project_owning_values_preserve_coercion_missing_and_variant_results() {
    let modules = [module(
        "Api",
        ModuleKind::Standard,
        "Public Function Echo(ByVal n As Long, ByVal x As Double, ByVal b As Boolean, ByVal s As String) As String\n Echo = s & \":\" & CStr(n) & \":\" & CStr(x) & \":\" & CStr(b)\nEnd Function\nPublic Function OptionalEcho(Optional v As Variant) As Variant\n If IsMissing(v) Then\n  OptionalEcho = \"missing\"\n Else\n  OptionalEcho = v\n End If\nEnd Function\n",
    )];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let args = vec![
            CalcValue::number(7.0),
            CalcValue::number(1.25),
            CalcValue::logical(true),
            CalcValue::text(calc_func::value::ExcelText::from_utf16_code_units(
                "hi".encode_utf16().collect(),
            )),
        ];
        assert_eq!(
            project
                .functions()
                .call("Echo", &args)
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "hi:7:1.25:True"
        );
        assert_eq!(
            project
                .functions()
                .call("OptionalEcho", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "missing"
        );
        let error = CalcValue::error(calc_func::value::WorksheetErrorCode::NA);
        assert_eq!(
            project
                .functions()
                .call("OptionalEcho", &[error.clone()])
                .unwrap(),
            error
        );
        let too_many = [module(
            "Api",
            ModuleKind::Standard,
            "Public Function TooMany(a As Long,b As Long,c As Long,d As Long,e As Long) As Long\n TooMany = a+b+c+d+e\nEnd Function\n",
        )];
        // More arguments than the owning typed slots hold: the function runs on the dynamic
        // runtime, as from an add-in, instead of refusing the project (dc-hsa5.12).
        let project = load_project(&too_many, 10000, Some(backend)).unwrap();
        let five: Vec<_> = (1..=5).map(|n| CalcValue::number(f64::from(n))).collect();
        assert_eq!(
            project
                .functions()
                .call("TooMany", &five)
                .unwrap()
                .as_number(),
            Some(15.0)
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn event_target_count_uses_long_and_preserves_documented_overflow() {
    let modules = [
        module(
            "Api",
            ModuleKind::Standard,
            "Public Result As Long\nPublic Function Probe() As Long\n Probe = Result\nEnd Function\n",
        ),
        module(
            "Sheet1",
            ModuleKind::Worksheet,
            "Private Sub Worksheet_Change(ByVal Target As Excel.Range)\n On Error GoTo Failed\n Result = Target.Count\n Exit Sub\nFailed:\n Result = Err.Number\nEnd Sub\n",
        ),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10000, Some(backend)).unwrap();
        let source = EventSource::worksheet("S");
        project.attach_document("Sheet1", &source).unwrap();
        let sheet = target().sheet();
        source
            .change(
                ReferenceLike::area(calc_func::value::GridArea::full_sheet(sheet)),
                &Read,
                10000,
            )
            .unwrap();
        assert_eq!(
            project.functions().call("Probe", &[]).unwrap().as_number(),
            Some(6.0)
        );
    }
}

// The MSForms library (FM20): a project that lists it compiles against its types and `fm`
// constants on every platform, from the descriptor written from the recorded FM20 type library
// (dc-1jia7). Before this, a file that listed MSForms was refused at compile.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_project_that_lists_msforms_compiles_against_its_types_and_constants() {
    let references = ProjectReferences::of_source_libraries(&[(
        "MSForms".into(),
        Some("{0D452EE1-E08F-101A-852E-02608C4D0BB4}".into()),
    )]);
    for backend in backends() {
        let loaded = load_file_project_with(
            &LoadContext::default(),
            &[module(
                "Api",
                ModuleKind::Standard,
                "Option Explicit\nPublic Function Paste() As Long\n Dim box As MSForms.TextBox\n Paste = fmActionPaste\nEnd Function\n\
                 Public Function Wide() As Long\n Wide = fmPictureSizeModeStretch + fmMousePointerCross\nEnd Function\n\
                 Public Function Up() As Long\n Up = xlUp\nEnd Function\n\
                 Public Sub Touch(box As MSForms.TextBox, lst As MSForms.ListBox)\n box.Text = \"a\"\n box.Font.Bold = True\n lst.AddItem \"b\"\n lst.ListIndex = 0\nEnd Sub\n\
                 Public Sub LateMembers(itemLabel As MSForms.Label, itemButton As MSForms.CommandButton, box As MSForms.TextBox, _\n\
                     combo As MSForms.ComboBox, itemFrame As MSForms.Frame, itemForm As MSForms.UserForm)\n\
                   itemLabel.Visible = False\n itemLabel.NoSuchMember\n itemButton.NoSuchMember\n box.NoSuchMember\n\
                   combo.NoSuchMember\n itemFrame.NoSuchMember\n itemForm.NoSuchMember\nEnd Sub\n",
            )],
            &references,
            1000,
            Some(backend),
            DocumentEvents::Workbook,
        )
        .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        let functions = loaded.functions();
        assert_eq!(functions.call("Paste", &[]).unwrap().as_number(), Some(2.0), "{backend:?}");
        assert_eq!(functions.call("Wide", &[]).unwrap().as_number(), Some(3.0), "{backend:?}");
        // The Excel library still resolves beside MSForms (the bead's xlUp question).
        assert_eq!(functions.call("Up", &[]).unwrap().as_number(), Some(-4162.0), "{backend:?}");
    }
}

// The upstream CalcVBA catalogue provides these declarations. A hosted workbook must be
// able to bind them without access to a live Windows VBE.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_workbook_can_compile_a_vbide_event_variable() {
    let references = ProjectReferences::of_source_libraries(&[(
        "VBIDE".into(),
        Some("{0002E157-0000-0000-C000-000000000046}".into()),
    )]);
    for backend in backends() {
        let workbook = load_file_project_with(
            &LoadContext::default(),
            &[
                module(
                    "EditorListener",
                    ModuleKind::Class,
                    "Option Explicit\nPrivate WithEvents Clicks As VBIDE.CommandBarEvents\n",
                ),
                module(
                    "ReadMetadata",
                    ModuleKind::Standard,
                    "Option Explicit\nPublic Function ReadKind() As Long\n ReadKind = vbext_ct_ClassModule\nEnd Function\n",
                ),
            ],
            &references,
            1_000,
            Some(backend),
            DocumentEvents::Workbook,
        )
        .unwrap_or_else(|error| panic!("{backend:?}: {error}"));
        assert_eq!(
            workbook.functions().call("ReadKind", &[]).unwrap().as_number(),
            Some(2.0),
            "{backend:?}",
        );
    }
}

// A UserForm module compiles as a class with a default instance named after it, and answers the
// members of MSForms.UserForm (Show, Hide, Caption) and the form events (dc-1jia7).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_userform_module_compiles_with_its_default_instance_and_form_members() {
    let references = ProjectReferences::of_source_libraries(&[(
        "MSForms".into(),
        Some("{0D452EE1-E08F-101A-852E-02608C4D0BB4}".into()),
    )]);
    let form = module(
        "UserForm1",
        ModuleKind::Form,
        "Option Explicit\nPrivate Sub UserForm_Initialize()\n Me.Caption = \"a\"\nEnd Sub\n\
         Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\n Cancel = 1\nEnd Sub\n\
         Public Sub Fill()\n Me.Caption = \"b\"\n Me.Move Left:=5, Height:=20\n Me.Height = Me.Width\n Me.Hide\nEnd Sub\n",
    );
    let mut modules = vec![
        crate::calcforms::compose(&form, &Default::default()).unwrap(),
        module(
            "Api",
            ModuleKind::Standard,
            "Option Explicit\nPublic Function Open1() As Long\n UserForm1.Show\n UserForm1.Fill\n Unload UserForm1\n Open1 = 7\nEnd Function\n\
             Public Function Open2() As Long\n Dim f As UserForm1\n Set f = New UserForm1\n f.Move 5, 8\n f.Width = f.Height\n f.Show vbModeless\n Open2 = 8\nEnd Function\n",
        ),
    ];
    modules.extend(crate::calcforms::support_modules(["UserForm1"], false));
    for backend in backends() {
        let loaded = load_file_project_with(
            &LoadContext::default(),
            &modules,
            &references,
            1000,
            Some(backend),
            DocumentEvents::Workbook,
        )
        .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        assert!(loaded.functions().contains("Open1"), "{backend:?}");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn standalone_invocation_model_checks_host_availability() {
    for backend in backends() {
        let loaded = load_project(
            &[module(
                "Api",
                ModuleKind::Standard,
                "Public Sub LoadAddin()\n    Application.RegisterXLL \"demo.xll\"\nEnd Sub\n",
            )],
            1000,
            Some(backend),
        )
        .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        let err = loaded
            .run_procedure_recorded("Api", "LoadAddin", &[], 1000)
            .0
            .unwrap_err();
        #[cfg(windows)]
        assert!(
            !matches!(err, ProcedureError::NotAvailableHere { .. }),
            "{backend:?}: {err:?}"
        );
        #[cfg(not(windows))]
        assert!(
            matches!(
                err,
                ProcedureError::NotAvailableHere {
                    facility: calc_object_model::policy::Unavailable {
                        capability: calc_object_model::descriptor::Need::Xll,
                        route: Some("DNA Calc on Windows"),
                    },
                    ..
                }
            ),
            "{backend:?}: {err:?}"
        );
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn source_projects_compile_exported_class_modules() {
    let counter = include_str!("../../../calc-xll-reference/fixture/vba/DnaCounter.cls");
    let examples = include_str!("../../../calc-xll-reference/fixture/vba/DnaExamples.bas");
    let start = examples.find("Public Function DnaCounted(").unwrap();
    let end = examples.find("Public Function DnaDistinct(").unwrap();
    let modules = [
        module("DnaCounter", ModuleKind::Class, counter),
        module("DnaExamples", ModuleKind::Standard, &examples[start..end]),
    ];
    for backend in backends() {
        let project = load_project(&modules, 10_000, Some(backend))
            .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        let functions = project.functions();
        // The original workbook's answers are recorded in x9-vba-cases.json.
        assert_eq!(
            functions
                .call("DnaCounted", &[CalcValue::number(40.0), CalcValue::number(2.0)])
                .unwrap()
                .as_number(),
            Some(42.0),
            "{backend:?}"
        );
        assert_eq!(
            functions
                .call("DnaCounterName", &[])
                .unwrap()
                .as_text()
                .unwrap()
                .to_string_lossy(),
            "DnaCounter",
            "{backend:?}"
        );
    }
}

/// dc-9brxh (owner decision 2 + ww27 Excel observation: unrelated proc returns 2703):
/// A project listing an unknown type library compiles so independent procedures run;
/// only a procedure naming the unknown library's types is refused when invoked.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn unknown_reference_runs_unrelated_procedure_and_refuses_only_the_procedure_that_names_it() {
    let references = ProjectReferences::of_source_libraries(&[(
        "MissingControls".into(),
        Some("{1967BEAC-A012-4000-8000-000000000001}".into()),
    )]);
    let modules = [module(
        "Api",
        ModuleKind::Standard,
        r#"Option Explicit
Public Function Unrelated() As Long
    Unrelated = 2703
End Function
Public Sub UsesMissing()
    Dim widget As MissingControls.Widget
    Set widget = New MissingControls.Widget
End Sub
"#,
    )];
    for backend in backends() {
        let loaded = load_project_with_references(&LoadContext::default(), &modules, &references, 10_000, Some(backend))
            .unwrap_or_else(|e| panic!("{backend:?}: project with unknown reference should load: {e}"));
        let ok = loaded
            .run_procedure_recorded("Api", "Unrelated", &[], 10_000)
            .0
            .unwrap_or_else(|e| panic!("{backend:?}: unrelated proc should run: {e:?}"));
        assert_eq!(ok, ProcedureResult::Number(2703.0), "{backend:?}");
        let err = loaded
            .run_procedure_recorded("Api", "UsesMissing", &[], 10_000)
            .0
            .unwrap_err();
        let detail = format!("{err:?}");
        assert!(
            detail.contains("MissingControls"),
            "{backend:?}: expected error naming MissingControls, got {detail}"
        );
    }
}

/// dc-9brxh (`PORTABLE_EXECUTION.md` 5.2, 5.3): A `TypesOnly` descriptor in `tools/com-descriptor`
/// `LibraryFile` JSON format lets early-bound declarations and enum constants compile and run on
/// every host, while creating an instance (`New`) off Windows raises VBA error 429.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn types_only_descriptor_compiles_early_bound_and_raises_429_on_activation() {
    const WORD_JSON: &str = r#"{
        "library": {
            "name": "Word",
            "guid": "{00020905-0000-0000-C000-000000000046}",
            "version": "8.7",
            "lcid": 0,
            "source_file": "MSWORD.OLB",
            "file_version": "16.0"
        },
        "types": [
            {
                "name": "_Application",
                "guid": "{00020970-0000-0000-C000-000000000046}",
                "kind": "interface",
                "dual": true,
                "members": [
                    {
                        "name": "Name",
                        "dispid": 0,
                        "invoke": "get",
                        "params": [{"name": "prop", "type": "BSTR*", "flags": ["out", "retval"]}],
                        "return": "HRESULT"
                    }
                ]
            },
            {
                "name": "Application",
                "guid": "{000209FF-0000-0000-C000-000000000046}",
                "kind": "coclass",
                "interfaces": [{"name": "_Application", "default": true}]
            }
        ],
        "enums": [
            {
                "name": "WdSaveOptions",
                "members": [
                    {"name": "wdDoNotSaveChanges", "value": 0},
                    {"name": "wdSaveChanges", "value": -1}
                ]
            }
        ]
    }"#;

    let references = ProjectReferences::of_source_libraries(&[(
        "Word".into(),
        Some("{00020905-0000-0000-C000-000000000046}".into()),
    )])
    .with_types_only_json(WORD_JSON)
    .expect("valid LibraryFile JSON");

    let modules = [module(
        "Api",
        ModuleKind::Standard,
        r#"Option Explicit
Public Function SaveFlag() As Long
    SaveFlag = Word.wdSaveChanges
End Function
Public Function DeclOnly() As Long
    Dim app As Word.Application
    DeclOnly = 7
End Function
Public Function CreateCaught() As Long
    On Error Resume Next
    Dim app As Word.Application
    Set app = New Word.Application
    CreateCaught = Err.Number
End Function
Public Sub CreateUncaught()
    Dim app As Word.Application
    Set app = New Word.Application
End Sub
"#,
    )];
    for backend in backends() {
        let loaded = load_project_with_references(&LoadContext::default(), &modules, &references, 10_000, Some(backend))
            .unwrap_or_else(|e| panic!("{backend:?}: types-only project should compile: {e}"));
        assert_eq!(
            loaded
                .run_procedure_recorded("Api", "SaveFlag", &[], 10_000)
                .0
                .unwrap(),
            ProcedureResult::Number(-1.0),
            "{backend:?}"
        );
        assert_eq!(
            loaded
                .run_procedure_recorded("Api", "DeclOnly", &[], 10_000)
                .0
                .unwrap(),
            ProcedureResult::Number(7.0),
            "{backend:?}"
        );
        #[cfg(not(windows))]
        {
            assert_eq!(
                loaded
                    .run_procedure_recorded("Api", "CreateCaught", &[], 10_000)
                    .0
                    .unwrap(),
                ProcedureResult::Number(429.0),
                "{backend:?}"
            );
            let err = loaded
                .run_procedure_recorded("Api", "CreateUncaught", &[], 10_000)
                .0
                .unwrap_err();
            assert!(
                matches!(err, ProcedureError::Runtime { number: 429, .. }),
                "{backend:?}: expected runtime error 429, got {err:?}"
            );
        }
    }
}

/// A DAO reference makes an unqualified `CreateDatabase` / `OpenDatabase` a member of DAO's
/// application object `DBEngine`, which the session creates once and calls by DISPID. The host
/// sent its CLSID to `CreateObject` as a ProgID (429), then CalcVBA sent its members to the
/// vtable path, which refused them (5) (dc-x5o1d). The field read `!N.Value` chains through
/// `Fields.Item`, which returns DAO's `Field` coclass; CalcVBA lowered it late, which DNA Calc
/// refuses (CalcVBA bd-anrip). Needs ACE DAO registered.
#[cfg(windows)]
#[test]
#[ignore = "live COM: needs ACE DAO registered"]
fn dao_application_object_members_run_unqualified() {
    let references = ProjectReferences {
        compiler: vec![calcvba_symbol::manifest::ProjectReference::TypeLibrary {
            name: "DAO".into(),
            guid: Some("{4AC9E1DA-5BAD-4AC7-86E3-24F4CDCECA28}".into()),
            version_major: Some(12),
            version_minor: Some(0),
            lcid: Some(0),
            import_lib: None,
        }],
        libraries: vec!["DAO".into()],
        unavailable: vec![],
        msforms: false,
        worksheet_controls: Default::default(),
        types_only: Default::default(),
        projects: vec![],
        shared: false,
    };
    let source = r#"Option Explicit
Public Function RoundTrip(ByVal Path As String) As String
    Dim db As Database
    Set db = CreateDatabase(Path, dbLangGeneral)
    db.Execute "CREATE TABLE T (N LONG)"
    db.Execute "INSERT INTO T (N) VALUES (7)"
    db.Close
    Set db = OpenDatabase(Path)
    Dim rs As Recordset
    Set rs = db.OpenRecordset("SELECT N FROM T")
    With rs
        RoundTrip = !N.Value
    End With
    rs.Close
    db.Close
End Function
"#;
    for backend in backends() {
        let path = std::env::temp_dir().join(format!(
            "dnacalc_dao_{}_{backend:?}.accdb",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let loaded = load_project_with_references(
            &LoadContext::default(),
            &[module("Api", ModuleKind::Standard, source)],
            &references,
            1_000_000,
            Some(backend),
        )
        .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        let arguments = [ProcedureArg::Text(path.display().to_string())];
        let result = loaded.run_procedure_recorded("Api", "RoundTrip", &arguments, 1_000_000).0;
        let _ = std::fs::remove_file(&path);
        assert_eq!(format!("{result:?}"), r#"Ok(Text("7"))"#, "{backend:?}");
    }
}

/// A failed request for an outside object is an ordinary VBA error, and the load's audit log says
/// which class, which line and who decided, the same on both engines (dc-j48s6, dc-jhrky). A
/// member of one of DNA's own objects is recorded as the host's.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_audit_log_explains_a_failed_outside_request() {
    use calcvba_hal::outside::{CallRecording, OutsideRequest, route::{Decider, Route}};
    let source = "Public Function Go() As String\n    Dim o As Object, app As Object\n    Set app = Application\n    Go = TypeName(app.WorksheetFunction)\n    On Error Resume Next\n    Set o = CreateObject(\"No.Such.Class\")\n    Go = Go & Err.Number\nEnd Function\n";
    let mut logs = Vec::new();
    for backend in backends() {
        let context = LoadContext::default().with_policy(crate::policy::PolicyMode::Full);
        let log = context.audit().unwrap().clone();
        log.record_calls(CallRecording::All);
        let loaded = load_project_with_references(
            &context,
            &[module("Api", ModuleKind::Standard, source)],
            &ProjectReferences::none(),
            1_000_000,
            Some(backend),
        )
        .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        let result = loaded.run_procedure_recorded("Api", "Go", &[], 1_000_000).0;
        assert!(format!("{result:?}").contains("429"), "{backend:?}: {result:?}");
        let log = log.drain();
        let failure = log.last_failure.clone().expect("the failure is kept");
        assert_eq!(failure.request, OutsideRequest::Create, "{failure}");
        assert_eq!(failure.class.as_deref(), Some("No.Such.Class"));
        let at = failure.location.as_ref().expect("a source location");
        assert_eq!((at.module.as_str(), at.line), ("Api", 6), "{backend:?}");
        let own = log
            .calls
            .iter()
            .find(|call| call.member.as_deref() == Some("WorksheetFunction"))
            .expect("the call on Application");
        assert_eq!((own.route, own.decided_by), (Some(Route::HostObject), Decider::Host));
        logs.push(log.calls);
    }
    assert!(logs.iter().all(|log| *log == logs[0]), "{logs:#?}");
}

/// On a host with registered type libraries a source project's every outside library is read from
/// its registration, as an Office file's is (dc-z2jpu); elsewhere only those the engine serves are.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_source_projects_library_is_read_from_its_registration() {
    let named = [
        ("ADODB", "{B691E011-1797-432E-907A-4D8C69339129}"),
        ("Scripting", "{420B2830-E718-11CF-893D-00A0C9054228}"),
        ("Excel", "{00020813-0000-0000-C000-000000000046}"),
    ]
    .map(|(name, id)| (name.to_owned(), Some(id.to_owned())));
    let registered = ProjectReferences::of_libraries(&named, true);
    assert_eq!(registered.libraries, ["ADODB", "Scripting"]);
    assert!(registered.unavailable.is_empty());
    let bare = ProjectReferences::of_libraries(&named, false);
    assert_eq!(bare.libraries, ["Scripting"]);
    assert_eq!(bare.unavailable, ["ADODB"]);
    assert_eq!((registered.compiler.len(), bare.compiler.len()), (3, 3));
}

/// The same module gives the same values and errors in DNA Calc as in CalcVBA alone, on both
/// engines, with Object, Variant and typed receivers (dc-jhrky).
#[cfg(windows)]
#[test]
fn outside_objects_answer_as_in_standalone_calcvba() {
    use calcvba_hal::{HostPolicy, adapters::builder::HostBuilder, model::native_host_profile};
    use calcvba_host_api as api;
    let source = r#"Option Explicit
Private Function E() As String
    E = Err.Number & ":" & Err.Description & ";"
    Err.Clear
End Function
Public Function Go() As String
    Dim s As String, k As Variant
    Dim o As Object, v As Variant
    Dim d As Scripting.Dictionary
    Set o = CreateObject("Scripting.FileSystemObject")
    s = o.GetFileName("C:\a\b.txt") & ";"
    Set v = CreateObject("MSXML2." & "DOMDocument.6.0")
    v.async = False
    s = s & v.loadXML("<a><b/><c/></a>") & v.documentElement.childNodes.Length & ";"
    For Each k In v.documentElement.childNodes
        s = s & k.nodeName
    Next k
    Set d = New Scripting.Dictionary
    d.Add "x", 1
    d.Item("y") = 2
    For Each k In d
        s = s & k & d(k)
    Next k
    s = s & TypeName(o) & TypeName(v) & TypeName(d) & ";"
    On Error Resume Next
    o.NoSuchMember 1
    s = s & E()
    o.GetFile "C:\no\such\file.txt"
    s = s & E()
    d.Add "x", 1
    s = s & E()
    v.selectSingleNode "///"
    s = s & E()
    For Each k In o
    Next k
    s = s & E()
    Set o = GetObject(, "No.Such.Class")
    s = s & E()
    Set o = GetObject("C:\no\such\file.xlsx")
    s = s & E()
    Go = s
End Function
"#;
    let mut answers = Vec::new();
    for backend in backends() {
        let references = ProjectReferences::of_source_libraries(&[(
            "Scripting".into(),
            Some("{420B2830-E718-11CF-893D-00A0C9054228}".into()),
        )]);
        let loaded = load_project_with_references(
            &LoadContext::default().with_policy(crate::policy::PolicyMode::Full),
            &[module("Api", ModuleKind::Standard, source)],
            &references,
            1_000_000,
            Some(backend),
        )
        .unwrap_or_else(|e| panic!("{backend:?}: {e}"));
        let inside = loaded.run_procedure_recorded("Api", "Go", &[], 1_000_000).0;
        let Ok(ProcedureResult::Text(inside)) = inside else {
            panic!("{backend:?} in DNA Calc: {inside:?}")
        };
        answers.push((format!("DNA Calc {backend:?}"), inside));

        let mut project = api::Project::module("Api", source);
        project.references = vec![api::TypeLibraryReference::named("Scripting")];
        let host = HostBuilder::new()
            .profile(native_host_profile())
            .policy(HostPolicy::native())
            .build();
        let session = calcvba_host::provider::Provider::with_host(host)
            .compile(&project)
            .unwrap()
            .into_session(backend)
            .unwrap();
        let go = session.bind("Api", "Go", calcvba_host::ProcedureKind::Function).unwrap();
        let alone = session.call_bound(&go, &[], 1_000_000).unwrap();
        answers.push((
            format!("CalcVBA {backend:?}"),
            alone.as_bstr().expect("a String").as_str().to_string(),
        ));
    }
    for (who, answer) in &answers {
        assert_eq!(answer, &answers[0].1, "{who} differs from {}", answers[0].0);
    }
    assert!(answers[0].1.starts_with("b.txt;True2;bcx1y2"), "{}", answers[0].1);
}
