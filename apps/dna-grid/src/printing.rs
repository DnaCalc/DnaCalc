//! Classic prints a bounded worksheet snapshot through the same page plan as Page Break Preview.
use super::css_text::CssText;
use super::{alignment, merged, rgb_css, worksheet_metrics};
use calc_skin::grid::{Key, Sheet};
use calc_skin::print::{
    HeaderContext, HeaderRun, MAX_PRINT_PAGES, PrintRegion, header_runs, page_header,
};
use calc_skin::{Service, ServiceOutcome, SurfaceAnswer, SurfaceId};
use calc_skin::{
    Coverage, HorizontalAlignment as H, ModelChange, PageMargins, PageOrder, PageOrientation, PageScaling, PageSettings,
    PrintComments, PrintErrors, RawValue, Refusal, Stamp, WorkbookCell,
    WorksheetPrint, address, query,
};
use dna_formula_ui::style::styled;
use dna_kit::dialogs::page_setup::{
    PAPERS, PRINT_ERRORS, PageBreakEdit, PrintAreaEdit, first_page_number, fit_pages, join_title_bands, manual_break_lines,
    print_error_id, print_error_mode, print_margins, print_percentage, selected_print_area, selected_title_band, title_bands,
};
use dna_kit::services::{self, ServiceKind};
use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;

pub const OPEN: &str = "classic.print-preview";
pub const SELECTION: &str = "classic.print-selection";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Sheet,
    IgnoreArea,
    Selection,
}

impl Scope {
    fn area_edits(self) -> &'static [(&'static str, PrintAreaEdit)] {
        match self {
            Self::Selection => &[("print-set-area", PrintAreaEdit::Set), ("print-add-area", PrintAreaEdit::Add)],
            Self::Sheet | Self::IgnoreArea => &[("print-clear-area", PrintAreaEdit::Clear)],
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Preview {
    generation: RwSignal<u64>,
    // Screen preferences survive repagination. Page limits belong to one plan.
    zoom: RwSignal<String>,
    show_margins: RwSignal<bool>,
    selection: RwSignal<Vec<calc_skin::grid::Area>>,
    document: RwSignal<Option<(Stamp, Arc<WorksheetPrint>, Scope)>>,
    /// The macro waiting for the shown document.
    job: RwSignal<Option<Job>>,
}

/// `Worksheet.PrintOut` or `PrintPreview` in a macro.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Job {
    id: SurfaceId,
    preview: bool,
}

impl Preview {
    /// Take the document away and tell the macro waiting for it.
    fn finish(self, session: Session, outcome: ServiceOutcome) {
        self.document.try_set(None);
        if let Some(job) = self.job.try_update(Option::take).flatten() {
            services::answer(session, job.id, SurfaceAnswer::Service(outcome));
        }
    }
}

fn serve_macros(session: Session, preview: Preview) {
    services::offer(session, ServiceKind::Print, move |id, service| {
        let refuse = move |reason| services::answer(session, id, SurfaceAnswer::Refused(reason));
        let Service::PrintSheet { sheet, preview: only_preview, .. } = service else {
            return refuse(Refusal::NotModelled { owner: "dc-rti9g".into(), what: "Printing separate areas".into() });
        };
        preview.zoom.set("100".into());
        preview.show_margins.set(false);
        preview.document.set(None);
        preview.generation.update(|value| *value = value.wrapping_add(1));
        session.ask_once_with_budget(query::PrintPreviewOf { sheet }, BUDGET, move |result| {
            let checked = result.and_then(|answer| {
                if answer.coverage != Coverage::Complete {
                    return Err(Refusal::Invalid { reason: "The print preview is incomplete.".into() });
                }
                check(&answer.body)?;
                Ok(answer)
            });
            match checked {
                Ok(answer) => {
                    preview.selection.set(Vec::new());
                    preview.job.set(Some(Job { id, preview: only_preview }));
                    preview.document.set(Some((answer.stamp, Arc::new(answer.body), Scope::Sheet)));
                }
                Err(reason) => refuse(reason),
            }
        });
    });
}

/// A comment's time, saved in UTC, as this computer's clock and region write it: the short date, hours and minutes.
fn note_time(utc: &str) -> String {
    use web_sys::js_sys::{Date, Object, Reflect};
    // Excel saves the time without a mark of its zone.
    let marked = if utc.ends_with(['Z', 'z']) { utc.to_owned() } else { format!("{utc}Z") };
    let date = Date::new(&marked.into());
    if date.get_time().is_nan() {
        return utc.to_owned();
    }
    let options = Object::new();
    for (name, value) in [("hour", "numeric"), ("minute", "2-digit")] {
        let _ = Reflect::set(&options, &name.into(), &value.into());
    }
    let day = date.to_locale_date_string("default", &Object::new());
    format!("{day} {}", date.to_locale_string("default", &options))
}

/// Refuse a document the page cannot print whole.
fn check(document: &WorksheetPrint) -> Result<(), Refusal> {
    if document.plan.pages.is_empty() {
        return Err(Refusal::Invalid { reason: "There is nothing to print.".into() });
    }
    let notes = document.plan.note_pages.iter().map(Vec::len).sum::<usize>();
    if notes != document.notes.len() || notes != document.note_marks.len() {
        return Err(Refusal::Invalid {
            reason: "The print preview is missing worksheet notes. Refresh it before printing.".into(),
        });
    }
    for i in 0..document.plan.page_count() {
        for footer in [false, true] {
            runs(document, i, footer, "", "").map_err(|what| Refusal::NotModelled { owner: "dc-971p.57".into(), what })?;
        }
    }
    Ok(())
}

const BUDGET: calc_skin::Budget = calc_skin::Budget {
    cells: 65_536,
    bytes: 16 * 1024 * 1024,
    millis: 5000,
    ..dna_kit::PAGE_BUDGET
};

pub fn commands(view: &dna_kit::view::Scope, session: Session) -> [ViewCommand; 2] {
    [
        ViewCommand::new(view, OPEN, "Print…", &["Ctrl+P"], move |_| {
            open(session, Scope::Sheet)
        })
        .when("mode:ready"),
        ViewCommand::new(view, SELECTION, "Print Selection…", &[], move |_| {
            open(session, Scope::Selection)
        })
        .when("mode:ready"),
    ]
}

fn open(session: Session, scope: Scope) -> Result<(), String> {
    let stamp = session.stamp().ok_or("Open a workbook to print.")?;
    let preview = session.mounted::<Preview>();
    preview.zoom.set("100".into());
    preview.show_margins.set(false);
    open_at(session, scope, stamp)
}

// A Page Setup commit can be acknowledged before its revision reaches
// the view. Request that revision and check it again on delivery.
fn open_at(session: Session, scope: Scope, stamp: Stamp) -> Result<(), String> {
    let preview = session.mounted::<Preview>();
    let Key(book, generation, _, _) = session.active().ok_or("Select a worksheet to print.")?;
    let sheet = Sheet(book, generation);
    let ticket = preview.generation.get_untracked().wrapping_add(1);
    preview.generation.set(ticket);
    // Discard the previous pages and bounds before switching scope. Never
    // leave the old Print button live if the new request fails or is pending.
    preview.document.set(None);
    let selected = (scope == Scope::Selection).then(|| super::selected_areas(session));
    if selected.as_ref().is_some_and(Vec::is_empty) {
        return Err("Select worksheet cells to print.".into());
    }
    let requested = selected.clone();
    // The carrier may return the preview before the matching frame. In
    // that case store it under the accepted stamp. The view and Print
    // button both require that exact stamp before it can be used.
    let sending = session.stamp();
    let complete = move |result: Result<calc_skin::Answer<WorksheetPrint>, Refusal>| {
        let current = session.stamp();
        if preview.generation.get_untracked() != ticket
            || (current != Some(stamp) && current != sending)
            || session.active().map(|k| Sheet(k.0, k.1)) != Some(sheet)
            || requested.as_ref().is_some_and(|areas| &super::selected_areas(session) != areas)
        {
            return;
        }
        match result {
            Ok(answer) if answer.stamp == stamp && answer.coverage == Coverage::Complete => {
                let document = answer.body;
                if let Err(reason) = check(&document) {
                    return session.refuse(reason);
                }
                preview.selection.set(requested.unwrap_or_default());
                preview
                    .document
                    .set(Some((stamp, Arc::new(document), scope)));
            }
            Ok(_) => session.refuse(Refusal::Invalid {
                reason: "The print preview is incomplete. Refresh it before printing.".into(),
            }),
            Err(reason) => session.refuse(reason),
        }
    };
    if let Some(areas) = selected {
        session.ask_once_with_budget(query::PrintSelectionOf { sheet, areas }, BUDGET, complete);
    } else if scope == Scope::IgnoreArea {
        session.ask_once_with_budget(query::PrintIgnoringAreaOf { sheet }, BUDGET, complete);
    } else {
        session.ask_once_with_budget(query::PrintPreviewOf { sheet }, BUDGET, complete);
    }
    Ok(())
}

const SCALING: [(&str, &str, PageScaling); 4] = [
    ("none", "No Scaling", PageScaling::AdjustTo(100)),
    ("sheet", "Fit Sheet on One Page", PageScaling::FitTo { wide: Some(1), tall: Some(1) }),
    ("columns", "Fit All Columns on One Page", PageScaling::FitTo { wide: Some(1), tall: None }),
    ("rows", "Fit All Rows on One Page", PageScaling::FitTo { wide: None, tall: Some(1) }),
];

// Compare the saved mode, not the computed scale. A small fitted sheet
// can print at 100% and still ignore manual page breaks.
fn adjusted_percent(settings: &calc_skin::print::PageSettings) -> Option<f64> {
    (!settings.flag("pageSetUpPr", "fitToPage", false))
        .then(|| settings.number("pageSetup", "scale", 100.))
}

fn fit_targets(settings: &calc_skin::print::PageSettings) -> Option<[f64; 2]> {
    settings.flag("pageSetUpPr", "fitToPage", false).then(|| {
        ["fitToWidth", "fitToHeight"].map(|name| settings.number("pageSetup", name, 1.))
    })
}

fn scaling_matches(settings: &calc_skin::print::PageSettings, scaling: PageScaling) -> bool {
    match scaling {
        PageScaling::AdjustTo(percent) => adjusted_percent(settings) == Some(f64::from(percent)),
        PageScaling::FitTo { wide, tall } => fit_targets(settings)
            == Some([wide, tall].map(|pages| f64::from(pages.unwrap_or(0)))),
    }
}

fn current_scaling(settings: &calc_skin::print::PageSettings) -> Option<&'static str> {
    SCALING.iter().find_map(|&(id, _, scaling)| scaling_matches(settings, scaling).then_some(id))
}

const ORIENTATIONS: [(&str, &str, PageOrientation); 2] = [
    ("portrait", "Portrait Orientation", PageOrientation::Portrait),
    ("landscape", "Landscape Orientation", PageOrientation::Landscape),
];

fn current_orientation(settings: &calc_skin::print::PageSettings) -> &'static str {
    if settings.get("pageSetup", "orientation") == Some("landscape") { "landscape" } else { "portrait" }
}

fn current_paper(settings: &calc_skin::print::PageSettings) -> Option<u16> {
    if settings.get("pageSetup", "paperWidth").is_some() && settings.get("pageSetup", "paperHeight").is_some() {
        return None;
    }
    settings.get("pageSetup", "paperSize").unwrap_or("1").parse().ok()
}

/// Change the sheet scaling from an open preview and request its new pages.
pub fn set_scaling(session: Session, id: &str) -> Result<(), String> {
    let Some(&(_, label, scaling)) = SCALING.iter().find(|&&(key, _, _)| key == id) else {
        return Err("Choose a print scaling option.".into());
    };
    change_scaling(session, label, scaling)
}

fn change_scaling(session: Session, label: &str, scaling: PageScaling) -> Result<(), String> {
    let patch = PageSettings { scaling: Some(scaling), ..Default::default() };
    change_setup(session, label, patch, |settings| scaling_matches(settings, scaling))
}

pub fn set_print_percentage(session: Session, text: &str) -> Result<(), String> {
    change_scaling(session, "Adjust print scaling", PageScaling::AdjustTo(print_percentage(text)?))
}

pub fn set_print_fit(session: Session, width: &str, height: &str) -> Result<(), String> {
    let (wide, tall) = (fit_pages(width)?, fit_pages(height)?);
    // Reject a target the preview cannot plan before committing a worksheet edit.
    if [wide, tall].into_iter().flatten().any(|n| usize::from(n) > MAX_PRINT_PAGES) {
        return Err(format!("Print preview supports fit targets up to {MAX_PRINT_PAGES} pages."));
    }
    change_scaling(session, "Fit to pages", PageScaling::FitTo { wide, tall })
}

fn current_first_page(settings: &calc_skin::print::PageSettings) -> &str {
    if settings.flag("pageSetup", "useFirstPageNumber", false) {
        settings.get("pageSetup", "firstPageNumber").unwrap_or("1")
    } else {
        "Auto"
    }
}

/// Apply just the changed header and footer options. Leave the six section
/// strings and the choice of different first and even pages intact.
pub fn set_print_numbering(session: Session, first: &str, scale: bool, align: bool) -> Result<(), String> {
    let preview = session.mounted::<Preview>();
    let (number, scaled, aligned) = preview.document.with_untracked(|current| {
        let (_, doc, _) = current.as_ref()?;
        Some((
            current_first_page(&doc.settings).to_owned(),
            doc.settings.flag("headerFooter", "scaleWithDoc", true),
            doc.settings.flag("headerFooter", "alignWithMargins", true),
        ))
    }).ok_or("Open a print preview before changing Page Setup.")?;
    let mut patch = PageSettings::default();
    if first != number {
        let parsed = first_page_number(first)?;
        if first_page_number(&number) != Ok(parsed) {
            patch.first_page_number = Some(parsed);
        }
    }
    patch.scale_with_document = (scale != scaled).then_some(scale);
    patch.align_with_margins = (align != aligned).then_some(align);
    let unchanged = patch == PageSettings::default();
    change_setup(session, "Change page numbering and header and footer options", patch, |_| unchanged)
}

const HEADER_FIELDS: [(&str, &str); 6] = [
    ("oddHeader", "Header"), ("oddFooter", "Footer"),
    ("firstHeader", "First page header"), ("firstFooter", "First page footer"),
    ("evenHeader", "Even page header"), ("evenFooter", "Even page footer"),
];

fn header_text(settings: &calc_skin::print::PageSettings, key: &str) -> String {
    // Match the textarea's newline normalization without rewriting untouched fields.
    settings.headers.get(key).map(|s| s.replace("\r\n", "\n").replace('\r', "\n")).unwrap_or_default()
}

/// Submit the normal, first and even header/footer pairs as a single Page Setup edit.
pub fn set_print_headers(session: Session, fields: [&str; 6], first: bool, even: bool) -> Result<(), String> {
    let preview = session.mounted::<Preview>();
    let (_, doc, _) = preview.document.get_untracked().ok_or("Open a print preview before changing Page Setup.")?;
    let settings = &doc.settings;
    let mut patch = PageSettings::default();
    let mut next = settings.clone();
    for (name, enabled, slot) in [
        ("differentFirst", first, &mut patch.different_first_page),
        ("differentOddEven", even, &mut patch.different_odd_even),
    ] {
        if enabled != settings.flag("headerFooter", name, false) {
            *slot = Some(enabled);
            next.sections.entry("headerFooter".into()).or_default().insert(name.into(), enabled.to_string());
        }
    }
    let slots = [
        &mut patch.header, &mut patch.footer, &mut patch.first_header, &mut patch.first_footer,
        &mut patch.even_header, &mut patch.even_footer,
    ];
    for (((key, label), value), slot) in HEADER_FIELDS.into_iter().zip(fields).zip(slots) {
        if value == header_text(settings, key) {
            continue;
        }
        if value.encode_utf16().count() > 255 {
            return Err(format!("{label} must be 255 characters or fewer, including field codes."));
        }
        header_runs(value, &header_context(&doc, 0, "", ""))?;
        *slot = Some(value.to_owned());
        next.headers.insert(key.into(), value.to_owned());
    }
    // A flag change can expose an imported field that was previously inactive.
    for index in 0..doc.plan.page_count().min(3) {
        let context = header_context(&doc, index, "", "");
        for footer in [false, true] {
            header_runs(page_header(&next, index, context.page, footer), &context)?;
        }
    }
    let unchanged = patch == PageSettings::default();
    change_setup(session, "Change print headers and footers", patch, |_| unchanged)
}

// Read the saved lines, including breaks outside this preview's scope
// and those currently ignored by Fit to. The plan also has automatic cuts.
fn stored_breaks(lines: &[calc_skin::print::PageBreak], limit: u32) -> Result<Vec<u32>, &'static str> {
    let mut numbers = Vec::new();
    for line in lines.iter().filter(|b| b.manual) {
        if !(1..limit).contains(&line.id) {
            return Err("The worksheet contains a manual page break outside the editable range.");
        }
        numbers.push(line.id + 1);
    }
    numbers.sort_unstable();
    numbers.dedup();
    Ok(numbers)
}

/// Replace the worksheet's manual breaks in one Page Setup edit.
pub fn set_print_breaks(session: Session, rows: &str, columns: &str) -> Result<(), String> {
    let rows = manual_break_lines(rows, true)?;
    let columns = manual_break_lines(columns, false)?;
    let preview = session.mounted::<Preview>();
    let (_, doc, _) = preview.document.get_untracked().ok_or("Open a print preview before changing Page Setup.")?;
    let patch = PageSettings {
        row_breaks: (rows != stored_breaks(&doc.settings.row_breaks, super::LAST_ROW)?).then_some(rows),
        column_breaks: (columns != stored_breaks(&doc.settings.column_breaks, super::LAST_COLUMN)?).then_some(columns),
        ..Default::default()
    };
    let unchanged = patch.row_breaks.is_none() && patch.column_breaks.is_none();
    change_setup(session, "Change manual page breaks", patch, |_| unchanged)
}

// A title field takes a single whole-axis band. Check it before closing
// the current preview, and compare the same absolute spelling as Page Setup.
fn title_band(text: &str, rows: bool) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(String::new());
    }
    let invalid = if rows {
        "Enter one row range such as $1:$2, or leave it blank."
    } else {
        "Enter one column range such as $A:$B, or leave it blank."
    };
    let endpoint = |part: &str| {
        let part = part.trim();
        let bare = part.strip_prefix('$').unwrap_or(part);
        if rows && bare.bytes().all(|b| b.is_ascii_digit()) {
            address::parse_address(&format!("A{bare}")).map(|(row, _)| row)
        } else if !rows && bare.bytes().all(|b| b.is_ascii_alphabetic()) {
            address::parse_address(&format!("{bare}1")).map(|(_, col)| col)
        } else {
            None
        }
    };
    let (a, b) = text.split_once(':').ok_or(invalid)?;
    let first = endpoint(a).ok_or(invalid)?;
    let last = endpoint(b).ok_or(invalid)?;
    let limit = if rows { super::LAST_ROW } else { super::LAST_COLUMN };
    if first > last || (first == 1 && last == limit) {
        return Err(invalid);
    }
    Ok(if rows {
        format!("${first}:${last}")
    } else {
        format!("${}:${}", address::column_letters(first), address::column_letters(last))
    })
}

/// Replace both repeated bands in a single worksheet edit.
pub fn set_print_titles(session: Session, rows: &str, columns: &str) -> Result<(), String> {
    let rows = title_band(rows, true)?;
    let columns = title_band(columns, false)?;
    let (_, doc, _) = session.mounted::<Preview>().document.get_untracked()
        .ok_or("Open a print preview before changing Page Setup.")?;
    let patch = PageSettings { print_titles: Some(join_title_bands(&rows, &columns)), ..Default::default() };
    let unchanged = title_bands(&doc.print_titles) == [rows, columns];
    change_setup(session, "Change print titles", patch, |_| unchanged)
}

fn current_margins(settings: &calc_skin::print::PageSettings) -> PageMargins {
    let normal = PageMargins::NORMAL;
    let inches = |name, default| settings.number("pageMargins", name, default);
    PageMargins {
        left: inches("left", normal.left), right: inches("right", normal.right),
        top: inches("top", normal.top), bottom: inches("bottom", normal.bottom),
        header: inches("header", normal.header), footer: inches("footer", normal.footer),
    }
}

pub fn set_print_margins(session: Session, fields: [&str; 6]) -> Result<(), String> {
    let margins = print_margins(fields)?;
    let preview = session.mounted::<Preview>();
    // Keep an invalid edit in the form. Committing it first would leave
    // the worksheet without a printable page and close the preview.
    if preview.document.with_untracked(|current| current.as_ref().is_some_and(|(_, doc, _)| {
        doc.plan.paper_width - margins.left * 96. - margins.right * 96. <= 0.
            || doc.plan.paper_height - margins.top * 96. - margins.bottom * 96. <= 0.
    })) {
        return Err("The margins leave no printable area on this paper.".into());
    }
    let patch = PageSettings { margins: Some(margins), ..Default::default() };
    change_setup(session, "Change print margins", patch, |settings| current_margins(settings) == margins)
}

pub fn set_orientation(session: Session, id: &str) -> Result<(), String> {
    let Some(&(_, label, orientation)) = ORIENTATIONS.iter().find(|&&(key, _, _)| key == id) else {
        return Err("Choose a page orientation.".into());
    };
    let patch = PageSettings { orientation: Some(orientation), ..Default::default() };
    change_setup(session, label, patch, |settings| current_orientation(settings) == id)
}

pub fn set_paper(session: Session, id: &str) -> Result<(), String> {
    let code = id.parse::<u16>().ok();
    let Some(&(paper, label)) = PAPERS.iter().find(|&&(key, _)| Some(key) == code) else {
        return Err("Choose a paper size.".into());
    };
    let patch = PageSettings { paper_size: Some(paper), ..Default::default() };
    change_setup(session, label, patch, |settings| current_paper(settings) == code)
}

const PAGE_ORDERS: [(&str, &str, PageOrder); 2] = [
    ("down", "Down, then over", PageOrder::DownThenOver),
    ("over", "Over, then down", PageOrder::OverThenDown),
];

fn current_page_order(settings: &calc_skin::print::PageSettings) -> &'static str {
    if settings.get("pageSetup", "pageOrder") == Some("overThenDown") { "over" } else { "down" }
}

/// Repaginate through Page Setup so printed numbers, headers and jump targets
/// all follow the worksheet's page order.
pub fn set_page_order(session: Session, id: &str) -> Result<(), String> {
    let Some(&(_, label, order)) = PAGE_ORDERS.iter().find(|&&(key, _, _)| key == id) else {
        return Err("Choose a page order.".into());
    };
    let patch = PageSettings { page_order: Some(order), ..Default::default() };
    change_setup(session, label, patch, |settings| current_page_order(settings) == id)
}

fn current_errors(settings: &calc_skin::print::PageSettings) -> PrintErrors {
    match settings.get("pageSetup", "errors") {
        Some("blank") => PrintErrors::Blank,
        Some("dash") => PrintErrors::Dashes,
        Some("NA") => PrintErrors::NotAvailable,
        _ => PrintErrors::Displayed,
    }
}

pub fn set_errors(session: Session, id: &str) -> Result<(), String> {
    let errors = print_error_mode(id).ok_or("Choose how to print cell errors.")?;
    let patch = PageSettings { errors: Some(errors), ..Default::default() };
    change_setup(session, "Print cell errors", patch, |settings| current_errors(settings) == errors)
}

pub fn set_gridlines(session: Session, enabled: bool) -> Result<(), String> {
    let patch = PageSettings { gridlines: Some(enabled), ..Default::default() };
    change_setup(session, "Print gridlines", patch, |settings| settings.print_gridlines() == enabled)
}

pub fn set_headings(session: Session, enabled: bool) -> Result<(), String> {
    let patch = PageSettings { headings: Some(enabled), ..Default::default() };
    change_setup(session, "Print headings", patch, |settings| {
        settings.flag("printOptions", "headings", false) == enabled
    })
}

fn notes_at_end(settings: &calc_skin::print::PageSettings) -> bool {
    settings.get("pageSetup", "cellComments") == Some("atEnd")
}

// The preview only accepts None and At end of sheet. As displayed on
// sheet still requires in-place note layout and is refused by the host.
pub fn set_notes_at_end(session: Session, enabled: bool) -> Result<(), String> {
    let comments = if enabled { PrintComments::AtEndOfSheet } else { PrintComments::None };
    let patch = PageSettings { comments: Some(comments), ..Default::default() };
    change_setup(session, "Print notes at end of sheet", patch, |settings| notes_at_end(settings) == enabled)
}

pub fn set_black_and_white(session: Session, enabled: bool) -> Result<(), String> {
    let patch = PageSettings { black_and_white: Some(enabled), ..Default::default() };
    change_setup(session, "Black and white", patch, |settings| {
        settings.flag("pageSetup", "blackAndWhite", false) == enabled
    })
}

pub fn set_draft_quality(session: Session, enabled: bool) -> Result<(), String> {
    let patch = PageSettings { draft_quality: Some(enabled), ..Default::default() };
    change_setup(session, "Draft quality", patch, |settings| {
        settings.flag("pageSetup", "draft", false) == enabled
    })
}

pub fn center_horizontally(session: Session, enabled: bool) -> Result<(), String> {
    let patch = PageSettings { center_horizontally: Some(enabled), ..Default::default() };
    change_setup(session, "Center horizontally", patch, |settings| {
        settings.flag("printOptions", "horizontalCentered", false) == enabled
    })
}

pub fn center_vertically(session: Session, enabled: bool) -> Result<(), String> {
    let patch = PageSettings { center_vertically: Some(enabled), ..Default::default() };
    change_setup(session, "Center vertically", patch, |settings| {
        settings.flag("printOptions", "verticalCentered", false) == enabled
    })
}

fn change_setup(
    session: Session,
    label: &str,
    patch: PageSettings,
    unchanged: impl FnOnce(&calc_skin::print::PageSettings) -> bool,
) -> Result<(), String> {
    edit_preview(session, |target, scope, doc| {
        let sheet = target.sheet;
        Ok((!unchanged(&doc.settings)).then(|| {
            let batch = target.batch(label, ModelChange::PageSetup { sheet, settings: Box::new(patch) });
            (batch, scope)
        }))
    })
}

/// Keep the current pages available for correction if a local reference is invalid.
pub fn set_print_area(session: Session, text: &str) -> Result<(), String> {
    edit_preview(session, |target, scope, doc| {
        if scope == Scope::Selection {
            return Err("Choose Print Active Sheet before editing the print area.".into());
        }
        let mut ranges = Vec::new();
        if !text.trim().is_empty() {
            for part in text.split(',') {
                if ranges.len() == 128 {
                    return Err("Enter at most 128 print ranges.".into());
                }
                let part = part.trim();
                let range = dna_kit::dialogs::parse_range(part, target.sheet).map(dna_kit::dialogs::absolute_area)
                    .or_else(|| title_band(part, true).ok())
                    .or_else(|| title_band(part, false).ok())
                    .filter(|s| !s.is_empty())
                    .ok_or("Enter ranges on this sheet separated by commas, such as B2:C3,E6:F7.")?;
                ranges.push(range);
            }
        }
        let area = ranges.join(",");
        if area == doc.print_area {
            return Ok(None);
        }
        let settings = Box::new(PageSettings { print_area: Some(area), ..Default::default() });
        let batch = target.batch("Change print area", ModelChange::PageSetup { sheet: target.sheet, settings });
        Ok(Some((batch, Scope::Sheet)))
    })
}

/// Save the exact selection shown in preview, then show the resulting worksheet pages.
pub fn edit_print_area(session: Session, edit: PrintAreaEdit) -> Result<(), String> {
    edit_preview(session, |target, scope, _| {
        if !scope.area_edits().iter().any(|&(_, allowed)| allowed == edit) {
            return Err("Choose Print Selection to set or add an area, or Print Active Sheet to clear it.".into());
        }
        Ok(Some((edit.batch(target), Scope::Sheet)))
    })
}

fn edit_preview(
    session: Session,
    change: impl FnOnce(&dna_kit::dialog::Target, Scope, &WorksheetPrint) -> Result<Option<(calc_skin::Batch, Scope)>, String>,
) -> Result<(), String> {
    let preview = session.mounted::<Preview>();
    let (stamp, doc, scope) = preview.document.get_untracked().ok_or("Open a print preview before changing Page Setup.")?;
    let key = doc.plan.pages.first().ok_or("There is nothing to print.")?.body.0;
    let sheet = Sheet(key.0, key.1);
    if session.stamp() != Some(stamp) || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle) {
        return Err("Refresh the preview before changing Page Setup.".into());
    }
    let target = dna_kit::dialog::Target::selection(session)?;
    if target.sheet != sheet {
        return Err("Refresh the preview after switching worksheets.".into());
    }
    if scope == Scope::Selection && target.areas != preview.selection.get_untracked() {
        return Err("Refresh the preview after changing the selection.".into());
    }
    let Some((batch, next)) = change(&target, scope, &doc)? else { return Ok(()) };
    // The old print button and page limits no longer describe the requested pages.
    cancel(session);
    let ticket = preview.generation.get_untracked();
    let view = session.view();
    session.submit_then_with_stamp(batch, move |accepted| {
        if preview.generation.get_untracked() == ticket && session.view() == view
            && accepted.workbook == stamp.workbook
            && session.stamp().is_some_and(|current| current == stamp || current == accepted)
            && session.active().map(|k| Sheet(k.0, k.1)) == Some(target.sheet)
            && (scope != Scope::Selection || super::selected_areas(session) == target.areas)
            && let Err(reason) = open_at(session, next, accepted)
        {
            session.refuse(Refusal::Invalid { reason });
        }
    });
    Ok(())
}

/// Whether a print preview is on the stage.
pub fn is_open(session: Session) -> bool {
    session.mounted::<Preview>().document.with_untracked(Option::is_some)
}

pub fn cancel(session: Session) -> bool {
    let preview = session.mounted::<Preview>();
    preview
        .generation
        .update(|value| *value = value.wrapping_add(1));
    let pages = preview.document.try_with_untracked(|shown| shown.as_ref().map(|(_, doc, _)| doc.plan.page_count())).flatten();
    let closed = match preview.job.try_get_untracked().flatten() {
        Some(Job { preview: true, .. }) => ServiceOutcome::Previewed { pages: pages.unwrap_or(0) as u32 },
        _ => ServiceOutcome::Cancelled,
    };
    preview.finish(session, closed);
    pages.is_some()
}

fn header_context<'a>(doc: &'a WorksheetPrint, index: usize, date: &'a str, time: &'a str) -> HeaderContext<'a> {
    HeaderContext {
        page: doc.plan.page_number(index),
        pages: doc.plan.page_count(),
        sheet: &doc.sheet,
        book: &doc.book,
        date,
        time,
    }
}

fn runs(
    doc: &WorksheetPrint,
    index: usize,
    footer: bool,
    date: &str,
    time: &str,
) -> Result<[Vec<HeaderRun>; 3], String> {
    let context = header_context(doc, index, date, time);
    header_runs(page_header(&doc.settings, index, context.page, footer), &context)
}

// A page-wide CSS filter turns even plain text into a bitmap in Firefox
// PDFs. Apply the grayscale weights to ink and fills, filtering only images.
fn print_color(rgb: [u8; 3], monochrome: bool) -> String {
    if !monochrome {
        return rgb_css(rgb);
    }
    let [red, green, blue] = rgb.map(f64::from);
    let gray = (0.2126 * red + 0.7152 * green + 0.0722 * blue).round() as u8;
    rgb_css([gray; 3])
}

fn header_color(color: String, monochrome: bool) -> String {
    if monochrome && let Some(hex) = color.strip_prefix('#')
        && let Ok(value) = u32::from_str_radix(hex, 16)
    {
        let [_, r, g, b] = value.to_be_bytes();
        return print_color([r, g, b], true);
    }
    color
}

fn header(
    doc: &WorksheetPrint,
    index: usize,
    footer: bool,
    date: &str,
    time: &str,
) -> impl IntoView + use<> {
    let scale = if doc.settings.flag("headerFooter", "scaleWithDoc", true) {
        doc.plan.scale
    } else {
        1.
    };
    let margins = doc.plan.margins;
    let sides = if doc.settings.flag("headerFooter", "alignWithMargins", true) {
        [margins[0], margins[1]]
    } else {
        [67.2; 2]
    };
    let monochrome = doc.settings.flag("pageSetup", "blackAndWhite", false);
    let sections = runs(doc,index,footer,date,time).expect("validated before publishing preview")
        .into_iter().map(|section| {
            let text = section.into_iter().map(|run| view! {
                <span style:font-family=run.font style:font-size=format!("{}pt",run.points*scale)
                    style:font-weight=run.bold.then_some("bold") style:font-style=run.italic.then_some("italic")
                    style:color=header_color(run.color,monochrome) style:vertical-align=match run.script { 1=>"super", -1=>"sub", _=>"baseline" }
                    style:text-decoration-style=(run.underline==2).then_some("double")
                    style:text-decoration-line=match (run.underline>0,run.strike) {
                        (true,true)=>"underline line-through",(true,false)=>"underline",(false,true)=>"line-through",_=>"none"
                    }>{run.text}</span>
            }).collect_view();
            view! { <span>{text}</span> }
        }).collect_view();
    view! { <div class="dna-print-heading" style:left=px(sides[0]) style:right=px(sides[1])
    style:top=(!footer).then(||px(margins[4])) style:bottom=footer.then(||px(margins[5]))>{sections}</div> }
}

fn px(value: f64) -> String {
    format!("{value}px")
}

/// UI27 g12-cut and q4-merge. The text belongs to the page containing
/// its alignment point in the full merge, independent of page order.
fn merge_position(
    layout: &super::GridMetrics,
    merge: super::Area,
    horizontal: H,
    vertical: calc_skin::VerticalAlignment,
) -> Key {
    use calc_skin::VerticalAlignment as V;
    let super::Area(first, last) = merge;
    let column = match horizontal {
        H::Right => layout.visible_col(last.3, false, last.3),
        H::Center | H::CenterAcrossSelection => {
            let middle = (layout.col_start(first.3) + layout.col_start(last.3 + 1)) / 2.;
            layout.col_at(middle, last.3)
        }
        _ => layout.visible_col(first.3, true, last.3),
    };
    let row = match vertical {
        V::Bottom => layout.visible_row(last.2, false, last.2),
        V::Center | V::Distributed => {
            let middle = (layout.row_start(first.2) + layout.row_start(last.2 + 1)) / 2.;
            layout.row_at(middle, last.2)
        }
        _ => layout.visible_row(first.2, true, last.2),
    };
    Key(first.0, first.1, row, column)
}

fn region(
    doc: &WorksheetPrint,
    region: &PrintRegion,
    cells: &BTreeMap<Key, &WorkbookCell>,
    pending: RwSignal<usize>,
    failed: RwSignal<bool>,
) -> impl IntoView + use<> {
    let monochrome = doc.settings.flag("pageSetup", "blackAndWhite", false);
    let rgb = |value| print_color(value, monochrome);
    let layout = worksheet_metrics(&doc.geometry);
    let first = region.area.0;
    let last = region.area.1;
    // Use worksheet coordinates for each fragment before page scaling.
    let drawings = (!doc.charts.is_empty() || !doc.pictures.is_empty() || !doc.controls.is_empty() || !doc.open_notes.is_empty()).then(|| {
        let left = |x| px(x - layout.col_start(first.3));
        let top = |y| px(y - layout.row_start(first.2));
        let charts = doc.charts.iter().enumerate().filter_map(|(index, (frame, image))| {
            let rect = frame.rect(&layout, 1.);
            if !rect.intersects(&layout, region) {
                return None;
            }
            pending.update(|count| *count += 1);
            Some((doc.chart_layers.get(index).copied().unwrap_or(0), view! {
                <img data-print-chart=image.label.clone() alt=image.label.clone()
                    style:position="absolute" style:left=left(rect.x) style:top=top(rect.y)
                    style:width=px(rect.width) style:height=px(rect.height)
                    on:load=move |_| { pending.try_update(|count| *count -= 1); }
                    on:error=move |_| { failed.try_set(true); }
                    src=image.data_url.clone() />
            }.into_any()))
        });
        let pictures = doc.pictures.iter().filter_map(|drawing| {
            if let Some(appearance) = &drawing.appearance {
                let degrees = appearance.rotation;
                let rect = drawing.frame?.rect(&layout, 1.).unturned(degrees);
                let bounds = rect.turned_extent(degrees);
                // A horizontal or vertical line has no area to intersect with; the region clips it.
                if bounds.width > 0. && bounds.height > 0. && !bounds.intersects(&layout, region) {
                    return None;
                }
                let markup = super::objects::shape_markup(appearance, &BTreeMap::new(), rect.width, rect.height, 1.)?;
                return Some((drawing.layer, view! {
                    <div data-print-shape=drawing.name.clone() style:position="absolute"
                        style:left=left(rect.x) style:top=top(rect.y) style:width=px(rect.width) style:height=px(rect.height)
                        style:transform=(degrees != 0.).then(|| format!("rotate({degrees}deg)")) use:styled=markup />
                }.into_any()));
            }
            let style = super::objects::PictureStyle::of(drawing)?;
            let degrees = drawing.rotation as f64 / 60_000.;
            let rect = drawing.frame?.rect(&layout, 1.).unturned(degrees);
            if !rect.turned_extent(degrees).intersects(&layout, region) {
                return None;
            }
            let image = drawing.picture.as_ref()?;
            let src = image.data_url.clone()?;
            let [x, y, width, height] = style.crop_box();
            pending.update(|count| *count += 1);
            Some((drawing.layer, view! {
                <div data-print-picture=drawing.name.clone() style:position="absolute" style:overflow="hidden"
                    style:left=left(rect.x) style:top=top(rect.y) style:width=px(rect.width) style:height=px(rect.height)
                    style:transform=style.transform()>
                    <img alt=image.description.clone().unwrap_or_else(|| drawing.name.clone())
                        style:position="absolute" style:left=x style:top=y style:width=width style:height=height
                        on:load=move |_| { pending.try_update(|count| *count -= 1); }
                        on:error=move |_| { failed.try_set(true); }
                        src=src />
                </div>
            }.into_any()))
        });
        let mut drawn: Vec<_> = charts.chain(pictures).collect();
        drawn.sort_by_key(|&(layer, _)| layer);
        let drawn = drawn.into_iter().map(|(_, object)| object).collect_view();
        let controls = doc.controls.iter().filter_map(|control| {
            let rect = control.frame?.rect(&layout, 1.);
            rect.intersects(&layout, region).then(|| view! {
                <div data-print-control=control.name.clone() style:position="absolute"
                    style:left=left(rect.x) style:top=top(rect.y) style:width=px(rect.width) style:height=px(rect.height)
                    use:styled=super::objects::control_face(control, rect.width, rect.height, 1.) />
            })
        }).collect_view();
        let notes = doc.open_notes.iter().filter_map(|note| {
            let rect = note.look.frame().rect(&layout, 1.);
            rect.intersects(&layout, region).then(|| {
                let (x, y) = (layout.col_start(first.3), layout.row_start(first.2));
                let place = super::reviews::NotePlace {
                    rect: calc_skin::ObjectRect { x: rect.x - x, y: rect.y - y, ..rect },
                    corner: (layout.col_start(note.at.3 + 1) - x, layout.row_start(note.at.2) - y),
                    scale: 1.,
                };
                // In black and white the text is black, while the boxes keep their fill (Excel 16.0.20625, dc-971p.57).
                let mut look = note.look.clone();
                if monochrome {
                    look.runs.iter_mut().for_each(|run| run.color = None);
                }
                super::reviews::open_note(note.at, &note.text, &look, place)
            })
        }).collect_view();
        view! { <div style:position="absolute" style:left="0" style:top="0" style:overflow="hidden"
            style:width=px(region.width) style:height=px(region.height)>
            <div style:position="absolute" style:inset="0" style:filter=monochrome.then_some("grayscale(1)")>{drawn}{controls}</div>{notes}</div> }
    });
    let rows = (first.2..=last.2)
        .filter(|&r| layout.height(r) > 0.)
        .map(|r| (r, 0))
        .collect::<Vec<_>>();
    let cols = (first.3..=last.3)
        .filter(|&c| layout.width(c) > 0.)
        .map(|c| (c, 0))
        .collect::<Vec<_>>();
    let slots = merged::slots(&doc.geometry.merges, &rows, &cols);
    let headings = doc.settings.flag("printOptions", "headings", false);
    let grid = doc.settings.print_gridlines();
    let errors = current_errors(&doc.settings);
    let widths = cols
        .iter()
        .map(|&(c, _)| view! {<col style:width=px(layout.width(c))/>})
        .collect_view();
    let column_labels =
        (headings && region.y == layout.header_h).then(|| {
            let labels = cols.iter().map(|&(col,_)|view! {
            <span style:width=px(layout.width(col))>{address::column_letters(col)}</span>
        }).collect_view();
            view! { <div class="dna-print-columns" style:height=px(layout.header_h)>{labels}</div> }
        });
    let row_labels = (headings && region.x == layout.header_w).then(|| {
        let labels = rows
            .iter()
            .map(|&(row, _)| view! {<span style:height=px(layout.height(row))>{row}</span>})
            .collect_view();
        view! { <div class="dna-print-rows" style:width=px(layout.header_w)>{labels}</div> }
    });
    let rows = rows.iter().map(|&(row,_)| {
        let values = cols.iter().filter_map(|&(col,_)| {
            let key = Key(first.0,first.1,row,col);
            let slot = slots.get(&(row,col)).copied();
            let piece = match slot {
                Some(merged::Slot::Covered) => return None,
                Some(merged::Slot::Host(piece)) => Some(piece),
                None => None,
            };
            // Keep the borders on their own fragments. Only the fragment at
            // the alignment point gets the anchor's text and number format.
            let mut cell = cells.get(&key).copied();
            let mut shift = None;
            if let Some(piece) = piece
                && let Some(anchor) = cells.get(&piece.merge.0).copied()
                && merged::extent(key, slot) != piece.merge
            {
                let align = anchor.alignment;
                let horizontal = alignment::horizontal(align.horizontal, Some(&anchor.shown.value));
                let point = merge_position(&layout, piece.merge, horizontal, align.vertical);
                // A clipped print selection may not include the alignment
                // point at all. In that case keep the visible anchor.
                if doc.plan.pages.iter().flat_map(|p| &p.regions)
                    .any(|r| merged::overlaps(r.area, super::Area(point, point)))
                {
                    cell = None;
                    if (row..=piece.last.0).contains(&point.2) && (col..=piece.last.1).contains(&point.3) {
                        cell = Some(anchor);
                        let super::Area(a, b) = piece.merge;
                        let left = layout.col_start(a.3) - layout.col_start(col);
                        let right = layout.col_start(piece.last.1 + 1) - layout.col_start(b.3 + 1);
                        let top = if matches!(align.vertical, calc_skin::VerticalAlignment::Center | calc_skin::VerticalAlignment::Distributed) {
                            (layout.row_start(a.2) - layout.row_start(row)
                                + layout.row_start(b.2 + 1) - layout.row_start(piece.last.0 + 1)) / 2.
                        } else { 0. };
                        shift = Some((left, right, top));
                    }
                }
            }
            let align = cell.map(|c|c.alignment).unwrap_or_default();
            let horizontal = alignment::horizontal(align.horizontal,cell.map(|c|&c.shown.value));
            let font = cell.map(|c|c.font_effects).unwrap_or_default();
            let edges = super::borders::Sheet {
                cells,
                joined: &|a, b| merged::joined(&slots, &doc.geometry.merges, a, b),
                column: &|column| layout.width(column), row: &|row| layout.height(row),
                at: &|row, column| (layout.col_start(column), layout.row_start(row)),
                shown: &|at| at.2 >= first.2 && at.3 >= first.3 && layout.height(at.2) > 0. && layout.width(at.3) > 0.,
                color: &rgb, scale: 1., normal: doc.geometry.normal_face.as_ref(),
            }.paint(merged::extent(key, slot), cells.get(&key).copied());
            let indent = alignment::beside_icon(cell, horizontal, alignment::indent(align.indent, 1.), doc.geometry.normal_face.as_ref(), 1.);
            let face = cell.and_then(|c| c.face.as_deref());
            let text = cell.filter(|c| c.draws_text()).map(|c| {
                if matches!(c.shown.value,RawValue::Error(_)) {
                    match errors {
                        PrintErrors::Blank => return String::new(),
                        PrintErrors::Dashes => return "--".into(),
                        PrintErrors::NotAvailable => return "#N/A".into(),
                        PrintErrors::Displayed => {}
                    }
                }
                c.text.clone()
            }).unwrap_or_default();
            let across = if horizontal == H::CenterAcrossSelection && piece.is_none() && !text.is_empty() {
                alignment::across_width(key, &cols, cells, &slots, |c| layout.width(c))
            } else { 0. };
            let text_value = cell.is_some_and(|c| !c.wrap_text && matches!(c.shown.value, RawValue::Text(_)));
            let normal = doc.geometry.normal_face.as_ref();
            let em = alignment::em(face.or(normal), 1.);
            let turned = align.rotation != 0 && !text.is_empty();
            let overflow = (text_value && !align.shrink && !turned).then(|| {
                alignment::overflow(key, &text, horizontal, piece.is_some(), em, &cols, cells, &slots, |c| layout.width(c))
            }).flatten();
            let overflows = overflow.as_ref().is_some_and(|room| room.left + room.right > 0.);
            let number = cell.is_some_and(|c| matches!(c.shown.value, RawValue::Number { .. }));
            let figures = alignment::figures(&text);
            let classes = [
                alignment::horizontal_class(horizontal),alignment::vertical_class(align.vertical),
                if across > 0. || overflows {"dna-extend-across "} else {""},
                if turned {alignment::turned_class(key, align, piece.is_some(), cells)} else {""},
                if number || (text_value && figures) {"dna-number "} else {""},
                if font.bold {"dna-font-bold "} else {""},if font.italic {"dna-font-italic "} else {""},
                if font.underline.is_some() {"dna-font-underline "} else {""}, if font.strikethrough {"dna-font-strike"} else {""},
            ].concat();
            let shrink = align.shrink && piece.is_none();
            let general = cell.filter(|c| matches!(c.shown.value,RawValue::Number{..})).map(|c| alignment::NumberFit {
                general: c.general_number, digit: super::headings::digit(doc.geometry.default_digit_px), zoom: 1.,
                slack: face.or(normal).map_or(0., |face| face.number_slack()),
                icon: alignment::number_beside_icon(cell, horizontal, normal, 1.),
            });
            let entry = if turned {
                alignment::turned_text(text, align, false, None)
            } else if across > 0. {
                alignment::across_text(text, general, across, false, None)
            } else if !text.is_empty() && (general.is_some() || horizontal==H::Fill || shrink) {
                crate::fitting::fitted(text,general,horizontal==H::Fill,shrink,false,None)
            } else if cell.is_some_and(|c|c.wrap_text) || matches!(horizontal,H::Justify|H::Distributed) {
                let height = (row..=piece.map_or(row,|p|p.last.0)).map(|r|layout.height(r)).sum::<f64>();
                view! {<span class="dna-wrapped-text" style:max-height=px(height-1.)>{text}</span>}.into_any()
            } else if let Some(room) = &overflow {
                alignment::overflow_text(text, room, horizontal, layout.width(col), false, None)
            } else { text.into_any() };
            // Keep the full merge width for fitting and centering. The
            // fragment clips the text to its own page.
            let entry = if let Some((left, right, top)) = shift {
                view! {<span style:display="block" style:position="relative" style:top=px(top)
                    style:margin-left=px(left) style:margin-right=px(right)>{entry}</span>}.into_any()
            } else { entry };
            // Text that began on an earlier page goes on over this page's first empty cells.
            let incoming = alignment::landing(key, &cols, cells, &slots, |c| layout.width(c)).and_then(|landing| {
                let source = alignment::printed_before(key, cells, |c| layout.width(c) == 0.
                    || doc.plan.pages.iter().flat_map(|p| &p.regions).any(|r| merged::overlaps(r.area, {
                        let at = Key(key.0, key.1, row, c);
                        super::Area(at, at)
                    })))?;
                alignment::incoming(source, &landing, &doc.geometry.merges, normal, 1., layout.height(row),
                    horizontal == H::Left, source.font_color.map(rgb), |c| layout.width(c))
            });
            let style = CssText::of([
                ("--dna-cell-indent", indent),
                ("--dna-cell-below", cell.and_then(|cell| alignment::below(cell, doc.geometry.normal_face.as_ref(), 1.))),
                ("--dna-sheet-cell-fill", cells.get(&key).and_then(|c| c.display_fill()).map(rgb)),
                ("color", cell.and_then(|c| c.font_color).map(rgb)),
                ("border-right-color", edges.end),
                ("border-bottom-color", edges.bottom),
            ]).and(edges.layers).and(face.map(|face| face.css(1., None)));
            Some(view! {<td class=classes style=style colspan=piece.map(|p|p.columns) rowspan=piece.map(|p|p.rows)>{entry}{incoming}</td>})
        }).collect_view();
        view! { <tr style:height=px(layout.height(row)) style=("--dna-sheet-row",px(layout.height(row)))>{values}</tr> }
    }).collect_view();
    let digit = super::headings::digit(doc.geometry.default_digit_px);
    let table_style = CssText(format!("width:{};", px(region.width)))
        .and(doc.geometry.normal_face.as_ref().map(|face| face.css(1., Some(digit))));
    view! { <div class="dna-print-region" style:left=px(region.x) style:top=px(region.y)>
        {column_labels}{row_labels}
        <table class:dna-sheet-gridlines-hidden=!grid style=table_style>
            <colgroup>{widths}</colgroup><tbody>{rows}</tbody>
        </table>
        {drawings}
    </div> }
}

// Use the application's linked stylesheet, as in the desktop print frame. The
// preview's page policy does not allow an inline stylesheet. Restore the sheet
// when this preview is replaced, closed or unmounted.
fn paper_rule(width: f64, height: f64) -> Option<()> {
    use leptos::wasm_bindgen::JsCast;
    let sheet = || {
        document()
            .query_selector("link[rel=stylesheet]")
            .ok()??
            .dyn_into::<web_sys::HtmlLinkElement>()
            .ok()?
            .sheet()?
            .dyn_into::<web_sys::CssStyleSheet>()
            .ok()
    };
    let index = sheet()?
        .insert_rule(&format!(
            "@page {{ size: {width}px {height}px; margin: 0 }}"
        ))
        .ok()?;
    on_cleanup(move || {
        if let Some(styles) = sheet() {
            let _ = styles.delete_rule(index);
        }
    });
    Some(())
}

// These are positions in the preview, independent of the worksheet's
// first page number. Leave the authored headers and total page count intact.
fn page_range(from: &str, to: &str, count: usize) -> Option<std::ops::RangeInclusive<usize>> {
    let bound = |text: &str, default| {
        let text = text.trim();
        if text.is_empty() {
            Some(default)
        } else if text.bytes().all(|b| b.is_ascii_digit()) {
            text.parse::<usize>().ok()
        } else {
            None
        }
    };
    let first = bound(from, 1)?;
    let last = bound(to, count)?;
    (1 <= first && first <= last && last <= count).then_some(first..=last)
}

// The page range uses positions. Give each jump destination its printed
// number and body too, so a custom first number cannot obscure the position.
fn page_label(position: usize, number: u32, body: Option<calc_skin::grid::Area>) -> String {
    let target = match body {
        Some(area) => address::local_area(area.area().expect("validated print region")),
        None => "Notes".into(),
    };
    if position == number as usize {
        format!("{position} · {target}")
    } else {
        format!("{position} · Page {number} · {target}")
    }
}

fn setup_choice(
    session: Session,
    name: &'static str,
    label: &'static str,
    current: Option<String>,
    custom: &'static str,
    choices: impl Iterator<Item = (String, &'static str)>,
    change: fn(Session, &str) -> Result<(), String>,
) -> impl IntoView {
    let options = choices.map(|(id, text)| {
        let selected = current.as_ref() == Some(&id);
        view! { <option value=id selected=selected>{text}</option> }
    }).collect_view();
    let unknown = current.is_none();
    view! {
        <select data-dnacalc=name aria-label=label
            disabled=move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle)
            on:change=move |event| {
                let select = event_target::<web_sys::HtmlSelectElement>(&event);
                if let Err(reason) = change(session, &select.value()) {
                    select.set_value(current.as_deref().unwrap_or(""));
                    session.refuse(Refusal::Invalid { reason });
                }
            }>
            {unknown.then(|| view! { <option value="" disabled selected>{custom}</option> })}
            {options}
        </select>
    }
}

fn setup_checkbox(
    session: Session,
    name: &'static str,
    label: &'static str,
    checked: bool,
    change: fn(Session, bool) -> Result<(), String>,
) -> impl IntoView {
    view! {
        <label><input type="checkbox" data-dnacalc=name checked=checked
            disabled=move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle)
            on:change=move |event| {
                let input = event_target::<web_sys::HtmlInputElement>(&event);
                if let Err(reason) = change(session, input.checked()) {
                    input.set_checked(checked);
                    session.refuse(Refusal::Invalid { reason });
                }
            }/>" "{label}</label>
    }
}

fn scaling_forms(session: Session, settings: &calc_skin::print::PageSettings) -> impl IntoView + use<> {
    // A fitted page has no authored percentage. Show its effective scale
    // in the preview summary only, so submitting 100 can leave fit mode.
    let percent = adjusted_percent(settings).map(|p| p.to_string()).unwrap_or_default();
    let [width, height] = fit_targets(settings).unwrap_or_default()
        .map(|n| if n == 0. { String::new() } else { n.to_string() });
    let input = NodeRef::<leptos::html::Input>::new();
    let wide = NodeRef::<leptos::html::Input>::new();
    let tall = NodeRef::<leptos::html::Input>::new();
    let disabled = move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle);
    view! {
        <form on:submit=move |event| {
            event.prevent_default();
            if let Some(input) = input.get_untracked()
                && let Err(reason) = set_print_percentage(session, &input.value())
            {
                session.refuse(Refusal::Invalid { reason });
            }
        }>
            <label>"Adjust to " <input node_ref=input data-dnacalc="print-percent" type="number" min="10" max="400"
                required disabled=disabled value=percent placeholder="Fit" />"% "</label>
            <button type="submit" data-dnacalc="print-apply-percent" disabled=disabled>"Apply"</button>
        </form>
        <form on:submit=move |event| {
            event.prevent_default();
            if let (Some(w), Some(h)) = (wide.get_untracked(), tall.get_untracked())
                && let Err(reason) = set_print_fit(session, &w.value(), &h.value())
            {
                session.refuse(Refusal::Invalid { reason });
            }
        }>
            <label>"Fit to " <input node_ref=wide data-dnacalc="print-wide" type="number" min="1" max=MAX_PRINT_PAGES
                disabled=disabled value=width placeholder="Auto" />" pages wide "</label>
            <label>"by " <input node_ref=tall data-dnacalc="print-tall" type="number" min="1" max=MAX_PRINT_PAGES
                disabled=disabled value=height placeholder="Auto" />" tall "</label>
            <button type="submit" data-dnacalc="print-apply-fit" disabled=disabled>"Fit"</button>
        </form>
    }
}

fn numbering_form(session: Session, settings: &calc_skin::print::PageSettings) -> impl IntoView + use<> {
    let first = NodeRef::<leptos::html::Input>::new();
    let scale = NodeRef::<leptos::html::Input>::new();
    let align = NodeRef::<leptos::html::Input>::new();
    let error = RwSignal::new(String::new());
    let disabled = move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle);
    view! {
        <details class="dna-print-options">
            <summary data-dnacalc="print-edit-numbering">"Page numbers and headers/footers"</summary>
            <form on:submit=move |event| {
                event.prevent_default();
                error.set(String::new());
                if let (Some(first), Some(scale), Some(align)) =
                    (first.get_untracked(), scale.get_untracked(), align.get_untracked())
                    && let Err(reason) = set_print_numbering(session, &first.value(), scale.checked(), align.checked())
                {
                    error.set(reason);
                }
            }>
                <label>"First page number " <input node_ref=first data-dnacalc="print-first-page"
                    value=current_first_page(settings).to_owned() size="10" placeholder="Auto" disabled=disabled /></label>
                <label><input node_ref=scale data-dnacalc="print-scale-headers" type="checkbox" disabled=disabled
                    checked=settings.flag("headerFooter", "scaleWithDoc", true) />"Scale with document"</label>
                <label><input node_ref=align data-dnacalc="print-align-headers" type="checkbox" disabled=disabled
                    checked=settings.flag("headerFooter", "alignWithMargins", true) />"Align with page margins"</label>
                <button type="submit" data-dnacalc="print-apply-numbering" disabled=disabled>"Apply"</button>
            </form>
            <span data-dnacalc="print-numbering-error" role="alert">{move || error.get()}</span>
        </details>
    }
}

fn header_form(session: Session, settings: &calc_skin::print::PageSettings) -> impl IntoView + use<> {
    let disabled = move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle);
    let inputs = [(); 6].map(|_| NodeRef::<leptos::html::Textarea>::new());
    let first = NodeRef::<leptos::html::Input>::new();
    let even = NodeRef::<leptos::html::Input>::new();
    let error = RwSignal::new(String::new());
    let fields = HEADER_FIELDS.into_iter().zip(inputs).map(|((key, label), input)| {
        view! {
            <label>{label}<textarea node_ref=input data-dnacalc=format!("print-{key}") rows="2"
                prop:value=header_text(settings, key) disabled=disabled /></label>
        }
    }).collect_view();
    view! {
        <details class="dna-print-options dna-print-headers">
            <summary data-dnacalc="print-edit-headers">"Edit headers and footers"</summary>
            <form on:input=move |_| error.set(String::new()) on:submit=move |event| {
                event.prevent_default();
                if let (Some(first), Some(even)) = (first.get_untracked(), even.get_untracked()) {
                    let text = inputs.map(|input| input.get_untracked().expect("mounted header field").value());
                    if let Err(reason) = set_print_headers(session, text.each_ref().map(String::as_str), first.checked(), even.checked()) {
                        error.set(reason);
                    }
                }
            }>
                <label><input node_ref=first data-dnacalc="print-different-first" type="checkbox" disabled=disabled
                    checked=settings.flag("headerFooter", "differentFirst", false) />"Different first page"</label>
                <label><input node_ref=even data-dnacalc="print-different-even" type="checkbox" disabled=disabled
                    checked=settings.flag("headerFooter", "differentOddEven", false) />"Different odd and even pages"</label>
                <span>"Use &L for left, &C for center, &R for right, &P for page, &N for total pages and && for an ampersand."</span>
                {fields}
                <button type="submit" data-dnacalc="print-apply-headers" disabled=disabled>"Apply headers and footers"</button>
                <span data-dnacalc="print-headers-error" role="alert">{move || error.get()}</span>
            </form>
        </details>
    }
}

fn area_form(session: Session, saved: String) -> impl IntoView {
    let error = RwSignal::new(String::new());
    let input = NodeRef::<leptos::html::Input>::new();
    let disabled = move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle);
    let selection = untrack(|| dna_kit::dialog::Target::selection(session)).ok()
        .map(|target| selected_print_area(&target)).filter(|area| !area.is_empty());
    let unavailable = selection.is_none();
    view! {
        <details class="dna-print-options">
            <summary data-dnacalc="print-edit-area">"Edit print area"</summary>
            <form on:input=move |_| error.set(String::new()) on:submit=move |event| {
                event.prevent_default();
                if let Some(input) = input.get_untracked()
                    && let Err(reason) = set_print_area(session, &input.value())
                {
                    error.set(reason);
                }
            }>
                <label>"Print area "<input node_ref=input data-dnacalc="print-area" disabled=disabled value=saved /></label>
                <button type="button" data-dnacalc="print-use-selection" disabled=move || unavailable || disabled()
                    on:click=move |_| {
                        if let (Some(input), Some(area)) = (input.get_untracked(), &selection) {
                            input.set_value(area);
                            error.set(String::new());
                        }
                    }>"Use selected cells"</button>
                <span>"Separate ranges with commas. Leave blank to clear the print area."</span>
                <button type="submit" data-dnacalc="print-apply-area" disabled=disabled>"Apply print area"</button>
                <span data-dnacalc="print-area-error" role="alert">{move || error.get()}</span>
            </form>
        </details>
    }
}

enum SheetBands<'a> {
    Titles(&'a str),
    Breaks(&'a calc_skin::print::PageSettings),
}

fn band_form(session: Session, bands: SheetBands<'_>) -> impl IntoView + use<> {
    let error = RwSignal::new(String::new());
    let rows = NodeRef::<leptos::html::Input>::new();
    let columns = NodeRef::<leptos::html::Input>::new();
    let apply: fn(Session, &str, &str) -> Result<(), String>;
    let (name, label, button, row_label, col_label, help, [row_text, col_text]) = match bands {
        SheetBands::Titles(saved) => {
            apply = set_print_titles;
            ("title", "Repeat rows and columns", "Apply print titles", "Rows to repeat at top ", "Columns to repeat at left ",
                "Enter ranges such as $1:$2 and $A:$B. Clear a box to stop repeating that band.",
                title_bands(saved).map(Ok))
        }
        SheetBands::Breaks(settings) => {
            apply = set_print_breaks;
            let text = |lines: &[_], limit| {
                stored_breaks(lines, limit).map(|numbers| numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", "))
            };
            ("break", "Manual page breaks", "Apply page breaks", "Before rows ", "Before columns ",
                "Enter worksheet numbers separated by commas. Clear a box to remove those breaks.",
                [text(&settings.row_breaks, super::LAST_ROW), text(&settings.column_breaks, super::LAST_COLUMN)])
        }
    };
    let fitted = matches!(bands, SheetBands::Breaks(settings) if fit_targets(settings).is_some());
    let invalid = row_text.as_ref().err().or(col_text.as_ref().err()).copied();
    let disabled = move || invalid.is_some() || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle);
    let target = untrack(|| dna_kit::dialog::Target::selection(session)).ok();
    let break_buttons = matches!(bands, SheetBands::Breaks(_)).then(|| {
        [
            (PageBreakEdit::Insert, "print-insert-break", "Insert at selection"),
            (PageBreakEdit::Remove, "print-remove-break", "Remove at selection"),
            (PageBreakEdit::Reset, "print-reset-breaks", "Reset all breaks"),
        ].into_iter().map(|(edit, id, label)| {
            let target = target.clone().filter(|target| edit.available(target));
            let unavailable = target.is_none();
            view! {
                <button type="button" data-dnacalc=id disabled=move || unavailable || disabled()
                    on:click=move |_| {
                        let (Some(target), Some(rows), Some(columns)) =
                            (&target, rows.get_untracked(), columns.get_untracked()) else { return };
                        if edit == PageBreakEdit::Reset {
                            rows.set_value("");
                            columns.set_value("");
                        } else {
                            let parse = |value: &str, axis| manual_break_lines(value, axis).map_err(|why| error.set(why));
                            let Ok(r) = parse(&rows.value(), true) else { return };
                            let Ok(c) = parse(&columns.value(), false) else { return };
                            let patch = edit.patch(target, Some(r), Some(c));
                            for (input, lines) in [(rows, patch.row_breaks), (columns, patch.column_breaks)] {
                                if let Some(lines) = lines {
                                    input.set_value(&lines.iter().map(u32::to_string).collect::<Vec<_>>().join(", "));
                                }
                            }
                        }
                        error.set(String::new());
                    }>{label}</button>
            }
        }).collect_view()
    });
    let selection_buttons = matches!(bands, SheetBands::Titles(_)).then(|| {
        [(true, "rows", rows), (false, "columns", columns)].into_iter().map(|(axis, name, input)| {
            let band = target.as_ref().and_then(|target| selected_title_band(target, axis));
            let unavailable = band.is_none();
            view! {
                <button type="button" data-dnacalc=format!("print-use-{name}") disabled=move || unavailable || disabled()
                    on:click=move |_| {
                        if let (Some(field), Some(text)) = (input.get_untracked(), &band) {
                            field.set_value(text);
                            error.set(String::new());
                        }
                    }>{format!("Use selected {name}")}</button>
            }
        }).collect_view()
    });
    view! {
        <details class="dna-print-options">
            <summary data-dnacalc=format!("print-edit-{name}s")>{label}</summary>
            <form on:input=move |_| error.set(String::new()) on:submit=move |event| {
                event.prevent_default();
                if let (Some(rows), Some(columns)) = (rows.get_untracked(), columns.get_untracked())
                    && let Err(reason) = apply(session, &rows.value(), &columns.value())
                {
                    error.set(reason);
                }
            }>
                <label>{row_label}<input node_ref=rows data-dnacalc=format!("print-{name}-rows") disabled=disabled
                    value=row_text.unwrap_or_default() /></label>
                <label>{col_label}<input node_ref=columns data-dnacalc=format!("print-{name}-columns") disabled=disabled
                    value=col_text.unwrap_or_default() /></label>
                {selection_buttons}
                {break_buttons}
                <span>{help}</span>
                {fitted.then_some("Fit to ignores manual breaks. Choose No Scaling or a percentage to use them.")}
                <button type="submit" data-dnacalc=format!("print-apply-{name}s") disabled=disabled>{button}</button>
                <span data-dnacalc=format!("print-{name}s-error") role="alert">{move || invalid.map(String::from).unwrap_or_else(|| error.get())}</span>
            </form>
        </details>
    }
}

fn margin_form(session: Session, current: PageMargins) -> impl IntoView {
    let disabled = move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle);
    let error = RwSignal::new(String::new());
    let inputs = [(); 6].map(|_| NodeRef::<leptos::html::Input>::new());
    let values = |m: PageMargins| [m.left, m.right, m.top, m.bottom, m.header, m.footer];
    let fields = ["Left", "Right", "Top", "Bottom", "Header", "Footer"]
        .into_iter().zip(inputs).zip(values(current)).map(|((name, input), value)| {
            view! {
                <label>{name}" "<input node_ref=input data-dnacalc=format!("print-margin-{}", name.to_lowercase())
                    type="number" min="0" max="100" step="any" required disabled=disabled value=value.to_string()/></label>
            }
        }).collect_view();
    view! {
        <details class="dna-print-options dna-print-margin-editor">
            <summary data-dnacalc="print-edit-margins">"Custom margins (inches)"</summary>
            <form on:input=move |_| error.set(String::new()) on:submit=move |event| {
                event.prevent_default();
                let text = inputs.map(|input| input.get_untracked().map(|field| field.value()).unwrap_or_default());
                if let Err(reason) = set_print_margins(session, text.each_ref().map(String::as_str)) {
                    error.set(reason);
                }
            }>
                {fields}
                <button type="button" data-dnacalc="print-normal-margins" disabled=disabled on:click=move |_| {
                    error.set(String::new());
                    for (input, value) in inputs.into_iter().zip(values(PageMargins::NORMAL)) {
                        if let Some(field) = input.get_untracked() {
                            field.set_value(&value.to_string());
                        }
                    }
                }>"Use Normal margins"</button>
                <button type="submit" data-dnacalc="print-apply-margins" disabled=disabled>"Apply margins"</button>
            </form>
            <span data-dnacalc="print-margin-error" role="alert">{move || error.get()}</span>
        </details>
    }
}

pub fn mount(session: Session) -> impl IntoView {
    let preview = session.mounted::<Preview>();
    serve_macros(session, preview);
    on_cleanup(move || preview.finish(session, ServiceOutcome::Cancelled));
    move || {
        let (stamp, doc, scope) = preview.document.get()?;
        if session.stamp() != Some(stamp) {
            return None;
        }
        let plan = &doc.plan;
        if paper_rule(plan.paper_width, plan.paper_height).is_none() {
            session.refuse(Refusal::Invalid {
                reason: "The browser could not apply the print paper size.".into(),
            });
            cancel(session);
            return None;
        }
        let cells = doc
            .cells
            .cells
            .iter()
            .map(|c| (c.at, c))
            .collect::<BTreeMap<_, _>>();
        let now = web_sys::js_sys::Date::new_0();
        let date = now
            .to_locale_date_string("default", &web_sys::js_sys::Object::new())
            .as_string()
            .unwrap_or_default();
        let time = now
            .to_locale_time_string("default")
            .as_string()
            .unwrap_or_default();
        let count = plan.page_count();
        let from = RwSignal::new(String::new());
        let to = RwSignal::new(String::new());
        let pages = Memo::new(move |_| page_range(&from.get(), &to.get(), count));
        let pending = RwSignal::new(0usize);
        let failed = RwSignal::new(false);
        let ready = Memo::new(move |_| pages.get().is_some() && pending.get() == 0 && !failed.get());
        let job = preview.job.get_untracked();
        let print = move || {
            if !ready.get_untracked() || session.stamp() != Some(stamp) {
                return;
            }
            let printed = window().print().is_ok();
            if !printed {
                session.refuse(Refusal::NotAvailableHere { capability: calc_skin::Capability::Printing, route: None });
            }
            // The browser does not say whether the person printed or cancelled its own dialog.
            if job.is_some_and(|job| preview.job.get_untracked() == Some(job)) {
                let pages = pages.get_untracked().map_or(0, Iterator::count) as u32;
                preview.finish(session, if printed { ServiceOutcome::Printed { pages } } else { ServiceOutcome::Cancelled });
            }
        };
        // PrintOut asks for no preview: the browser's dialog opens once the pages are drawn.
        if job.is_some_and(|job| !job.preview) {
            Effect::new(move |asked: Option<bool>| {
                let ready = ready.get();
                if ready && asked != Some(true) {
                    request_animation_frame(move || set_timeout(print, std::time::Duration::ZERO));
                }
                ready || asked == Some(true)
            });
        }
        let paper = (0..count).map(|_| NodeRef::<leptos::html::Article>::new()).collect::<Vec<_>>();
        let jump_options = (0..count).map(|index| {
            let position = index + 1;
            let label = page_label(position, plan.page_number(index), plan.pages.get(index).map(|p| p.body));
            view! { <option value=position.to_string()
                disabled=move || !pages.get().is_some_and(|range| range.contains(&position))>{label}</option> }
        }).collect_view();
        let zoom = preview.zoom;
        let show_margins = preview.show_margins;
        let current_zoom = zoom.get_untracked();
        let [left, right, top, bottom, header_top, footer_bottom] = plan.margins;
        let mut texts = doc.notes.iter().zip(&doc.note_marks);
        // The labels of every notes page are as wide as the widest one on the sheet.
        let comments = doc.note_marks.iter().flat_map(|marks| &marks.labels).any(|(_, label)| label == "Comment:");
        let sheets = (0..count).map(|index| {
            let body = if let Some(page) = plan.pages.get(index) {
                let regions = page.regions.iter().map(|r|region(&doc,r,&cells,pending,failed)).collect_view();
                view! { <div class="dna-print-body" style:left=px(page.offset_x) style:top=px(page.offset_y)
                    style:transform=format!("scale({})",plan.scale)>{regions}</div> }.into_any()
            } else {
                let notes = plan.note_pages[index - plan.pages.len()].iter().map(|at| {
                    let (text, marks) = texts.next().expect("checked note count");
                    let address = (!marks.continued).then(|| view! {
                        <span>"Cell:"</span><span>{address::address(at.2, at.3)}</span>
                    });
                    let lines = (0..).zip(text.split('\n')).map(|(line, text)| {
                        let label = marks.labels.iter().find(|(at, _)| *at == line).map(|(_, label)| label.clone());
                        let text = if marks.times.contains(&line) { note_time(text) } else { text.to_owned() };
                        view! { <span>{label}</span><span>{text}</span> }
                    }).collect_view();
                    view! { <div class="dna-print-note" class:dna-print-comments=comments>{address}{lines}</div> }
                }).collect_view();
                view! { <div class="dna-print-body" style:left=px(plan.margins[0])
                    style:top=px(plan.margins[2])>{notes}</div> }.into_any()
            };
            view! { <article node_ref=paper[index] class="dna-print-paper" data-print-page=plan.page_number(index)
                hidden=move || !pages.get().is_some_and(|range| range.contains(&(index + 1)))
                style:width=px(plan.paper_width) style:height=px(plan.paper_height)
                class:dna-print-monochrome=doc.settings.flag("pageSetup","blackAndWhite",false)>
                {header(&doc,index,false,&date,&time)}
                // Margins are measured from the paper edges, independently
                // of sheet scale, centering and the size of the printed area.
                <div class="dna-print-guides" aria-hidden="true">
                    <div class="dna-guide-sides" style:left=px(left) style:right=px(right)></div>
                    <div class="dna-guide-body" style:top=px(top) style:bottom=px(bottom)></div>
                    <div class="dna-guide-headings" style:top=px(header_top) style:bottom=px(footer_bottom)></div>
                </div>
                {body}
                {header(&doc,index,true,&date,&time)}
            </article> }
        }).collect_view();
        let preset = current_scaling(&doc.settings);
        let selection_available = !untrack(|| super::selected_areas(session)).is_empty();
        let change_scope = move |next| {
            if let Err(reason) = open_at(session, next, stamp) {
                session.refuse(Refusal::Invalid { reason });
            }
        };
        let close = NodeRef::<leptos::html::Button>::new();
        close.on_load(|button| {
            let _ = button.focus();
        });
        Some(view! {
            <section class="dna-print-preview" data-dnacalc="classic-print-preview" role="dialog" aria-label="Print preview"
                on:keydown=move |event| {
                    event.stop_propagation();
                    if event.key()=="Escape" {event.prevent_default();cancel(session);}
                }>
                <div class="dna-print-actions">
                    <button node_ref=close on:click=move |_| {cancel(session);}>"Close preview"</button>
                    <button data-dnacalc="classic-print" disabled=move || !ready.get() on:click=move |_| print()>"Print…"</button>
                    // A macro waits for this document, and the workbook takes no change until it goes on.
                    {job.is_none().then(|| view! {
                    {[
                        ("print-setup", "Page Setup…", dna_kit::dialogs::page_setup::OPEN),
                        ("print-titles", "Print Titles…", dna_kit::dialogs::page_setup::PRINT_TITLES),
                    ].into_iter().map(move |(id, label, command)| view! {
                        <button data-dnacalc=id disabled=move || session.context().read_only
                            on:click=move |_| {
                                cancel(session);
                                let _ = session.command(command);
                            }>{label}</button>
                    }).collect_view()}
                    <select data-dnacalc="print-scope" aria-label="What to print"
                        on:change=move |event| {
                            change_scope(if event_target_value(&event) == "selection" { Scope::Selection } else { Scope::Sheet });
                        }>
                        <option value="sheet" selected=scope != Scope::Selection>"Print Active Sheet"</option>
                        <option value="selection" selected=scope == Scope::Selection disabled=!selection_available>"Print Selection"</option>
                    </select>
                    {(scope != Scope::Selection).then(|| {
                        let ignoring = scope == Scope::IgnoreArea;
                        view! {
                            <button data-dnacalc="print-ignore-area" aria-pressed=ignoring.to_string()
                                on:click=move |_| change_scope(if ignoring { Scope::Sheet } else { Scope::IgnoreArea })>
                                {if ignoring { "Use Print Area" } else { "Ignore Print Area" }}
                            </button>
                        }
                    })}
                    {scope.area_edits().iter().map(move |&(id, edit)| {
                        view! {
                            <button data-dnacalc=id
                                disabled=move || session.context().read_only || !matches!(session.seam(), dna_kit::Seam::Idle)
                                on:click=move |_| {
                                    if let Err(reason) = edit_print_area(session, edit) {
                                        session.refuse(Refusal::Invalid { reason });
                                    }
                                }>{edit.label()}</button>
                        }
                    }).collect_view()}
                    })}
                    <span>{format!("{} · {} pages · Print scale {:.0}%",doc.sheet,count,plan.scale*100.)}</span>
                    {job.is_none().then(|| view! {
                    {setup_choice(session, "print-orientation", "Page orientation",
                        Some(current_orientation(&doc.settings).into()), "",
                        ORIENTATIONS.into_iter().map(|(id, label, _)| (id.into(), label)), set_orientation)}
                    {setup_choice(session, "print-paper", "Paper size",
                        current_paper(&doc.settings).map(|id| id.to_string()), "Custom Size",
                        PAPERS.iter().map(|&(id, label)| (id.to_string(), label)), set_paper)}
                    {setup_choice(session, "print-scaling", "Change sheet scaling",
                        preset.map(String::from), "Custom Scaling",
                        SCALING.into_iter().map(|(id, label, _)| (id.into(), label)), set_scaling)}
                    {scaling_forms(session, &doc.settings)}
                    {margin_form(session, current_margins(&doc.settings))}
                    {numbering_form(session, &doc.settings)}
                    {header_form(session, &doc.settings)}
                    {(scope != Scope::Selection).then(|| area_form(session, doc.print_area.clone()))}
                    {band_form(session, SheetBands::Titles(&doc.print_titles))}
                    {band_form(session, SheetBands::Breaks(&doc.settings))}
                    {setup_choice(session, "print-order", "Page order",
                        Some(current_page_order(&doc.settings).into()), "",
                        PAGE_ORDERS.into_iter().map(|(id, label, _)| (id.into(), label)), set_page_order)}
                    <label>"Cell errors as "
                        {setup_choice(session, "print-errors", "Cell errors as",
                            Some(print_error_id(current_errors(&doc.settings)).into()), "",
                            PRINT_ERRORS.into_iter().map(|(id, label, _)| (id.into(), label)), set_errors)}
                    </label>
                    {setup_checkbox(session, "print-gridlines", "Print gridlines",
                        doc.settings.print_gridlines(), set_gridlines)}
                    {setup_checkbox(session, "print-headings", "Print row and column headings",
                        doc.settings.flag("printOptions", "headings", false), set_headings)}
                    {setup_checkbox(session, "print-notes", "Print notes at end of sheet",
                        notes_at_end(&doc.settings), set_notes_at_end)}
                    {setup_checkbox(session, "print-black-white", "Black and white",
                        doc.settings.flag("pageSetup", "blackAndWhite", false), set_black_and_white)}
                    {setup_checkbox(session, "print-draft-quality", "Draft quality",
                        doc.settings.flag("pageSetup", "draft", false), set_draft_quality)}
                    {setup_checkbox(session, "print-center-horizontal", "Center horizontally",
                        doc.settings.flag("printOptions", "horizontalCentered", false), center_horizontally)}
                    {setup_checkbox(session, "print-center-vertical", "Center vertically",
                        doc.settings.flag("printOptions", "verticalCentered", false), center_vertically)}
                    })}
                    <select data-dnacalc="print-jump" aria-label="Go to preview page"
                        disabled=move || pages.get().is_none()
                        on:change=move |event| {
                            let select = event_target::<web_sys::HtmlSelectElement>(&event);
                            if let Ok(position) = select.value().parse::<usize>()
                                && pages.get_untracked().is_some_and(|range| range.contains(&position))
                                && let Some(page) = paper[position - 1].get_untracked()
                            {
                                page.scroll_into_view();
                            }
                            select.set_value("");
                        }>
                        <option value="">"Go to page…"</option>
                        {jump_options}
                    </select>
                    <label>"Preview zoom " <select data-dnacalc="print-zoom"
                        on:change=move |event| zoom.set(event_target_value(&event))>
                        {[50, 75, 100, 125, 150, 200].into_iter().map(|value| view! {
                            <option value=value.to_string() selected=value.to_string()==current_zoom>{format!("{value}%")}</option>
                        }).collect_view()}
                    </select></label>
                    <label><input type="checkbox" data-dnacalc="print-margins" checked=show_margins.get_untracked()
                        on:change=move |event| show_margins.set(event_target_checked(&event))/>" Show margins"</label>
                    <label>"Pages from " <input data-dnacalc="print-from" inputmode="numeric" size="3"
                        placeholder="1" on:input=move |ev| from.set(event_target_value(&ev))/></label>
                    <label>"to " <input data-dnacalc="print-to" inputmode="numeric" size="3"
                        placeholder=count.to_string() on:input=move |ev| to.set(event_target_value(&ev))/></label>
                    <span role="status">{move || pages.get().is_none()
                        .then(|| format!("Choose pages from 1 to {count} in ascending order."))}</span>
                    <span role="status">{move || if failed.get() {
                        Some("An image could not be loaded. Close the preview and try again.")
                    } else {
                        (pending.get() > 0).then_some("Loading images…")
                    }}</span>
                    {doc.settings.flag("pageSetup", "draft", false).then(|| view! {
                        <span data-dnacalc="print-draft">"Draft prints the values only, without graphics, fills and borders. Choose printer quality in the print dialog."</span>
                    })}
                    {doc.circular_holds.then_some("Includes values held by circular references.")}
                    {doc.external_caches.then_some("Includes values from saved external links.")}
                </div>
                <div class="dna-sheet dna-print-pages" class:dna-show-margins=move || show_margins.get()
                    style:--preview-zoom=move || format!("{}%", zoom.get())>{sheets}</div>
            </section>
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{header_color, page_label, page_range, print_color};

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn printed_merge_uses_the_alignment_point_in_worksheet_pixels() {
        use super::{H, merge_position};
        use calc_skin::VerticalAlignment as V;
        use calc_skin::grid::{Area, Key};
        use calc_skin::metrics::{GridMetrics, Sizes};
        let at = |r, c| Key(1, 0, r, c);
        let mut layout = GridMetrics::default();
        let area = Area(at(2, 2), at(3, 4));
        assert_eq!(merge_position(&layout, area, H::Center, V::Bottom), at(3, 3));
        assert_eq!(merge_position(&layout, area, H::Left, V::Top), at(2, 2));
        let label = Area(at(19, 3), at(22, 6));
        assert_eq!(merge_position(&layout, label, H::Left, V::Bottom), at(22, 3));
        layout.cols = Sizes::new(layout.col_width, [(2, 250.), (4, 0.)]);
        layout.rows = Sizes::new(layout.row_height, [(2, 46.)]);
        assert_eq!(merge_position(&layout, area, H::Center, V::Center), at(2, 2));
        assert_eq!(merge_position(&layout, area, H::Right, V::Bottom), at(3, 3));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn preview_recognizes_saved_title_bands_in_either_order_and_normalizes_input() {
        let [rows, cols] = super::title_bands("$AA:$XFD,$4:$1048576");
        assert_eq!(super::title_band(" 4 : $1048576 ", true).unwrap(), rows);
        assert_eq!(super::title_band("aa : $xfd", false).unwrap(), cols);
        assert_eq!(super::join_title_bands(&rows, &cols), "$4:$1048576,$AA:$XFD");
        for bad in ["$1:$2:$3", "A1:B2", "1A:2B", "$:$", "Sheet1!1:2", "1:2,3:4"] {
            assert!(super::title_band(bad, true).is_err());
            assert!(super::title_band(bad, false).is_err());
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn preview_lists_manual_breaks_once_per_line_and_rejects_out_of_range_ids() {
        use calc_skin::print::PageBreak;
        let line = |id, min, manual| PageBreak { id, min, max: 8, manual, pivot: false };
        let lines = [line(4, 0, true), line(2, 0, true), line(3, 0, false), line(2, 4, true)];
        assert_eq!(super::stored_breaks(&lines, 5).unwrap(), [3, 5]);
        for id in [0, 5, u32::MAX] {
            assert!(super::stored_breaks(&[line(id, 0, true)], 5).is_err());
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn scaling_choices_distinguish_custom_settings_from_the_active_preset() {
        use super::current_scaling;
        let mut settings = calc_skin::print::PageSettings::default();
        assert_eq!(current_scaling(&settings), Some("none"));
        let set = |settings: &mut calc_skin::print::PageSettings, section: &str, name: &str, value: &str| {
            settings.sections.entry(section.into()).or_default().insert(name.into(), value.into());
        };
        set(&mut settings, "pageSetup", "scale", "75");
        assert_eq!(current_scaling(&settings), None);
        set(&mut settings, "pageSetUpPr", "fitToPage", "true");
        assert_eq!(current_scaling(&settings), Some("sheet"));
        for (wide, tall, preset) in [
            ("0", "1", Some("rows")), ("1", "0", Some("columns")),
            ("2", "1", None), ("0", "0", None),
        ] {
            set(&mut settings, "pageSetup", "fitToWidth", wide);
            set(&mut settings, "pageSetup", "fitToHeight", tall);
            assert_eq!(current_scaling(&settings), preset);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn preview_destinations_distinguish_positions_printed_numbers_and_notes() {
        use calc_skin::grid::{Area, Key};
        let start = Key(0, 0, 3, 2);
        assert_eq!(page_label(1, 1, Some(Area(start, start))), "1 · B3");
        assert_eq!(page_label(2, 5, Some(Area(start, Key(0, 0, 10, 27)))), "2 · Page 5 · B3:AA10");
        assert_eq!(page_label(3, 6, None), "3 · Page 6 · Notes");
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn monochrome_ink_keeps_black_and_white_and_converts_header_and_cell_rgb() {
        for (rgb, gray) in [
            ([0, 0, 0], "#000000"), ([255, 255, 255], "#ffffff"), ([255, 0, 0], "#363636"),
            ([0, 255, 0], "#b6b6b6"), ([0, 0, 255], "#121212"),
        ] {
            let color = super::rgb_css(rgb);
            assert_eq!(print_color(rgb, false), color);
            assert_eq!(header_color(color.clone(), false), color);
            assert_eq!(print_color(rgb, true), gray);
            assert_eq!(header_color(color, true), gray);
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn preview_page_bounds_are_inclusive_and_blank_means_no_limit() {
        assert_eq!(page_range("", "", 4), Some(1..=4));
        assert_eq!(page_range(" 2 ", "", 4), Some(2..=4));
        assert_eq!(page_range("", "3", 4), Some(1..=3));
        assert_eq!(page_range("4", "4", 4), Some(4..=4));
        for (from, to) in [("0", ""), ("3", "2"), ("", "5"), ("x", ""), ("", "1.5"), ("-1", "3")] {
            assert_eq!(page_range(from, to, 4), None);
        }
    }
}
