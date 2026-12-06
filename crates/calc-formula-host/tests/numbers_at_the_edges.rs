//! Numbers at the edges: typed cell input alignment against Excel 16.0.20625.20142
//! (AMD Ryzen 7 4800H). See docs/semantics/numbers-at-the-edges.md.

use calc_formula_host::{InputError, InputValue, Session};

/// dc-0610x (NUM.SUBNORMAL.CELL-WRITE, NUM.NEGZERO.CELL): Excel's typed Value2 cell writes flush
/// every subnormal (both signs) and -0.0 to +0.0, and preserve normal binary64 values bit-for-bit.
/// Non-finite IEEE values (NaN, +/-infinity) remain refused.
#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_0610x_typed_subnormal_and_negzero_inputs_flush_to_pos_zero() {
    let cases: &[(&str, u64, u64)] = &[
        ("+zero", 0x0000_0000_0000_0000, 0x0000_0000_0000_0000),
        ("-zero", 0x8000_0000_0000_0000, 0x0000_0000_0000_0000),
        ("+min_sub", 0x0000_0000_0000_0001, 0x0000_0000_0000_0000),
        ("-min_sub", 0x8000_0000_0000_0001, 0x0000_0000_0000_0000),
        ("+hi16_below", 0x0000_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("-hi16_below", 0x8000_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("+hi16_edge", 0x0001_0000_0000_0000, 0x0000_0000_0000_0000),
        ("-hi16_edge", 0x8001_0000_0000_0000, 0x0000_0000_0000_0000),
        ("+mid_sub", 0x0008_0000_0000_0000, 0x0000_0000_0000_0000),
        ("-mid_sub", 0x8008_0000_0000_0000, 0x0000_0000_0000_0000),
        ("+max_sub", 0x000f_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("-max_sub", 0x800f_ffff_ffff_ffff, 0x0000_0000_0000_0000),
        ("+min_norm", 0x0010_0000_0000_0000, 0x0010_0000_0000_0000),
        ("-min_norm", 0x8010_0000_0000_0000, 0x8010_0000_0000_0000),
        ("+min_norm_next", 0x0010_0000_0000_0001, 0x0010_0000_0000_0001),
        ("-min_norm_next", 0x8010_0000_0000_0001, 0x8010_0000_0000_0001),
    ];

    let mut session = Session::new("Sheet1").expect("session");
    session.set_formula_cell("B1").expect("formula cell");

    for &(label, in_bits, expected_bits) in cases {
        let input = InputValue::number(f64::from_bits(in_bits))
            .unwrap_or_else(|e| panic!("{label} (0x{in_bits:016x}) should be accepted: {e:?}"));
        let stored_bits = input
            .value()
            .as_number()
            .expect("number value")
            .to_bits();
        assert_eq!(
            stored_bits, expected_bits,
            "{label}: InputValue::number(0x{in_bits:016x}) stored 0x{stored_bits:016x}, expected 0x{expected_bits:016x}"
        );

        let a1 = session.set_input("A1", input).expect("set A1");
        let echoed = session
            .input(a1)
            .expect("input stored")
            .value()
            .as_number()
            .expect("numeric input")
            .to_bits();
        assert_eq!(
            echoed, expected_bits,
            "{label}: Session::input echo was 0x{echoed:016x}, expected 0x{expected_bits:016x}"
        );

        let calc = session.calculate_text("=A1");
        let got = calc
            .result
            .as_ref()
            .and_then(|v| v.as_number())
            .map(f64::to_bits)
            .unwrap_or_else(|| panic!("{label}: =A1 did not yield number: {calc:?}"));
        assert_eq!(
            got, expected_bits,
            "{label}: =A1 yielded 0x{got:016x}, expected 0x{expected_bits:016x}"
        );
    }

    for refused in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            matches!(
                InputValue::number(refused),
                Err(InputError::NumberNotHeld { value }) if value.to_bits() == refused.to_bits()
            ),
            "non-finite {refused} must remain refused"
        );
    }
}
