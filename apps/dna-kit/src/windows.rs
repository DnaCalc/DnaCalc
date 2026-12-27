//! View > Switch Windows: the open workbooks, and showing one of them in this window.

use crate::{Session, ViewCommand};
use calc_skin::{Operation, OpenWorkbooks, StyleChoice, StyleChoices, WorkbookId};
use calc_skin::query::OpenWorkbooksOf;
use dna_skin_runtime::{client::Watch, commands::Args};
use leptos::prelude::{GetValue, SetValue, StoredValue};
use serde_json::json;

pub(crate) const SWITCH: &str = "shell.switch-window";

/// The open workbooks, as the parts of the page that are always there follow them: one watch for them all.
pub(crate) fn followed(session: Session) -> Watch<OpenWorkbooksOf> {
    #[derive(Clone, Copy, Default)]
    struct Followed(StoredValue<Option<Watch<OpenWorkbooksOf>>>);
    let held = session.local::<Followed>().0;
    held.get_value().unwrap_or_else(|| {
        let watch = session.watch(OpenWorkbooksOf {});
        held.set_value(Some(watch));
        watch
    })
}

/// The menu's entries as Excel numbers them, with the workbook on show marked. An entry's name is the workbook's identity.
pub(crate) fn choices(open: &OpenWorkbooks) -> StyleChoices {
    let styles = open.workbooks.iter().enumerate().map(|(place, book)| StyleChoice {
        name: book.workbook.0.to_string(),
        label: format!("{} {}", place + 1, book.name),
        heading: String::new(),
        samples: Vec::new(),
        picture: None,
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

/// Whether closing the page would lose changes in one of several open workbooks, because the recovery journal has none of
/// them: a macro made or changed it.
fn closing_loses(open: &OpenWorkbooks, covered: impl Fn(WorkbookId) -> bool) -> bool {
    open.workbooks.len() > 1 && open.workbooks.iter().any(|book| book.unsaved && !covered(book.workbook))
}

/// The browser asks before it closes the page while [`closing_loses`] changes. The browser words the question itself.
#[cfg(target_arch = "wasm32")]
pub fn ask_before_closing(session: Session) -> Result<(), leptos::wasm_bindgen::JsValue> {
    use leptos::{wasm_bindgen::{JsCast, closure::Closure}, web_sys};
    let watch = followed(session);
    let asked = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
        if let crate::Live::Ready(open) = leptos::prelude::untrack(|| session.read(watch))
            && closing_loses(&open.body, |workbook| session.journal_covers(workbook))
        {
            event.prevent_default();
        }
    });
    let window = web_sys::window().ok_or("No browser window")?;
    window.add_event_listener_with_callback("beforeunload", asked.as_ref().unchecked_ref())?;
    asked.forget();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::OpenWorkbook;

    fn book(id: u64, name: &str, unsaved: bool) -> OpenWorkbook {
        OpenWorkbook { workbook: WorkbookId(id), name: name.into(), unsaved }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_o1yy3__the_open_workbooks_are_numbered_and_the_one_on_show_is_marked() {
        let shown = choices(&OpenWorkbooks { workbooks: vec![book(7, "Sales.xlsm", false), book(9, "Book1", false)], shown: WorkbookId(9) });
        let labels: Vec<_> = shown.styles.iter().map(|entry| (entry.name.as_str(), entry.label.as_str())).collect();
        assert_eq!(labels, [("7", "1 Sales.xlsm"), ("9", "2 Book1")]);
        assert_eq!(shown.chosen.as_deref(), Some("9"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_o1yy3__closing_the_page_asks_when_one_of_several_workbooks_has_changes() {
        let lost = |unsaved: &[bool]| closing_loses(&OpenWorkbooks {
            workbooks: (0..).zip(unsaved).map(|(id, unsaved)| book(id, "Book1", *unsaved)).collect(),
            shown: WorkbookId(0),
        }, |workbook| workbook == WorkbookId(2));
        assert_eq!([lost(&[true]), lost(&[false, false]), lost(&[true, false]), lost(&[false, true]), lost(&[false, false, true])], [false, false, true, true, false]);
    }
}
