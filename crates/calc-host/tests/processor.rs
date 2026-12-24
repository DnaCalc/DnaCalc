//! The processor a workbook calculates as (dc-vnkxi): one build gives Intel's answers and AMD's, on
//! one thread and on several, and a saved file holds the values, not the choice.

use calc_func::Processor;
use calc_host::value::{CellKey, CoreRef};
use calc_host::{
    CachedValue, CalcMode, CellEdit, CellInput, FiniteNumber, HostCommand, HostOptions, HostProgress, HostState, MemorySource,
    OpenPolicy, ProjectedValue, ProjectionRequest, SavePolicy, Unobserved, WorkBudget, blank_package,
    calculate_full, dispatch, interpret_entry, project, save, step,
};
use std::sync::Arc;

/// (function, argument, AMD, Intel): one through each instruction the makers answer differently. The
/// answers are those of calc-func's `tests/processor.rs` and of the stock take of 24 December 2026.
const CALLS: [(&str, u64, u64, u64); 4] = [
    ("LN", 0x420be30a078fed72, 0x40376deebfb7f46e, 0x40376deebfb7f46d),
    ("EXP", 0x4004392a8b7a0e81, 0x40290dff0dd25909, 0x40290dff0dd2590a),
    ("ATAN", 0x3fafdae65756e97c, 0x3fafd066d89a3552, 0x3fafd066d89a3551),
    ("TAN", 0x3e5251745227138e, 0x3e5251745227138f, 0x3e5251745227138e),
];

/// How many rows hold each call, enough for several threads to share.
const REPEATS: u32 = 16;

fn open(bytes: Vec<u8>, processor: Processor, threads: usize) -> HostState {
    let options = HostOptions {
        numeric: processor.numeric_mode().unwrap(),
        calc_mode: Some(CalcMode::Automatic),
        ..HostOptions::default()
    };
    let mut host = HostState::open(Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options).unwrap();
    host.set_threads(threads);
    host.set_parallel_minimum(1, 1);
    host
}

fn recalculate(host: &mut HostState) {
    loop {
        match step(host, WorkBudget::UNLIMITED, &mut Unobserved) {
            HostProgress::Calculating { .. } => {}
            HostProgress::Published(_) | HostProgress::Current => return,
            other => panic!("the recalculation did not publish: {other:?}"),
        }
    }
}

fn enter(host: &mut HostState) {
    let sheet = host.sheets()[0].id();
    let at = |row, column| CellKey::new(sheet, row, column).unwrap();
    let mut edits = Vec::new();
    for row in 0..REPEATS * CALLS.len() as u32 {
        let (name, argument, ..) = CALLS[row as usize % CALLS.len()];
        let argument = FiniteNumber::new(f64::from_bits(argument)).unwrap();
        edits.push(CellEdit::Set { at: at(row + 1, 1), input: CellInput::Number(argument) });
        let formula = interpret_entry(&format!("={name}(A{})", row + 1)).unwrap().unwrap();
        edits.push(CellEdit::Set { at: at(row + 1, 2), input: formula });
    }
    let base = host.revision();
    dispatch(host, HostCommand { base, edits }).unwrap();
}

/// The formula cells' numbers, as bits.
fn answers(host: &HostState) -> Vec<u64> {
    let sheet = host.sheets()[0].id();
    let cells = (1..=REPEATS * CALLS.len() as u32).map(|row| CellKey::new(sheet, row, 2).unwrap()).collect();
    let projected = project(host, &ProjectionRequest { cells }).unwrap();
    let bits = |value: &ProjectedValue| match value {
        ProjectedValue::Calculated { value, .. } => match value.core_ref() {
            CoreRef::Number(number) => number.to_bits(),
            other => panic!("{other:?}"),
        },
        ProjectedValue::FileCached(cached) => match cached.value() {
            CachedValue::Number(number) => number.get().to_bits(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    projected.cells().iter().map(|cell| bits(cell.value())).collect()
}

fn expected(processor: Processor) -> Vec<u64> {
    let one = |row: usize| match processor {
        Processor::Intel => CALLS[row % CALLS.len()].3,
        _ => CALLS[row % CALLS.len()].2,
    };
    (0..REPEATS as usize * CALLS.len()).map(one).collect()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_workbook_calculates_as_the_chosen_processor_on_every_thread() {
    for processor in [Processor::Intel, Processor::Amd] {
        for threads in [1, 4] {
            let mut host = open(blank_package(), processor, threads);
            enter(&mut host);
            recalculate(&mut host);
            assert_eq!(answers(&host), expected(processor), "{processor:?}, {threads} threads");
        }
    }
}

/// The values of a file stand until they are recalculated, whoever calculated them; the choice of
/// the application that opened it then decides.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_saved_file_keeps_its_values_and_not_the_choice() {
    let mut host = open(blank_package(), Processor::Intel, 1);
    enter(&mut host);
    recalculate(&mut host);
    let mut bytes = Vec::new();
    save(&host, &SavePolicy::default(), &mut bytes).unwrap();
    let mut host = open(bytes, Processor::Amd, 1);
    assert_eq!(answers(&host), expected(Processor::Intel));
    calculate_full(&mut host);
    recalculate(&mut host);
    assert_eq!(answers(&host), expected(Processor::Amd));
}

/// Every workbook an application opens calculates as the same processor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn another_workbook_of_the_application_opens_with_the_choice() {
    let numeric = Processor::Intel.numeric_mode().unwrap();
    let options = HostOptions { numeric: numeric.clone(), ..HostOptions::default() };
    assert_eq!(options.regional().numeric, numeric);
}
