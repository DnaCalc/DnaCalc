//! Runs in Node at bundle time. Write only the library procedures the JIT published while
//! using these workbooks. The WASI JIT emits WebAssembly just as the page's worker does.
use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy};
use calc_host_vba::{Backend, Outcome, Placement, ProjectGrant, VbaPolicy, prepare_file_project};
use calc_vba::{OfficeModuleKind, calcforms};
use std::{cell::Cell, collections::BTreeSet, rc::Rc, sync::Arc};

fn exercise(file: &[u8], steps: &str, turns: &[&str]) -> BTreeSet<String> {
    let mut book = HostSession::open(
        Arc::new(MemorySource::new(file.to_vec()).named("Forms.xlsm")),
        &OpenPolicy::default(),
        HostOptions::default(),
    )
    .unwrap();
    let saved = book
        .host()
        .vba_project(&Default::default())
        .unwrap()
        .unwrap();
    let source = format!("Public Sub Exercise()\n{steps}\nEnd Sub\n");
    let project = calc_vba::read_office_project(&saved.bytes)
        .and_then(|project| project.with_module("Steps", OfficeModuleKind::Standard, &source))
        .and_then(|project| project.to_blob())
        .unwrap();
    book.set_vba_project(project);
    let form = Rc::new(Cell::new(None));
    let link = calcforms::MessageLink::start({
        let form = form.clone();
        move |message| {
            let message: serde_json::Value = serde_json::from_str(&message).unwrap();
            if let Some(id) = message["open"]["form"].as_u64() {
                form.set(Some(id));
            } else if message["close"].is_number() {
                form.set(None);
            }
        }
    });
    let placement = Placement::new_book_in(&calc_host::automation::HostRuntime::new());
    let grant = ProjectGrant::trust_all("forms.code", VbaPolicy::Guarded);
    let project = prepare_file_project(
        &placement,
        &grant,
        book.host(),
        "Forms.xlsm",
        50_000_000,
        Some(Backend::Jit),
    )
    .unwrap()
    .unwrap();
    assert_eq!(project.backend(), Backend::Jit);
    project.clone().install(&mut book);
    match project
        .run_procedure(&mut book, "Steps.Exercise", &[])
        .outcome
    {
        Outcome::Success(_) => {}
        error => panic!("{steps}: {error:?}"),
    }
    project.serve_forms(&mut book).unwrap();
    let id = form.get().expect("the macro opened a form");
    for turn in turns.iter().copied().chain(["close"]) {
        link.take(serde_json::json!({"form": id, "turn": turn}).to_string())
            .unwrap();
        project.serve_forms(&mut book).unwrap();
    }
    assert!(
        form.get().is_none(),
        "the form processed its input and closed"
    );
    let made: BTreeSet<_> = calcforms::jit_made().map(|(name, _)| name).collect();
    assert!(!made.is_empty(), "the form ran no code on the JIT");
    made
}

fn main() {
    // Greeter has labels, a text box, a check box and a command button. Add an image.
    let mut made = exercise(
        include_bytes!("../tests/fixtures/calcforms/workbook-greeter.xlsm"),
        r#"ShowGreeter
With WorkbookGreeter.Controls.Add("Forms.Image.1", "Photo")
    .Move 10, 90, 32, 32
End With
WorkbookGreeter.InputName.Text = "Lin"
WorkbookGreeter.Loud.Value = True"#,
        &[
            "mouse\tmousedown\t220\t45\t1\t0",
            "mouse\tmouseup\t220\t45\t1\t0",
            // Replace the name with Ctrl+A and typing, then click the check box.
            "mouse\tmousemove\t25\t45\t0\t0",
            "mouse\tmousedown\t25\t45\t1\t0",
            "mouse\tmouseup\t25\t45\t1\t0",
            "key\tkeydown\t65\t2",
            "key\tkeyup\t65\t2",
            "char\tA",
            "mouse\tmousedown\t20\t75\t1\t0",
            "mouse\tmouseup\t20\t75\t1\t0",
        ],
    );
    // ComboBox, ListBox, frames of option buttons and a MultiPage.
    made.extend(exercise(
        include_bytes!("../tests/fixtures/calcforms/order-entry.xlsm"),
        r#"OpenOrderEntry
OrderEntryForm.SetName "Ada"
OrderEntryForm.SetTeam 1
OrderEntryForm.SetProduct 2
OrderEntryForm.ChoosePriority
OrderEntryForm.ChoosePrepaid
OrderEntryForm.SelectPage 1"#,
        &["key\tkeydown\t13\t0", "key\tkeyup\t13\t0"],
    ));
    // SpinButton, ScrollBar, ToggleButton and TabStrip.
    made.extend(exercise(
        include_bytes!("../tests/fixtures/calcforms/planner.xlsm"),
        r#"OpenPlanner
PlannerForm.Controls("DayPicker").Value = 5
PlannerForm.Controls("HourPicker").Value = 14
PlannerForm.Controls("AllDay").Value = True
PlannerForm.Controls("ViewTabs").Value = 1"#,
        &["key\tkeydown\t9\t0", "key\tkeyup\t9\t0"],
    ));
    made.extend(exercise(
        include_bytes!("../tests/fixtures/calcforms/inventory.xlsm"),
        "OpenInventory",
        &[
            "mouse\tmousedown\t24\t30\t1\t0",
            "mouse\tmouseup\t24\t30\t1\t0",
            "key\tkeydown\t34\t0",
            "key\tkeyup\t34\t0",
        ],
    ));
    #[cfg(target_os = "wasi")]
    {
        use std::io::Write;
        let code = calc_vba::forms_writer::stored_code(&|name| made.contains(name));
        std::io::stdout().write_all(&code).unwrap();
    }
}
