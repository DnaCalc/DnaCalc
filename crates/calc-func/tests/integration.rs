//! Integration suites for this package.
//! xtask accept selects named cases under acceptance_cases.

#[path = "acceptance.rs"]
mod acceptance_cases;

#[path = "argument_reading.rs"]
mod argument_reading;

#[cfg(not(target_arch = "wasm32"))]
#[path = "declared_services.rs"]
mod declared_services;

#[path = "excel_versions.rs"]
mod excel_versions;

#[path = "f1_engineering.rs"]
mod f1_engineering;

#[path = "f1_math.rs"]
mod f1_math;

#[path = "f1_stats.rs"]
mod f1_stats;

#[path = "f2_dates.rs"]
mod f2_dates;

#[path = "f2_text.rs"]
mod f2_text;

#[path = "f3_arrays.rs"]
mod f3_arrays;

#[path = "f3_financial.rs"]
mod f3_financial;

#[path = "compatibility_policy.rs"]
mod compatibility_policy;

#[path = "import_excel.rs"]
mod import_excel;

#[path = "jnt_inputs.rs"]
mod jnt_inputs;

#[path = "processor.rs"]
mod processor;

#[path = "witnesses.rs"]
mod witnesses;

#[path = "f1_support/x87_cpu.rs"]
mod x87_cpu;

#[path = "regression_overflow_bank.rs"]
mod regression_overflow_bank;
