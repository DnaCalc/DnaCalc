//! The Clear menu's commands besides Clear Contents, Clear Rules and Clear in Sort & Filter.

use calc_skin::grid::Sheet;
use calc_skin::{ClearWhat, ModelChange, SourceRef};
use dna_kit::dialogs::advanced_filter::FilteredLists;
use dna_kit::{Session, ViewCommand};

use super::{edit_command, model_batch, selected_areas};

pub(super) fn commands(view: &(impl dna_kit::view::Scoped + ?Sized), session: Session) -> Vec<ViewCommand> {
    let clear = |id, label: &'static str, what| {
        ViewCommand::new(view, id, label, &[], move |_| {
            let areas = selected_areas(session);
            let stamp = session.stamp().filter(|_| !areas.is_empty()).ok_or("Select worksheet cells to clear.")?;
            session.submit(model_batch(stamp, label, ModelChange::Clear { areas, what }));
            Ok(())
        })
        .when("mode:ready && writable")
    };
    vec![
        edit_command(view, session, "grid.clear-all", "Clear All", &[]),
        edit_command(view, session, "grid.clear-formats", "Clear Formats", &[]),
        clear("grid.clear-notes", "Clear Comments and Notes", ClearWhat::Notes),
        clear("grid.clear-hyperlinks", "Clear Hyperlinks", ClearWhat::Links),
        clear("grid.remove-hyperlinks", "Remove Hyperlinks", ClearWhat::LinksAndFormats),
        edit_command(view, session, "grid.clear-rules", "Clear Rules from Selected Cells", &[]),
        ViewCommand::new(view, "grid.clear-filter", "Clear Filter", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Select a worksheet cell.")?;
            // The rows that Advanced Filter hid on the sheet are shown first.
            let change = match session.mounted::<FilteredLists>().take(stamp.workbook, Sheet(at.0, at.1)) {
                Some(list) => ModelChange::AdvancedFilter { list, criteria: None, to: None, unique: false },
                None => ModelChange::ClearFilter { at },
            };
            session.submit(model_batch(stamp, "Clear Filter", change));
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.clear-outline", "Clear Outline", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Open a worksheet first.")?;
            session.submit(model_batch(stamp, "Clear Outline", ModelChange::ClearOutline { sheet: Sheet(at.0, at.1) }));
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.auto-outline", "Auto Outline", &[], move |_| {
            let selection = session.selection().ok_or("Open a worksheet first.")?;
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Open a worksheet first.")?;
            // One cell stands for the whole worksheet.
            let area = match &selection.target {
                SourceRef::Cells { areas, .. } => areas.first().copied().filter(|area| area.0 != area.1),
                _ => None,
            };
            session.submit(model_batch(stamp, "Auto Outline", ModelChange::AutoOutline { sheet: Sheet(at.0, at.1), area }));
            Ok(())
        })
        .when("mode:ready && writable"),
        ViewCommand::new(view, "grid.clear-sheet-rules", "Clear Rules from Entire Sheet", &[], move |_| {
            let (stamp, at) = session.stamp().zip(session.active()).ok_or("Open a worksheet first.")?;
            // Keeping none of the rules removes them all.
            let change = ModelChange::ArrangeConditionalRules { sheet: Sheet(at.0, at.1), order: Vec::new() };
            session.submit(model_batch(stamp, "Clear Rules from Entire Sheet", change));
            Ok(())
        })
        .when("mode:ready && writable"),
    ]
}
