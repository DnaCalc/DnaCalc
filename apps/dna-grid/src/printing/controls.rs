//! What stands beside the pages of the print preview: one form of CalcForms from the top down.
//!
//! What a person enters is kept in [`Preview::entered`] under the control's name until the pages are there anew;
//! a control without an entry shows what the worksheet has.
use super::*;
use dna_kit::pane_form::{Column, Control, Event, Kind, KeyInput, Place, Value, mark};
use dna_forms::{Arrow, Face, Form, FormView, Handle};
use dna_kit::dialogs::page_setup;

const LINE: f64 = 19.;
const FIELD: f64 = 17.;
const GAP: f64 = 4.;

const CLOSE: &str = "print-close";
const PRINT: &str = "classic-print";

/// The parts that open and close.
const SECTIONS: [(&str, &str); 6] = [
    ("print-edit-margins", "Custom margins (inches)"),
    ("print-edit-numbering", "Page numbers and headers/footers"),
    ("print-edit-headers", "Edit headers and footers"),
    ("print-edit-area", "Edit print area"),
    ("print-edit-titles", "Repeat rows and columns"),
    ("print-edit-breaks", "Manual page breaks"),
];
const MARGINS: [&str; 6] = ["Left", "Right", "Top", "Bottom", "Header", "Footer"];
const ZOOMS: [u32; 6] = [50, 75, 100, 125, 150, 200];

fn margin_id(name: &str) -> String {
    format!("print-margin-{}", name.to_lowercase())
}

fn margin_values(margins: PageMargins) -> [String; 6] {
    [margins.left, margins.right, margins.top, margins.bottom, margins.header, margins.footer].map(|value| value.to_string())
}

/// The button that Enter presses in a field.
fn submits(id: &str) -> Option<&'static str> {
    Some(match id {
        "print-percent" => "print-apply-percent",
        "print-wide" | "print-tall" => "print-apply-fit",
        "print-first-page" => "print-apply-numbering",
        "print-area" => "print-apply-area",
        "print-title-rows" | "print-title-columns" => "print-apply-titles",
        "print-break-rows" | "print-break-columns" => "print-apply-breaks",
        _ if id.starts_with("print-margin-") => "print-apply-margins",
        _ => return None,
    })
}

/// Where the message about a refused entry stands.
fn error_of(button: &str) -> &'static str {
    match button {
        "print-apply-percent" | "print-apply-fit" => "print-scaling-error",
        "print-apply-margins" | "print-normal-margins" => "print-margin-error",
        "print-apply-numbering" => "print-numbering-error",
        "print-apply-headers" => "print-headers-error",
        "print-apply-area" | "print-use-selection" => "print-area-error",
        "print-apply-titles" | "print-use-rows" | "print-use-columns" => "print-titles-error",
        _ => "print-breaks-error",
    }
}

type Choose = fn(Session, &str) -> Result<(), String>;
type Switch = fn(Session, bool) -> Result<(), String>;

const CHOICES: [(&str, Choose); 5] = [
    ("print-orientation", set_orientation),
    ("print-paper", set_paper),
    ("print-scaling", set_scaling),
    ("print-order", set_page_order),
    ("print-errors", set_errors),
];

/// The settings that a check box writes at once: name, caption, change.
const SWITCHES: [(&str, &str, Switch); 7] = [
    ("print-gridlines", "Print gridlines", set_gridlines),
    ("print-headings", "Print row and column headings", set_headings),
    ("print-notes", "Print notes at end of sheet", set_notes_at_end),
    ("print-black-white", "Black and white", set_black_and_white),
    ("print-draft-quality", "Draft quality", set_draft_quality),
    ("print-center-horizontal", "Center horizontally", center_horizontally),
    ("print-center-vertical", "Center vertically", center_vertically),
];

fn is_on(settings: &calc_skin::print::PageSettings, id: &str) -> bool {
    match id {
        "print-gridlines" => settings.print_gridlines(),
        "print-headings" => settings.flag("printOptions", "headings", false),
        "print-notes" => notes_at_end(settings),
        "print-black-white" => settings.flag("pageSetup", "blackAndWhite", false),
        "print-draft-quality" => settings.flag("pageSetup", "draft", false),
        "print-center-horizontal" => settings.flag("printOptions", "horizontalCentered", false),
        "print-center-vertical" => settings.flag("printOptions", "verticalCentered", false),
        "print-scale-headers" => settings.flag("headerFooter", "scaleWithDoc", true),
        "print-align-headers" => settings.flag("headerFooter", "alignWithMargins", true),
        "print-different-first" => settings.flag("headerFooter", "differentFirst", false),
        _ => settings.flag("headerFooter", "differentOddEven", false),
    }
}

/// What the fields for the manual breaks show, or why they can't.
fn break_texts(settings: &calc_skin::print::PageSettings) -> [Result<String, &'static str>; 2] {
    [(&settings.row_breaks, super::super::LAST_ROW), (&settings.column_breaks, super::super::LAST_COLUMN)]
        .map(|(lines, limit)| stored_breaks(lines, limit).map(|numbers| listed(&numbers)))
}

fn listed(numbers: &[u32]) -> String {
    numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// What a field shows when nothing was entered in it.
fn saved(doc: &WorksheetPrint, id: &str) -> String {
    let settings = &doc.settings;
    match id {
        "print-percent" => adjusted_percent(settings).map(|percent| percent.to_string()).unwrap_or_default(),
        "print-wide" | "print-tall" => {
            let pages = fit_targets(settings).map_or(0., |pages| pages[usize::from(id == "print-tall")]);
            if pages == 0. { String::new() } else { pages.to_string() }
        }
        "print-first-page" => current_first_page(settings).to_owned(),
        "print-area" => doc.print_area.clone(),
        "print-title-rows" => title_bands(&doc.print_titles)[0].clone(),
        "print-title-columns" => title_bands(&doc.print_titles)[1].clone(),
        "print-break-rows" => break_texts(settings)[0].clone().unwrap_or_default(),
        "print-break-columns" => break_texts(settings)[1].clone().unwrap_or_default(),
        _ => {
            let margin = MARGINS.iter().position(|name| margin_id(name) == id);
            let header = id.strip_prefix("print-").filter(|key| HEADER_FIELDS.iter().any(|(known, _)| known == key));
            margin.map(|at| margin_values(current_margins(settings))[at].clone())
                .or_else(|| header.map(|key| header_text(settings, key)))
                .unwrap_or_default()
        }
    }
}

fn target(session: Session) -> Option<dna_kit::dialog::Target> {
    untrack(|| dna_kit::dialog::Target::selection(session)).ok()
}

fn break_edits() -> [(&'static str, &'static str, PageBreakEdit); 3] {
    [
        ("print-insert-break", "Insert at selection", PageBreakEdit::Insert),
        ("print-remove-break", "Remove at selection", PageBreakEdit::Remove),
        ("print-reset-breaks", "Reset all breaks", PageBreakEdit::Reset),
    ]
}

/// Places the controls from the top down.
struct Pen<'a> {
    column: Column,
    entered: &'a BTreeMap<String, String>,
    doc: &'a WorksheetPrint,
    /// Whether the worksheet takes a change now.
    writable: bool,
    /// What a button takes from the next line of fields.
    taken: f64,
    /// The least room for the name of a field, so that fields below each other line up.
    names: f64,
}

impl Pen<'_> {
    fn put(&mut self, id: &str, kind: Kind, x: f64, w: f64, h: f64) -> &mut Control {
        let place = Place { x, y: self.column.top, w, h };
        self.column.controls.push(Control { marks: vec![mark("data-dnacalc", id)], ..Control::new(id, kind, place) });
        self.column.controls.last_mut().expect("just added")
    }

    fn room(&self) -> f64 {
        (self.column.width - 2. * self.column.edge).max(80.)
    }

    fn below(&mut self, height: f64) {
        self.column.top += height + GAP;
    }

    fn words(&mut self, id: &str, text: &str, bold: bool, marks: Vec<(String, String)>) {
        let end = self.column.text(id.to_owned(), text, self.column.edge, bold, marks);
        self.column.top = end + GAP;
    }

    /// A message, for which there is only room while there is one.
    fn message(&mut self, id: &str, text: Option<&str>, role: &str) {
        if let Some(text) = text {
            self.words(id, text, false, vec![mark("data-dnacalc", id), mark("role", role)]);
        }
    }

    /// Buttons beside each other, each with its share of the width.
    fn buttons(&mut self, all: &[(&str, &str, bool)]) {
        let width = (self.room() - GAP * (all.len() - 1) as f64) / all.len() as f64;
        for (at, (id, caption, enabled)) in all.iter().enumerate() {
            let x = self.column.edge + at as f64 * (width + GAP);
            let button = self.put(id, Kind::Button { default: *id == PRINT }, x, width, LINE);
            button.caption = (*caption).into();
            button.enabled = *enabled;
        }
        self.below(LINE);
    }

    /// A button at the right end of the line of fields that comes next.
    fn beside(&mut self, id: &str, caption: &str, enabled: bool) {
        const WIDTH: f64 = 40.;
        let x = self.column.width - self.column.edge - WIDTH;
        self.column.top -= 1.;
        let button = self.put(id, Kind::Button { default: false }, x, WIDTH, LINE);
        button.caption = caption.into();
        button.enabled = enabled;
        self.column.top += 1.;
        self.taken = WIDTH + GAP;
    }

    fn drop(&mut self, id: &str, label: &str, choices: Vec<(String, String)>, now: Option<&str>, enabled: bool) {
        let (left, width) = (self.column.edge, self.room());
        let at = now.and_then(|now| choices.iter().position(|(id, _)| id == now));
        let drop = self.put(id, Kind::Drop, left, width, FIELD);
        drop.marks.push(mark("aria-label", label));
        drop.tip = label.into();
        drop.enabled = enabled;
        (drop.names, drop.items) = choices.into_iter().map(|(id, text)| (id, vec![text])).unzip();
        drop.value = Value::Rows(at.into_iter().collect());
        self.below(FIELD);
    }

    /// A field with its name at the left.
    fn field(&mut self, id: &str, label: &str, tip: &str, enabled: bool) {
        self.fields(&[(id, label)], tip, enabled);
    }

    /// Fields beside each other, each with its name at the left.
    fn fields(&mut self, all: &[(&str, &str)], tip: &str, enabled: bool) {
        let share = (self.room() - std::mem::take(&mut self.taken) + GAP) / all.len() as f64;
        let edge = self.column.edge;
        for (at, (id, label)) in all.iter().enumerate() {
            let x = edge + at as f64 * share;
            let names = (dna_forms::text_size(label, false, None).0 + GAP).max(self.names);
            self.column.top += 2.;
            let name = self.put(&format!("{id} name"), Kind::Label { wrap: false }, x, names, 12.);
            name.caption = (*label).into();
            name.marks = vec![mark("aria-hidden", "true")];
            self.column.top -= 2.;
            let text = self.entered.get(*id).cloned().unwrap_or_else(|| saved(self.doc, id));
            let field = self.put(id, Kind::Text { lines: false, secret: false, locked: false, most: 0 }, x + names, (share - GAP - names).max(20.), FIELD);
            field.value = Value::Text(text);
            field.marks.push(mark("aria-label", *label));
            field.tip = tip.into();
            field.enabled = enabled;
        }
        self.below(FIELD);
    }

    fn check(&mut self, id: &str, label: &str, on: bool, enabled: bool) {
        let on = self.entered.get(id).map_or(on, |now| now == "true");
        let (left, width) = (self.column.edge, self.room());
        let check = self.put(id, Kind::Check, left, width, 15.5);
        check.caption = label.into();
        check.value = Value::Flag(Some(on));
        check.enabled = enabled;
        self.below(13.);
    }

    /// The head of a part that opens and closes.
    fn section(&mut self, id: &str, open: bool) {
        let label = SECTIONS.iter().find(|section| section.0 == id).map_or("", |section| section.1);
        let turned = if open { r#"<path d="M4 6l4 4 4-4"/>"# } else { r#"<path d="M6 4l4 4-4 4"/>"# };
        let (left, width) = (self.column.edge - 3., self.room() + 6.);
        let head = self.put(id, Kind::RibbonButton { large: false, arrow: Arrow::None }, left, width, LINE);
        head.caption = label.into();
        head.picture = Some(dna_kit::icons::file(turned));
        head.value = Value::Face(Face::default());
        head.marks.push(mark("aria-expanded", open.to_string()));
        self.below(LINE);
    }
}

/// The form for the pages that are shown.
fn form(session: Session, preview: Preview, doc: &WorksheetPrint, scope: Scope, size: (f64, f64)) -> Form {
    let settings = &doc.settings;
    let entered = preview.entered.get();
    let errors = preview.errors.get();
    let current = preview.is_current(session);
    let read_only = session.context().read_only;
    let writable = current && !read_only && matches!(session.seam(), dna_kit::Seam::Idle);
    let others = preview.others.get();
    let sheets: Vec<_> = placed(doc, &others).collect();
    let count = sheets[0].0.total;
    let range = preview.range(count);
    let own = preview.job.get().is_none();
    let open = |id: &str| preview.sections.with(|open| open.contains(id));
    let error = |button: &str| errors.get(error_of(button)).map(String::as_str);
    let mut pen = Pen { column: Column::new(size.0, 9.), entered: &entered, doc, writable, taken: 0., names: 0. };

    pen.buttons(&[(CLOSE, "Close preview", true), (PRINT, "Print…", preview.is_ready(session, count))]);
    let pages = if count == 1 { "page" } else { "pages" };
    let summary = match sheets.len() {
        1 => format!("{} · {count} {pages} · Print scale {:.0}%", doc.sheet, doc.plan.scale * 100.),
        several => format!("{several} sheets · {count} {pages}"),
    } + &match preview.job.get().map_or(1, |job| job.copies) {
        1 => String::new(),
        copies => format!(" · {copies} copies"),
    };
    pen.words("print-summary", &summary, false, Vec::new());
    pen.fields(&[("print-from", "Pages"), ("print-to", "to")], &format!("From 1 to {count}. Empty for all."), true);
    let wrong = range.is_none().then(|| format!("Choose pages from 1 to {count} in ascending order."));
    pen.message("print-pages-error", wrong.as_deref(), "status");
    let images = preview.images.get().and_then(|(pending, failed)| {
        failed.get().then_some("An image could not be loaded. Close the preview and try again.")
            .or_else(|| (pending.get() > 0).then_some("Loading images…"))
    });
    pen.message("print-images", images, "status");
    if sheets.iter().any(|(_, doc)| doc.settings.flag("pageSetup", "draft", false)) {
        pen.message("print-draft", Some("Draft prints the values only, without graphics, fills and borders. Choose printer quality in the print dialog."), "note");
    }
    pen.message("print-circular", sheets.iter().any(|(_, doc)| doc.circular_holds).then_some("Includes values held by circular references."), "note");
    pen.message("print-external", sheets.iter().any(|(_, doc)| doc.external_caches).then_some("Includes values from saved external links."), "note");

    // A macro waits for these pages, and the workbook takes no change until it goes on.
    if own {
        worksheet_settings(&mut pen, session, scope, current && !read_only, &open, &error);
    }

    pen.words("print-view", "Preview", true, Vec::new());
    let mut pages = vec![(String::new(), "Go to page…".to_owned())];
    for (place, sheet) in &sheets {
        pages.extend((0..sheet.plan.page_count()).map(|index| {
            let position = place.before + index + 1;
            let label = page_label(position, place.number(sheet, index), sheet.plan.pages.get(index).map(|page| page.body));
            (position.to_string(), if sheets.len() > 1 { format!("{label} · {}", sheet.sheet) } else { label })
        }));
    }
    let outside = pages.iter().map(|(id, _)| match (id.parse::<usize>(), &range) {
        (Ok(at), Some(range)) if !range.contains(&at) => vec![mark("disabled", "")],
        _ => Vec::new(),
    }).collect();
    let jump = pen.entered.get("print-jump").cloned().unwrap_or_default();
    pen.drop("print-jump", "Go to preview page", pages, Some(&jump), range.is_some());
    if let Some(drop) = pen.column.controls.last_mut() {
        drop.row_marks = outside;
    }
    let zooms = ZOOMS.iter().map(|zoom| (zoom.to_string(), format!("Zoom {zoom}%"))).collect();
    pen.drop("print-zoom", "Preview zoom", zooms, Some(&preview.zoom.get()), true);
    pen.check("print-margins", "Show margins", preview.show_margins.get(), true);
    pen.column.form("Print", size.1)
}

fn worksheet_settings<'e>(
    pen: &mut Pen, session: Session, scope: Scope, reachable: bool, open: &dyn Fn(&str) -> bool, error: &dyn Fn(&str) -> Option<&'e str>,
) {
    let writable = pen.writable;
    let settings = &pen.doc.settings;
    let selected = target(session);
    pen.words("print-settings", "Settings", true, Vec::new());
    let mut what = vec![("sheet".to_owned(), "Print Active Sheet".to_owned())];
    if scope == Scope::Selection || !untrack(|| super::super::selected_areas(session)).is_empty() {
        what.push(("selection".into(), "Print Selection".into()));
    }
    pen.drop("print-scope", "What to print", what, Some(if scope == Scope::Selection { "selection" } else { "sheet" }), true);
    let mut area = Vec::new();
    if scope != Scope::Selection {
        area.push(("print-ignore-area", if scope == Scope::IgnoreArea { "Use Print Area" } else { "Ignore Print Area" }, true));
    }
    area.extend(scope.area_edits().iter().map(|&(id, edit)| (id, edit.label(), writable)));
    pen.buttons(&area);
    if let Some(ignore) = pen.column.controls.iter_mut().find(|control| control.id == "print-ignore-area") {
        ignore.marks.push(mark("aria-pressed", (scope == Scope::IgnoreArea).to_string()));
    }

    let named = |all: &[(&str, &str)]| all.iter().map(|(id, label)| ((*id).to_owned(), (*label).to_owned())).collect::<Vec<_>>();
    let entered = pen.entered;
    let now = |id: &str, saved: Option<String>| entered.get(id).cloned().or(saved);
    let orientation = now("print-orientation", Some(current_orientation(settings).into()));
    pen.drop("print-orientation", "Page orientation", named(&ORIENTATIONS.map(|(id, label, _)| (id, label))), orientation.as_deref(), writable);
    let paper = now("print-paper", current_paper(settings).map(|id| id.to_string()));
    let papers = PAPERS.iter().map(|&(id, label)| (id.to_string(), label.to_owned())).collect();
    pen.drop("print-paper", "Paper size", papers, paper.as_deref(), writable);
    let scaling = now("print-scaling", current_scaling(settings).map(Into::into));
    pen.drop("print-scaling", "Change sheet scaling", named(&SCALING.map(|(id, label, _)| (id, label))), scaling.as_deref(), writable);
    pen.beside("print-apply-percent", "Adjust", writable);
    pen.field("print-percent", "Adjust to %", "From 10 to 400. Empty while the sheet is fitted to pages.", writable);
    pen.beside("print-apply-fit", "Fit", writable);
    pen.fields(&[("print-wide", "Fit to wide"), ("print-tall", "tall")], "Pages. Empty for as many as it takes.", writable);
    pen.message("print-scaling-error", error("print-apply-fit"), "alert");
    let order = now("print-order", Some(current_page_order(settings).into()));
    pen.drop("print-order", "Page order", named(&PAGE_ORDERS.map(|(id, label, _)| (id, label))), order.as_deref(), writable);
    let errors = now("print-errors", Some(print_error_id(current_errors(settings)).into()));
    let shown = PRINT_ERRORS.iter().map(|(id, label, _)| ((*id).to_owned(), format!("Cell errors as {label}"))).collect();
    pen.drop("print-errors", "Cell errors as", shown, errors.as_deref(), writable);
    for (id, label, _) in SWITCHES {
        pen.check(id, label, is_on(settings, id), writable);
    }

    for (id, _) in SECTIONS {
        if id == "print-edit-area" && scope == Scope::Selection {
            continue;
        }
        pen.section(id, open(id));
        if open(id) {
            pen.names = match id {
                "print-edit-margins" => 38.,
                "print-edit-titles" | "print-edit-breaks" => 72.,
                _ => 0.,
            };
            match id {
                "print-edit-margins" => {
                    for pair in MARGINS.chunks(2) {
                        let ids = pair.iter().map(|name| margin_id(name)).collect::<Vec<_>>();
                        pen.fields(&[(&ids[0], pair[0]), (&ids[1], pair[1])], "", writable);
                    }
                    pen.buttons(&[("print-normal-margins", "Use Normal", writable), ("print-apply-margins", "Apply margins", writable)]);
                    pen.message("print-margin-error", error("print-apply-margins"), "alert");
                }
                "print-edit-numbering" => {
                    pen.field("print-first-page", "First page number", "Auto, or a whole number.", writable);
                    for (id, label) in [("print-scale-headers", "Scale with document"), ("print-align-headers", "Align with page margins")] {
                        pen.check(id, label, is_on(settings, id), writable);
                    }
                    pen.buttons(&[("print-apply-numbering", "Apply", writable)]);
                    pen.message("print-numbering-error", error("print-apply-numbering"), "alert");
                }
                "print-edit-headers" => header_part(pen, error),
                "print-edit-area" => {
                    pen.words("print-area-help", "Separate ranges with commas. Leave blank to clear the print area.", false, Vec::new());
                    pen.field("print-area", "Print area", "", writable);
                    let any = selected.as_ref().is_some_and(|target| !selected_print_area(target).is_empty());
                    pen.buttons(&[("print-use-selection", "Use selected cells", writable && any), ("print-apply-area", "Apply", writable)]);
                    pen.message("print-area-error", error("print-apply-area"), "alert");
                }
                "print-edit-titles" => {
                    pen.words("print-titles-help", "Enter ranges such as $1:$2 and $A:$B. Clear a box to stop repeating that band.", false, Vec::new());
                    for (id, label, button, caption, rows) in [
                        ("print-title-rows", "Rows at top", "print-use-rows", "Use selected rows", true),
                        ("print-title-columns", "Columns at left", "print-use-columns", "Use selected columns", false),
                    ] {
                        pen.field(id, label, "", writable);
                        let band = selected.as_ref().and_then(|target| selected_title_band(target, rows));
                        pen.buttons(&[(button, caption, writable && band.is_some())]);
                    }
                    pen.buttons(&[("print-apply-titles", "Apply print titles", writable)]);
                    pen.message("print-titles-error", error("print-apply-titles"), "alert");
                }
                _ => {
                    let invalid = break_texts(settings).into_iter().find_map(Result::err);
                    let writable = writable && invalid.is_none();
                    pen.words("print-breaks-help", "Enter worksheet numbers separated by commas. Clear a box to remove those breaks.", false, Vec::new());
                    pen.field("print-break-rows", "Before rows", "", writable);
                    pen.field("print-break-columns", "Before columns", "", writable);
                    for (id, caption, edit) in break_edits() {
                        pen.buttons(&[(id, caption, writable && selected.as_ref().is_some_and(|target| edit.available(target)))]);
                    }
                    if fit_targets(settings).is_some() {
                        pen.words("print-breaks-fit", "Fit to ignores manual breaks. Choose No Scaling or a percentage to use them.", false, Vec::new());
                    }
                    pen.buttons(&[("print-apply-breaks", "Apply page breaks", writable)]);
                    pen.message("print-breaks-error", invalid.or(error("print-apply-breaks")), "alert");
                }
            }
        }
    }
    pen.names = 0.;
    pen.buttons(&[("print-setup", "Page Setup…", reachable), ("print-titles", "Print Titles…", reachable)]);
}

fn header_part<'e>(pen: &mut Pen, error: &dyn Fn(&str) -> Option<&'e str>) {
    const LINES: f64 = 28.;
    let writable = pen.writable;
    for (id, label) in [("print-different-first", "Different first page"), ("print-different-even", "Different odd and even pages")] {
        pen.check(id, label, is_on(&pen.doc.settings, id), writable);
    }
    pen.words("print-headers-help", "&L is left, &C center, &R right, &P the page, &N the number of pages and && an ampersand.", false, Vec::new());
    for (key, label) in HEADER_FIELDS {
        let id = format!("print-{key}");
        pen.words(&format!("{id} name"), label, false, vec![mark("aria-hidden", "true")]);
        pen.column.top -= GAP - 1.;
        let text = pen.entered.get(&id).cloned().unwrap_or_else(|| saved(pen.doc, &id));
        let (left, width) = (pen.column.edge, pen.room());
        let field = pen.put(&id, Kind::Text { lines: true, secret: false, locked: false, most: 0 }, left, width, LINES);
        field.value = Value::Text(text);
        field.marks.push(mark("aria-label", label));
        field.enabled = writable;
        pen.below(LINES);
    }
    pen.buttons(&[("print-apply-headers", "Apply headers and footers", writable)]);
    pen.message("print-headers-error", error("print-apply-headers"), "alert");
}

/// What a button does. An error is about what was entered.
fn press(session: Session, preview: Preview, doc: &WorksheetPrint, scope: Scope, id: &str) -> Result<(), String> {
    let text = |id: &str| preview.entered.with_untracked(|all| all.get(id).cloned()).unwrap_or_else(|| saved(doc, id));
    let on = |id: &str| preview.entered.with_untracked(|all| all.get(id).map(|now| now == "true")).unwrap_or_else(|| is_on(&doc.settings, id));
    let enter = |values: Vec<(&str, String)>| preview.entered.update(|all| {
        all.extend(values.into_iter().map(|(id, value)| (id.to_owned(), value)));
    });
    match id {
        "print-ignore-area" => {
            let next = if scope == Scope::IgnoreArea { Scope::Sheet } else { Scope::IgnoreArea };
            return preview.rescope(session, next);
        }
        "print-apply-percent" => return set_print_percentage(session, &text("print-percent")),
        "print-apply-fit" => return set_print_fit(session, &text("print-wide"), &text("print-tall")),
        "print-apply-margins" => {
            let values = MARGINS.map(|name| text(&margin_id(name)));
            return set_print_margins(session, values.each_ref().map(String::as_str));
        }
        "print-normal-margins" => {
            let ids = MARGINS.map(margin_id);
            enter(ids.iter().map(String::as_str).zip(margin_values(PageMargins::NORMAL)).collect());
        }
        "print-apply-numbering" => {
            return set_print_numbering(session, &text("print-first-page"), on("print-scale-headers"), on("print-align-headers"));
        }
        "print-apply-headers" => {
            let values = HEADER_FIELDS.map(|(key, _)| text(&format!("print-{key}")));
            return set_print_headers(session, values.each_ref().map(String::as_str), on("print-different-first"), on("print-different-even"));
        }
        "print-apply-area" => return set_print_area(session, &text("print-area")),
        "print-use-selection" => {
            if let Some(target) = target(session) {
                enter(vec![("print-area", selected_print_area(&target))]);
            }
        }
        "print-apply-titles" => return set_print_titles(session, &text("print-title-rows"), &text("print-title-columns")),
        "print-use-rows" | "print-use-columns" => {
            let rows = id == "print-use-rows";
            if let Some(band) = target(session).and_then(|target| selected_title_band(&target, rows)) {
                enter(vec![(if rows { "print-title-rows" } else { "print-title-columns" }, band)]);
            }
        }
        "print-apply-breaks" => return set_print_breaks(session, &text("print-break-rows"), &text("print-break-columns")),
        "print-reset-breaks" => enter(vec![("print-break-rows", String::new()), ("print-break-columns", String::new())]),
        "print-insert-break" | "print-remove-break" => {
            let edit = if id == "print-insert-break" { PageBreakEdit::Insert } else { PageBreakEdit::Remove };
            let rows = manual_break_lines(&text("print-break-rows"), true)?;
            let columns = manual_break_lines(&text("print-break-columns"), false)?;
            if let Some(target) = target(session) {
                let patch = edit.patch(&target, Some(rows), Some(columns));
                let lines = [("print-break-rows", patch.row_breaks), ("print-break-columns", patch.column_breaks)];
                enter(lines.into_iter().filter_map(|(id, lines)| Some((id, listed(&lines?)))).collect());
            }
        }
        "print-setup" | "print-titles" => {
            cancel(session);
            let _ = session.command(if id == "print-setup" { page_setup::OPEN } else { page_setup::PRINT_TITLES });
        }
        _ => {
            if let Some((_, edit)) = scope.area_edits().iter().find(|(known, _)| *known == id) {
                return edit_print_area(session, *edit).inspect_err(|reason| session.refuse(Refusal::Invalid { reason: reason.clone() }));
            }
            preview.sections.update(|open| {
                if let Some((id, _)) = SECTIONS.iter().find(|(known, _)| *known == id)
                    && !open.remove(id)
                {
                    open.insert(id);
                }
            });
        }
    }
    Ok(())
}

pub(super) fn view(session: Session, preview: Preview, print: Callback<()>) -> impl IntoView {
    let ready = dna_kit::pane_form::ready();
    let element = NodeRef::<leptos::html::Aside>::new();
    let size = dna_kit::pane_form::watched(element);
    let handle = Handle::default();
    let shown = Memo::new(move |_| {
        preview.shown.with(|shown| shown.as_ref().map(|(_, doc, scope)| form(session, preview, doc, *scope, size.get()))).unwrap_or_default()
    });
    // What the worksheet refused goes back to what it has. The form shows the entry first, so that it sees a change.
    let forget = move |id: String| request_animation_frame(move || {
        preview.entered.try_update(|all| drop(all.remove(&id)));
    });
    let act = move |id: &str| {
        let Some((_, doc, scope)) = preview.shown.get_untracked() else { return };
        let done = press(session, preview, &doc, scope, id);
        preview.errors.update(|errors| {
            errors.remove(error_of(id));
            if let Err(reason) = done {
                errors.insert(error_of(id), reason);
            }
        });
    };
    let told = move |id: String, done: Result<(), String>| {
        if let Err(reason) = done {
            session.refuse(Refusal::Invalid { reason });
            forget(id);
        }
    };
    let on_event = Callback::new(move |event: Event| match event {
        Event::Pressed { id } if id == CLOSE => {
            cancel(session);
        }
        Event::Pressed { id } if id == PRINT => print.run(()),
        Event::Pressed { id } => act(&id),
        Event::Changed { id, value: Value::Text(text) } => {
            if let Some(button) = submits(&id).or_else(|| HEADER_FIELDS.iter().any(|(key, _)| id == format!("print-{key}")).then_some("print-apply-headers")) {
                preview.errors.update(|errors| drop(errors.remove(error_of(button))));
            }
            preview.entered.update(|all| drop(all.insert(id, text)));
        }
        Event::Changed { id, value: Value::Flag(Some(on)) } => {
            if id == "print-margins" {
                return preview.show_margins.set(on);
            }
            preview.entered.update(|all| drop(all.insert(id.clone(), on.to_string())));
            if let Some((.., change)) = SWITCHES.iter().find(|switch| switch.0 == id) {
                told(id, change(session, on));
            }
        }
        Event::Changed { id, value: Value::Rows(rows) } => {
            let name = shown.with_untracked(|form| {
                form.controls.iter().find(|control| control.id == id)?.names.get(*rows.first()?).cloned()
            });
            let Some(name) = name else { return };
            if id == "print-zoom" {
                return preview.zoom.set(name);
            }
            preview.entered.update(|all| drop(all.insert(id.clone(), name.clone())));
            match id.as_str() {
                "print-jump" => {
                    jump(preview, &name);
                    forget(id);
                }
                "print-scope" => told(id, preview.rescope(session, if name == "selection" { Scope::Selection } else { Scope::Sheet })),
                _ => if let Some((_, change)) = CHOICES.iter().find(|choice| choice.0 == id) {
                    told(id, change(session, &name));
                },
            }
        }
        _ => {}
    });
    let on_key = Callback::new(move |(key, from): (KeyInput, Option<String>)| {
        // Of an open list it closes the list only: the form keeps that key then.
        if key.key == "Escape" && !key.composing {
            cancel(session);
            return true;
        }
        let button = from.as_deref().and_then(submits).filter(|_| key.key == "Enter" && !key.composing);
        if let Some(button) = button {
            act(button);
        }
        button.is_some()
    });
    view! {
        <aside class="dna-print-actions" node_ref=element>
            <Show when=move || ready.get() && size.with(|size| size.0 > 0.)>
                <FormView form=shown handle=handle on_event=on_event on_key=on_key />
                {handle.focus(PRINT)}
            </Show>
        </aside>
    }
}

fn jump(preview: Preview, position: &str) {
    let count = untrack(|| preview.count());
    if let Ok(position) = position.parse::<usize>()
        && preview.range(count).is_some_and(|range| range.contains(&position))
        && let Ok(pages) = document().query_selector_all(".dna-print-paper")
        && let Some(page) = pages.item(position as u32 - 1)
    {
        use leptos::wasm_bindgen::JsCast;
        page.unchecked_into::<web_sys::Element>().scroll_into_view();
    }
}
