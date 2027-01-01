//! `print`: a workbook's pages as a PDF or as pictures.

use crate::session::{self, clock_now, file_name};
use crate::{Cli, Failure, fail};
use calc_grid_draw::{DrawingList, Fonts, PRINTER_DPI, pdf, picture};
use calc_host::{FormatProfile, SheetVisibility, page_export::PagePart};
use calc_page_export::Printed;
use serde_json::{Value, json};

/// The fonts of this computer, with Carlito for one that has neither it nor Calibri.
pub(crate) fn fonts() -> Result<Fonts, Failure> {
    Fonts::new(calc_platform_desktop::fonts::system("Carlito", &calc_chart_render::FONTS)).map_err(fail)
}

/// Lets macros write charts as pictures and sheets as PDF files.
pub(crate) fn install() {
    calc_chart_render::install();
    calc_page_export::install(
        || Fonts::new(calc_platform_desktop::fonts::system("Carlito", &calc_chart_render::FONTS)),
        || clock_now(),
    );
}

/// Lays out the pages of the workbook at `dpi`. `paint` gets how many pages each sheet has, and the pages in turn.
fn lay<T>(
    cli: &Cli, dpi: f64, paint: impl FnOnce(Vec<(String, usize)>, &mut dyn Iterator<Item = Result<DrawingList, String>>) -> Result<T, Failure>,
) -> Result<(T, Vec<String>), Failure> {
    let book = session::open(cli)?;
    let mut session = book.session.borrow_mut();
    book.recalculate(&mut session)?;
    let sheets: Vec<_> = session.host().sheets().iter()
        .filter(|sheet| cli.sheet.is_some() || sheet.visibility() == SheetVisibility::Visible)
        .map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy()))
        .filter(|(_, name)| cli.sheet.as_ref().is_none_or(|wanted| wanted.to_lowercase() == name.to_lowercase()))
        .collect();
    if let (Some(name), true) = (&cli.sheet, sheets.is_empty()) {
        return Err(fail(format!("{}: there is no sheet {name}", cli.book)));
    }
    let mut printed = Vec::new();
    let mut undecided = Vec::new();
    for (id, name) in sheets {
        if let Some(at) = session.host().conditional_formats(id).undecided(session.host()) {
            undecided.push(session::a1(&session, at));
        }
        // A sheet with nothing on it has no page.
        printed.extend(Printed::new(&session, id, &PagePart::Sheet).map_err(|reason| fail(format!("{name}: {reason}")))?);
    }
    if printed.is_empty() {
        return Err(fail(format!("{}: there is nothing to print", cli.book)));
    }
    let fonts = fonts()?;
    let profile = FormatProfile::for_culture(&cli.locale).ok_or_else(|| fail(format!("--locale {:?} is not a culture this build knows", cli.locale)))?;
    let sheets = printed.iter().map(Printed::sheet).map(|(name, pages)| (name.to_owned(), pages)).collect();
    calc_page_export::lay(&printed, &fonts, &profile, clock_now(), dpi, |lists| paint(sheets, lists)).map(|painted| (painted, undecided))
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
    let (mut report, undecided) = lay(cli, dpi, |sheets, lists| {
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
    if !undecided.is_empty() {
        // The pages are there, but a color or a word that the rule gives may be missing from them.
        report["conditional_formats_not_calculated"] = json!(undecided);
    }
    Ok((report, u8::from(!undecided.is_empty())))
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
            .unwrap_or_else(|error| panic!("{}", error.message)).0;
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

    /// Comments "As displayed on sheet": the note that stays open is on the page beside its cell.
    #[test]
    fn a_note_that_stays_open_is_printed_as_it_stands() {
        let book = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/open-note.xlsx");
        let cli = crate::parse(&["print".to_owned(), book.to_owned()]).unwrap_or_else(|error| panic!("{}", error.message));
        let list = super::lay(&cli, super::PRINTER_DPI, |_, lists| lists.next().unwrap().map_err(crate::fail))
            .unwrap_or_else(|error| panic!("{}", error.message)).0;
        let text: String = list.items.iter().filter_map(|item| match item {
            Item::Text(text) => Some(text.text.as_str()),
            _ => None,
        }).collect::<Vec<_>>().join(" ");
        assert!(text.contains("HOLD for deposit"), "{text}");
        let yellow = list.items.iter().any(|item| matches!(item, Item::Fill { color: [255, 255, 225], rect } if rect.w > 400. && rect.h > 200.));
        assert!(yellow, "the note's box");
    }

    /// A text goes on over the next pages, past a number in a hidden column between them.
    #[test]
    fn text_goes_on_past_what_a_hidden_column_holds() {
        let book = concat!(env!("CARGO_MANIFEST_DIR"), "/../../crates/calc-host/tests/fixtures/print-hidden/text-over-hidden.xlsx");
        let cli = crate::parse(&["print".to_owned(), book.to_owned()]).unwrap_or_else(|error| panic!("{}", error.message));
        let pages: Vec<String> = super::lay(&cli, super::PRINTER_DPI, |_, lists| Ok(lists.map(|list| {
            list.unwrap().items.iter().filter_map(|item| match item {
                Item::Text(text) => Some(text.text.as_str()),
                _ => None,
            }).collect()
        }).collect())).unwrap_or_else(|error| panic!("{}", error.message)).0;
        // Each page draws the whole line, and shows its own part of it.
        assert_eq!(pages.len(), 3, "{pages:?}");
        assert!(pages.iter().all(|page| page.contains("holds a number.")), "{pages:?}");
    }
}
