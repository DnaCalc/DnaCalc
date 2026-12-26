//! Sheets of an open workbook as pages: laid out as DNA Calc prints them, and written as a PDF for a macro's
//! `ExportAsFixedFormat` ([`install`]).

use calc_func::cell_text;
use calc_func::locale::DateSystem;
pub use calc_grid_draw::Fonts;
use calc_grid_draw::{Clock, DrawingList, PRINTER_DPI, Paper, page, pdf, picture};
use calc_host::page_export::{CellPicture, PagedObject, PageExport, PagePart, set_cell_painter, set_page_exporter, set_web_page_writer};
use calc_host::value::{CalcValue, SheetId};
use calc_host::{FormatProfile, HostSession};
use calc_skin::{ObjectRect, Refusal, WorksheetPrint, metrics::GridMetrics};
use std::cell::RefCell;

mod web_page;

/// The serial number of a time as a workbook stores it for a note: `2025-11-30T14:05:09.12`, in UTC.
fn serial(text: &str) -> Option<f64> {
    let (day, time) = text.trim_end_matches(['Z', 'z']).split_once('T')?;
    let day: Vec<f64> = day.split('-').map(str::parse).collect::<Result<_, _>>().ok()?;
    let time: Vec<f64> = time.split(':').map(str::parse).collect::<Result<_, _>>().ok()?;
    let (&[year, month, day], &[hours, minutes, seconds]) = (day.as_slice(), time.as_slice()) else { return None };
    // Days since 1 March of the year 0, so that a leap day is the last of its year.
    let (year, month) = if month > 2. { (year, month - 3.) } else { (year - 1., month + 9.) };
    let days = 365. * year + (year / 4.).floor() - (year / 100.).floor() + (year / 400.).floor() + ((153. * month + 2.) / 5.).floor() + day - 1.;
    Some(days - 693_899. + (hours + (minutes + seconds / 60.) / 60.) / 24.)
}

fn reason_of(refusal: Refusal) -> String {
    match refusal {
        Refusal::Excel { reason } | Refusal::Invalid { reason } => reason,
        Refusal::NotModelled { what, owner } => format!("{what} is unavailable ({owner})"),
        other => format!("{other:?}"),
    }
}

/// One sheet, ready to be drawn.
pub struct Printed {
    print: WorksheetPrint,
    bands: GridMetrics,
}

impl Printed {
    /// The pages of a part of a sheet, or `None` when there is nothing on it.
    pub fn new(session: &HostSession, sheet: SheetId, part: &PagePart) -> Result<Option<Self>, String> {
        if let PagePart::Object(object) = part {
            return Self::object(session, sheet, object).map(Some);
        }
        let print = calc_skin_host::print_pages(session, sheet, part).map_err(reason_of)?;
        let last = print.plan.pages.iter().flat_map(|page| &page.regions).map(|region| region.area.1.2).max();
        Ok(last.map(|last| {
            let geometry = calc_host::print_plan::print_geometry(session.host(), sheet);
            let bands = calc_host::printing::printer_metrics(&geometry, print.plan.scale, last);
            Self { print, bands }
        }))
    }

    /// An object as large as the sheet's paper lets it be, turned to landscape, between the margins of a new chart sheet.
    fn object(session: &HostSession, sheet: SheetId, object: &PagedObject) -> Result<Self, String> {
        let paper = calc_skin_host::print_pages(session, sheet, &PagePart::Sheet).map_err(reason_of)?.plan;
        let (mut print, place) = calc_skin_host::object_as_page(session, sheet, object).map_err(reason_of)?;
        let plan = &mut print.plan;
        (plan.paper_width, plan.paper_height) = (paper.paper_width.max(paper.paper_height), paper.paper_width.min(paper.paper_height));
        let (side, end) = (0.7 * 96., 0.75 * 96.);
        let (wide, high) = (plan.paper_width - 2. * side, plan.paper_height - 2. * end);
        plan.scale = (wide / place.width.max(1.)).min(high / place.height.max(1.));
        let from = [side + (wide - place.width * plan.scale) / 2., end + (high - place.height * plan.scale) / 2.];
        let scale = plan.scale;
        stand(&mut print, place, from, scale);
        let bands = calc_skin::worksheet_metrics(&print.geometry).scaled(scale * PRINTER_DPI / 96.);
        Ok(Self { print, bands })
    }

    /// The name of the sheet, and how many pages it has.
    pub fn sheet(&self) -> (&str, usize) {
        (&self.print.sheet, self.print.plan.page_count())
    }
}

/// Moves the page's cells so that the object on them stands at `from`, in pixels of the page.
fn stand(print: &mut WorksheetPrint, place: ObjectRect, from: [f64; 2], scale: f64) {
    // The page of a printer starts a little inside its margin.
    let inside = calc_grid_draw::START * 96. / PRINTER_DPI;
    let [left, top] = [from[0] - place.x * scale - inside, from[1] - place.y * scale - inside];
    print.plan.margins = [left, left, top, top, 0., 0.];
}

/// Draws the pages of `printed`, one after another, at `dpi`. `now` is the date and time that a header can show.
pub fn lay<T>(
    printed: &[Printed], fonts: &Fonts, profile: &FormatProfile, now: f64, dpi: f64,
    paint: impl FnOnce(&mut dyn Iterator<Item = Result<DrawingList, String>>) -> T,
) -> T {
    let total = printed.iter().map(|sheet| sheet.sheet().1).sum();
    let write = |at: f64, code: &str| cell_text(profile, DateSystem::System1900, &CalcValue::number(at), code).unwrap_or_default();
    let clock_code = profile.system_time.unwrap_or("hh:mm:ss").replace(":ss", "");
    let note = |utc: &str| serial(utc).map_or_else(|| utc.to_owned(), |at| format!("{} {}", write(at, profile.short_date_pattern), write(at, &clock_code)));
    let clock = Clock { date: write(now, profile.short_date_pattern), time: write(now, &clock_code), note: &note };
    let mut before = 0;
    let papers: Vec<_> = printed.iter().map(|sheet| {
        let mut paper = Paper::new(&sheet.print, &sheet.bands, fonts, &clock, dpi);
        (paper.before, paper.total) = (before, total);
        before += sheet.sheet().1;
        paper
    }).collect();
    let mut lists = papers.iter().flat_map(|paper| (0..paper.print.plan.page_count()).map(move |index| (paper, index)))
        .map(|(paper, index)| page(paper, index).map_err(|reason| format!("{}: {reason}", paper.print.sheet)));
    paint(&mut lists)
}

/// What the program brings: the fonts of its computer, and its clock.
#[derive(Clone, Copy)]
struct Program {
    fonts: fn() -> Result<Fonts, String>,
    now: fn() -> f64,
}

static PROGRAM: std::sync::OnceLock<Program> = std::sync::OnceLock::new();

/// Lets macros and programs write sheets as PDF files. `now` is the local time as a serial number of the 1900 system.
pub fn install(fonts: fn() -> Result<Fonts, String>, now: fn() -> f64) {
    let _ = PROGRAM.set(Program { fonts, now });
    set_page_exporter(export);
    set_cell_painter(cells);
    set_web_page_writer(web_page::write);
}

thread_local!(static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) });

fn export(session: &HostSession, wanted: &PageExport) -> Result<Vec<u8>, String> {
    let program = PROGRAM.get().ok_or("This program has no fonts to print with.")?;
    let mut printed = Vec::new();
    for (sheet, part) in &wanted.sheets {
        printed.extend(Printed::new(session, *sheet, part)?);
    }
    let total: usize = printed.iter().map(|sheet| sheet.sheet().1).sum();
    let (first, last) = (wanted.first.unwrap_or(1).max(1) as usize, wanted.last.map_or(total, |last| last as usize).min(total));
    if total == 0 && let Some((sheet, part)) = wanted.sheets.first() {
        // Excel (16.0.20729) writes a file for sheets with nothing on them: one page without anything.
        let plan = calc_skin_host::print_pages(session, *sheet, part).map_err(reason_of)?.plan;
        let device = |pixels: f64| (pixels * PRINTER_DPI / 96.).round() as f32;
        let page = DrawingList { width: device(plan.paper_width), height: device(plan.paper_height), dpi: PRINTER_DPI as f32, faces: Vec::new(), items: Vec::new() };
        return pdf::write(&wanted.title, [Ok(page)]);
    }
    if first > last {
        return Err("There is nothing to print.".into());
    }
    let profile = session.host().options().locale.clone()
        .unwrap_or_else(|| calc_func::locale::format_profile(calc_func::locale::LocaleId::EnUs));
    with_fonts(program, |fonts| {
        lay(&printed, fonts, &profile, (program.now)(), PRINTER_DPI, |pages| {
            pdf::write(&wanted.title, pages.skip(first - 1).take(last + 1 - first))
        })
    })
}

/// Excel's grid lines on the screen.
const GRID: calc_grid_draw::Color = [212; 3];

/// Cells as a PNG file, for `Range.CopyPicture`.
fn cells(session: &HostSession, wanted: &CellPicture) -> Result<Vec<u8>, String> {
    let program = PROGRAM.get().ok_or("This program has no fonts to draw with.")?;
    let print = match &wanted.object {
        Some(object) => {
            let (mut print, place) = calc_skin_host::object_as_page(session, wanted.sheet, object).map_err(reason_of)?;
            // Half of a line lies outside its shape.
            (print.plan.paper_width, print.plan.paper_height) = (place.width.ceil() + 1., place.height.ceil() + 1.);
            stand(&mut print, place, [0.; 2], 1.);
            print
        }
        None => {
            let mut print = calc_skin_host::cells_as_page(session, wanted.cells, wanted.screen).map_err(reason_of)?;
            stand(&mut print, ObjectRect { x: 0., y: 0., width: 0., height: 0. }, [0.; 2], 1.);
            print
        }
    };
    let bands = calc_skin::worksheet_metrics(&print.geometry).scaled(PRINTER_DPI / 96.);
    let clock = Clock { date: String::new(), time: String::new(), note: &|utc| utc.to_owned() };
    with_fonts(program, |fonts| {
        let mut paper = Paper::new(&print, &bands, fonts, &clock, f64::from(wanted.dpi));
        paper.screen_grid = (wanted.screen && wanted.object.is_none()).then_some(GRID);
        picture::png(&page(&paper, 0)?)
    })
}

/// Runs `with` with the fonts of the computer, which are read once.
fn with_fonts<T>(program: &Program, with: impl FnOnce(&Fonts) -> Result<T, String>) -> Result<T, String> {
    FONTS.with_borrow_mut(|held| {
        if held.is_none() {
            *held = Some((program.fonts)()?);
        }
        with(held.as_ref().expect("the fonts are held"))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_time_of_a_note_reads_as_a_serial_number() {
        assert_eq!(super::serial("1900-03-01T12:00:00"), Some(61.5));
        assert_eq!(super::serial("2024-02-29T06:00:00.00Z"), Some(45_351.25));
        assert_eq!(super::serial("soon"), None);
    }
}
