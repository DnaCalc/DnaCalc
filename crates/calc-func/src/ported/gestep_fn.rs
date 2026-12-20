use crate::ported::real_policy::value_order;
use crate::value::WorksheetErrorCode;

pub fn gestep_kernel(number: f64, step: f64) -> Result<f64, WorksheetErrorCode> {
    Ok(if value_order(number, step).is_ge() { 1.0 } else { 0.0 })
}
