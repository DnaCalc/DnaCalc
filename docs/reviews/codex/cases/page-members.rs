//! Run with `bash docs/reviews/codex/cases/macros.sh page-members.rs`.
use calc_host::{CellInput, HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{ModuleSource, ModuleTarget, Outcome, ProcedureResult};
use calc_vba::calcforms::{ControlKind, FormDesign, PersistedControl, PersistedPage, SavedForm};
use std::{collections::BTreeMap, sync::Arc};

const STATEMENT: &str = r#"Option Explicit
Public Property Get Sales() As Long
    Sales = 125 + 50
End Property
Public Function Pages(ByVal Section As String) As Long
    If Section = "Sales" Then Pages = 2
End Function
"#;

const MODULE: &str = r#"Option Explicit
Public Sub WriteSales()
    Dim Report As Statement, SameReport As Statement
    Set Report = New Statement
    Set SameReport = Report
    ThisWorkbook.Worksheets(1).Range("A1").Value2 = Report.Sales
    ThisWorkbook.Worksheets(1).Range("B1").Value2 = SameReport.Sales
End Sub
"#;

fn main() {
    let modules = [
        ModuleSource { name: "Picker".into(), target: ModuleTarget::Form, source: "Option Explicit\n".into() },
        ModuleSource { name: "Statement".into(), target: ModuleTarget::Class, source: STATEMENT.into() },
        ModuleSource { name: "Module1".into(), target: ModuleTarget::Standard, source: MODULE.into() },
    ];
    let mut wrong = 0;
    for (book, page) in [("Tabs", "Sales"), ("Report", "Other"), ("Report", "Sales")] {
        let mut tabs = PersistedControl::new(book.into(), ControlKind::MultiPage);
        tabs.width = 120.0;
        tabs.height = 90.0;
        tabs.pages = [page, "Costs"].map(|name| PersistedPage { name: name.into(), caption: name.into(), ..Default::default() }).into();
        let design = FormDesign { saved: SavedForm { controls: vec![tabs], ..Default::default() }, ..Default::default() };
        let forms = BTreeMap::from([("Picker".into(), design)]);
        for backend in [calc_vba::Backend::Interpreter, calc_vba::Backend::Jit] {
            let source = MemorySource::new(calc_host::blank_package()).named("Report.xlsm");
            let mut session = HostSession::open(Arc::new(source), &OpenPolicy::default(), HostOptions::default()).unwrap();
            let runtime = calc_host::automation::HostRuntime::new();
            let context = calc_vba::LoadContext::default().with_policy(calc_vba::policy::PolicyMode::Safe);
            let placement = calc_host_vba::Placement::new_book_in(&runtime).with_context(context);
            let project = calc_host_vba::prepare_with_forms(&placement, session.host(), "Report.xlsm", &modules, &forms, 1_000_000, Some(backend)).unwrap();
            project.clone().install(&mut session);
            let result = project.run_procedure(&mut session, "Module1.WriteSales", &[]).outcome;
            assert_eq!(result, Outcome::Success(ProcedureResult::Empty));
            let sheet = session.host().sheets()[0].id();
            let cells = [1, 2].map(|column| {
                let at = calc_value::CellKey::new(sheet, 1, column).unwrap();
                let Some(CellInput::Number(n)) = session.host().model().cell(at) else { panic!("expected a number at {at:?}") };
                n.get()
            });
            println!("{backend:?} Picker.{book}.{page}: A1 and B1 = {cells:?}, expected [175, 175]");
            wrong += usize::from(cells.map(f64::to_bits) != [175.0_f64.to_bits(); 2]);
        }
    }
    assert_eq!(wrong, 0);
}
