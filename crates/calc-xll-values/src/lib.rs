//! The meaning of the Excel C API's values and callbacks, apart from how an operand is laid out in memory:
//! the published numbers, registration type strings and the conversions both add-in hosts apply. The native
//! host (`calc-xll-host`) and the page's host (`calc-xll-page`) use the same ones.

mod commands;
mod function_info;
mod information;
mod nowhere;
mod numbers;
mod registration;
mod ribbon;
mod signature;
mod toolbars;
mod values;
mod workbook;

pub use commands::command_name;
pub use function_info::{
    FUNCTION_INFO_NAMESPACE, ToldDescriptions, function_info, function_info_file, function_info_rows, is_registration_info,
};
pub use information::{INFORMATION, information, is_information, too_many_arguments};
pub use nowhere::{is_address, leads_nowhere, may_lead_nowhere};
pub use numbers::*;
pub use registration::{RegistrationDocs, registration_docs};
pub use ribbon::{AddinRibbon, RibbonText, is_menu_function};
pub use signature::{XllSignature, XllType};
pub use toolbars::*;
pub use values::*;
pub use workbook::{AddinNames, MacroWorkbook, OwnNames, no_panes};
