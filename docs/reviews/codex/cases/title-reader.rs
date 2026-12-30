use calc_host::{HostSession, MemorySource, SkinIntent, automation::HostRuntime, value::CellKey};
use calc_host_vba::{ModuleSource, ModuleTarget, Outcome, Placement, ProcedureResult};
use std::sync::Arc;

const READ: &str = r#"
Public Function ReadTitle() As String
    Dim s As Worksheet, t As ChartTitle
    Set s = Worksheets("Data")
    Set t = s.ChartObjects(1).Chart.ChartTitle
    s.Range("E1").Value2 = t.Text
    ReadTitle = t.Formula & ":" & t.Text & ":" & s.Range("C1").Text & ":" & s.Range("E1").Text
End Function
"#;

fn main() {
    let folder = std::path::PathBuf::from(std::env::args_os().nth(1).expect("workbook folder"));
    let mut wrong = 0;
    for file in ["cached.xlsx", "empty.xlsx"] {
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let mut bytes = std::fs::read(folder.join(file)).unwrap();
            for reopened in [false, true] {
                let mut book = HostSession::open(
                    Arc::new(MemorySource::new(bytes).named("Sales.xlsx")),
                    &Default::default(),
                    Default::default(),
                )
                .unwrap();
                let sheet = book.host().sheets()[0].id();
                let runtime = HostRuntime::new();
                let placement = Placement::new_book_in(&runtime);
                let project = calc_host_vba::prepare(
                    &placement,
                    book.host(),
                    "Sales.xlsx",
                    &[ModuleSource {
                        name: "Report".into(),
                        source: READ.into(),
                        target: ModuleTarget::Standard,
                    }],
                    100_000,
                    Some(backend),
                )
                .unwrap();
                project.clone().install(&mut book);
                for heading in ["Sales", "Revenue"].into_iter().skip(usize::from(reopened)) {
                    if !reopened && heading == "Revenue" {
                        assert!(
                            book.dispatch(SkinIntent::EnterCell {
                                at: CellKey::new(sheet, 1, 3).unwrap(),
                                text: heading.into()
                            })
                            .accepted()
                        );
                    }
                    assert!(book.dispatch(SkinIntent::Rebuild).accepted());
                    while book.has_pending_calculation() {
                        book.advance_calculation();
                    }
                    let chart = &book.host().charts(sheet).0[0];
                    assert_eq!(chart.title.as_deref(), Some(heading));
                    let result = project.run_procedure(&mut book, "Report.ReadTitle", &[]);
                    let Outcome::Success(ProcedureResult::Text(text)) = result.outcome else {
                        panic!("{:?}", result.outcome)
                    };
                    println!("{file} {backend:?} reopened={reopened} view={heading} macro: {text}");
                    wrong +=
                        usize::from(text != format!("=Data!$C$1:{heading}:{heading}:{heading}"));
                }
                if reopened {
                    break;
                }
                bytes = Vec::new();
                book.save_copy(&Default::default(), &mut bytes).unwrap();
                std::fs::write(folder.join(format!("saved-{backend:?}-{file}")), &bytes).unwrap();
            }
        }
    }
    assert_eq!(wrong, 0);
}
