//! Clear: what `Range.Clear` and the entries of Home's Clear menu take away from the selected cells.
use crate::{CellEdit, HostState};
use calc_value::ReferenceLike;

/// One entry of the Clear menu, or Clear Rules from Selected Cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearWhat {
    /// Contents, formats, notes, links, validation and merges.
    All,
    /// Cell formats, conditional formats and merges.
    Formats,
    /// Notes. A cell with a threaded comment refuses.
    Notes,
    /// Hyperlinks. The cells keep their text and format.
    Links,
    /// Hyperlinks and the format of the cells that had one.
    LinksAndFormats,
    /// Conditional formats.
    ConditionalRules,
}

/// The edits that clear `what` from the areas of `range`, none when there is nothing to clear.
/// The caller has checked the worksheet's protection.
pub fn prepare_clear(host: &HostState, range: &ReferenceLike, what: ClearWhat) -> Result<Vec<CellEdit>, String> {
    use crate::copy_metadata as metadata;
    let areas = range.areas();
    let mut edits = Vec::new();
    if what == ClearWhat::All {
        edits.extend(metadata::prepare_clear_validations(host, range).map_err(|why| why.to_string())?);
    }
    if matches!(what, ClearWhat::All | ClearWhat::Formats | ClearWhat::ConditionalRules) {
        edits.extend(metadata::prepare_clear_conditional_rules(host, range).map_err(|why| why.to_string())?);
    }
    if matches!(what, ClearWhat::All | ClearWhat::Links | ClearWhat::LinksAndFormats) {
        edits.extend(metadata::prepare_clear_links(host, range).map_err(|why| why.to_string())?);
    }
    if matches!(what, ClearWhat::All | ClearWhat::Notes) {
        edits.extend(crate::review::prepare_clear_legacy_notes(host, range)?);
    }
    match what {
        ClearWhat::All | ClearWhat::Formats => {
            // Without a merge there is nothing here for the worksheet's protection to refuse.
            if host.merged_areas(range.sheet()).iter().any(|merge| areas.iter().any(|area| area.intersection(*merge).is_some())) {
                edits.extend(crate::merge::prepare_unmerge(host, areas)?);
            }
            edits.extend(crate::format::prepare_clear_formats(host, areas)?);
        }
        ClearWhat::LinksAndFormats => {
            let linked: Vec<_> = host
                .model()
                .definitions()
                .review_links(range.sheet())
                .iter()
                .flat_map(|link| areas.iter().filter_map(|area| area.intersection(link.area)))
                .collect();
            edits.extend(crate::format::prepare_clear_formats(host, &linked)?);
        }
        ClearWhat::Notes | ClearWhat::Links | ClearWhat::ConditionalRules => {}
    }
    if what == ClearWhat::All {
        edits.extend(areas.iter().map(|&area| CellEdit::Clear { area }));
    }
    Ok(edits)
}
