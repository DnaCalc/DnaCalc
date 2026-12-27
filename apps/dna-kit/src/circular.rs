//! Error Checking > Circular References: the cell that the workbook reports for a circular reference, and going to it.

use crate::{Session, ViewCommand};
use calc_skin::address::quoted_sheet;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{StyleChoice, StyleChoices};
use dna_skin_runtime::commands::Args;
use serde_json::json;

pub(crate) const GO: &str = "classic.circular-reference";

/// The menu's entry for the reported cell: its address, with the name of a sheet that is not the active one.
pub(crate) fn choices(session: Session, at: Option<Key>) -> StyleChoices {
    let entry = at.and_then(|at| {
        let sheet = session.summary()?.sheets.into_iter().find(|sheet| sheet.sheet == Sheet(at.0, at.1))?.name;
        let cell = crate::dialogs::absolute_area(Area(at, at));
        let name = format!("{}!{cell}", quoted_sheet(&sheet));
        let here = session.active().is_some_and(|active| (active.0, active.1) == (at.0, at.1));
        Some(StyleChoice { label: if here { cell } else { name.clone() }, name, heading: String::new(), samples: Vec::new(), picture: None })
    });
    StyleChoices { chosen: None, styles: entry.into_iter().collect() }
}

pub(crate) fn command(view: &crate::view::Scope, session: Session) -> ViewCommand {
    ViewCommand::new(view, GO, "Circular References", &[], move |invocation| {
        let address = invocation.args.as_str().filter(|address| !address.is_empty()).ok_or("The workbook has no circular references.")?;
        session.go_to(address.to_owned());
        Ok(())
    })
    .when("block:grid && mode:ready")
    .args(Args::Schema(json!({ "type": "string" })))
}
