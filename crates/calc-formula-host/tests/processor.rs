//! The processor a formula session calculates as (dc-vnkxi).

use calc_formula_host::{InputValue, Session};
use calc_func::Processor;

/// LN of 14971650289.99094 as Excel gives it on AMD and calc-func on an Intel processor.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn a_session_calculates_as_the_chosen_processor() {
    let mut session = Session::new("Sheet1").unwrap();
    let by_default = session.processor();
    assert_ne!(by_default, Processor::Default);
    session.set_formula_cell("B1").unwrap();
    session.set_input("A1", InputValue::number(f64::from_bits(0x420b_e30a_078f_ed72)).unwrap()).unwrap();
    for (processor, expected) in
        [(Processor::Intel, 0x4037_6dee_bfb7_f46d), (Processor::Amd, 0x4037_6dee_bfb7_f46e_u64)]
    {
        session.set_processor(processor).unwrap();
        assert_eq!(session.processor(), processor);
        // The same text again, so that a plan kept from the other processor would show.
        let value = session.calculate_text("=SUM(LN(A1),0)").result.unwrap();
        assert_eq!(value.as_number().unwrap().to_bits(), expected, "{processor:?}");
    }
    session.set_processor(Processor::Default).unwrap();
    assert_eq!(session.processor(), by_default);
}
