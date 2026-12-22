//! Page Setup: Page, Margins, Header/Footer and Sheet, as Excel's dialog has them.
//!
//! The dialog opens on the active sheet's settings and commits only what was changed, as one
//! `ModelChange::PageSetup`: one workbook edit and one Undo.

use crate::dialog::{Choice, Commit, Family, Field, FieldId, Kind, Spec, State, Tab, Target, Value};
use crate::{Live, Session, ViewCommand};
use calc_skin::{
    FirstPageNumber, ModelChange, PageMargins, PageOrder, PageOrientation, PageScaling, PageSettings, PrintComments,
    PrintErrors, query,
};
use leptos::prelude::*;

pub const OPEN: &str = "classic.page-setup";
pub const PRINT_TITLES: &str = "classic.print-titles";

pub const SET_AREA: &str = "classic.set-print-area";
pub const ADD_AREA: &str = "classic.add-print-area";
pub const CLEAR_AREA: &str = "classic.clear-print-area";

pub const INSERT_BREAK: &str = "classic.insert-page-break";
pub const REMOVE_BREAK: &str = "classic.remove-page-break";
pub const RESET_BREAKS: &str = "classic.reset-page-breaks";

pub fn selected_print_area(target: &Target) -> String {
    target.areas.iter().copied().map(super::absolute_area).collect::<Vec<_>>().join(",")
}

/// The deck and print preview submit the same worksheet edits.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PrintAreaEdit {
    Set,
    Add,
    Clear,
}

impl PrintAreaEdit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Set => "Set Print Area",
            Self::Add => "Add to Print Area",
            Self::Clear => "Clear Print Area",
        }
    }

    pub fn batch(self, target: &Target) -> calc_skin::Batch {
        let sheet = target.sheet;
        let change = match self {
            Self::Add => ModelChange::AddPrintArea { sheet, areas: target.areas.clone() },
            Self::Set | Self::Clear => {
                let area = if self == Self::Set { selected_print_area(target) } else { String::new() };
                let settings = PageSettings { print_area: Some(area), ..Default::default() };
                ModelChange::PageSetup { sheet, settings: Box::new(settings) }
            }
        };
        target.batch(self.label(), change)
    }
}

/// The deck applies these changes directly. Preview applies them to the
/// two draft fields first, so a user can review both axes before saving.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PageBreakEdit {
    Insert,
    Remove,
    Reset,
}

impl PageBreakEdit {
    pub fn available(self, target: &Target) -> bool {
        self == Self::Reset || matches!(target.areas.as_slice(), [area] if area.0.2 > 1 || area.0.3 > 1)
    }

    pub fn patch(self, target: &Target, rows: Option<Vec<u32>>, columns: Option<Vec<u32>>) -> PageSettings {
        if !self.available(target) {
            return PageSettings::default();
        }
        // Whole rows start in column A and whole columns in row 1.
        let corner = target.areas.first().map(|area| area.0);
        let update = |lines: Option<Vec<u32>>, line: u32| {
            let mut lines = lines?;
            match self {
                Self::Reset if !lines.is_empty() => lines.clear(),
                Self::Insert if line > 1 && !lines.contains(&line) => {
                    lines.push(line);
                    lines.sort_unstable();
                }
                Self::Remove if lines.contains(&line) => lines.retain(|&n| n != line),
                _ => return None,
            }
            Some(lines)
        };
        PageSettings {
            row_breaks: update(rows, corner.map_or(1, |key| key.2)),
            column_breaks: update(columns, corner.map_or(1, |key| key.3)),
            ..Default::default()
        }
    }
}

/// One of the Page Layout tab's settings as its command writes it: a function of the arguments and the settings now.
type LayoutEdit = fn(&serde_json::Value, &PageSettings) -> Result<PageSettings, String>;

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

/// The commands of the Page Layout tab that write one setting of the active sheet.
fn layout_commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    use dna_skin_runtime::commands::{Args, MarginPreset, PageState, StateBinding};
    fn turned(orientation: PageOrientation) -> Result<PageSettings, String> {
        Ok(PageSettings { orientation: Some(orientation), ..Default::default() })
    }
    fn margins(preset: MarginPreset) -> Result<PageSettings, String> {
        Ok(PageSettings { margins: Some(preset.margins()), ..Default::default() })
    }
    let entries: [(&'static str, &'static str, PageState, LayoutEdit); 11] = [
        ("classic.page-portrait", "Portrait", PageState::Orientation(PageOrientation::Portrait), |_, _| turned(PageOrientation::Portrait)),
        ("classic.page-landscape", "Landscape", PageState::Orientation(PageOrientation::Landscape), |_, _| turned(PageOrientation::Landscape)),
        ("classic.margins-normal", "Normal Margins", PageState::Margins(MarginPreset::Normal), |_, _| margins(MarginPreset::Normal)),
        ("classic.margins-wide", "Wide Margins", PageState::Margins(MarginPreset::Wide), |_, _| margins(MarginPreset::Wide)),
        ("classic.margins-narrow", "Narrow Margins", PageState::Margins(MarginPreset::Narrow), |_, _| margins(MarginPreset::Narrow)),
        ("classic.paper-size", "Paper Size", PageState::Paper, |args, _| {
            let code = number(args).filter(|code| PAPERS.iter().any(|(known, _)| known == code)).ok_or("Choose a paper size.")?;
            Ok(PageSettings { paper_size: Some(code), ..Default::default() })
        }),
        ("classic.fit-width", "Fit to Pages Wide", PageState::Wide, |args, now| fitted(now, args, true)),
        ("classic.fit-height", "Fit to Pages Tall", PageState::Tall, |args, now| fitted(now, args, false)),
        ("classic.print-scale", "Print Scale", PageState::Scale, |args, _| {
            let percent = number(args).filter(|percent| (10..=400).contains(percent)).ok_or("Enter a scale from 10 to 400 percent.")?;
            Ok(PageSettings { scaling: Some(PageScaling::AdjustTo(percent)), ..Default::default() })
        }),
        ("classic.print-gridlines", "Print Gridlines", PageState::Gridlines, |_, now| {
            Ok(PageSettings { gridlines: Some(now.gridlines != Some(true)), ..Default::default() })
        }),
        ("classic.print-headings", "Print Headings", PageState::Headings, |_, now| {
            Ok(PageSettings { headings: Some(now.headings != Some(true)), ..Default::default() })
        }),
    ];
    entries
        .into_iter()
        .map(|(command, label, state, edit)| {
            let command = ViewCommand::new(view, command, label, &[], move |invocation| {
                if invocation.args.as_str() == Some("more") {
                    return open_tab(session, "page");
                }
                let target = Target::selection(session)?;
                let geometry = untrack(|| session.worksheet_geometry());
                let Live::Ready(answer) = geometry else { return Err("The page setup is not known yet.".into()) };
                let now = answer.body.page.as_deref().ok_or("This workbook does not tell its page setup.")?;
                let patch = edit(&invocation.args, now)?;
                let change = ModelChange::PageSetup { sheet: target.sheet, settings: Box::new(patch) };
                session.submit(target.batch(label, change));
                Ok(())
            })
            .when("mode:ready && writable")
            .state(StateBinding::Page(state));
            if matches!(state, PageState::Paper | PageState::Wide | PageState::Tall | PageState::Scale) {
                command.args(Args::Schema(serde_json::json!({ "type": ["string", "number"] })))
            } else {
                command
            }
        })
        .chain([("classic.custom-margins", "Custom Margins", "margins"), ("classic.sheet-options", "Sheet Options", "sheet")]
            .map(|(command, label, tab)| {
                ViewCommand::new(view, command, label, &[], move |_| open_tab(session, tab)).when("mode:ready && writable")
            }))
        .collect()
}

/// Opens the dialog on one of its tabs.
fn open_tab(session: Session, tab: &'static str) -> Result<(), String> {
    session.command(OPEN).map_err(|error| format!("{error:?}"))?;
    crate::dialog::show(session, tab);
    Ok(())
}

pub(super) fn page_commands(view: &crate::view::Scope, session: Session) -> Vec<ViewCommand> {
    let mut commands = layout_commands(view, session);
    commands.extend([
        (PRINT_TITLES, "Print Titles"),
        (SET_AREA, PrintAreaEdit::Set.label()),
        (ADD_AREA, PrintAreaEdit::Add.label()),
        (CLEAR_AREA, PrintAreaEdit::Clear.label()),
        (INSERT_BREAK, "Insert Page Break"),
        (REMOVE_BREAK, "Remove Page Break"),
        (RESET_BREAKS, "Reset All Page Breaks"),
    ]
    .into_iter()
    .map(|(command, label)| {
        ViewCommand::new(view, command, label, &[], move |_| {
            if command == PRINT_TITLES {
                return open_tab(session, "sheet");
            }
            let target = Target::selection(session)?;
            let submit = move |target: &Target, settings: PageSettings| {
                let change = ModelChange::PageSetup { sheet: target.sheet, settings: Box::new(settings) };
                session.submit(target.batch(label, change));
            };
            let edit = match command {
                SET_AREA => Some(PrintAreaEdit::Set),
                ADD_AREA => Some(PrintAreaEdit::Add),
                CLEAR_AREA => Some(PrintAreaEdit::Clear),
                _ => None,
            };
            if let Some(edit) = edit {
                session.submit(edit.batch(&target));
                return Ok(());
            }
            if command != RESET_BREAKS && target.areas.len() != 1 {
                return Err("Select one cell, row or column for the page break.".into());
            }
            let view = session.view();
            session.ask_once(query::PageSetupOf { sheet: target.sheet }, move |result| {
                if session.view() != view || session.mode() != crate::InputMode::Ready
                    || Target::selection(session).as_ref() != Ok(&target)
                {
                    return;
                }
                let current = match result {
                    Ok(answer) if answer.stamp.workbook == target.workbook && answer.stamp.model == target.revision => answer.body,
                    Ok(_) => return,
                    Err(reason) => return session.refuse(reason),
                };
                let edit = match command {
                    INSERT_BREAK => PageBreakEdit::Insert,
                    REMOVE_BREAK => PageBreakEdit::Remove,
                    RESET_BREAKS => PageBreakEdit::Reset,
                    _ => return,
                };
                let patch = edit.patch(&target, current.row_breaks, current.column_breaks);
                if patch.row_breaks.is_some() || patch.column_breaks.is_some() {
                    submit(&target, patch);
                }
            });
            Ok(())
        }).when("mode:ready && writable")
    }));
    commands
}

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
    shown: |state, id| {
        if id.starts_with("first-") {
            state.flag("hf.first") == Some(true)
        } else if id.starts_with("even-") {
            state.flag("hf.odd-even") == Some(true)
        } else {
            id != GROUPED
        }
    },
    changed: Family::unlinked,
    press: |state, id| {
        let field = match id {
            "margins.normal" => return fill_margins(state, PageMargins::NORMAL),
            "sheet.use-area" => "sheet.area",
            "sheet.use-rows" => "sheet.rows",
            "sheet.use-columns" => "sheet.columns",
            _ => return,
        };
        if !state.text(id).is_empty() {
            state.set_text(field, state.text(id).to_owned());
        }
    },
    act: Family::no_act,
    custom: Family::no_custom,
    commit,
    done: Family::no_done,
    modal: true,
};

/// The same Cell errors as choices appear on the Sheet tab and in print preview.
pub const PRINT_ERRORS: [(&str, &str, PrintErrors); 4] = [
    ("displayed", "displayed", PrintErrors::Displayed),
    ("blank", "<blank>", PrintErrors::Blank),
    ("dashes", "--", PrintErrors::Dashes),
    ("na", "#N/A", PrintErrors::NotAvailable),
];

pub fn print_error_id(mode: PrintErrors) -> &'static str {
    PRINT_ERRORS.iter().find(|entry| entry.2 == mode).expect("a choice for each error mode").0
}

pub fn print_error_mode(id: &str) -> Option<PrintErrors> {
    PRINT_ERRORS.iter().find(|entry| entry.0 == id).map(|entry| entry.2)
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

const MARGINS: [(FieldId, &str); 6] = [
    ("margins.top", "&Top:"),
    ("margins.bottom", "&Bottom:"),
    ("margins.left", "&Left:"),
    ("margins.right", "&Right:"),
    ("margins.header", "He&ader:"),
    ("margins.footer", "&Footer:"),
];

const HEADER: [FieldId; 3] = ["header.left", "header.center", "header.right"];
const FIRST_HEADER: [FieldId; 3] = ["first-header.left", "first-header.center", "first-header.right"];
const EVEN_HEADER: [FieldId; 3] = ["even-header.left", "even-header.center", "even-header.right"];
const FOOTER: [FieldId; 3] = ["footer.left", "footer.center", "footer.right"];
const FIRST_FOOTER: [FieldId; 3] = ["first-footer.left", "first-footer.center", "first-footer.right"];
const EVEN_FOOTER: [FieldId; 3] = ["even-footer.left", "even-footer.center", "even-footer.right"];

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
                        Field::new("margins.normal", "Use Normal margins", Kind::Button),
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
                    text("first-header.left", "First page left:").in_group("Header"),
                    text("first-header.center", "First page center:").in_group("Header"),
                    text("first-header.right", "First page right:").in_group("Header"),
                    text("even-header.left", "Even page left:").in_group("Header"),
                    text("even-header.center", "Even page center:").in_group("Header"),
                    text("even-header.right", "Even page right:").in_group("Header"),
                    text("footer.left", "L&eft section:").in_group("Footer"),
                    text("footer.center", "Ce&nter section:").in_group("Footer"),
                    text("footer.right", "Ri&ght section:").in_group("Footer"),
                    text("first-footer.left", "First page left:").in_group("Footer"),
                    text("first-footer.center", "First page center:").in_group("Footer"),
                    text("first-footer.right", "First page right:").in_group("Footer"),
                    text("even-footer.left", "Even page left:").in_group("Footer"),
                    text("even-footer.center", "Even page center:").in_group("Footer"),
                    text("even-footer.right", "Even page right:").in_group("Footer"),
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
                    Field::new("sheet.use-area", "Use current selection", Kind::Button),
                    text("sheet.rows", "&Rows to repeat at top:").in_group("Print titles"),
                    Field::new("sheet.use-rows", "Use selected rows", Kind::Button).in_group("Print titles"),
                    text("sheet.columns", "&Columns to repeat at left:").in_group("Print titles"),
                    Field::new("sheet.use-columns", "Use selected columns", Kind::Button)
                        .in_group("Print titles"),
                    Field::new(GROUPED, "", Kind::Check),
                    Field::new(
                        "breaks.rows",
                        "Before row numbers:",
                        Kind::Edit { max_length: 10000 },
                    )
                    .in_group("Manual page breaks"),
                    Field::new(
                        "breaks.columns",
                        "Before column numbers:",
                        Kind::Edit { max_length: 10000 },
                    )
                    .in_group("Manual page breaks"),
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
                    Field::new("sheet.errors", "Cell &errors as:", Kind::DropDown(
                        PRINT_ERRORS.into_iter().map(|(id, label, _)| Choice::new(id, label)).collect(),
                    ))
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
            state.set_text("sheet.use-area", selected_print_area(target));
            selected_titles(state, target);
            state.set_flag(
                GROUPED,
                session
                    .selection()
                    .is_some_and(|selection| !selection.grouped.is_empty()),
            );
            Live::Ready(())
        }
        Live::Refused(reason) => Live::Refused(reason),
        _ => Live::Loading,
    }
}

// A title is one contiguous band. Use the selection that opened the
// dialog and leave both saved fields alone until the user picks a band.
/// Page Setup and preview can repeat a single continuous selection
/// along either axis. Never turn gaps into extra titles.
pub fn selected_title_band(target: &Target, rows: bool) -> Option<String> {
    use calc_skin::address::column_letters;
    let limit = if rows { 1_048_576 } else { 16_384 };
    match super::axis_size::bands(target, rows).as_slice() {
        [(1, last)] if *last == limit => None,
        [(first, last)] if rows => Some(format!("${first}:${last}")),
        [(first, last)] => Some(format!("${}:${}", column_letters(*first), column_letters(*last))),
        _ => None,
    }
}

fn selected_titles(state: &mut State, target: &Target) {
    for (id, rows) in [("sheet.use-rows", true), ("sheet.use-columns", false)] {
        state.set_text(id, selected_title_band(target, rows).unwrap_or_default());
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
                Some('&') => {
                    parts[at].push_str("&&");
                    letters.next();
                    continue;
                }
                Some('"') => {
                    parts[at].push_str("&\"");
                    letters.next();
                    for c in letters.by_ref() {
                        parts[at].push(c);
                        if c == '"' {
                            break;
                        }
                    }
                    continue;
                }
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

fn fill_margins(state: &mut State, margins: PageMargins) {
    for (id, value) in [
        ("margins.top", margins.top),
        ("margins.bottom", margins.bottom),
        ("margins.left", margins.left),
        ("margins.right", margins.right),
        ("margins.header", margins.header),
        ("margins.footer", margins.footer),
    ] {
        // The host commits all six margins together. Preserve fractional
        // inches in fields the user leaves alone when changing another.
        state.set_text(id, value.to_string());
    }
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
    let mut papers: Vec<Choice> = PAPERS.iter().map(|(code, name)| Choice::new(code.to_string(), *name)).collect();
    let selected = match settings.paper_size {
        Some(paper) => {
            if !PAPERS.iter().any(|(code, _)| *code == paper) {
                papers.push(Choice::new(paper.to_string(), format!("Paper {paper}")));
            }
            paper.to_string()
        }
        None => {
            papers.push(Choice::new("custom", "Custom Size"));
            "custom".into()
        }
    };
    state.set_choices("page.paper", papers);
    state.set_choice("page.paper", selected);
    state.set_text("page.first", match settings.first_page_number {
        Some(FirstPageNumber::Number(number)) => number.to_string(),
        _ => "Auto".into(),
    });
    fill_margins(state, settings.margins.unwrap_or(PageMargins::NORMAL));
    state.set("margins.horizontally", Value::Flag(Some(settings.center_horizontally.unwrap_or(false))));
    state.set("margins.vertically", Value::Flag(Some(settings.center_vertically.unwrap_or(false))));
    for (fields, code) in [
        (HEADER, &settings.header), (FOOTER, &settings.footer),
        (FIRST_HEADER, &settings.first_header), (FIRST_FOOTER, &settings.first_footer),
        (EVEN_HEADER, &settings.even_header), (EVEN_FOOTER, &settings.even_footer),
    ] {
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
    let [rows, columns] = title_bands(settings.print_titles.as_deref().unwrap_or_default());
    state.set_text("sheet.rows", rows);
    state.set_text("sheet.columns", columns);
    for (id, lines) in [("breaks.rows", &settings.row_breaks), ("breaks.columns", &settings.column_breaks)] {
        let numbers = lines.iter().flatten().map(u32::to_string).collect::<Vec<_>>();
        state.set_text(id, numbers.join(", "));
    }
    state.set_flag("sheet.gridlines", settings.gridlines.unwrap_or(false));
    state.set_flag("sheet.black-white", settings.black_and_white.unwrap_or(false));
    state.set_flag("sheet.draft", settings.draft_quality.unwrap_or(false));
    state.set_flag("sheet.headings", settings.headings.unwrap_or(false));
    state.set_choice("sheet.comments", match settings.comments {
        Some(PrintComments::AtEndOfSheet) => "at-end",
        Some(PrintComments::AsDisplayed) => "as-displayed",
        _ => "none",
    });
    state.set_choice("sheet.errors", print_error_id(settings.errors.unwrap_or(PrintErrors::Displayed)));
    state.set_choice("sheet.order", match settings.page_order {
        Some(PageOrder::OverThenDown) => "over",
        _ => "down",
    });
}

/// Never shown: several sheets are selected.
const GROUPED: FieldId = "sheet.grouped";

fn enabled(state: &State, id: FieldId) -> bool {
    let fit = state.choice("page.scaling") == Some("fit");
    match id {
        // These name cells of one sheet.
        "sheet.area" | "sheet.use-area" | "sheet.rows" | "sheet.use-rows" | "sheet.columns"
        | "sheet.use-columns" | "breaks.rows" | "breaks.columns"
            if state.flag(GROUPED) == Some(true) =>
        {
            false
        }
        "sheet.use-area" | "sheet.use-rows" | "sheet.use-columns" => !state.text(id).is_empty(),
        "page.percent" => !fit,
        "page.wide" | "page.tall" => fit,
        _ => true,
    }
}

/// Page Setup and preview show the two axes separately, regardless of
/// their order in the worksheet name. Keep unread entries visible.
pub fn title_bands(titles: &str) -> [String; 2] {
    let (rows, columns): (Vec<_>, Vec<_>) = titles.split(',').filter(|text| !text.is_empty())
        .partition(|range| range.chars().any(|c| c.is_ascii_digit()));
    [rows.join(","), columns.join(",")]
}

pub fn join_title_bands(rows: &str, columns: &str) -> String {
    [rows.trim(), columns.trim()].into_iter().filter(|band| !band.is_empty()).collect::<Vec<_>>().join(",")
}

/// Page numbers in the worksheet file are unsigned. Check before submitting
/// the edit so a rejected number stays in the dialog or preview.
pub fn first_page_number(text: &str) -> Result<FirstPageNumber, String> {
    let text = text.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("auto") {
        Ok(FirstPageNumber::Auto)
    } else {
        text.parse::<i32>().ok().filter(|n| *n >= 0)
            .map(FirstPageNumber::Number)
            .ok_or_else(|| "Enter Auto or a nonnegative whole number for the first page.".into())
    }
}

/// Validate the Adjust to box in Page Setup and print preview.
pub fn print_percentage(text: &str) -> Result<u16, String> {
    text.trim().parse::<u16>().ok().filter(|n| (10..=400).contains(n))
        .ok_or_else(|| "Adjust to a whole number from 10 to 400.".into())
}

/// A blank width or height leaves that axis unconstrained.
pub fn fit_pages(text: &str) -> Result<Option<u16>, String> {
    match text.trim() {
        "" => Ok(None),
        text => text.parse::<u16>().ok().filter(|pages| (1..=32_767).contains(pages))
            .map(Some)
            .ok_or_else(|| "Fit to a whole number of pages from 1 to 32767, or leave the box empty.".into()),
    }
}

/// Page Setup and preview both list the one-based row or column after each break.
pub fn manual_break_lines(text: &str, rows: bool) -> Result<Vec<u32>, String> {
    let limit = if rows { 1_048_576 } else { 16_384 };
    let mut lines = Vec::new();
    for entry in text.split([',', ';', ' ']).filter(|s| !s.is_empty()) {
        let Some(line) = entry.parse::<u32>().ok().filter(|n| (2..=limit).contains(n)) else {
            return Err(format!("Enter page break numbers from 2 to {limit}, separated by commas."));
        };
        lines.push(line);
    }
    lines.sort_unstable();
    lines.dedup();
    if lines.len() > 1026 {
        return Err("Use at most 1026 manual page breaks per axis.".into());
    }
    Ok(lines)
}

/// Parse inches in the order used by the print plan.
pub fn print_margins([left, right, top, bottom, header, footer]: [&str; 6]) -> Result<PageMargins, String> {
    let parse = |text: &str| {
        text.trim().parse::<f64>().ok()
            .filter(|inches| inches.is_finite() && (0.0..=100.0).contains(inches))
            .ok_or("Enter each margin as a number of inches from 0 to 100.")
    };
    Ok(PageMargins {
        left: parse(left)?, right: parse(right)?, top: parse(top)?,
        bottom: parse(bottom)?, header: parse(header)?, footer: parse(footer)?,
    })
}

/// The change the dialog's fields make: every setting that no longer holds what it opened with. With several sheets
/// selected each of them gets all the settings, changed or not, as in Excel (16.0.20625, dc-971p.74).
pub fn settings(state: &State) -> Result<PageSettings, String> {
    let mut change = PageSettings::default();
    let grouped = state.flag(GROUPED) == Some(true);
    let changed = |id: &str| grouped || state.changed(id);
    let flag = |id: &str| if changed(id) { state.flag(id) } else { None };
    if changed("page.orientation") {
        change.orientation = Some(if state.choice("page.orientation") == Some("landscape") {
            PageOrientation::Landscape
        } else {
            PageOrientation::Portrait
        });
    }
    if ["page.scaling", "page.percent", "page.wide", "page.tall"]
        .iter()
        .any(|id| changed(id))
    {
        change.scaling = Some(if state.choice("page.scaling") == Some("fit") {
            PageScaling::FitTo {
                wide: fit_pages(state.text("page.wide"))?,
                tall: fit_pages(state.text("page.tall"))?,
            }
        } else {
            PageScaling::AdjustTo(print_percentage(state.text("page.percent"))?)
        });
    }
    if changed("page.paper") {
        change.paper_size = state
            .choice("page.paper")
            .and_then(|code| code.parse().ok());
    }
    if changed("page.first") {
        change.first_page_number = Some(first_page_number(state.text("page.first"))?);
    }
    if MARGINS.iter().any(|(id, _)| changed(id)) {
        change.margins = Some(print_margins([
            state.text("margins.left"), state.text("margins.right"),
            state.text("margins.top"), state.text("margins.bottom"),
            state.text("margins.header"), state.text("margins.footer"),
        ])?);
    }
    change.center_horizontally = flag("margins.horizontally");
    change.center_vertically = flag("margins.vertically");
    for (fields, slot) in [
        (HEADER, &mut change.header), (FOOTER, &mut change.footer),
        (FIRST_HEADER, &mut change.first_header), (FIRST_FOOTER, &mut change.first_footer),
        (EVEN_HEADER, &mut change.even_header), (EVEN_FOOTER, &mut change.even_footer),
    ] {
        if fields.iter().any(|id| changed(id)) {
            *slot = Some(code([
                state.text(fields[0]),
                state.text(fields[1]),
                state.text(fields[2]),
            ]));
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
        change.print_titles = Some(join_title_bands(state.text("sheet.rows"), state.text("sheet.columns")));
    }
    for (id, rows, slot) in [
        ("breaks.rows", true, &mut change.row_breaks),
        ("breaks.columns", false, &mut change.column_breaks),
    ] {
        if state.changed(id) {
            *slot = Some(manual_break_lines(state.text(id), rows)?);
        }
    }
    change.gridlines = flag("sheet.gridlines");
    change.black_and_white = flag("sheet.black-white");
    change.draft_quality = flag("sheet.draft");
    change.headings = flag("sheet.headings");
    if changed("sheet.comments") {
        change.comments = Some(match state.choice("sheet.comments") {
            Some("at-end") => PrintComments::AtEndOfSheet,
            Some("as-displayed") => PrintComments::AsDisplayed,
            _ => PrintComments::None,
        });
    }
    if changed("sheet.errors") {
        change.errors = Some(
            state
                .choice("sheet.errors")
                .and_then(print_error_mode)
                .unwrap_or(PrintErrors::Displayed),
        );
    }
    if changed("sheet.order") {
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
            first_header: Some(String::new()),
            first_footer: Some(String::new()),
            even_header: Some(String::new()),
            even_footer: Some(String::new()),
            row_breaks: Some(Vec::new()),
            column_breaks: Some(Vec::new()),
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
    fn selected_titles_join_adjacent_bands_and_never_fill_a_gap_or_repeat_a_whole_axis() {
        let mut target = target();
        let mut state = opened(&PageSettings { print_titles: Some("$1:$1,$A:$B".into()), ..defaults() });
        let at = |r, c| Key(0, 1, r, c);
        target.areas = vec![Area(at(4, 27), at(5, 28)), Area(at(2, 30), at(3, 30))];
        selected_titles(&mut state, &target);
        assert_eq!(settings(&state), Ok(PageSettings::default()));
        assert!((FAMILY.enabled)(&state, "sheet.use-rows"));
        assert!(!(FAMILY.enabled)(&state, "sheet.use-columns"));
        (FAMILY.press)(&mut state, "sheet.use-rows");
        (FAMILY.press)(&mut state, "sheet.use-columns");
        assert_eq!(settings(&state).unwrap().print_titles.as_deref(), Some("$2:$5,$A:$B"));
        target.areas = vec![Area(at(1, 27), at(1_048_576, 28))];
        selected_titles(&mut state, &target);
        assert!(!(FAMILY.enabled)(&state, "sheet.use-rows"));
        (FAMILY.press)(&mut state, "sheet.use-columns");
        assert_eq!(settings(&state).unwrap().print_titles.as_deref(), Some("$2:$5,$AA:$AB"));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn break_shortcuts_change_only_the_selected_axes_and_keep_other_lines() {
        let mut target = target();
        let at = |r, c| Key(0, 1, r, c);
        let edit = |change: PageBreakEdit, target: &Target| change.patch(target, Some(vec![7]), Some(vec![3, 8]));
        target.areas = vec![Area(at(4, 3), at(8, 6))];
        let added = edit(PageBreakEdit::Insert, &target);
        assert_eq!(added.row_breaks, Some(vec![4, 7]));
        assert_eq!(added.column_breaks, None);
        let removed = edit(PageBreakEdit::Remove, &target);
        assert_eq!(removed.row_breaks, None);
        assert_eq!(removed.column_breaks, Some(vec![8]));
        target.areas = vec![Area(at(1, 5), at(1_048_576, 5))];
        let column = edit(PageBreakEdit::Insert, &target);
        assert_eq!(column.row_breaks, None);
        assert_eq!(column.column_breaks, Some(vec![3, 5, 8]));
        target.areas.push(Area(at(4, 1), at(4, 16_384)));
        assert!(!PageBreakEdit::Insert.available(&target));
        assert_eq!(edit(PageBreakEdit::Remove, &target), PageSettings::default());
        let reset = edit(PageBreakEdit::Reset, &target);
        assert_eq!((reset.row_breaks, reset.column_breaks), (Some(vec![]), Some(vec![])));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn page_variants_preserve_literal_sections_and_break_fields_only_change_their_axis() {
        let mut state = opened(&PageSettings {
            first_header: Some(r#"&L&&Right&C&"A&L,Bold"Title"#.into()),
            even_footer: Some("&RPage &P".into()),
            row_breaks: Some(vec![5, 15]),
            column_breaks: Some(vec![4]),
            ..defaults()
        });
        assert!(!(FAMILY.shown)(&state, "first-header.left"));
        assert!(!(FAMILY.shown)(&state, "even-footer.right"));
        assert_eq!(settings(&state), Ok(PageSettings::default()));
        state.set_flag("hf.first", true);
        state.set_flag("hf.odd-even", true);
        assert!((FAMILY.shown)(&state, "first-header.left"));
        assert!((FAMILY.shown)(&state, "even-footer.right"));
        assert_eq!(state.text("first-header.left"), "&&Right");
        assert_eq!(state.text("first-header.center"), r#"&"A&L,Bold"Title"#);
        assert_eq!(state.text("even-footer.right"), "Page &P");
        state.set_text("first-header.right", "End");
        assert_eq!(state.text("breaks.rows"), "5, 15");
        state.set_text("breaks.rows", "15, 5, 15; 10");
        let patch = settings(&state).unwrap();
        assert_eq!(patch.first_header.as_deref(), Some(r#"&L&&Right&C&"A&L,Bold"Title&REnd"#));
        assert_eq!(patch.even_footer, None);
        assert_eq!(patch.row_breaks, Some(vec![5, 10, 15]));
        assert_eq!(patch.column_breaks, None);
        state.set_text("breaks.rows", "");
        assert_eq!(settings(&state).unwrap().row_breaks, Some(vec![]));
        for invalid in ["1", "3, 16385", "x"] {
            state.set_text("breaks.columns", invalid);
            assert!(settings(&state).is_err());
        }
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
    fn normal_margins_replace_all_six_fields_without_changing_centering() {
        let custom = PageSettings {
            margins: Some(PageMargins { left: 0.625, right: 0.5, top: 1., bottom: 1., header: 0.25, footer: 0.25 }),
            center_horizontally: Some(true),
            ..defaults()
        };
        let mut state = opened(&custom);
        state.set_text("margins.top", "invalid");
        state.set_flag("margins.vertically", true);
        (FAMILY.press)(&mut state, "margins.normal");
        assert_eq!(settings(&state), Ok(PageSettings {
            margins: Some(PageMargins::NORMAL), center_vertically: Some(true), ..Default::default()
        }));
        assert_eq!(state.flag("margins.horizontally"), Some(true));
        let mut state = opened(&defaults());
        state.set_text("margins.header", "0.3125");
        (FAMILY.press)(&mut state, "margins.normal");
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
        for (id, entry) in [
            ("page.wide", "0"), ("page.wide", "many"), ("page.first", "one"),
            ("page.first", "-1"), ("margins.left", "-1"), ("margins.left", ""),
        ] {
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
    fn several_sheets_get_every_setting_of_the_active_one_but_not_its_cells() {
        let active = PageSettings {
            print_area: Some("A1:B2".into()),
            print_titles: Some("$1:$1".into()),
            row_breaks: Some(vec![4]),
            different_odd_even: Some(false),
            different_first_page: Some(false),
            scale_with_document: Some(true),
            align_with_margins: Some(true),
            gridlines: Some(true),
            black_and_white: Some(false),
            draft_quality: Some(false),
            headings: Some(false),
            comments: Some(PrintComments::None),
            errors: Some(PrintErrors::Displayed),
            page_order: Some(PageOrder::DownThenOver),
            ..defaults()
        };
        let mut state = State::new(spec(&target()), []);
        fill(&mut state, &active);
        state.set_flag(GROUPED, true);
        state.settle();
        let expected = PageSettings {
            print_area: None,
            print_titles: None,
            row_breaks: None,
            column_breaks: None,
            ..active
        };
        assert_eq!(settings(&state), Ok(expected));
        assert!(
            !enabled(&state, "sheet.area")
                && !enabled(&state, "breaks.rows")
                && enabled(&state, "sheet.gridlines")
        );
        assert!(!(FAMILY.shown)(&state, GROUPED));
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
