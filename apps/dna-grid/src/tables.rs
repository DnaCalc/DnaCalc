//! The commands of Home's Insert, Delete and Clear Rules menus that are about the table under the selection.

use calc_skin::grid::Area;
use calc_skin::{ClearWhat, ModelChange, TableShift};
use dna_kit::commands::StateBinding;
use dna_kit::{Live, Session, ViewCommand};

use super::{containing_table, model_batch, selected_areas};

const SHIFTS: [(&str, &str, TableShift); 6] = [
    ("grid.insert-table-rows", "Insert Table Rows Above", TableShift::RowsAbove),
    ("grid.insert-table-row-below", "Insert Table Row Below", TableShift::RowBelow),
    ("grid.insert-table-columns", "Insert Table Columns to the Left", TableShift::ColumnsLeft),
    ("grid.insert-table-column-right", "Insert Table Columns to the Right", TableShift::ColumnRight),
    ("grid.delete-table-rows", "Delete Table Rows", TableShift::DeleteRows),
    ("grid.delete-table-columns", "Delete Table Columns", TableShift::DeleteColumns),
];

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let mut commands: Vec<ViewCommand> = SHIFTS.into_iter().map(|(id, label, shift)| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let areas = selected_areas(session);
            let [selected] = areas[..] else { return Err("Select one range of a table.".into()) };
            let stamp = session.stamp().ok_or("Select cells of a table.")?;
            session.submit(model_batch(stamp, label, ModelChange::ShiftTable { selected, shift }));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Table(Some(shift)))
    }).collect();
    commands.push(
        ViewCommand::new(view, "grid.clear-table-rules", "Clear Rules from This Table", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select a cell of a table.")?;
            let Live::Ready(geometry) = session.worksheet_geometry() else {
                return Err("The worksheet is still loading.".into());
            };
            let (whole, _) = *containing_table(Area(at, at), &geometry.body).ok_or("Select a cell of a table.")?;
            let change = ModelChange::Clear { areas: vec![whole], what: ClearWhat::ConditionalRules };
            session.submit(model_batch(stamp, "Clear Rules from This Table", change));
            Ok(())
        })
        .when("mode:ready && writable")
        .state(StateBinding::Table(None)),
    );
    commands
}
