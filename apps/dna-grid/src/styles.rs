//! The commands of the Format as Table and Cell Styles galleries.

use calc_skin::ModelChange;
use calc_skin::grid::Area;
use dna_kit::commands::Args;
use dna_kit::dialogs::create_table;
use dna_kit::{Live, Session, ViewCommand};
use serde_json::json;

use super::{containing_table, model_batch, selected_areas};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let name = || Args::Schema(json!({ "type": "string", "minLength": 1 }));
    vec![
        // On a table its style changes. Elsewhere Excel asks for the range of a new table first.
        ViewCommand::new(view, "grid.table-style", "Format as Table", &[], move |invocation| {
            let style = invocation.args.as_str().ok_or("Choose one of the list.")?.to_owned();
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select worksheet cells to format.")?;
            let Live::Ready(geometry) = session.worksheet_geometry() else {
                return Err("The worksheet is still loading.".into());
            };
            if containing_table(Area(at, at), &geometry.body).is_some() {
                session.submit(model_batch(stamp, "Table Style", ModelChange::StyleTable { at, style }));
                return Ok(());
            }
            create_table::open_with(session, style)
        })
        .when("mode:ready && writable")
        .args(name()),
        ViewCommand::new(view, "grid.cell-style", "Cell Styles", &[], move |invocation| {
            let style = invocation.args.as_str().ok_or("Choose one of the list.")?.to_owned();
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells to format.")?;
            session.submit(model_batch(stamp, "Cell Style", ModelChange::ApplyCellStyle { areas, style }));
            Ok(())
        })
        .when("mode:ready && writable")
        .args(name()),
    ]
}
