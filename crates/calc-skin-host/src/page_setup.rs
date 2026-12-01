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
    formula
        .split(',')
        .map(|range| range.rsplit_once('!').map_or(range, |(_, cells)| cells))
        .collect::<Vec<_>>()
        .join(",")
}

/// Every setting of the sheet, with Excel's default where the file states none.
pub(crate) fn facts(state: &State, sheet: Sheet) -> Result<PageSettings, Refusal> {
    let held = state.session(); let host = held.host();
    let id = crate::query::checked_sheet(host, sheet)?;
    let setup = host.model().definitions().page_setup(id);
    let get = |section: &str, name: &str| setup.get(section, name);
    let number = |section: &str, name: &str| get(section, name).and_then(|text| text.parse::<f64>().ok());
    let fit = flag(get("pageSetUpPr", "fitToPage"), false);
    let pages = |name: &str| match get("pageSetup", name).and_then(|text| text.parse::<u16>().ok()) {
        Some(0) => None,
        Some(count) => Some(count),
        None => Some(1),
    };
    let header = |name: &str| setup.headers.get(name).map(|text| text.to_string_lossy()).unwrap_or_default();
    Ok(PageSettings {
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
        paper_size: Some(get("pageSetup", "paperSize").and_then(|text| text.parse().ok()).unwrap_or(1)),
        first_page_number: Some(if flag(get("pageSetup", "useFirstPageNumber"), false) {
            FirstPageNumber::Number(get("pageSetup", "firstPageNumber").and_then(|text| text.parse().ok()).unwrap_or(1))
        } else {
            FirstPageNumber::Auto
        }),
        margins: Some(PageMargins {
            top: number("pageMargins", "top").unwrap_or(PageMargins::NORMAL.top),
            bottom: number("pageMargins", "bottom").unwrap_or(PageMargins::NORMAL.bottom),
            left: number("pageMargins", "left").unwrap_or(PageMargins::NORMAL.left),
            right: number("pageMargins", "right").unwrap_or(PageMargins::NORMAL.right),
            header: number("pageMargins", "header").unwrap_or(PageMargins::NORMAL.header),
            footer: number("pageMargins", "footer").unwrap_or(PageMargins::NORMAL.footer),
        }),
        center_horizontally: Some(flag(get("printOptions", "horizontalCentered"), false)),
        center_vertically: Some(flag(get("printOptions", "verticalCentered"), false)),
        header: Some(header("oddHeader")),
        footer: Some(header("oddFooter")),
        different_odd_even: Some(flag(get("headerFooter", "differentOddEven"), false)),
        different_first_page: Some(flag(get("headerFooter", "differentFirst"), false)),
        scale_with_document: Some(flag(get("headerFooter", "scaleWithDoc"), true)),
        align_with_margins: Some(flag(get("headerFooter", "alignWithMargins"), true)),
        print_area: Some(shown(host, id, AREA)),
        print_titles: Some(shown(host, id, TITLES)),
        gridlines: Some(flag(get("printOptions", "gridLines"), false)),
        black_and_white: Some(flag(get("pageSetup", "blackAndWhite"), false)),
        draft_quality: Some(flag(get("pageSetup", "draft"), false)),
        headings: Some(flag(get("printOptions", "headings"), false)),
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
    })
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
    let headers = [("oddHeader", &setup.header), ("oddFooter", &setup.footer)]
        .into_iter()
        .filter_map(|(name, text)| text.as_ref().map(|text| (name.to_owned(), text.clone())))
        .collect();
    let change = PageSetupChange {
        attributes,
        headers,
        row_breaks: None,
        column_breaks: None,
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
