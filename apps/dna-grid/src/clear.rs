//! The Clear menu's commands besides Clear Contents, Clear Rules and Clear in Sort & Filter.

use calc_skin::grid::Sheet;
use calc_skin::ModelChange;
use dna_kit::dialogs::advanced_filter::FilteredLists;
use dna_kit::{Session, ViewCommand, edits};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let edit = |id, label| edits::command(view, session, id, label, &[]);
    vec![
        edit("grid.clear-all", "Clear All"),
        edit("grid.clear-formats", "Clear Formats"),
        edit("grid.clear-notes", "Clear Comments and Notes"),
        edit("grid.clear-hyperlinks", "Clear Hyperlinks"),
        edit("grid.remove-hyperlinks", "Remove Hyperlinks"),
        edit("grid.clear-rules", "Clear Rules from Selected Cells"),
        ViewCommand::new(view, "grid.clear-filter", "Clear Filter", &[], move |invocation| {
            // The rows that Advanced Filter hid on the sheet are shown first.
            let hidden = session.stamp().zip(session.active()).and_then(|(stamp, at)| {
                Some((stamp, session.mounted::<FilteredLists>().take(stamp.workbook, Sheet(at.0, at.1))?))
            });
            let Some((stamp, list)) = hidden else {
                return edits::run(session, "grid.clear-filter", "Clear Filter", &invocation.args);
            };
            let change = ModelChange::AdvancedFilter { list, criteria: None, to: None, unique: false };
            session.submit(edits::batch(stamp, "Clear Filter", change));
            Ok(())
        })
        .when("mode:ready && writable"),
        edit("grid.clear-outline", "Clear Outline"),
        edit("grid.auto-outline", "Auto Outline"),
        edit("grid.clear-sheet-rules", "Clear Rules from Entire Sheet"),
    ]
}
