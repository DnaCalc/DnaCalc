//! Revision-bound print settings and the existing scoped Print_Area / Print_Titles names.
use crate::{CellEdit, HostState};
use calc_doc_model::{HEADER_FIELDS, PageBreak};
use calc_value::{CellKey, ExcelText, GridArea, NameScope, SheetId};
/// The refusal text of a Page Setup command that changes nothing.
pub(crate) const NO_CHANGES: &str = "Page Setup has no changes";
/// Patch to a worksheet’s print settings and built-in print names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageSetupChange {
    /// Updates as (element, attribute, value), with no value removing the attribute.
    pub attributes: Vec<(String, String, Option<String>)>,
    /// Header or footer field names and their replacement text.
    pub headers: Vec<(String, String)>,
    /// The pictures of header and footer sections, by [`calc_doc_model::header_picture_place`]. `None` takes one away.
    pub pictures: Vec<(String, Option<calc_doc_model::HeaderPicture>)>,
    /// Replacement horizontal page breaks. `None` leaves the current breaks in place.
    pub row_breaks: Option<Vec<PageBreak>>,
    /// Replacement vertical page breaks. `None` leaves the current breaks in place.
    pub column_breaks: Option<Vec<PageBreak>>,
    /// Empty removes the scoped name; None leaves it unchanged.
    pub print_area: Option<String>,
    /// Print title rows or columns. Empty text removes the name and `None` leaves it in place.
    pub print_titles: Option<String>,
}
/// Split a reference union without splitting a quoted sheet name containing commas.
pub fn print_references(
    host: &HostState,
    sheet: SheetId,
    text: &str,
) -> Result<Vec<GridArea>, String> {
    references(host, sheet, text, 128)
}
/// The same for a union of at most `most` references.
pub(crate) fn references(host: &HostState, sheet: SheetId, text: &str, most: usize) -> Result<Vec<GridArea>, String> {
    let mut quoted = false;
    let mut start = 0;
    let mut tokens = Vec::new();
    for (i, c) in text.char_indices() {
        if c == '\'' {
            quoted = !quoted;
        } else if c == ',' && !quoted {
            tokens.push(&text[start..i]);
            start = i + 1;
        }
    }
    tokens.push(&text[start..]);
    if quoted || tokens.len() > most {
        return Err("Print ranges need at most 128 references on this worksheet (dc-971p)".into());
    }
    let origin = CellKey::new(sheet, 1, 1).map_err(|e| e.to_string())?;
    tokens.into_iter().map(|t|match host.resolve_reference_text(origin,t.trim().trim_start_matches('=')) {
        crate::ReferenceTarget::Area(area) if area.sheet()==sheet=>Ok(area),
        _=>Err("Print ranges need cell ranges or whole rows/columns on this worksheet (dc-971p)".into()),
    }).collect()
}
/// Return the text of a worksheet-scoped print name, if defined.
pub fn print_name(host: &HostState, sheet: SheetId, name: &str) -> Option<String> {
    host.model()
        .definitions()
        .names()
        .iter()
        .find(|n| {
            n.scope == NameScope::Sheet(sheet) && calc_value::workbook_names_equal(&n.name, name)
        })
        .map(|n| n.formula.clone())
}
pub(crate) fn prepare(
    host: &HostState,
    sheet: SheetId,
    revision: u64,
    change: PageSetupChange,
) -> Result<Vec<CellEdit>, String> {
    if host.revision().get() != revision {
        return Err("The workbook changed; reopen Page Setup (dc-971p)".into());
    }
    // Excel permits changing the worksheet-scoped Print_Area and Print_Titles names on a protected worksheet (mac1 cases
    // 6, 86 and 90), and a macro changes everything of its page setup (mvf1).
    let print_names_only = (change.print_area.is_some() || change.print_titles.is_some())
        && change.attributes.is_empty()
        && change.headers.is_empty()
        && change.pictures.is_empty()
        && change.row_breaks.is_none()
        && change.column_breaks.is_none();
    let worksheet = host.loaded().sheet(sheet).is_some_and(|loaded| {
        !loaded.is_macro_sheet() && loaded.preserved_kind().is_none()
    }) && !crate::chart::is_chart_sheet(host, sheet);
    if (!print_names_only || !worksheet) && !host.edited_by_a_program() {
        crate::can_edit(host, CellKey::new(sheet, 1, 1).map_err(|e| e.to_string())?)?;
    }
    let original = host.model().definitions().page_setup(sheet);
    let mut setup = original.clone();
    for (section, name, value) in change.attributes {
        setup.set(&section, &name, value)?;
    }
    for (name, value) in change.headers {
        if !HEADER_FIELDS.contains(&name.as_str()) {
            return Err("Unknown header/footer field (dc-971p)".into());
        }
        if value.is_empty() {
            setup.headers.remove(&name);
        } else {
            setup.sections.entry("headerFooter".into()).or_default();
            setup.headers.insert(
                name,
                ExcelText::from_utf16_code_units(value.encode_utf16().collect()),
            );
        }
    }
    for (place, picture) in change.pictures {
        match picture {
            Some(picture) => setup.pictures.insert(place, picture),
            None => setup.pictures.remove(&place),
        };
    }
    if let Some(breaks) = change.row_breaks {
        setup.row_breaks = breaks;
    }
    if let Some(breaks) = change.column_breaks {
        setup.column_breaks = breaks;
    }
    if change.print_area.as_deref().is_some_and(|text| text.trim().is_empty()) {
        // A non-range print name can still be cleared. Without its bounds
        // there is no evidence that any stored break belongs to it.
        if let Ok(areas) = crate::print_members::break_areas(host, sheet, None) {
            crate::print_members::release_area_breaks(&mut setup, &areas);
        }
    }
    setup.validate()?;
    let mut edits = Vec::new();
    if setup != original {
        edits.push(CellEdit::PageSetup { sheet, setup });
    }
    // As Excel writes it, so that the same area again is no change.
    let qualifier = host
        .model()
        .sheet_by_id(sheet)
        .ok_or("Worksheet unavailable")?
        .name()
        .text()
        .to_string_lossy();
    let qualifier = calc_fml::reference::format_sheet_qualifier(&qualifier);
    let col = |c| {
        let mut n = c;
        let mut out = String::new();
        while n > 0 {
            n -= 1;
            out.insert(0, (b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        out
    };
    for (name, text, titles) in [
        ("_xlnm.Print_Area", change.print_area, false),
        ("_xlnm.Print_Titles", change.print_titles, true),
    ] {
        let Some(text) = text else {
            continue;
        };
        let formula = if text.trim().is_empty() {
            None
        } else {
            let ranges = print_references(host, sheet, &text)?;
            let mut row_titles = 0;
            let mut col_titles = 0;
            let mut out = Vec::new();
            for area in ranges {
                let a = area.first();
                let b = area.last();
                let range = if titles {
                    if a.column() == 1 && b.column() == 16_384 {
                        row_titles += 1;
                        format!("${}:${}", a.row(), b.row())
                    } else if a.row() == 1 && b.row() == 1_048_576 {
                        col_titles += 1;
                        format!("${}:${}", col(a.column()), col(b.column()))
                    } else {
                        return Err(
                            "Print titles need whole rows and/or whole columns (dc-971p)".into(),
                        );
                    }
                } else if a == b {
                    format!("${}${}", col(a.column()), a.row())
                } else {
                    format!(
                        "${}${}:${}${}",
                        col(a.column()),
                        a.row(),
                        col(b.column()),
                        b.row()
                    )
                };
                out.push(format!("{qualifier}!{range}"));
            }
            if row_titles > 1 || col_titles > 1 {
                return Err(
                    "Choose one consecutive title row band and one title column band (dc-971p)"
                        .into(),
                );
            }
            // As the workbook keeps it, so that the same settings again are no change.
            let formula = out.join(",");
            Some(crate::shown::written_references(host.model(), &formula).unwrap_or(formula))
        };
        let old = print_name(host, sheet, name);
        if old != formula && (old.is_some() || formula.is_some()) {
            edits.push(CellEdit::SetName {
                name: name.into(),
                scope: NameScope::Sheet(sheet),
                formula,
            });
        }
    }
    if edits.is_empty() {
        return Err(NO_CHANGES.into());
    }
    Ok(edits)
}
