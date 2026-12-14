use crate::ported::factorial_common::trunc_nonnegative;
use crate::value::WorksheetErrorCode;

/// Worksheet `PERMUT` — bit-exact to 64-bit Excel on `x86_64` (W109 Phase 2,
/// unique surviving candidate over 402 live witnesses, build 20131): the
/// ASCENDING legacy x87 spill-loop product
/// `acc = RN53(RN64(acc · f))` for `f = n-k+1 ..= n` — not a factorial
/// ratio (the former `n!/(n-k)!` staging is 1 ULP off on the catalog witness
/// and overflows spuriously for large `n`).
pub fn permut_kernel(n: f64, k: f64) -> Result<f64, WorksheetErrorCode> {
    use crate::ported::excel_numeric::excel_x87_mul;
    let n = trunc_nonnegative(n)?;
    let k = trunc_nonnegative(k)?;
    // Excel 16.0.20625 (ww29 lx1, dc-j9k.636): n >= 2^31 - 1 is #NUM! for every k, as in COMBIN.
    if k > n || n > crate::ported::combin::COMBIN_MAX_N {
        return Err(WorksheetErrorCode::Num);
    }
    let mut acc = 1.0f64;
    // Every factor is at least 1, so an infinite product stays infinite: stop there (dc-067ka:
    // PERMUT(1444003735.07, 1030961454.54) ran 1.03e9 products, 157 s, to reach #NUM!).
    for f in (n - k + 1)..=n {
        acc = excel_x87_mul(acc, f as f64);
        if !acc.is_finite() {
            break;
        }
    }
    if acc.is_finite() {
        Ok(acc)
    } else {
        Err(WorksheetErrorCode::Num)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // dc-067ka: the product overflows within a few hundred factors and the loop stops there
    // (it ran 1.03e9 x87 products, 157 s in a debug build, for this call).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn permut_past_the_overflow_answers_at_once() {
        assert_eq!(
            permut_kernel(1444003735.073389, 1030961454.5404798),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(permut_kernel(3785239.08, 3166444.76), Err(WorksheetErrorCode::Num));
    }

    fn assert_bits(actual: f64, expected: f64) {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "{actual} vs {expected}"
        );
    }

    /// Excel 16.0.20625 (ww29 lx1, dc-j9k.636): n >= 2147483647 is #NUM! whatever k; 2147483646 and 1e9 compute.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn permut_n_bound_matches_combin() {
        for n in [2_147_483_647.0, 4_294_967_295.0, 1e10, 4503599627370496.0, 2.75e216, 1.26e242] {
            for k in [0.0, 1.0, 2.0, 5.0] {
                assert_eq!(permut_kernel(n, k), Err(WorksheetErrorCode::Num), "{n} {k}");
            }
        }
        assert_eq!(permut_kernel(2_147_483_646.0, 0.0), Ok(1.0));
        assert_eq!(permut_kernel(2_147_483_646.0, 1.0), Ok(2_147_483_646.0));
        assert_eq!(permut_kernel(1e9, 1.0), Ok(1e9));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn permut_kernel_matches_excel_lanes() {
        assert_eq!(permut_kernel(10.0, 3.0), Ok(720.0));
        assert_eq!(permut_kernel(10.9, 3.2), Ok(720.0));
        assert_eq!(permut_kernel(0.0, 0.0), Ok(1.0));
        assert_eq!(permut_kernel(3.0, 4.0), Err(WorksheetErrorCode::Num));
        assert_eq!(permut_kernel(-1.0, 1.0), Err(WorksheetErrorCode::Num));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn permut_exact_publication_controls_remain_exact() {
        assert_bits(permut_kernel(10.0, 3.0).expect("permut(10,3)"), 720.0_f64);
        assert_bits(permut_kernel(9.0, 2.0).expect("permut(9,2)"), 72.0_f64);
    }

    /// W109 PERMUT identification pin — live Excel 16.0 build 20131. The
    /// former catalog witness PERMUT(61,20) was 1 ULP off under the factorial
    /// ratio; the ascending spill-loop product matches Excel's bits.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn permut_matches_live_excel_pinned_witnesses() {
        assert_eq!(
            permut_kernel(61.0, 20.0).unwrap().to_bits(),
            0x470760c0a63908aa
        );
        assert_eq!(
            permut_kernel(500.0, 1.0).unwrap().to_bits(),
            500.0f64.to_bits()
        );
    }
}
