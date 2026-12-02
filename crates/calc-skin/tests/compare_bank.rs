//! M5 of review-2026-12-02-formula-explorer.md, registered in the divergence bank (dc-a1r06):
//! the Compare verdict is exact. +0 against -0 is not "the same stored double", and a NaN has no
//! ulp distance.

use calc_skin::microscope::{compare, Comparison};

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
fn dc_a1r06__compare_says_zeros_of_opposite_sign_and_nan_honestly() {
    let bits = f64::to_bits;
    assert_eq!(compare(bits(0.0), bits(-0.0), 0), Comparison::EqualZeros);
    assert_eq!(compare(bits(1.5), bits(1.5), 0), Comparison::Equal);
    assert_eq!(compare(bits(f64::NAN), bits(1.0), 5), Comparison::NotComparable);
    assert_eq!(compare(bits(f64::NAN), bits(f64::NAN), 0), Comparison::NotComparable);
    assert_eq!(compare(bits(1.0), bits(1.0 + f64::EPSILON), 0), Comparison::Different { ulps: 1 });
}
