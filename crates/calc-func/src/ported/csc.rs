use crate::ported::real_policy::ExcelRealPolicy;
use crate::value::WorksheetErrorCode;

pub fn csc_kernel(n: f64) -> Result<f64, WorksheetErrorCode> {
    ExcelRealPolicy::CIRCULAR_TRIG.check_arg(n)?;
    // W109 G4-01: CSC = RN53(RN64(1/SIN)) over the published SIN chain.
    let sin = crate::ported::excel_numeric::excel_sin(n);
    // A sine below the normal range divides as zero (NUM.SUBNORMAL.DIVISOR; sweep280, Excel
    // 16.0.20625: CSC and IMCSC of 2^-1023 computed in a cell are #DIV/0! and #NUM!).
    if sin.abs() < f64::MIN_POSITIVE {
        return Err(WorksheetErrorCode::Div0);
    }
    Ok(crate::ported::excel_numeric::excel_x87_recip(sin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn csc_kernel_zero_is_div0() {
        assert_eq!(csc_kernel(0.0), Err(WorksheetErrorCode::Div0));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn csc_matches_live_excel_recip_sin_pins() {
        // Excel 16.0 build 20326, Windows x64, AMD Ryzen 7 4800H.
        use crate::ported::excel_numeric::x87_cpu::AMD_RYZEN_7_4800H;
        if !AMD_RYZEN_7_4800H.compares_on_active_backend() {
            return;
        }
        assert_eq!(csc_kernel(0.5).unwrap().to_bits(), 0x4000afc773ab69dc);
        assert_eq!(csc_kernel(1.0).unwrap().to_bits(), 0x3ff303aa9620b224);
        assert_eq!(csc_kernel(-0.5).unwrap().to_bits(), 0xc000afc773ab69dc);
    }
}
