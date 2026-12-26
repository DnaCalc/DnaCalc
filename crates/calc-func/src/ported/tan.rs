use crate::value::WorksheetErrorCode;

/// W109 G4-01: the TAN π/2-quadrant chain (see `excel_numeric::excel_tan`).
pub fn tan_kernel(n: f64) -> f64 {
    crate::ported::excel_numeric::excel_tan(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tan_kernel_gives_the_nearest_number() {
        // tan(1) = 1.557407724654902230506..., rounded. Not `f64::tan`: a Mac's own is one ULP below it.
        assert_eq!(tan_kernel(1.0).to_bits(), 0x3ff8_eb24_5cbe_e3a6);
    }
}
