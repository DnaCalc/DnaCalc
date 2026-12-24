//! The settings of the Page Layout tab, and the print area.

use super::{Edit, Given, Made, Make};
use crate::commands::MarginPreset;
use calc_skin::address::column_letters;
use calc_skin::grid::{Area, Key, Sheet};
use calc_skin::{ModelChange, PageOrientation, PageScaling, PageSettings};
use serde_json::Value;

pub(super) fn make(command: &str) -> Option<Make> {
    Some(match command {
        "classic.page-portrait" => |given| turn(given, PageOrientation::Portrait),
        "classic.page-landscape" => |given| turn(given, PageOrientation::Landscape),
        "classic.margins-normal" => |given| margins(given, MarginPreset::Normal),
        "classic.margins-wide" => |given| margins(given, MarginPreset::Wide),
        "classic.margins-narrow" => |given| margins(given, MarginPreset::Narrow),
        "classic.paper-size" => |given| set(given, |args, _| {
            let code = number(args).filter(|code| PAPERS.iter().any(|(known, _)| known == code)).ok_or("Choose a paper size.")?;
            Ok(PageSettings { paper_size: Some(code), ..Default::default() })
        }),
        "classic.fit-width" => |given| set(given, |args, now| fitted(now, args, true)),
        "classic.fit-height" => |given| set(given, |args, now| fitted(now, args, false)),
        "classic.print-scale" => |given| set(given, |args, _| {
            let percent = number(args).filter(|percent| (10..=400).contains(percent)).ok_or("Enter a scale from 10 to 400 percent.")?;
            Ok(PageSettings { scaling: Some(PageScaling::AdjustTo(percent)), ..Default::default() })
        }),
        "classic.print-gridlines" => |given| set(given, |_, now| {
            Ok(PageSettings { gridlines: Some(now.gridlines != Some(true)), ..Default::default() })
        }),
        "classic.print-headings" => |given| set(given, |_, now| {
            Ok(PageSettings { headings: Some(now.headings != Some(true)), ..Default::default() })
        }),
        "classic.set-print-area" => |given| area(given, PrintArea::Set),
        "classic.add-print-area" => |given| area(given, PrintArea::Add),
        "classic.clear-print-area" => |given| area(given, PrintArea::Clear),
        _ => return None,
    })
}

const NO_CELLS: &str = "Select worksheet cells first.";

/// Writes what `edit` makes of the argument and the settings that the sheet has.
fn set(given: &Given, edit: fn(&Value, &PageSettings) -> Result<PageSettings, String>) -> Made {
    let now = known(given)?;
    write(given, edit(given.args, &now)?)
}

/// The settings that the sheet has. Without them a window can't show what a change does.
fn known(given: &Given) -> Result<Box<PageSettings>, &'static str> {
    (given.geometry)().ok_or("The page setup is not known yet.")?.page.ok_or("This workbook does not tell its page setup.")
}

fn write(given: &Given, settings: PageSettings) -> Made {
    let first = given.some(NO_CELLS)?[0].0;
    Ok(Edit::Change(ModelChange::PageSetup { sheet: Sheet(first.0, first.1), settings: Box::new(settings) }))
}

fn turn(given: &Given, orientation: PageOrientation) -> Made {
    known(given)?;
    write(given, PageSettings { orientation: Some(orientation), ..Default::default() })
}

fn margins(given: &Given, preset: MarginPreset) -> Made {
    known(given)?;
    write(given, PageSettings { margins: Some(preset.margins()), ..Default::default() })
}

fn number(args: &serde_json::Value) -> Option<u16> {
    args.as_str().and_then(|text| text.trim().trim_end_matches('%').trim_end().parse().ok())
        .or_else(|| args.as_u64().and_then(|number| number.try_into().ok()))
}

/// Width and Height leave each other as they are. A sheet that is fitted to nothing any more prints at its full size.
fn fitted(now: &PageSettings, args: &serde_json::Value, set_wide: bool) -> Result<PageSettings, String> {
    let pages = match args.as_str() {
        Some("auto") => None,
        _ => Some(number(args).filter(|pages| *pages > 0).ok_or("Enter a number of pages, or Automatic.")?),
    };
    let (mut wide, mut tall) = match now.scaling {
        Some(PageScaling::FitTo { wide, tall }) => (wide, tall),
        _ => (None, None),
    };
    *(if set_wide { &mut wide } else { &mut tall }) = pages;
    let scaling = match (now.scaling, wide, tall) {
        (Some(PageScaling::AdjustTo(percent)), None, None) => PageScaling::AdjustTo(percent),
        (_, None, None) => PageScaling::AdjustTo(100),
        _ => PageScaling::FitTo { wide, tall },
    };
    Ok(PageSettings { scaling: Some(scaling), ..Default::default() })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintArea {
    Set,
    Add,
    Clear,
}

impl PrintArea {
    pub fn label(self) -> &'static str {
        match self {
            Self::Set => "Set Print Area",
            Self::Add => "Add to Print Area",
            Self::Clear => "Clear Print Area",
        }
    }
}

fn area(given: &Given, edit: PrintArea) -> Made {
    let areas = given.some(NO_CELLS)?;
    Ok(Edit::Change(print_area(edit, Sheet(areas[0].0.0, areas[0].0.1), &areas)))
}

/// Changes the print area by the cells `areas`.
pub fn print_area(edit: PrintArea, sheet: Sheet, areas: &[Area]) -> ModelChange {
    let text = match edit {
        PrintArea::Add => return ModelChange::AddPrintArea { sheet, areas: areas.to_vec() },
        PrintArea::Set => areas.iter().copied().map(absolute).collect::<Vec<_>>().join(","),
        PrintArea::Clear => String::new(),
    };
    ModelChange::PageSetup { sheet, settings: Box::new(PageSettings { print_area: Some(text), ..Default::default() }) }
}

/// A range as an absolute A1 reference on its own sheet.
pub fn absolute(area: Area) -> String {
    let cell = |at: Key| format!("${}${}", column_letters(at.3), at.2);
    if area.0 == area.1 { cell(area.0) } else { format!("{}:{}", cell(area.0), cell(area.1)) }
}

/// The papers the Paper size box lists, by the workbook file's code.
pub const PAPERS: &[(u16, &str)] = &[
    (1, "Letter"),
    (2, "Letter Small"),
    (3, "Tabloid"),
    (5, "Legal"),
    (6, "Statement"),
    (7, "Executive"),
    (8, "A3"),
    (9, "A4"),
    (10, "A4 Small"),
    (11, "A5"),
    (12, "B4 (JIS)"),
    (13, "B5 (JIS)"),
    (14, "Folio"),
    (15, "Quarto"),
    (16, "10 x 14"),
    (17, "11 x 17"),
    (18, "Note"),
    (19, "Envelope #9"),
    (20, "Envelope #10"),
    (27, "Envelope DL"),
    (28, "Envelope C5"),
    (29, "Envelope C3"),
    (30, "Envelope C4"),
    (31, "Envelope C6"),
    (32, "Envelope C65"),
    (33, "Envelope B4"),
    (34, "Envelope B5"),
    (35, "Envelope B6"),
    (37, "Envelope Monarch"),
    (38, "Envelope Personal"),
    (43, "Japanese Postcard"),
    (66, "A2"),
    (70, "A6"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_sei2d__width_and_height_leave_each_other_as_they_are() {
        let scaled = |scaling| PageSettings { scaling: Some(scaling), ..Default::default() };
        let set = |now, pages: &str, set_wide| fitted(&scaled(now), &serde_json::json!(pages), set_wide).map(|settings| settings.scaling.unwrap());
        let fit = |wide, tall| PageScaling::FitTo { wide, tall };
        assert_eq!(set(PageScaling::AdjustTo(80), "1", true), Ok(fit(Some(1), None)));
        assert_eq!(set(fit(Some(1), None), "3", false), Ok(fit(Some(1), Some(3))));
        assert_eq!(set(fit(Some(1), Some(3)), "auto", true), Ok(fit(None, Some(3))));
        assert_eq!(set(fit(None, Some(3)), "auto", false), Ok(PageScaling::AdjustTo(100)));
        assert_eq!(set(PageScaling::AdjustTo(80), "auto", false), Ok(PageScaling::AdjustTo(80)));
        assert!(set(PageScaling::AdjustTo(80), "0", true).is_err());
    }
}
