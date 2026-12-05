use crate::value::WorksheetErrorCode;

pub fn acosh_kernel(n: f64) -> Result<f64, WorksheetErrorCode> {
    if n < 1.0 {
        return Err(WorksheetErrorCode::Num);
    }
    // Inverse-problem identity, live Excel 16.0 b20228 Range.Value2:
    // ACOSH(x) == LN(x+SQRT(x*x-1)) on 29/29 including 1, 1+1ulp, and
    // large finite x. SQRT((x-1)*(x+1)) is not the graph (18/24).
    // When x*x overflows, Excel publishes #NUM! (ACOSH(1e200)), the same
    // intermediate overflow ASINH uses.
    if !(n * n).is_finite() {
        return Err(WorksheetErrorCode::Num);
    }
    // Each step is an x87 operation stored to binary64, the root included, as in ASINH (15 of 15
    // separating rows, Excel 16.0.20625).
    use crate::ported::excel_numeric::{excel_sqrt_staged, excel_x87_add, excel_x87_mul, excel_x87_sub};
    let radicand = excel_x87_sub(excel_x87_mul(n, n), 1.0);
    Ok(crate::ported::excel_numeric::excel_log(excel_x87_add(n, excel_sqrt_staged(radicand))))
}

#[cfg(test)]
mod tests {

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_90qmz_acosh_is_stored_x87_like_asinh() {
        // Excel 16.0.20625.20142 (Touchstone, 2026-12-05): rows where LN(x + SQRT(x*x - 1)) in
        // binary64 and with each step an x87 operation stored (the root included) differ.
        let rows: [(u64, u64); 8] = [
            (0x40c0b972dd605905, 0x40237f268f7b63a5),
            (0x3ff89768d40a4068, 0x3fefd539800596c6),
            (0x40657c95ac88d1b2, 0x40175c2c3b98cfea),
            (0x40a400bd59dae4f5, 0x402115050c1b9047),
            (0x3ff35c4e72fb11f0, 0x3fe464adb34a57d9),
            (0x3ffaba0212ce1dac, 0x3ff19f66e086d06a),
            (0x4003c6eec846792b, 0x3ff8df76af82a00d),
            (0x4086c61bbdb6bfee, 0x401d2352edb11142),
        ];
        for (x, expected) in rows {
            let x = f64::from_bits(x);
            assert_eq!(super::acosh_kernel(x).unwrap().to_bits(), expected, "ACOSH({x})");
        }
    }
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn acosh_kernel_rejects_values_below_one() {
        assert_eq!(acosh_kernel(0.5), Err(WorksheetErrorCode::Num));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn acosh_just_above_one_is_nonzero_matching_excel() {
        // BUG-FUNC-027 C5: the "Excel collapses to 0" near-1 witness was a
        // formula-literal artifact (the parser rounded 1+1e-15 down to 1.0).
        // Range.Value2 on Excel 16.0 b20228 publishes the LN identity at
        // 1+1ulp (0x3e56a09e67ffffff) and at 1+1e-15 (0x3e694c5839fffffe).
        let one_ulp = f64::from_bits(0x3ff0000000000001);
        assert_eq!(acosh_kernel(one_ulp).unwrap().to_bits(), 0x3e56a09e67ffffff);
        let y = acosh_kernel(1.0 + 1e-15).expect("non-zero just above 1");
        assert_eq!(y.to_bits(), 0x3e694c5839fffffe);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn acosh_follows_worksheet_ln_identity() {
        for x in [1.0, 1.0 + f64::EPSILON, 1.1, 2.0, 10.0, 1e6, 1e150] {
            let got = acosh_kernel(x).unwrap();
            let expect = crate::ported::excel_numeric::excel_log(x + (x * x - 1.0).sqrt());
            assert_eq!(got.to_bits(), expect.to_bits(), "x={x}");
        }
        assert_eq!(acosh_kernel(1e200), Err(WorksheetErrorCode::Num));
    }
}
