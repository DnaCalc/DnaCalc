use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy};
use calc_host_vba::{Outcome, ProcedureResult};
use std::sync::Arc;

const CODE: &str = r#"
Option Explicit
Public Sub Build()
    Worksheets("Results").Range("C5").Value2 = False
    Worksheets("Results").Range("C6").Formula = "=30+5"
    With Me.OLEObjects.Add("Forms.CheckBox.1", Left:=10, Top:=60, Width:=80, Height:=20)
        .LinkedCell = "Results!C5"
    End With
End Sub
Public Sub Shift()
    Worksheets("Results").Rows(1).Insert
End Sub
Public Sub Duplicate()
    Me.Copy After:=Me
End Sub
Public Function ReadLinks() As String
    Dim w As Worksheet, box As Object, link As String
    For Each w In Worksheets
        For Each box In w.OLEObjects
            link = box.LinkedCell
            ReadLinks = ReadLinks & link & ":" & Application.Range(link).Value2 & ";"
        Next
    Next
End Function
"#;

fn main() {
    let name = "Months.xlsm";
    let grant = calc_host_vba::ProjectGrant::trust_all(
        "synthetic",
        calc_macro_security::VbaPolicy::Guarded,
    );
    let start = calc_doc::source_vba_package_for_sheets(
        &["Month", "Results"],
        &[calc_doc::SourceModule {
            name: "Sheet1",
            kind: calc_doc::SourceModuleKind::Worksheet,
            source: CODE,
        }],
    )
    .unwrap();
    let expected = "Results!C6:False;Results!C6:False;";
    let mut wrong = 0;
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        for reopen in [true, false] {
            let mut file = start.clone();
            let stages: &[&[&str]] = if reopen {
                &[
                    &["Build"],
                    &["Shift"],
                    &["Duplicate", "ReadLinks"],
                    &["ReadLinks"],
                ]
            } else {
                &[
                    &["Build"],
                    &["Shift", "Duplicate", "ReadLinks"],
                    &["ReadLinks"],
                ]
            };
            for stage in stages {
                let mut book = HostSession::open(
                    Arc::new(MemorySource::new(file).named(name)),
                    &OpenPolicy::default(),
                    HostOptions::default(),
                )
                .unwrap();
                let runtime = calc_host::automation::HostRuntime::new();
                let placement = calc_host_vba::Placement::new_book_in(&runtime)
                    .with_context(calc_vba::LoadContext::default());
                let project = calc_host_vba::open_file_project(
                    &placement,
                    &grant,
                    &mut book,
                    name,
                    1_000_000,
                    Some(backend),
                )
                .unwrap()
                .unwrap();
                for &entry in *stage {
                    let result = project.run_procedure(&mut book, &format!("Sheet1.{entry}"), &[]);
                    match result.outcome {
                        Outcome::Success(ProcedureResult::Text(text)) if entry == "ReadLinks" => {
                            println!("{backend:?} reopen before copy={reopen} {stage:?}: {text}");
                            wrong += usize::from(text != expected);
                        }
                        Outcome::Success(_) if entry != "ReadLinks" => (),
                        other => panic!("{entry}: {other:?}"),
                    }
                }
                file = Vec::new();
                book.save(&SavePolicy::default(), &mut file).unwrap();
            }
        }
    }
    assert_eq!(wrong, 0, "expected {expected} on every read");
}
