//! Page Setup: Page, Margins, Header/Footer and Sheet, as Excel's dialog has them.
//!
//! The dialog opens on the active sheet's settings and commits only what was changed, as one
//! `ModelChange::PageSetup`: one workbook edit and one Undo.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value};
use crate::{Live, Session};
use calc_skin::{
    FirstPageNumber, ModelChange, PageMargins, PageOrder, PageOrientation, PageScaling, PageSettings, PrintComments,
    PrintErrors, query,
};
use leptos::prelude::*;

pub const OPEN: &str = "classic.page-setup";

pub static FAMILY: Family = Family {
    id: "page-setup",
    command: OPEN,
    label: "Page Setup",
    chords: &[],
    when: "mode:ready && writable",
    target: Target::selection,
    spec,
    begin,
    poll,
    end,
    enabled,
    shown: Family::always,
    changed: Family::unlinked,
    press: Family::unlinked,
    act: Family::no_act,
    custom: Family::no_custom,
    commit,
    done: Family::no_done,
    modal: true,
};

/// The papers the Paper size box lists, by the workbook file's code.
const PAPERS: &[(u16, &str)] = &[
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

const MARGINS: [(FieldId, &str); 6] = [
    ("margins.top", "&Top:"),
    ("margins.bottom", "&Bottom:"),
    ("margins.left", "&Left:"),
    ("margins.right", "&Right:"),
    ("margins.header", "He&ader:"),
    ("margins.footer", "&Footer:"),
];

const HEADER: [FieldId; 3] = ["header.left", "header.center", "header.right"];
const FOOTER: [FieldId; 3] = ["footer.left", "footer.center", "footer.right"];

fn spec(_: &Target) -> Spec {
    let text = |id, label| Field::new(id, label, Kind::Edit { max_length: 255 });
    Spec {
        id: "page-setup",
        title: "Page Setup",
        accept: "OK",
        tabs: vec![
            Tab {
                id: "page",
                label: "Page",
                fields: vec![
                    Field::new("page.orientation", "", Kind::Options(vec![
                        Choice::new("portrait", "Por&trait"),
                        Choice::new("landscape", "&Landscape"),
                    ]))
                    .in_group("Orientation"),
                    Field::new("page.scaling", "", Kind::Options(vec![
                        Choice::new("adjust", "&Adjust to:"),
                        Choice::new("fit", "&Fit to:"),
                    ]))
                    .in_group("Scaling"),
                    Field::new("page.percent", "% normal size", Kind::Spin { min: 10, max: 400 }).in_group("Scaling"),
                    Field::new("page.wide", "page(s) wide by", Kind::Edit { max_length: 5 }).in_group("Scaling"),
                    Field::new("page.tall", "tall", Kind::Edit { max_length: 5 }).in_group("Scaling"),
                    Field::new("page.paper", "Paper si&ze:", Kind::DropDown(Vec::new())),
                    Field::new("page.first", "Fi&rst page number:", Kind::Edit { max_length: 11 }),
                ],
            },
            Tab {
                id: "margins",
                label: "Margins",
                fields: MARGINS
                    .iter()
                    .map(|(id, label)| Field::new(id, label, Kind::Edit { max_length: 12 }))
                    .chain([
                        Field::new("margins.horizontally", "Hori&zontally", Kind::Check).in_group("Center on page"),
                        Field::new("margins.vertically", "&Vertically", Kind::Check).in_group("Center on page"),
                    ])
                    .collect(),
            },
            Tab {
                id: "header-footer",
                label: "Header/Footer",
                fields: vec![
                    text("header.left", "&Left section:").in_group("Header"),
                    text("header.center", "&Center section:").in_group("Header"),
                    text("header.right", "&Right section:").in_group("Header"),
                    text("footer.left", "L&eft section:").in_group("Footer"),
                    text("footer.center", "Ce&nter section:").in_group("Footer"),
                    text("footer.right", "Ri&ght section:").in_group("Footer"),
                    Field::new("hf.odd-even", "&Different odd and even pages", Kind::Check),
                    Field::new("hf.first", "Different first &page", Kind::Check),
                    Field::new("hf.scale", "Sca&le with document", Kind::Check),
                    Field::new("hf.align", "Align with page &margins", Kind::Check),
                ],
            },
            Tab {
                id: "sheet",
                label: "Sheet",
                fields: vec![
                    text("sheet.area", "Print &area:"),
                    text("sheet.rows", "&Rows to repeat at top:").in_group("Print titles"),
                    text("sheet.columns", "&Columns to repeat at left:").in_group("Print titles"),
                    Field::new("sheet.gridlines", "&Gridlines", Kind::Check).in_group("Print"),
                    Field::new("sheet.black-white", "&Black and white", Kind::Check).in_group("Print"),
                    Field::new("sheet.draft", "Draft &quality", Kind::Check).in_group("Print"),
                    Field::new("sheet.headings", "Row and co&lumn headings", Kind::Check).in_group("Print"),
                    Field::new("sheet.comments", "Co&mments:", Kind::DropDown(vec![
                        Choice::new("none", "(None)"),
                        Choice::new("at-end", "At end of sheet"),
                        Choice::new("as-displayed", "As displayed on sheet"),
                    ]))
                    .in_group("Print"),
                    Field::new("sheet.errors", "Cell &errors as:", Kind::DropDown(vec![
                        Choice::new("displayed", "displayed"),
                        Choice::new("blank", "<blank>"),
                        Choice::new("dashes", "--"),
                        Choice::new("na", "#N/A"),
                    ]))
                    .in_group("Print"),
                    Field::new("sheet.order", "", Kind::Options(vec![
                        Choice::new("down", "&Down, then over"),
                        Choice::new("over", "O&ver, then down"),
                    ]))
                    .in_group("Page order"),
                ],
            },
        ],
    }
}

#[derive(Clone, Copy, Default)]
struct Reading {
    watch: RwSignal<Option<dna_skin_runtime::client::Watch<query::PageSetupOf>>>,
}

fn begin(session: Session, target: &Target) {
    end(session);
    let watch = session.watch(query::PageSetupOf { sheet: target.sheet });
    session.local::<Reading>().watch.set(Some(watch));
}

fn end(session: Session) {
    let reading = session.local::<Reading>();
    if let Some(watch) = reading.watch.get_untracked() {
        session.unwatch(watch);
    }
    reading.watch.set(None);
}

fn poll(session: Session, target: &Target, state: &mut State) -> Live<()> {
    let Some(watch) = session.local::<Reading>().watch.get() else {
        return Live::Idle;
    };
    match session.read(watch) {
        Live::Ready(answer) if answer.stamp.workbook == target.workbook && answer.stamp.model == target.revision => {
            fill(state, &answer.body);
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

/// A header or footer in Excel's codes, as its left, centre and right sections. Text before any
/// section code belongs to the centre, as Excel reads it.
pub fn sections(code: &str) -> [String; 3] {
    let mut parts = [String::new(), String::new(), String::new()];
    let mut at = 1;
    let mut letters = code.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '&' {
            match letters.peek().map(|next| next.to_ascii_uppercase()) {
                Some('L') => at = 0,
                Some('C') => at = 1,
                Some('R') => at = 2,
                _ => {
                    parts[at].push('&');
                    continue;
                }
            }
            letters.next();
        } else {
            parts[at].push(letter);
        }
    }
    parts
}

/// Three sections as one header or footer code. Empty sections are left out.
pub fn code(sections: [&str; 3]) -> String {
    ["&L", "&C", "&R"]
        .iter()
        .zip(sections)
        .filter(|(_, text)| !text.is_empty())
        .map(|(mark, text)| format!("{mark}{text}"))
        .collect()
}

fn inches(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn fill(state: &mut State, settings: &PageSettings) {
    state.set_choice("page.orientation", match settings.orientation {
        Some(PageOrientation::Landscape) => "landscape",
        _ => "portrait",
    });
    // Each scaling keeps Excel's standing value for the one not in use: 100 %, 1 by 1.
    let (scaling, percent, wide, tall) = match settings.scaling {
        Some(PageScaling::FitTo { wide, tall }) => ("fit", 100, wide, tall),
        Some(PageScaling::AdjustTo(percent)) => ("adjust", percent, Some(1), Some(1)),
        None => ("adjust", 100, Some(1), Some(1)),
    };
    state.set_choice("page.scaling", scaling);
    state.set_text("page.percent", percent.to_string());
    state.set_text("page.wide", wide.map(|pages| pages.to_string()).unwrap_or_default());
    state.set_text("page.tall", tall.map(|pages| pages.to_string()).unwrap_or_default());
    let paper = settings.paper_size.unwrap_or(1);
    let mut papers: Vec<Choice> = PAPERS.iter().map(|(code, name)| Choice::new(code.to_string(), *name)).collect();
    if !PAPERS.iter().any(|(code, _)| *code == paper) {
        papers.push(Choice::new(paper.to_string(), format!("Paper {paper}")));
    }
    state.set_choices("page.paper", papers);
    state.set_choice("page.paper", paper.to_string());
    state.set_text("page.first", match settings.first_page_number {
        Some(FirstPageNumber::Number(number)) => number.to_string(),
        _ => "Auto".into(),
    });
    let margins = settings.margins.unwrap_or(PageMargins::NORMAL);
    for (id, value) in [
        ("margins.top", margins.top),
        ("margins.bottom", margins.bottom),
        ("margins.left", margins.left),
        ("margins.right", margins.right),
        ("margins.header", margins.header),
        ("margins.footer", margins.footer),
    ] {
        state.set_text(id, inches(value));
    }
    state.set("margins.horizontally", Value::Flag(Some(settings.center_horizontally.unwrap_or(false))));
    state.set("margins.vertically", Value::Flag(Some(settings.center_vertically.unwrap_or(false))));
    for (fields, code) in [(HEADER, &settings.header), (FOOTER, &settings.footer)] {
        let parts = sections(code.as_deref().unwrap_or_default());
        for (id, text) in fields.into_iter().zip(parts) {
            state.set_text(id, text);
        }
    }
    state.set_flag("hf.odd-even", settings.different_odd_even.unwrap_or(false));
    state.set_flag("hf.first", settings.different_first_page.unwrap_or(false));
    state.set_flag("hf.scale", settings.scale_with_document.unwrap_or(true));
    state.set_flag("hf.align", settings.align_with_margins.unwrap_or(true));
    state.set_text("sheet.area", settings.print_area.clone().unwrap_or_default());
    // Print titles hold whole rows and whole columns: the rows are the ranges with digits.
    let titles = settings.print_titles.clone().unwrap_or_default();
    let (rows, columns): (Vec<&str>, Vec<&str>) =
        titles.split(',').filter(|range| !range.is_empty()).partition(|range| range.chars().any(|c| c.is_ascii_digit()));
    state.set_text("sheet.rows", rows.join(","));
    state.set_text("sheet.columns", columns.join(","));
    state.set_flag("sheet.gridlines", settings.gridlines.unwrap_or(false));
    state.set_flag("sheet.black-white", settings.black_and_white.unwrap_or(false));
    state.set_flag("sheet.draft", settings.draft_quality.unwrap_or(false));
    state.set_flag("sheet.headings", settings.headings.unwrap_or(false));
    state.set_choice("sheet.comments", match settings.comments {
        Some(PrintComments::AtEndOfSheet) => "at-end",
        Some(PrintComments::AsDisplayed) => "as-displayed",
        _ => "none",
    });
    state.set_choice("sheet.errors", match settings.errors {
        Some(PrintErrors::Blank) => "blank",
        Some(PrintErrors::Dashes) => "dashes",
        Some(PrintErrors::NotAvailable) => "na",
        _ => "displayed",
    });
    state.set_choice("sheet.order", match settings.page_order {
        Some(PageOrder::OverThenDown) => "over",
        _ => "down",
    });
}

fn enabled(state: &State, id: FieldId) -> bool {
    let fit = state.choice("page.scaling") == Some("fit");
    match id {
        "page.percent" => !fit,
        "page.wide" | "page.tall" => fit,
        _ => true,
    }
}

/// The change the dialog's fields make: every setting that no longer holds what it opened with.
pub fn settings(state: &State) -> Result<PageSettings, String> {
    let mut change = PageSettings::default();
    let flag = |id: &str| if state.changed(id) { state.flag(id) } else { None };
    if state.changed("page.orientation") {
        change.orientation = Some(if state.choice("page.orientation") == Some("landscape") {
            PageOrientation::Landscape
        } else {
            PageOrientation::Portrait
        });
    }
    if ["page.scaling", "page.percent", "page.wide", "page.tall"].iter().any(|id| state.changed(id)) {
        change.scaling = Some(if state.choice("page.scaling") == Some("fit") {
            let pages = |id: &str| -> Result<Option<u16>, String> {
                match state.text(id).trim() {
                    "" => Ok(None),
                    text => text
                        .parse::<u16>()
                        .ok()
                        .filter(|pages| (1..=32_767).contains(pages))
                        .map(Some)
                        .ok_or_else(|| "Fit to a whole number of pages from 1 to 32767, or leave the box empty.".into()),
                }
            };
            PageScaling::FitTo { wide: pages("page.wide")?, tall: pages("page.tall")? }
        } else {
            let percent = state.number("page.percent").and_then(|n| u16::try_from(n).ok()).filter(|n| (10..=400).contains(n));
            PageScaling::AdjustTo(percent.ok_or("Adjust to a whole number from 10 to 400.")?)
        });
    }
    if state.changed("page.paper") {
        change.paper_size = state.choice("page.paper").and_then(|code| code.parse().ok());
    }
    if state.changed("page.first") {
        let text = state.text("page.first").trim();
        change.first_page_number = Some(if text.is_empty() || text.eq_ignore_ascii_case("auto") {
            FirstPageNumber::Auto
        } else {
            FirstPageNumber::Number(text.parse().map_err(|_| "First page number is Auto or a whole number.")?)
        });
    }
    if MARGINS.iter().any(|(id, _)| state.changed(id)) {
        let margin = |id: &str| {
            state
                .text(id)
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|inches| inches.is_finite() && (0.0..=100.0).contains(inches))
                .ok_or("Enter each margin as a number of inches from 0 to 100.")
        };
        change.margins = Some(PageMargins {
            top: margin("margins.top")?,
            bottom: margin("margins.bottom")?,
            left: margin("margins.left")?,
            right: margin("margins.right")?,
            header: margin("margins.header")?,
            footer: margin("margins.footer")?,
        });
    }
    change.center_horizontally = flag("margins.horizontally");
    change.center_vertically = flag("margins.vertically");
    for (fields, slot) in [(HEADER, &mut change.header), (FOOTER, &mut change.footer)] {
        if fields.iter().any(|id| state.changed(id)) {
            *slot = Some(code([state.text(fields[0]), state.text(fields[1]), state.text(fields[2])]));
        }
    }
    change.different_odd_even = flag("hf.odd-even");
    change.different_first_page = flag("hf.first");
    change.scale_with_document = flag("hf.scale");
    change.align_with_margins = flag("hf.align");
    if state.changed("sheet.area") {
        change.print_area = Some(state.text("sheet.area").trim().to_owned());
    }
    if state.changed("sheet.rows") || state.changed("sheet.columns") {
        let titles: Vec<&str> = [state.text("sheet.rows").trim(), state.text("sheet.columns").trim()]
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect();
        change.print_titles = Some(titles.join(","));
    }
    change.gridlines = flag("sheet.gridlines");
    change.black_and_white = flag("sheet.black-white");
    change.draft_quality = flag("sheet.draft");
    change.headings = flag("sheet.headings");
    if state.changed("sheet.comments") {
        change.comments = Some(match state.choice("sheet.comments") {
            Some("at-end") => PrintComments::AtEndOfSheet,
            Some("as-displayed") => PrintComments::AsDisplayed,
            _ => PrintComments::None,
        });
    }
    if state.changed("sheet.errors") {
        change.errors = Some(match state.choice("sheet.errors") {
            Some("blank") => PrintErrors::Blank,
            Some("dashes") => PrintErrors::Dashes,
            Some("na") => PrintErrors::NotAvailable,
            _ => PrintErrors::Displayed,
        });
    }
    if state.changed("sheet.order") {
        change.page_order = Some(if state.choice("sheet.order") == Some("over") {
            PageOrder::OverThenDown
        } else {
            PageOrder::DownThenOver
        });
    }
    Ok(change)
}

fn commit(state: &State, target: &Target) -> Result<Commit, String> {
    let settings = settings(state)?;
    if settings.is_empty() {
        return Ok(Commit::Nothing);
    }
    Ok(Commit::Edit(target.batch("Page Setup", ModelChange::PageSetup {
        sheet: target.sheet,
        settings: Box::new(settings),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key, Sheet};
    use calc_skin::{Change, Revision, WorkbookId};

    fn target() -> Target {
        Target {
            workbook: WorkbookId(1),
            revision: Revision(2),
            sheet: Sheet(0, 1),
            areas: vec![Area(Key(0, 1, 1, 1), Key(0, 1, 1, 1))],
            active: Key(0, 1, 1, 1),
        }
    }

    fn defaults() -> PageSettings {
        PageSettings {
            orientation: Some(PageOrientation::Portrait),
            scaling: Some(PageScaling::AdjustTo(100)),
            paper_size: Some(1),
            first_page_number: Some(FirstPageNumber::Auto),
            margins: Some(PageMargins::NORMAL),
            center_horizontally: Some(false),
            center_vertically: Some(false),
            header: Some(String::new()),
            footer: Some(String::new()),
            different_odd_even: Some(false),
            different_first_page: Some(false),
            scale_with_document: Some(true),
            align_with_margins: Some(true),
            print_area: Some(String::new()),
            print_titles: Some(String::new()),
            gridlines: Some(false),
            black_and_white: Some(false),
            draft_quality: Some(false),
            headings: Some(false),
            comments: Some(PrintComments::None),
            errors: Some(PrintErrors::Displayed),
            page_order: Some(PageOrder::DownThenOver),
        }
    }

    fn opened(settings: &PageSettings) -> State {
        let mut state = State::new(spec(&target()), []);
        fill(&mut state, settings);
        state.settle();
        state
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_dialog_has_excels_four_tabs_and_opens_on_the_sheets_settings() {
        let state = opened(&defaults());
        let tabs: Vec<_> = state.spec.tabs.iter().map(|tab| tab.label).collect();
        assert_eq!(tabs, ["Page", "Margins", "Header/Footer", "Sheet"]);
        assert_eq!(state.choice("page.orientation"), Some("portrait"));
        assert_eq!((state.choice("page.scaling"), state.text("page.percent")), (Some("adjust"), "100"));
        assert_eq!((state.text("page.wide"), state.text("page.tall")), ("1", "1"));
        assert_eq!((state.choice("page.paper"), state.text("page.first")), (Some("1"), "Auto"));
        assert_eq!((state.text("margins.top"), state.text("margins.left"), state.text("margins.header")), ("0.75", "0.7", "0.3"));
        assert_eq!((state.flag("hf.scale"), state.flag("hf.align"), state.flag("hf.first")), (Some(true), Some(true), Some(false)));
        assert_eq!((state.choice("sheet.comments"), state.choice("sheet.errors"), state.choice("sheet.order")), (Some("none"), Some("displayed"), Some("down")));
        assert!(enabled(&state, "page.percent") && !enabled(&state, "page.wide"));
        assert_eq!(commit(&state, &target()), Ok(Commit::Nothing));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_changed_settings_are_committed_as_one_edit() {
        let mut state = opened(&defaults());
        state.set_choice("page.orientation", "landscape");
        state.set_choice("page.scaling", "fit");
        assert!(enabled(&state, "page.wide") && !enabled(&state, "page.percent"));
        state.set_text("page.tall", "");
        state.set_choice("page.paper", "9");
        state.set_text("page.first", "3");
        state.set_text("margins.top", "1");
        state.set_flag("margins.horizontally", true);
        state.set_text("header.left", "Budget");
        state.set_text("header.right", "Page &P of &N");
        state.set_text("footer.center", "&D");
        state.set_text("sheet.area", " A1:C10 ");
        state.set_text("sheet.rows", "$1:$2");
        state.set_text("sheet.columns", "$A:$A");
        state.set_flag("sheet.gridlines", true);
        state.set_choice("sheet.errors", "dashes");
        state.set_choice("sheet.order", "over");
        let expected = PageSettings {
            orientation: Some(PageOrientation::Landscape),
            scaling: Some(PageScaling::FitTo { wide: Some(1), tall: None }),
            paper_size: Some(9),
            first_page_number: Some(FirstPageNumber::Number(3)),
            margins: Some(PageMargins { top: 1.0, ..PageMargins::NORMAL }),
            center_horizontally: Some(true),
            header: Some("&LBudget&RPage &P of &N".into()),
            footer: Some("&C&D".into()),
            print_area: Some("A1:C10".into()),
            print_titles: Some("$1:$2,$A:$A".into()),
            gridlines: Some(true),
            errors: Some(PrintErrors::Dashes),
            page_order: Some(PageOrder::OverThenDown),
            ..Default::default()
        };
        assert_eq!(settings(&state), Ok(expected.clone()));
        let Ok(Commit::Edit(batch)) = commit(&state, &target()) else { panic!("an edit") };
        assert_eq!((batch.base, batch.label.as_deref()), (Some(Revision(2)), Some("Page Setup")));
        assert_eq!(batch.changes, vec![Change::Model(ModelChange::PageSetup {
            sheet: Sheet(0, 1),
            settings: Box::new(expected),
        })]);
        for (id, entry) in [("page.wide", "0"), ("page.wide", "many"), ("page.first", "one"), ("margins.left", "-1"), ("margins.left", "")] {
            let mut state = opened(&defaults());
            state.set_choice("page.scaling", "fit");
            state.set_text(id, entry);
            assert!(settings(&state).is_err(), "{id} {entry:?}");
        }
        let mut state = opened(&defaults());
        state.set_text("page.percent", "401");
        assert_eq!(settings(&state), Err("Adjust to a whole number from 10 to 400.".into()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_header_code_reads_as_three_sections_and_writes_back_the_same() {
        assert_eq!(sections("&LBudget&RPage &P of &N"), ["Budget".to_owned(), String::new(), "Page &P of &N".to_owned()]);
        assert_eq!(sections("Plain title"), [String::new(), "Plain title".to_owned(), String::new()]);
        assert_eq!(sections("&l&D&c&\"Arial,Bold\"Q1&R&T"), ["&D".to_owned(), "&\"Arial,Bold\"Q1".to_owned(), "&T".to_owned()]);
        assert_eq!(code(["Budget", "", "Page &P of &N"]), "&LBudget&RPage &P of &N");
        assert_eq!(code(["", "", ""]), "");
        // Settings a workbook already has open in their boxes; an unlisted paper is still shown.
        let state = opened(&PageSettings {
            scaling: Some(PageScaling::FitTo { wide: Some(2), tall: None }),
            paper_size: Some(123),
            first_page_number: Some(FirstPageNumber::Number(-2)),
            header: Some("&CQ1 &A".into()),
            print_titles: Some("$1:$3,$A:$B".into()),
            ..defaults()
        });
        assert_eq!((state.choice("page.scaling"), state.text("page.wide"), state.text("page.tall")), (Some("fit"), "2", ""));
        assert_eq!((state.choice("page.paper"), state.text("page.first")), (Some("123"), "-2"));
        assert_eq!(state.text("header.center"), "Q1 &A");
        assert_eq!((state.text("sheet.rows"), state.text("sheet.columns")), ("$1:$3", "$A:$B"));
        assert_eq!(settings(&state), Ok(PageSettings::default()));
    }
}
