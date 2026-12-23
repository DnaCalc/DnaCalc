//! Workbooks with step scripts: a workbook, then edits, one at a time.
//!
//! [`scenario`] replays the committed cases and compares every state with Excel's reading of it. [`fuzz`] makes
//! new ones in the same form, checks them by properties that need no Excel, and shrinks what fails.

#[cfg(target_arch = "wasm32")]
compile_error!("workbook-cases is native-only: it reads files and starts processes");

pub mod fuzz;
pub mod readers;
pub mod scenario;
