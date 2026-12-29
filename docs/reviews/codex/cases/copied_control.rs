use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SavePolicy};
use calc_host_vba::{Outcome, ProcedureResult};
use std::sync::Arc;

pub fn check(sheets: &[&str], source: &str, expected: &str) {
    let name = "Months.xlsm";
    let grant = calc_host_vba::ProjectGrant::trust_all(
        "synthetic",
        calc_macro_security::VbaPolicy::Guarded,
    );
    let start = calc_doc::source_vba_package_for_sheets(
        sheets,
        &[calc_doc::SourceModule {
            name: "Sheet1",
            kind: calc_doc::SourceModuleKind::Worksheet,
            source,
        }],
    )
    .unwrap();
    let mut wrong = 0;
    for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
        for reopen in [true, false] {
            let mut file = start.clone();
            let stages: &[&[&str]] = if reopen {
                &[
                    &["Build"],
                    &["Shift"],
                    &["Duplicate", "Observe"],
                    &["Observe"],
                ]
            } else {
                &[&["Build"], &["Shift", "Duplicate", "Observe"], &["Observe"]]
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
                        Outcome::Success(ProcedureResult::Text(text)) if entry == "Observe" => {
                            println!("{backend:?} reopen before copy={reopen} {stage:?}: {text}");
                            wrong += usize::from(text != expected);
                        }
                        Outcome::Success(_) if entry != "Observe" => (),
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
