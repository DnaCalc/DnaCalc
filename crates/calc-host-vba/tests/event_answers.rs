//! Excel's answers about object identity, the order of event handlers and the life of objects that only
//! their own `WithEvents` variables hold (dc-23dqm, dc-2b973): the modules that asked Excel, run here.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent};
use calc_host_vba::{ModuleSource, ModuleTarget, Outcome, ProcedureArg, ProcedureResult};
use calc_vba::Backend;
use calc_vba::calcforms::{ControlKind, FormDesign, PersistedControl, SavedForm};
use std::collections::BTreeMap;
use std::sync::Arc;

const ANSWERS: &str = include_str!("fixtures/event-answers/answers.tsv");

/// The questions DNA Calc does not answer as Excel yet. One that comes to agree fails the test, so that it
/// leaves this list.
const NOT_YET: &[&str] = &[
    // The Application's SheetChange is refused by name (dc-p89s2). The order of `Application` variables is tested
    // with SheetSelectionChange in calc-skin-host's `macro_pause.rs`.
    "OrderApplication",
    // `Range.AddComment` is refused by name (dc-oxh8w).
    "CommentObject",
    // CalcForms' controls are VBA objects: a variable set again to the same button hears it last, and Excel's
    // MSForms gives it its old place.
    "VisForms2.AskTwoButtons",
];

/// A module as its stream holds it: the header lines of an exported class are not in it.
fn module(name: &str, text: &str) -> ModuleSource {
    let class = text.starts_with("VERSION");
    let source = if class { &text[text.find("Attribute").unwrap()..] } else { text };
    let target = if class { ModuleTarget::Class } else { ModuleTarget::Standard };
    ModuleSource { name: name.into(), source: source.into(), target }
}

/// What each question of the modules `asked` gives here beside what Excel gave. Excel was asked in a new
/// workbook for each, and so are we.
fn ours(backend: Backend, asked: &str) -> Vec<(String, String, String)> {
    let mut session = HostSession::open(
        Arc::new(MemorySource::new(calc_host::blank_package()).named("book.xlsx")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let sheet = session.host().sheets()[0].id();
    let second = calc_host::SheetChange::Add { name: "Sheet2".into() };
    let add = calc_host::WorkbookCommand::Sheet { sheet: None, change: second };
    assert!(session.dispatch(SkinIntent::Command(add)).accepted());
    let mut modules = vec![
        module("VisSource", include_str!("fixtures/event-answers/VisSource.cls")),
        module("VisPair", include_str!("fixtures/event-answers/VisPair.cls")),
        module("VisThree", include_str!("fixtures/event-answers/VisThree.cls")),
        module("VisWatcher", include_str!("fixtures/event-answers/VisWatcher.cls")),
        module("VisByRef", include_str!("fixtures/event-answers/VisByRef.cls")),
        module("VisAsk", include_str!("fixtures/event-answers/VisAsk.bas")),
        module("VisAsk2", include_str!("fixtures/event-answers/VisAsk2.bas")),
        ModuleSource { name: "Sheet1".into(), source: String::new(), target: ModuleTarget::Worksheet(sheet) },
        ModuleSource { name: "ThisWorkbook".into(), source: String::new(), target: ModuleTarget::Workbook },
    ];
    let mut designs = BTreeMap::new();
    if asked == "VisForms" {
        modules.push(module("VisButton", include_str!("fixtures/event-answers/VisButton.cls")));
        modules.push(module("VisForms", include_str!("fixtures/event-answers/VisForms.bas")));
        modules.push(module("VisButton2", include_str!("fixtures/event-answers/VisButton2.cls")));
        modules.push(module("VisForms2", include_str!("fixtures/event-answers/VisForms2.bas")));
        modules.push(ModuleSource {
            name: "VisForm".into(),
            source: include_str!("fixtures/event-answers/VisForm.txt").into(),
            target: ModuleTarget::Form,
        });
        let mut button = PersistedControl::new("AskButton".into(), ControlKind::CommandButton);
        (button.width, button.height) = (72.0, 24.0);
        let design = FormDesign { inside_width: 200.0, inside_height: 100.0, saved: SavedForm { controls: vec![button], ..Default::default() }, ..Default::default() };
        designs.insert("VisForm".to_owned(), design);
    }
    let runtime = calc_host::automation::HostRuntime::new();
    let project = calc_host_vba::prepare_with_forms(
        &calc_host_vba::Placement::new_book_in(&runtime),
        session.host(),
        "book.xlsm",
        &modules,
        &designs,
        5_000_000,
        Some(backend),
    )
    .unwrap();
    project.clone().install(&mut session);
    let answers = ANSWERS.lines().map(|line| {
        let mut fields = line.split('\t');
        [(); 3].map(|()| fields.next().unwrap())
    });
    answers
        .filter(|[entry, ..]| entry.starts_with(asked))
        .map(|[entry, question, excel]| {
            let argument = ProcedureArg::Text(question.into());
            let arguments = if question.is_empty() { &[][..] } else { &[argument][..] };
            let ours = match project.run_procedure(&mut session, entry, arguments).outcome {
                Outcome::Success(ProcedureResult::Text(text)) => text,
                other => format!("{other:?}"),
            };
            let name = if question.is_empty() { entry } else { question };
            (name.to_owned(), excel.to_owned(), ours)
        })
        .collect()
}

fn compare(asked: &str, count: usize) {
    let mut wrong = Vec::new();
    for backend in [Backend::Interpreter, Backend::Jit] {
        let answers = ours(backend, asked);
        assert_eq!(answers.len(), count);
        let differ = answers.into_iter().filter(|(name, excel, ours)| (excel != ours) != NOT_YET.contains(&name.as_str()));
        wrong.extend(differ.map(|(name, excel, ours)| format!("{backend:?} {name}: {ours} (Excel {excel})")));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn objects_and_events_answer_as_in_excel() {
    compare("VisAsk.", 18);
    compare("VisAsk2.", 4);
}

/// A form that was loaded and never shown ends with its last reference. A form's own handler runs before the
/// variables', and a variable set again keeps its place, unlike one on a sheet.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_form_and_its_watchers_answer_as_in_excel() {
    compare("VisForms", 5);
}
