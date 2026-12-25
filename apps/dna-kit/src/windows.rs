//! View > Switch Windows: the open workbooks, and showing one of them in this window.

use crate::{Session, ViewCommand};
use calc_skin::{Operation, OpenWorkbooks, StyleChoice, StyleChoices, WorkbookId};
use dna_skin_runtime::commands::Args;
use serde_json::json;

pub(crate) const SWITCH: &str = "shell.switch-window";

/// The menu's entries as Excel numbers them, with the workbook on show marked. An entry's name is the workbook's identity.
pub(crate) fn choices(open: &OpenWorkbooks) -> StyleChoices {
    let styles = open.workbooks.iter().enumerate().map(|(place, book)| StyleChoice {
        name: book.workbook.0.to_string(),
        label: format!("{} {}", place + 1, book.name),
        heading: String::new(),
        samples: Vec::new(),
    });
    StyleChoices { chosen: Some(open.shown.0.to_string()), styles: styles.collect() }
}

pub(crate) fn command(view: &crate::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, SWITCH, "Switch Windows", &[], move |invocation| {
        let id = invocation.args.as_str().and_then(|id| id.parse().ok()).ok_or("Choose an open workbook.")?;
        session.operate(Operation::SwitchWorkbook { to: WorkbookId(id) }, None);
        Ok(())
    })
    .when("block:grid && mode:ready")
    .args(Args::Schema(json!({ "type": "string" })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::OpenWorkbook;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_o1yy3__the_open_workbooks_are_numbered_and_the_one_on_show_is_marked() {
        let book = |id, name: &str| OpenWorkbook { workbook: WorkbookId(id), name: name.into(), unsaved: false };
        let shown = choices(&OpenWorkbooks { workbooks: vec![book(7, "Sales.xlsm"), book(9, "Book1")], shown: WorkbookId(9) });
        let labels: Vec<_> = shown.styles.iter().map(|entry| (entry.name.as_str(), entry.label.as_str())).collect();
        assert_eq!(labels, [("7", "1 Sales.xlsm"), ("9", "2 Book1")]);
        assert_eq!(shown.chosen.as_deref(), Some("9"));
    }
}
