//! Refresh saved local comma text queries into their existing worksheet ranges.

use crate::{CellEdit, HostState, PasteMode};
use calc_doc::TextQueryTable;
use calc_func::TextReference;
use calc_object_model::descriptor::Capability;
use calc_value::{CellKey, GridArea, NameScope, workbook_names_equal};

pub(crate) fn prepare_text_refresh(
    host: &HostState,
    revision: u64,
) -> Result<Vec<CellEdit>, String> {
    if revision != host.revision().get() {
        return Err("The workbook changed before Refresh All (dc-op3is)".into());
    }
    let definitions = host.model().definitions();
    let pivots = definitions.pivots();
    if definitions
        .data_model()
        .is_some_and(|model| model.model_connection.is_some())
        || pivots.tables().next().is_some()
        || !pivots.caches.issues.is_empty()
        || pivots.sheets.values().any(|sheet| !sheet.issues.is_empty())
    {
        return Err(
            "Refresh All with text queries and a data model or pivots is unsupported".into(),
        );
    }

    let mut destinations = Vec::new();
    let mut edits = Vec::new();
    for query in host.loaded().text_query_tables()? {
        let area = output_area(host, &query)?;
        if destinations
            .iter()
            .any(|old| area.intersection(*old).is_some())
        {
            return Err("Text query destinations overlap".into());
        }
        destinations.push(area);
        read_query(host, &query, area, &mut edits)?;
    }
    Ok(edits)
}

fn output_area(host: &HostState, query: &TextQueryTable) -> Result<GridArea, String> {
    let name = [NameScope::Sheet(query.sheet), NameScope::Workbook]
        .into_iter()
        .find_map(|scope| {
            host.defined_names().iter().find(|name| {
                name.scope == scope && workbook_names_equal(&name.name, &query.range_name)
            })
        })
        .ok_or("The text query destination name is unavailable")?;
    let anchor = CellKey::new(query.sheet, 1, 1).expect("first worksheet cell");
    let TextReference::Area(area) = host.resolve_reference_text(anchor, &name.formula) else {
        return Err("The text query destination must be one worksheet area".into());
    };
    let definitions = host.model().definitions();
    if area.sheet() != query.sheet
        || definitions.arrays_meeting(area).next().is_some()
        || definitions
            .tables()
            .iter()
            .any(|table| table.area.intersection(area).is_some())
        || host
            .engine
            .spills()
            .any(|spill| spill.area().intersection(area).is_some())
        || host
            .merged_areas(area.sheet())
            .iter()
            .any(|merge| merge.intersection(area).is_some())
    {
        return Err("The text query destination is not a plain worksheet area".into());
    }
    crate::check_destination(host, area, PasteMode::Values)
        .map_err(|reason| format!("Text query destination: {reason:?}"))?;
    Ok(area)
}

fn read_query(
    host: &HostState,
    query: &TextQueryTable,
    area: GridArea,
    edits: &mut Vec<CellEdit>,
) -> Result<(), String> {
    if !matches!(
        query.source.as_bytes(),
        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', _, ..]
    ) || query.source[2..].contains(':')
    {
        return Err("The text query requires an absolute local Windows file path".into());
    }
    if !host.formula_policy.borrow_mut().decide_and_audit(
        Capability::FsRead,
        "Workbook.RefreshAll",
        query.source.clone(),
    ) {
        return Err("Refresh All lacks approval to read the text query source".into());
    }
    let bytes = host
        .import_route
        .as_ref()
        .and_then(|route| route.read(&query.source))
        .ok_or("The approved text query source is unavailable")?;
    let rows = calc_func::local_comma_query_values(&bytes, host.entry_environment())?;
    if rows.len() != area.row_count() as usize
        || rows
            .iter()
            .any(|row| row.len() != area.column_count() as usize)
    {
        return Err("Changing the dimensions of a text query destination is unsupported".into());
    }
    for (row_offset, row) in rows.iter().enumerate() {
        for (column_offset, value) in row.iter().enumerate() {
            let at = CellKey::new(
                area.sheet(),
                area.first().row() + row_offset as u32,
                area.first().column() + column_offset as u32,
            )
            .expect("query output dimensions were checked");
            edits.push(match value {
                Some(value) => CellEdit::Set {
                    at,
                    input: crate::copy::value_input(value)
                        .ok_or("The text query value does not fit a cell")?,
                },
                None => CellEdit::Clear {
                    area: GridArea::cell(at),
                },
            });
        }
    }
    Ok(())
}
