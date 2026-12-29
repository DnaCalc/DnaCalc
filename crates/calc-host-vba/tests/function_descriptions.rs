//! The descriptions of functions stand where ExcelDna.IntelliSense finds them. The files are its own samples.

use calc_host::automation::HostRuntime;
use calc_host::{CallableDescriptor, CallableTable, HostOptions, HostSession, HostState, MemorySource, OpenPolicy, function_info};
use calc_host_vba::{Placement, ProjectGrant, VbaAddinFile, VbaAddins};
use calc_macro_security::VbaPolicy;
use std::sync::Arc;

const BESIDE: &[u8] = include_bytes!("fixtures/intellisense/VBAFunctionsNoIS.IntelliSense.xml");

fn grant() -> ProjectGrant {
    ProjectGrant::trust_all("sample", VbaPolicy::Guarded)
}

/// The function `name` as a formula of the workbook finds it, with its VBA code and the file beside it.
fn described(bytes: &[u8], beside: &[u8], name: &str) -> CallableDescriptor {
    let source = Arc::new(MemorySource::new(bytes.to_vec()).named("Book.xlsm"));
    let mut session = HostSession::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let owner = calc_host_vba::prepare_file_project_with_events(
        &Placement::thread_default(), &grant(), session.host(), "Book.xlsm", 100_000, None, false,
    )
    .unwrap()
    .unwrap();
    session.set_user_functions(owner.functions());
    let found = session.host().callable_functions(&function_info(beside).unwrap_or_default());
    found.into_iter().find(|function| function.name.eq_ignore_ascii_case(name)).expect("the function")
}

fn arguments(function: &CallableDescriptor) -> Vec<(&str, &str)> {
    function.parameters.iter().map(|held| (held.name.as_str(), held.description.as_str())).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn an_add_in_describes_its_functions_on_its_sheet() {
    let runtime = HostRuntime::new();
    let mut addins = VbaAddins::default();
    let file = VbaAddinFile {
        key: "VBAFunctions.xlam",
        name: "VBAFunctions.xlam",
        full_name: "VBAFunctions.xlam",
        bytes: include_bytes!("fixtures/intellisense/VBAFunctions.xlam").to_vec(),
        function_info: None,
    };
    addins.load(file, &Placement::new_book_in(&runtime), &grant(), &CallableTable::default(), true, 100_000).unwrap();
    let functions = addins.functions(&CallableTable::default()).unwrap();
    let function = functions.descriptor(None, "MyVbaFunction").unwrap();
    assert_eq!(function.description, "A test function for VBA IntelliSense - from an xlam");
    assert_eq!(arguments(function), [("FirstArg", "The first Argument"), ("SndArg", "The Second Argument")]);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_workbook_is_described_by_the_file_beside_it_or_by_its_custom_xml() {
    let bare = described(include_bytes!("fixtures/intellisense/VBAFunctionsNoIS.xlsm"), b"", "MyVBAFunction");
    assert_eq!((bare.description.as_str(), arguments(&bare).len()), ("", 2), "VBA itself names the arguments");
    let beside = described(include_bytes!("fixtures/intellisense/VBAFunctionsNoIS.xlsm"), BESIDE, "MyVBAFunction");
    assert_eq!(beside.description, "A function described by an external XML file");
    assert_eq!(beside.help_topic, "http://www.bing.com");
    assert_eq!(arguments(&beside), [("FirstArg", "Whatever you want to put in here"), ("AnotherArg", "Actually the second arg")]);
    // What the workbook says itself goes before the file beside it.
    let other = String::from_utf8_lossy(BESIDE).replace("an external XML file", "a file");
    let own = described(include_bytes!("fixtures/intellisense/VBAFunctionsCustomXMLPart.xlsm"), other.as_bytes(), "MyVBAFunction");
    assert_eq!(own, beside);
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_name_that_holds_a_lambda_is_a_function() {
    use calc_host::{CellEdit, HostCommand, dispatch};
    let source = Arc::new(MemorySource::new(calc_host::blank_package()).named("Book.xlsx"));
    let mut host = HostState::open(source, &OpenPolicy::default(), HostOptions::default()).unwrap();
    let name = |name: &str, formula: &str| CellEdit::SetName {
        name: name.into(), scope: calc_host::NameScope::Workbook, formula: Some(formula.into()),
    };
    let edits = vec![name("Tax", "LAMBDA(amount,[rate],amount*rate)"), name("Rate", "0.15"), name("Total", "LAMBDA(a,a)(2)")];
    let base = host.revision();
    dispatch(&mut host, HostCommand { base, edits }).unwrap();
    let found = host.callable_functions(&[]);
    assert_eq!(found.iter().map(CallableDescriptor::signature).collect::<Vec<_>>(), [
        "DNACALC.UNCERTAIN(name, low, middle, high, run)", "Tax(amount, [rate])",
    ], "the function that every workbook has, and the name");
}
