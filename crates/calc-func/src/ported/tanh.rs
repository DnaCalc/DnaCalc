use crate::ported::excel_numeric::{excel_expm1_spilled, excel_x87_add, excel_x87_div, excel_x87_sub};

pub fn tanh_kernel(n: f64) -> f64 {
    // For small arguments the denominator uses the same stored expm1 pair as SINH
    // (Excel 16.0.20625, dc-j9k.79). The public COSH uses an EXP pair instead.
    if n.abs() < 1.0 {
        let (up, down) = (excel_expm1_spilled(n), excel_expm1_spilled(-n));
        let cosh = excel_x87_add(excel_x87_add(up, down), 2.0) / 2.0;
        return excel_x87_div(excel_x87_sub(up, down) / 2.0, cosh);
    }
    excel_x87_div(crate::ported::sinh::sinh_kernel(n), crate::ported::cosh::cosh_kernel(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tanh_matches_live_excel_sinh_cosh_pins() {
        // Live Excel 16.0 b20326: TANH(x)=SINH(x)/COSH(x) 8/8.
        assert_eq!(tanh_kernel(0.5).to_bits(), 0x3fdd9353d7568af4);
        assert_eq!(tanh_kernel(1.0).to_bits(), 0x3fe85efab514f394);
        assert_eq!(tanh_kernel(-0.5).to_bits(), 0xbfdd9353d7568af4);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn tanh_kernel_matches_std() {
        assert_eq!(tanh_kernel(1.0), 1.0f64.tanh());
    }
}
