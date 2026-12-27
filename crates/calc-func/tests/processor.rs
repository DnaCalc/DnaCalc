//! The `processor` choice (dc-vnkxi): one build answers as this processor, as Intel's and as AMD's.

use crate::x87_cpu;
use calc_func::value::{CalcValue, CoreRef, NumericMode};
use calc_func::{EvalServices, FunctionCallScratch, Notation, PreparedArguments, Processor};

/// Arguments, the first of which is read only after a call under another mode has run.
struct Given<'a> {
    values: Vec<CalcValue>,
    between: Option<&'a dyn Fn()>,
}

impl PreparedArguments for Given<'_> {
    fn count(&self) -> usize {
        self.values.len()
    }
    fn argument(&mut self, index: usize) -> CalcValue {
        if let Some(run) = self.between.take() {
            run();
        }
        self.values[index].clone()
    }
}

fn call_with(name: &str, values: &[f64], mode: &NumericMode, between: Option<&dyn Fn()>) -> u64 {
    let target = calc_func::catalogue().resolve_surface(Notation::Call, name).unwrap();
    let values = values.iter().map(|value| CalcValue::number(*value)).collect();
    let value = calc_func::invoke(
        target,
        &mut Given { values, between },
        &mut EvalServices::new(mode),
        &mut FunctionCallScratch::new(),
    )
    .unwrap();
    match value.core_ref() {
        CoreRef::Number(number) => number.to_bits(),
        other => panic!("{name}: {other:?}"),
    }
}

fn call(name: &str, x: f64, mode: &NumericMode) -> u64 {
    call_with(name, &[x], mode, None)
}

fn mode(processor: Processor) -> NumericMode {
    processor.numeric_mode().unwrap()
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn one_build_answers_as_intel_as_amd_and_as_it_does_by_default() {
    let mut rows = 0;
    for row in x87_cpu::ROWS.iter().filter(|row| row.function == "LN") {
        let x = f64::from_bits(row.input);
        assert_eq!(call("LN", x, &mode(Processor::Intel)), row.for_vendor("GenuineIntel").bits, "Intel LN({x:e})");
        assert_eq!(call("LN", x, &mode(Processor::Amd)), row.for_vendor("AuthenticAMD").bits, "AMD LN({x:e})");
        assert_eq!(call("LN", x, &NumericMode::Fast), row.expected_bits(), "default LN({x:e})");
        rows += 1;
    }
    assert_eq!(rows, 13);
}

/// ATAN has a route of its own to the processor's instruction, which a chosen model must not take.
/// Both answers were recorded: Excel's on AMD, and this library's on an Intel processor
/// (stock take of 24 December 2026, intel-last-bit-rows.tsv).
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn atan_and_the_functions_of_the_other_instructions_follow_the_choice() {
    for (name, x, amd, intel) in RECORDED {
        let x = f64::from_bits(*x);
        assert_eq!(call(name, x, &mode(Processor::Amd)), *amd, "AMD {name}({x:e})");
        assert_eq!(call(name, x, &mode(Processor::Intel)), *intel, "Intel {name}({x:e})");
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_call_within_a_call_keeps_each_choice() {
    let row = &x87_cpu::ROWS[0];
    let x = f64::from_bits(row.input);
    let (intel, amd) = (mode(Processor::Intel), mode(Processor::Amd));
    let inner = || assert_eq!(call("LN", x, &amd), row.for_vendor("AuthenticAMD").bits);
    assert_eq!(call_with("LN", &[x], &intel, Some(&inner)), row.for_vendor("GenuineIntel").bits);
    let inner = || assert_eq!(call("LN", x, &NumericMode::Fast), row.expected_bits());
    assert_eq!(call_with("LN", &[x], &amd, Some(&inner)), row.for_vendor("AuthenticAMD").bits);
    assert_eq!(call("LN", x, &NumericMode::Fast), row.expected_bits());
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn the_choice_in_use_is_named_and_this_processor_is_refused_where_it_is_not_used() {
    let apple = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let expected = if apple { mode(Processor::Intel) } else { NumericMode::Fast };
    assert_eq!(Processor::default().numeric_mode(), Ok(expected));
    assert_eq!(Processor::in_use(&mode(Processor::Intel)), Processor::Intel);
    assert_eq!(Processor::in_use(&mode(Processor::Amd)), Processor::Amd);
    let by_default = Processor::in_use(&NumericMode::Fast);
    match calc_func::x87_backend_name() {
        "hard" => assert_eq!(by_default, Processor::This),
        name if name.ends_with("-intel") => assert_eq!(by_default, Processor::Intel),
        _ => assert_eq!(by_default, Processor::Amd),
    }
    assert_eq!(Processor::This.numeric_mode().is_ok(), by_default == Processor::This);
}

/// (function, argument, on AMD, on Intel).
const RECORDED: &[(&str, u64, u64, u64)] = &[
    ("ACOS", 0x3fe9b38b8908048f, 0x3fe46c2a760c3921, 0x3fe46c2a760c3922),
    ("ACOTH", 0x3ff311779ca24740, 0x3ff37d537460ecef, 0x3ff37d537460ecee),
    ("ACOTH", 0x3ff62f8cb0f5a60a, 0x3fed1f9a37c3d1be, 0x3fed1f9a37c3d1bd),
    ("ACOTH", 0x3ff78a424a47ff17, 0x3fea836924191787, 0x3fea836924191786),
    ("ASIN", 0x3fe9b38b8908048f, 0x3fedd7cc327c210f, 0x3fedd7cc327c210e),
    ("ATAN", 0x3fa457edc0e02768, 0x3fa45530cf69397c, 0x3fa45530cf69397b),
    ("ATAN", 0x3fafdae65756e97c, 0x3fafd066d89a3552, 0x3fafd066d89a3551),
    ("ATAN", 0x3fb00cd365522321, 0x3fb007747013b00d, 0x3fb007747013b00c),
    ("COS", 0x4062a6de010c2964, 0xbf86a1c16b8e1a81, 0xbf86a1c16b8e1a80),
    ("COS", 0x4062a6de013d1552, 0xbf86a1b530c38ba1, 0xbf86a1b530c38ba0),
    ("COS", 0x4062a6de01455e43, 0xbf86a1b31e8f956e, 0xbf86a1b31e8f956d),
    ("EXP", 0xbfcbd6dbaf60d52a, 0x3fe9beba0a17700e, 0x3fe9beba0a17700f),
    ("GAMMA", 0x4057c7094d411649, 0x5e4cb7e926a18565, 0x5e4cb7e926a18569),
    ("GAMMA", 0xc045285c84c333b0, 0xb5539a4b007d0460, 0xb5539a4b007d0461),
    ("GAMMA", 0xc057c7094d411649, 0x215bd4606164e00f, 0x215bd4606164e00b),
    ("SIN", 0x3ea309aca86b7f7d, 0x3ea309aca86b7e5e, 0x3ea309aca86b7e5d),
    ("SIN", 0x3f7fcf7ed7d103cc, 0x3f7fcf69e2ef626c, 0x3f7fcf69e2ef626b),
    ("SIN", 0x3f8a5c9a2214a061, 0x3f8a5c6a6cf54661, 0x3f8a5c6a6cf54662),
    ("TAN", 0x3e525170aeefc250, 0x3e525170aeefc251, 0x3e525170aeefc250),
    ("TAN", 0x3e5251745227138e, 0x3e5251745227138f, 0x3e5251745227138e),
    ("TAN", 0x3e5f515b26db2e5b, 0x3e5f515b26db2e5e, 0x3e5f515b26db2e5d),
];
