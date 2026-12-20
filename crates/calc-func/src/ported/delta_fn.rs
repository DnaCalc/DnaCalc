use crate::ported::real_policy::value_order;
use crate::value::WorksheetErrorCode;

pub fn delta_kernel(lhs: f64, rhs: f64) -> Result<f64, WorksheetErrorCode> {
    Ok(if value_order(lhs, rhs).is_eq() { 1.0 } else { 0.0 })
}
