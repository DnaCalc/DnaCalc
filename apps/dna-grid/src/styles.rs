//! The commands of the Format as Table and Cell Styles galleries.

use calc_skin::grid::Area;
use dna_kit::commands::Args;
use dna_kit::dialogs::create_table;
use dna_kit::{Live, Session, ViewCommand, edits};
use serde_json::json;

use super::containing_table;

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let name = || Args::Schema(json!({ "type": "string", "minLength": 1 }));
    vec![
        // On a table its style changes. Elsewhere Excel asks for the range of a new table first.
        ViewCommand::new(view, "grid.table-style", "Format as Table", &[], move |invocation| {
            let on_table = match (session.active(), session.worksheet_geometry()) {
                (Some(at), Live::Ready(geometry)) => containing_table(Area(at, at), &geometry.body).is_some(),
                _ => true,
            };
            match invocation.args.as_str() {
                Some(style) if !on_table => create_table::open_with(session, style.to_owned()),
                _ => edits::run(session, "grid.table-style", "Format as Table", &invocation.args),
            }
        })
        .when("mode:ready && writable")
        .args(name()),
        edits::command(view, session, "grid.cell-style", "Cell Styles", &[]).args(name()),
    ]
}
