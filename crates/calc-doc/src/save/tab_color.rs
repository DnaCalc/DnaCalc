//! Saving the color of a sheet's tab.
use super::{SaveRefusal, sheets::is_chart_sheet_part};
use crate::load::LoadedSheet;
use crate::xml::XmlPart;
use calc_doc_model::StyleColor;

/// Whether a save can write the tab color of `sheet`. A chart sheet and a dialog sheet can take one: only
/// their `sheetPr` changes. A macro sheet's part and a sheet without a part are not written.
pub(crate) fn check(sheet: &LoadedSheet) -> Result<(), SaveRefusal> {
    let part = || sheet.part().name().to_owned();
    if sheet.is_macro_sheet() {
        return Err(SaveRefusal::MacroSheetChanged { part: part() });
    }
    match sheet.preserved_kind() {
        None => Ok(()),
        Some(_) if root(sheet) != "worksheet" => Ok(()),
        Some(kind) => Err(SaveRefusal::PreservedSheetChanged { part: part(), kind }),
    }
}

fn root(sheet: &LoadedSheet) -> &'static str {
    match sheet.preserved_kind() {
        Some("chart sheet") => "chartsheet",
        Some("dialog sheet") => "dialogsheet",
        // A chart sheet made in this session has no preserved part yet.
        _ if is_chart_sheet_part(sheet.part().name()) => "chartsheet",
        _ => "worksheet",
    }
}

pub(super) fn rewrite(
    sheet: &LoadedSheet,
    xml: &XmlPart,
    color: Option<&StyleColor>,
) -> Result<Vec<u8>, SaveRefusal> {
    super::page_setup::rewrite_tab_color(xml, root(sheet), color)
}
