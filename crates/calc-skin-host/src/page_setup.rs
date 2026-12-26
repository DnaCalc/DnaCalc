//! Page Setup over CalcHost's print settings and the sheet's Print_Area and Print_Titles names.

use crate::{State, invalid};
use calc_host::{CellEdit, PageSetupChange, WorkbookCommand, print_name};
use calc_skin::grid::Sheet;
use calc_skin::*;

const AREA: &str = "_xlnm.Print_Area";
const TITLES: &str = "_xlnm.Print_Titles";

fn flag(value: Option<&str>, default: bool) -> bool {
    match value {
        Some("1" | "true") => true,
        Some("0" | "false") => false,
        _ => default,
    }
}

/// A print name as the dialog shows it: without the sheet's own name before each range.
fn shown(host: &calc_host::HostState, sheet: calc_host::value::SheetId, name: &str) -> String {
    let Some(formula) = print_name(host, sheet, name) else { return String::new() };
    // A quoted worksheet name can itself contain a comma or an escaped
    // apostrophe. Use the same resolver and A1 spelling as PageSetup.PrintArea.
    // Keep an unread formula visible for correction.
    match calc_host::print_references(host, sheet, &formula) {
        Ok(areas) => areas.iter().map(calc_host::print_members::area_text).collect::<Vec<_>>().join(","),
        Err(_) => formula,
    }
}

pub(crate) fn print_area(host: &calc_host::HostState, sheet: calc_host::value::SheetId) -> String {
    shown(host, sheet, AREA)
}

pub(crate) fn print_titles(host: &calc_host::HostState, sheet: calc_host::value::SheetId) -> String {
    shown(host, sheet, TITLES)
}

/// Every setting of the sheet, with Excel's default where the file states none.
/// The settings that the Page Layout tab shows.
pub(crate) fn layout(host: &calc_host::HostState, id: calc_host::value::SheetId) -> PageSettings {
    let setup = host.model().definitions().page_setup(id);
    let get = |section: &str, name: &str| setup.get(section, name);
    let number = |section: &str, name: &str| get(section, name).and_then(|text| text.parse::<f64>().ok());
    let fit = flag(get("pageSetUpPr", "fitToPage"), false);
    let pages = |name: &str| match get("pageSetup", name).and_then(|text| text.parse::<u16>().ok()) {
        Some(0) => None,
        Some(count) => Some(count),
        None => Some(1),
    };
    PageSettings {
        orientation: Some(if get("pageSetup", "orientation") == Some("landscape") {
            PageOrientation::Landscape
        } else {
            PageOrientation::Portrait
        }),
        scaling: Some(if fit {
            PageScaling::FitTo { wide: pages("fitToWidth"), tall: pages("fitToHeight") }
        } else {
            PageScaling::AdjustTo(get("pageSetup", "scale").and_then(|text| text.parse().ok()).unwrap_or(100))
        }),
        // Pagination uses explicit dimensions in preference to a paper code.
        paper_size: if get("pageSetup", "paperWidth").is_some() && get("pageSetup", "paperHeight").is_some() {
            None
        } else {
            Some(get("pageSetup", "paperSize").and_then(|text| text.parse().ok()).unwrap_or(1))
        },
        margins: Some(PageMargins {
            top: number("pageMargins", "top").unwrap_or(PageMargins::NORMAL.top),
            bottom: number("pageMargins", "bottom").unwrap_or(PageMargins::NORMAL.bottom),
            left: number("pageMargins", "left").unwrap_or(PageMargins::NORMAL.left),
            right: number("pageMargins", "right").unwrap_or(PageMargins::NORMAL.right),
            header: number("pageMargins", "header").unwrap_or(PageMargins::NORMAL.header),
            footer: number("pageMargins", "footer").unwrap_or(PageMargins::NORMAL.footer),
        }),
        gridlines: Some(flag(get("printOptions", "gridLines"), false) && flag(get("printOptions", "gridLinesSet"), true)),
        headings: Some(flag(get("printOptions", "headings"), false)),
        ..Default::default()
    }
}

pub(crate) fn facts(state: &State, sheet: Sheet) -> Result<PageSettings, Refusal> {
    let held = state.session(); let host = held.host();
    let id = crate::query::checked_sheet(host, sheet)?;
    let setup = host.model().definitions().page_setup(id);
    let get = |section: &str, name: &str| setup.get(section, name);
    let header = |name: &str| setup.headers.get(name).map(|text| text.to_string_lossy()).unwrap_or_default();
    let breaks = |rows| {
        let mut lines: Vec<_> = calc_host::print_members::manual_breaks(&setup, rows)
            .into_iter().map(|b| b.id + 1).collect();
        lines.dedup();
        Some(lines)
    };
    Ok(PageSettings {
        first_page_number: Some(if flag(get("pageSetup", "useFirstPageNumber"), false) {
            FirstPageNumber::Number(get("pageSetup", "firstPageNumber").and_then(|text| text.parse().ok()).unwrap_or(1))
        } else {
            FirstPageNumber::Auto
        }),
        center_horizontally: Some(flag(get("printOptions", "horizontalCentered"), false)),
        center_vertically: Some(flag(get("printOptions", "verticalCentered"), false)),
        header: Some(header("oddHeader")),
        footer: Some(header("oddFooter")),
        first_header: Some(header("firstHeader")),
        first_footer: Some(header("firstFooter")),
        even_header: Some(header("evenHeader")),
        even_footer: Some(header("evenFooter")),
        row_breaks: breaks(true),
        column_breaks: breaks(false),
        different_odd_even: Some(flag(get("headerFooter", "differentOddEven"), false)),
        different_first_page: Some(flag(get("headerFooter", "differentFirst"), false)),
        scale_with_document: Some(flag(get("headerFooter", "scaleWithDoc"), true)),
        align_with_margins: Some(flag(get("headerFooter", "alignWithMargins"), true)),
        print_area: Some(print_area(host, id)),
        print_titles: Some(print_titles(host, id)),
        black_and_white: Some(flag(get("pageSetup", "blackAndWhite"), false)),
        draft_quality: Some(flag(get("pageSetup", "draft"), false)),
        comments: Some(match get("pageSetup", "cellComments") {
            Some("atEnd") => PrintComments::AtEndOfSheet,
            Some("asDisplayed") => PrintComments::AsDisplayed,
            _ => PrintComments::None,
        }),
        errors: Some(match get("pageSetup", "errors") {
            Some("blank") => PrintErrors::Blank,
            Some("dash") => PrintErrors::Dashes,
            Some("NA") => PrintErrors::NotAvailable,
            _ => PrintErrors::Displayed,
        }),
        page_order: Some(if get("pageSetup", "pageOrder") == Some("overThenDown") {
            PageOrder::OverThenDown
        } else {
            PageOrder::DownThenOver
        }),
        ..layout(host, id)
    })
}

/// Join rectangles only when their union is rectangular. Keep the position
/// of the original area, which determines the order of the printed pages.
pub(crate) fn add_print_area(state: &State, sheet: Sheet, selected: &[grid::Area]) -> Result<PageSettings, Refusal> {
    use calc_host::value::{CellKey, GridArea};
    let held = state.session();
    let host = held.host();
    let id = crate::query::checked_sheet(host, sheet)?;
    let saved = print_name(host, id, AREA).filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("Set a print area before adding to it."))?;
    let mut ranges = calc_host::print_references(host, id, &saved).map_err(invalid)?;
    if selected.is_empty() || selected.len() > 128 {
        return Err(invalid("Select between 1 and 128 ranges to add to the print area."));
    }
    for &area in selected {
        let mut next = crate::grid_area(area)?;
        if next.sheet() != id {
            return Err(invalid("Choose print ranges on one worksheet."));
        }
        // An already printed selection must not join existing adjacent pages.
        if ranges.iter().any(|old| old.contains(next.first()) && old.contains(next.last())) {
            continue;
        }
        let mut position = ranges.len();
        // One addition can bridge two existing ranges. Only combine ranges
        // touched by this addition, leaving unrelated page boundaries alone.
        while let Some((index, joined)) = ranges.iter().enumerate().find_map(|(index, &old)| {
            let (a, b) = (old.first(), old.last());
            let (c, d) = (next.first(), next.last());
            let first = CellKey::new(id, a.row().min(c.row()), a.column().min(c.column())).ok()?;
            let last = CellKey::new(id, b.row().max(d.row()), b.column().max(d.column())).ok()?;
            let bounds = GridArea::new(first, last).ok()?;
            let overlap = old.intersection(next).map_or(0, |part| part.cell_count());
            (bounds.cell_count() == old.cell_count() + next.cell_count() - overlap).then_some((index, bounds))
        }) {
            position = position.min(index);
            ranges.remove(index);
            next = joined;
        }
        if ranges.iter().any(|old| old.intersection(next).is_some()) {
            return Err(crate::unavailable("dc-971p.57", "Overlapping print areas that do not form a rectangle"));
        }
        ranges.insert(position, next);
    }
    let area = ranges.iter().map(calc_host::print_members::area_text).collect::<Vec<_>>().join(",");
    Ok(PageSettings { print_area: Some(area), ..Default::default() })
}

/// The edits of one Page Setup commit. Nothing to change is no edit, as OK without a change.
pub(crate) fn prepare(state: &State, sheet: Sheet, setup: &PageSettings, revision: Revision) -> Result<Vec<CellEdit>, Refusal> {
    let held = state.session(); let host = held.host();
    let id = crate::query::checked_sheet(host, sheet)?;
    let mut attributes: Vec<(String, String, Option<String>)> = Vec::new();
    let mut set = |section: &str, name: &str, value: String| attributes.push((section.into(), name.into(), Some(value)));
    let bit = |value: bool| if value { "1".to_owned() } else { "0".to_owned() };
    if let Some(orientation) = setup.orientation {
        set("pageSetup", "orientation", match orientation {
            PageOrientation::Portrait => "portrait".into(),
            PageOrientation::Landscape => "landscape".into(),
        });
    }
    match setup.scaling {
        Some(PageScaling::AdjustTo(percent)) => {
            if !(10..=400).contains(&percent) {
                return Err(invalid("Scaling must be between 10 and 400 percent"));
            }
            set("pageSetUpPr", "fitToPage", bit(false));
            set("pageSetup", "scale", percent.to_string());
        }
        Some(PageScaling::FitTo { wide, tall }) => {
            if wide.is_some_and(|pages| pages > 32_767) || tall.is_some_and(|pages| pages > 32_767) {
                return Err(invalid("Fit to at most 32767 pages"));
            }
            set("pageSetUpPr", "fitToPage", bit(true));
            set("pageSetup", "fitToWidth", wide.unwrap_or(0).to_string());
            set("pageSetup", "fitToHeight", tall.unwrap_or(0).to_string());
        }
        None => {}
    }
    if let Some(paper) = setup.paper_size {
        set("pageSetup", "paperSize", paper.to_string());
    }
    match setup.first_page_number {
        Some(FirstPageNumber::Auto) => set("pageSetup", "useFirstPageNumber", bit(false)),
        Some(FirstPageNumber::Number(number)) => {
            set("pageSetup", "useFirstPageNumber", bit(true));
            set("pageSetup", "firstPageNumber", number.to_string());
        }
        None => {}
    }
    if let Some(margins) = setup.margins {
        for (name, inches) in [
            ("left", margins.left),
            ("right", margins.right),
            ("top", margins.top),
            ("bottom", margins.bottom),
            ("header", margins.header),
            ("footer", margins.footer),
        ] {
            if !inches.is_finite() || !(0.0..=100.0).contains(&inches) {
                return Err(invalid("Margins must be between 0 and 100 inches"));
            }
            set("pageMargins", name, inches.to_string());
        }
    }
    for (section, name, value) in [
        ("printOptions", "horizontalCentered", setup.center_horizontally),
        ("printOptions", "verticalCentered", setup.center_vertically),
        ("headerFooter", "differentOddEven", setup.different_odd_even),
        ("headerFooter", "differentFirst", setup.different_first_page),
        ("headerFooter", "scaleWithDoc", setup.scale_with_document),
        ("headerFooter", "alignWithMargins", setup.align_with_margins),
        ("printOptions", "gridLines", setup.gridlines),
        ("printOptions", "gridLinesSet", setup.gridlines.map(|_| true)),
        ("pageSetup", "blackAndWhite", setup.black_and_white),
        ("pageSetup", "draft", setup.draft_quality),
        ("printOptions", "headings", setup.headings),
    ] {
        if let Some(value) = value {
            set(section, name, bit(value));
        }
    }
    if let Some(comments) = setup.comments {
        set("pageSetup", "cellComments", match comments {
            PrintComments::None => "none".into(),
            PrintComments::AtEndOfSheet => "atEnd".into(),
            PrintComments::AsDisplayed => "asDisplayed".into(),
        });
    }
    if let Some(errors) = setup.errors {
        set("pageSetup", "errors", match errors {
            PrintErrors::Displayed => "displayed".into(),
            PrintErrors::Blank => "blank".into(),
            PrintErrors::Dashes => "dash".into(),
            PrintErrors::NotAvailable => "NA".into(),
        });
    }
    if let Some(order) = setup.page_order {
        set("pageSetup", "pageOrder", match order {
            PageOrder::DownThenOver => "downThenOver".into(),
            PageOrder::OverThenDown => "overThenDown".into(),
        });
    }
    // Only an explicit choice of standard paper replaces imported dimensions.
    if setup.paper_size.is_some() {
        for name in ["paperWidth", "paperHeight"] {
            attributes.push(("pageSetup".into(), name.into(), None));
        }
    }
    let headers = [
        ("oddHeader", &setup.header), ("oddFooter", &setup.footer),
        ("firstHeader", &setup.first_header), ("firstFooter", &setup.first_footer),
        ("evenHeader", &setup.even_header), ("evenFooter", &setup.even_footer),
    ]
        .into_iter()
        .filter_map(|(name, text)| text.as_ref().map(|text| (name.to_owned(), text.clone())))
        .collect();
    // Keep imported spans and pivot flags on retained breaks. Only new lines
    // need a new record, using the same builder as HPageBreaks/VPageBreaks.Add.
    let breaks = |rows, lines: &Option<Vec<u32>>| -> Result<_, Refusal> {
        let Some(lines) = lines else { return Ok(None) };
        let mut current = host.model().definitions().page_setup(id);
        let mut wanted = lines.iter().copied().collect::<std::collections::BTreeSet<_>>();
        if wanted.len() > 1026 {
            return Err(invalid("Use at most 1026 manual page breaks per axis."));
        }
        let stored = if rows { &mut current.row_breaks } else { &mut current.column_breaks };
        stored.retain(|b| !b.manual || wanted.contains(&(b.id + 1)));
        for retained in stored.iter().filter(|b| b.manual) {
            wanted.remove(&(retained.id + 1));
        }
        let areas = if wanted.is_empty() {
            Vec::new()
        } else {
            calc_host::print_members::break_areas(host, id, setup.print_area.as_deref()).map_err(invalid)?
        };
        for line in wanted {
            let updated = calc_host::print_members::with_break_in_areas(&current, rows, line, &areas)
                .map_err(|_| invalid("Manual breaks must be inside the worksheet after the first row or column."))?;
            if rows {
                current.row_breaks = updated;
            } else {
                current.column_breaks = updated;
            }
        }
        Ok(Some(if rows { current.row_breaks } else { current.column_breaks }))
    };
    let change = PageSetupChange {
        attributes,
        headers,
        pictures: Vec::new(),
        row_breaks: breaks(true, &setup.row_breaks)?,
        column_breaks: breaks(false, &setup.column_breaks)?,
        print_area: setup.print_area.clone(),
        print_titles: setup.print_titles.clone(),
    };
    match state.session().prepare_workbook_command(WorkbookCommand::PageSetup { sheet: id, revision: revision.0, change }) {
        Ok(edits) => Ok(edits),
        // Settings equal to the ones the sheet has are no change, and no error.
        Err(calc_host::IntentError::Workbook(reason)) if reason == "Page Setup has no changes" => Ok(Vec::new()),
        Err(error) => Err(crate::batch::refusal(error)),
    }
}
