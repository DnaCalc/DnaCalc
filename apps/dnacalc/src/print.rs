//! `print`: a workbook's pages as a PDF or as pictures.

use crate::session::{clock_now, file_name, open_session, recalculate};
use crate::{Cli, Failure, fail};
use calc_func::cell_text;
use calc_func::locale::DateSystem;
use calc_grid_draw::{Clock, DrawingList, Fonts, PRINTER_DPI, Paper, page, pdf, picture};
use calc_host::{FormatProfile, SheetVisibility, value::CalcValue};
use calc_skin::{Budget, Origin, WorkbookPort, WorksheetPrint, WritePolicy, grid::Sheet, metrics::GridMetrics, query::{self, Query}};
use serde_json::{Value, json};

/// A person who prints waits for it, so time and size have no limit here. The host keeps its own on cells and pages.
const BUDGET: Budget = Budget { cells: u64::MAX, nodes: u64::MAX, edges: u64::MAX, bytes: u64::MAX, millis: u64::MAX };

/// The fonts of this computer, with Carlito for one that has neither it nor Calibri.
fn fonts() -> Result<Fonts, Failure> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    if !db.faces().any(|face| face.families.iter().any(|(name, _)| name == "Carlito")) {
        for font in calc_chart_render::FONTS {
            db.load_font_data(font.to_vec());
        }
    }
    Fonts::new(db).map_err(fail)
}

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

/// Lays out the pages of the workbook at `dpi`. `paint` gets how many pages each sheet has, and the pages in turn.
fn lay<T>(
    cli: &Cli, dpi: f64, paint: impl FnOnce(Vec<(String, usize)>, &mut dyn Iterator<Item = Result<DrawingList, String>>) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let mut session = open_session(cli)?;
    recalculate(&mut session)?;
    let sheets: Vec<_> = session.host().sheets().iter()
        .filter(|sheet| cli.sheet.is_some() || sheet.visibility() == SheetVisibility::Visible)
        .map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy()))
        .filter(|(_, name)| cli.sheet.as_ref().is_none_or(|wanted| wanted.to_lowercase() == name.to_lowercase()))
        .collect();
    if let (Some(name), true) = (&cli.sheet, sheets.is_empty()) {
        return Err(fail(format!("{}: there is no sheet {name}", cli.book)));
    }
    let host = calc_skin_host::SkinHost::with_read_only(session, true);
    let port = host.connect(Origin::Automation, WritePolicy::Look);
    let mut printed: Vec<(WorksheetPrint, GridMetrics)> = Vec::new();
    for (id, name) in sheets {
        let print = port.ask(query::PrintPreviewOf { sheet: Sheet::of(id) }.request(), BUDGET).and_then(query::PrintPreviewOf::decode)
            .map_err(|reason| fail(format!("{name}: {}", dna_skin_runtime::client::refusal_text(reason))))?.body;
        let last = print.plan.pages.iter().flat_map(|page| &page.regions).map(|region| region.area.1.2).max();
        // A sheet with nothing on it has no page.
        let Some(last) = last else { continue };
        let bands = host.with_session(calc_skin::SelectionCause::Open, |session| {
            let geometry = calc_host::print_plan::print_geometry(session.host(), id);
            calc_host::printing::printer_metrics(&geometry, print.plan.scale, last)
        });
        printed.push((print, bands));
    }
    let total: usize = printed.iter().map(|(print, _)| print.plan.page_count()).sum();
    if total == 0 {
        return Err(fail(format!("{}: there is nothing to print", cli.book)));
    }
    let fonts = fonts()?;
    let profile = FormatProfile::for_culture(&cli.locale).ok_or_else(|| fail(format!("--locale {:?} is not a culture this build knows", cli.locale)))?;
    let write = |at: f64, code: &str| cell_text(&profile, DateSystem::System1900, &CalcValue::number(at), code).unwrap_or_default();
    let clock_code = profile.system_time.unwrap_or("hh:mm:ss").replace(":ss", "");
    let now = clock_now();
    let note = |utc: &str| serial(utc).map_or_else(|| utc.to_owned(), |at| format!("{} {}", write(at, profile.short_date_pattern), write(at, &clock_code)));
    let clock = Clock { date: write(now, profile.short_date_pattern), time: write(now, &clock_code), note: &note };
    let mut before = 0;
    let mut pages = Vec::new();
    for (print, bands) in &printed {
        for index in 0..print.plan.page_count() {
            pages.push((print, bands, before, index));
        }
        before += print.plan.page_count();
    }
    let sheets = printed.iter().map(|(print, _)| (print.sheet.clone(), print.plan.page_count())).collect();
    let mut lists = pages.into_iter().map(|(print, bands, before, index)| -> Result<DrawingList, String> {
        page(&Paper { print, bands, fonts: &fonts, clock: &clock, dpi, before, total }, index).map_err(|reason| format!("{}: {reason}", print.sheet))
    });
    paint(sheets, &mut lists)
}

pub(crate) fn print(cli: &Cli) -> Result<(Value, u8), Failure> {
    let out = cli.out.as_deref().ok_or_else(|| fail("print writes a file: name it with --out <file.pdf> or --out <file.png>"))?;
    if !cli.positional.is_empty() {
        return Err(fail(crate::USAGE));
    }
    let kind = std::path::Path::new(out).extension().map(|kind| kind.to_ascii_lowercase());
    let pictures = match kind.as_ref().and_then(|kind| kind.to_str()) {
        Some("pdf") if cli.dpi.is_some() => return Err(fail("--dpi is for pictures: a PDF is exact at every size")),
        Some("pdf") => false,
        Some("png") => true,
        _ => return Err(fail(format!("--out {out}: print writes .pdf or .png"))),
    };
    let save = |path: &str, bytes: &[u8]| std::fs::write(path, bytes).map_err(|error| fail(format!("cannot write {path}: {error}")));
    let dpi = if pictures { cli.dpi.unwrap_or(150.) } else { PRINTER_DPI };
    let report = lay(cli, dpi, |sheets, lists| {
        let total: usize = sheets.iter().map(|(_, pages)| pages).sum();
        let mut files = Vec::new();
        if pictures {
            let stem = &out[..out.len() - ".png".len()];
            for (index, list) in lists.enumerate() {
                let path = if total == 1 { out.to_owned() } else { format!("{stem}-{}.png", index + 1) };
                save(&path, &list.and_then(|list| picture::png(&list)).map_err(fail)?)?;
                files.push(path);
            }
        } else {
            save(out, &pdf::write(&file_name(&cli.book), lists).map_err(fail)?)?;
            files.push(out.to_owned());
        }
        let sheets: Vec<_> = sheets.into_iter().map(|(sheet, pages)| json!({ "sheet": sheet, "pages": pages })).collect();
        Ok(json!({ "book": cli.book, "sheets": sheets, "pages": total, "files": files }))
    })?;
    Ok((report, 0))
}

#[cfg(test)]
mod tests {
    use calc_grid_draw::{Item, Rect};

    /// Where Excel 16.0.20625 put the first page of conditional-formats.xlsx, read from its PDF of the sheet
    /// (cf-excel.pdf beside the workbook), in 600ths of an inch.
    #[test]
    fn a_page_lies_where_excel_prints_it() {
        let book = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/calc-host/tests/fixtures/dc_6yw/conditional-formats.xlsx");
        let cli = crate::parse(&["print".to_owned(), book.to_owned()]).unwrap_or_else(|error| panic!("{}", error.message));
        let list = super::lay(&cli, super::PRINTER_DPI, |_, lists| lists.next().unwrap().map_err(crate::fail))
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!((list.width, list.height), (5100., 6600.), "Letter");
        let fills: Vec<Rect> = list.items.iter().filter_map(|item| match item {
            Item::Fill { rect, .. } => Some(*rect),
            _ => None,
        }).collect();
        // B1 and A2, each a pixel into its neighbours.
        for (x, y) in [(854., 454.), (424., 581.)] {
            assert!(fills.contains(&Rect { x, y, w: 431., h: 128. }), "{x}, {y} in {fills:?}");
        }
        let first = list.items.iter().find_map(|item| match item {
            Item::Text(text) => Some(text),
            _ => None,
        }).expect("text");
        assert_eq!((first.text.as_str(), first.size.round(), first.at), ("4", 92., (791., 550.)));
    }

    #[test]
    fn the_time_of_a_note_reads_as_a_serial_number() {
        assert_eq!(super::serial("1900-03-01T12:00:00"), Some(61.5));
        assert_eq!(super::serial("2024-02-29T06:00:00.00Z"), Some(45_351.25));
        assert_eq!(super::serial("soon"), None);
    }
}
