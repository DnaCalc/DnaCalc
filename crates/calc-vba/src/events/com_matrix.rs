//! CalcVBA's COM call matrix (`calcvba-com-matrix`) in a project DNA Calc loaded, on VM3 and
//! the JIT: every way VBA source can call an outside object answers as in CalcVBA alone, whose
//! own tests run the same cells against the same expected answers.
use super::*;
use calcvba_com_matrix::{Outcome, Program, Report, Server, Verdict, cells, run_all};

fn run(program: &Program, backend: Backend) -> Result<Vec<Outcome>, Outcome> {
    let mut modules = vec![ProjectModule {
        name: "Api".into(),
        kind: ModuleKind::Standard,
        source: program.source.as_str().into(),
    }];
    if let Some(class) = &program.class {
        modules.push(ProjectModule {
            name: "Sink".into(),
            kind: ModuleKind::Class,
            source: class.as_str().into(),
        });
    }
    let (name, libid, ..) = program.server.library();
    let references = if program.early {
        ProjectReferences::of_source_libraries(&[(name.into(), Some(libid.into()))])
    } else {
        ProjectReferences::none()
    };
    let context = LoadContext::default().with_policy(crate::policy::PolicyMode::Full);
    let loaded = load_project_with_references(&context, &modules, &references, 1_000_000, Some(backend))
        .map_err(Outcome::CompileError)?;
    Ok(program
        .functions
        .iter()
        .map(|(_, function)| {
            match loaded.run_procedure_recorded("Api", function, &[], 1_000_000).0 {
                Ok(ProcedureResult::Text(text)) => Outcome::Answer(text),
                Ok(other) => Outcome::Gap(format!("{other:?}")),
                // DNA Calc loads the project and reports a procedure's compile error when the
                // procedure is called.
                Err(error) => {
                    let text = format!("{error:?}");
                    match text.split_once("(\"compile: ") {
                        Some((_, why)) => Outcome::CompileError(why.into()),
                        None => Outcome::Gap(text),
                    }
                }
            }
        })
        .collect())
}

fn all_agree(server: Server) {
    let cells = cells(server);
    let vm3 = run_all(&cells, |program| run(program, Backend::Interpreter));
    let jit = run_all(&cells, |program| run(program, Backend::Jit));
    let mut report = Report::default();
    for ((cell, vm3), jit) in cells.iter().zip(vm3).zip(jit) {
        report.add(cell, &[("DNA Calc VM3".into(), vm3), ("DNA Calc JIT".into(), jit)]);
    }
    println!("{report}");
    for verdict in [Verdict::Wrong, Verdict::RunsDiffer, Verdict::Gap] {
        assert_eq!(report.count(verdict.clone()), 0, "{verdict:?}\n{report}");
    }
}

#[test]
fn dictionary_calls_agree_with_vba_in_a_loaded_project() {
    all_agree(Server::Dictionary);
}

#[cfg(windows)]
#[test]
#[ignore = "needs the registered CalcVba.TestEventServer"]
fn test_server_calls_agree_with_vba_in_a_loaded_project() {
    all_agree(Server::TestServer);
}
