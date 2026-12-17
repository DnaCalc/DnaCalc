//! Numeric kernels ported from OxFunc (crates/oxfunc_core/src, functions/ and excel_numeric/), with
//! the OxFunc surface layer (argument preparation, references, lifting) removed: the catalogue's
//! family fragments read and coerce the arguments and call these kernels.

#![allow(
    dead_code,
    unused_imports,
    unused_variables,
    unreachable_patterns,
    private_interfaces,
    clippy::all
)]

pub(crate) mod a1_refs;
pub(crate) mod acos;
pub(crate) mod acosh;
pub(crate) mod acot;
pub(crate) mod acoth;
pub(crate) mod address;
pub(crate) mod address_name_classes;
pub(crate) mod arabic_fn;
pub(crate) mod asin;
pub(crate) mod asinh;
pub(crate) mod atan;
pub(crate) mod atan2;
pub(crate) mod atanh;
pub(crate) mod base_fn;
pub(crate) mod bessel;
mod bessel_rational;
pub(crate) mod beta_gamma_stats_family;
pub(crate) mod bit_common;
pub(crate) mod bitand_fn;
pub(crate) mod bitlshift_fn;
pub(crate) mod bitor_fn;
pub(crate) mod bitrshift_fn;
pub(crate) mod bitxor_fn;
pub(crate) mod ceiling_floor_family;
pub(crate) mod chi_f_t_family;
pub(crate) mod combin;
pub(crate) mod combina;
pub(crate) mod combinatorics_common;
pub(crate) mod complex_family;
pub(crate) mod confidence_test_family;
pub(crate) mod cos;
pub(crate) mod cosh;
pub(crate) mod cot;
pub(crate) mod coth;
pub(crate) mod csc;
pub(crate) mod csch;
pub(crate) mod date_kernels;
pub(crate) mod decimal_fn;
pub(crate) mod degrees;
pub(crate) mod delta_fn;
pub(crate) mod engineering_radix_family;
pub(crate) mod excel_numeric;
pub(crate) mod excel_numeric_compare;
pub(crate) mod exp_fn;
pub(crate) mod fact;
pub(crate) mod factdouble;
pub(crate) mod factorial_common;
pub(crate) mod fisher_fn;
pub(crate) mod fisherinv_fn;
pub(crate) mod gauss_fn;
pub(crate) mod gcd_fn;
pub(crate) mod gcd_lcm_common;
pub(crate) mod gestep_fn;
pub(crate) mod lcm_fn;
pub(crate) mod ln_fn;
pub(crate) mod log10_fn;
pub(crate) mod log_fn;
pub(crate) mod lookup_prob_frequency_family;
pub(crate) mod matrix_family;
pub(crate) mod misc_conversion_family;
pub(crate) mod moment_stats_family;
pub(crate) mod multinomial;
pub(crate) mod normal_dist_common;
pub(crate) mod normal_log_family;
pub(crate) mod paired_stats_common;
pub(crate) mod percentile_common;
pub(crate) mod percentrank_common;
pub(crate) mod permut_fn;
pub(crate) mod permutationa_fn;
pub(crate) mod phi_fn;
pub(crate) mod power_fn;
pub(crate) mod radians;
pub(crate) mod rank_common;
pub(crate) mod real_policy;
pub(crate) mod regex;
pub(crate) mod regression_forecast_family;
pub(crate) mod roman_fn;
pub(crate) mod sec;
pub(crate) mod sech;
pub(crate) mod sin;
pub(crate) mod sinh;
pub(crate) mod special_dist_family;
pub(crate) mod special_math_common;
pub(crate) mod sqrt_fn;
pub(crate) mod sqrtpi;
pub(crate) mod standardize_fn;
pub(crate) mod avedev_fn;
pub(crate) mod statistical_tests_family;
pub(crate) mod subtotal_aggregate_family;
pub(crate) mod sumproduct_family;
pub(crate) mod tan;
pub(crate) mod tanh;
pub(crate) mod text_kernels;
pub(crate) mod text_more;
pub(crate) mod variance_common;
// F3 (dc-728): the financial kernels.
pub(crate) mod amor_depreciation_family;
pub(crate) mod bond_core_family;
pub(crate) mod cashflow_rate_family;
pub(crate) mod coupon_family;
pub(crate) mod cumulative_finance_family;
pub(crate) mod day_count_common;
pub(crate) mod depreciation_family;
pub(crate) mod discount_bill_yearfrac_family;
pub(crate) mod discrete_dist;
pub(crate) mod dollar_fraction_family;
pub(crate) mod double_double;
pub(crate) mod dynamic_array_reshape_family;
pub(crate) mod financial_time_value_family;
pub(crate) mod odd_bond_family;
