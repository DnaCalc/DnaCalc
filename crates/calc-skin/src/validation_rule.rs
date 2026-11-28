//! Data Validation: every setting of Excel's three-tab dialog for one rule.

use serde::{Deserialize, Serialize};

/// The Settings tab's Allow box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationAllow {
    AnyValue,
    WholeNumber,
    Decimal,
    List,
    Date,
    Time,
    TextLength,
    Custom,
}

/// The Settings tab's Data box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationOperator {
    Between,
    NotBetween,
    EqualTo,
    NotEqualTo,
    GreaterThan,
    LessThan,
    GreaterThanOrEqualTo,
    LessThanOrEqualTo,
}

impl ValidationOperator {
    /// Whether the operator takes a minimum and a maximum.
    pub fn takes_two(self) -> bool {
        matches!(self, Self::Between | Self::NotBetween)
    }
}

/// The Error Alert tab's Style box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationAlert {
    Stop,
    Warning,
    Information,
}

/// One data validation rule as the dialog holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationRule {
    pub allow: ValidationAllow,
    pub operator: ValidationOperator,
    /// Minimum, Value, Start date, Start time, Length, Source or Formula, as its box holds it: a
    /// number, a list written `Red,Green`, or a formula with its equals sign.
    pub first: String,
    /// Maximum, End date or End time, for the two operators that take one.
    pub second: String,
    pub ignore_blank: bool,
    pub in_cell_dropdown: bool,
    pub show_input_message: bool,
    pub input_title: String,
    pub input_message: String,
    pub show_error_alert: bool,
    pub error_style: ValidationAlert,
    pub error_title: String,
    pub error_message: String,
}

impl Default for ValidationRule {
    /// What the dialog shows over cells with no rule.
    fn default() -> Self {
        Self {
            allow: ValidationAllow::AnyValue,
            operator: ValidationOperator::Between,
            first: String::new(),
            second: String::new(),
            ignore_blank: true,
            in_cell_dropdown: true,
            show_input_message: true,
            input_title: String::new(),
            input_message: String::new(),
            show_error_alert: true,
            error_style: ValidationAlert::Stop,
            error_title: String::new(),
            error_message: String::new(),
        }
    }
}
