//! One case of a function with DNA Calc's own answer, made the direct way without a sheet.

use super::rng::parse_hex_bits;
use calc_func::trace::{RouteTrace, with_trace};
use calc_verdict::WitnessInvocation;
use serde_json::Value;

/// One generated & locally predicted fuzz case.
#[derive(Clone, Debug)]
pub struct FuzzCase {
    pub id: String,
    pub region: String,
    pub round: usize,
    pub args: Vec<Value>,
    pub prediction: String,
    pub trace: RouteTrace,
    #[allow(dead_code)]
    pub outcome_class: String,
}

pub use crate::witness::witness_call::touchstone_bulk_context;

pub(super) fn touchstone_separators(env: &Value) -> Option<(&str, &str)> {
    // Excel's own report (Application.International) first: on en-ZA Windows names U+00A0 as the
    // group separator, and Excel writes and reads U+0020.
    let named = |international: &str, name: &str| {
        env.pointer(&format!("/international/{international}"))
            .and_then(Value::as_str)
            .filter(|separator| !separator.is_empty())
            .or_else(|| env.get(name)?.as_str())
    };
    Some((
        named("xlDecimalSeparator", "decimal_separator")?,
        named("xlThousandsSeparator", "thousands_separator")?,
    ))
}

/// Classify a witness-encoded result string into a coarse outcome class.
pub fn classify_outcome(encoded: &str) -> String {
    if let Some(rest) = encoded.strip_prefix("error:") {
        return format!("err:{rest}");
    }
    if let Some(rest) = encoded.strip_prefix("fault:") {
        return format!("fault:{rest}");
    }
    if encoded.starts_with("logical:") {
        return "logical".to_owned();
    }
    if encoded.starts_with("text:") {
        return "text".to_owned();
    }
    if encoded.starts_with("array:") {
        return "array".to_owned();
    }
    if let Some(bits) = parse_hex_bits(&Value::String(encoded.to_owned())) {
        let v = f64::from_bits(bits);
        if v == 0.0 {
            return "num:zero".to_owned();
        }
        let abs = v.abs();
        if abs < f64::MIN_POSITIVE {
            return "num:subnormal".to_owned();
        }
        if abs >= 549_755_813_888.0 {
            return "num:huge_r3".to_owned();
        }
        if abs >= 536_870_912.0 {
            return "num:huge_r2".to_owned();
        }
        if abs < 1e-6 {
            return if v < 0.0 { "num:tiny_neg" } else { "num:tiny_pos" }.to_owned();
        }
        return if v < 0.0 { "num:neg" } else { "num:pos" }.to_owned();
    }
    "other".to_owned()
}

/// Evaluate one case through the shared `witness` invocation route with branch tracing enabled.
pub fn evaluate_traced(
    function: &str,
    args: &[Value],
    context: &WitnessInvocation,
) -> (String, RouteTrace, String) {
    // A WEEKNUM that reads the week start is asked in a request of such calls alone
    // (oracle::request_groups), where no earlier WEEKNUM left one (dc-snm7w).
    let fresh_week;
    let context = if crate::witness::reads_week_start(function, args) && context.week_start.is_none() {
        fresh_week = WitnessInvocation {
            week_start: Some("none".to_owned()),
            ..context.clone()
        };
        &fresh_week
    } else {
        context
    };
    let (prediction, trace) = with_trace(|| {
        crate::witness::calculate_with_context(function, args, None, Some(context), true)
    });
    let outcome_class = classify_outcome(&prediction);
    (prediction, trace, outcome_class)
}
