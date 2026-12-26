//! One printed page: its header and footer, the regions of cells on it, or the notes at the end of the sheet.

use crate::fonts::{Fonts, Line, Style};
use crate::list::{Color, DrawingList, Face, Item, Rect};
use crate::sheet::Region;
use crate::text::{self, Look, Place};
use calc_skin::grid::Key;
use calc_skin::metrics::GridMetrics;
use calc_skin::print::{HeaderContext, PrintPage, header_runs, page_header};
use calc_skin::{CellFace, UnderlineStyle, WorkbookCell, WorksheetPrint, address};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The resolution Excel's own PDFs are laid out at, and the unit of [`Paper::bands`].
pub const PRINTER_DPI: f64 = 600.;

/// Excel starts the sheet this far from the margin, right and down, in 600ths of an inch.
pub const START: f64 = 4.;

/// The time as the page writes it.
pub struct Clock<'a> {
    pub date: String,
    pub time: String,
    /// A note's time, from the ISO 8601 text in UTC that the workbook stores.
    pub note: &'a dyn Fn(&str) -> String,
}

/// A sheet to print and what it is printed with.
pub struct Paper<'a> {
    pub print: &'a WorksheetPrint,
    /// The printed rows and columns in 600ths of an inch, at the sheet's print scale.
    pub bands: &'a GridMetrics,
    pub fonts: &'a Fonts,
    pub clock: &'a Clock<'a>,
    /// The device pixels in an inch of the list to make.
    pub dpi: f64,
    /// The pages printed before this sheet, and the pages of everything that is printed together.
    pub before: usize,
    pub total: usize,
    /// The colour of thin grid lines as on the screen. `None` for the ones of a printed page.
    pub screen_grid: Option<Color>,
    cells: BTreeMap<Key, &'a WorkbookCell>,
    /// The rows and columns in the pixels of the screen, which the objects on the sheet are placed by.
    layout: GridMetrics,
}

/// The Normal style's face of a workbook that does not say.
static NORMAL: std::sync::LazyLock<CellFace> = std::sync::LazyLock::new(|| CellFace { name: "Aptos Narrow".into(), size: 11. });

impl<'a> Paper<'a> {
    /// The sheet alone, as the only thing that is printed.
    pub fn new(print: &'a WorksheetPrint, bands: &'a GridMetrics, fonts: &'a Fonts, clock: &'a Clock<'a>, dpi: f64) -> Self {
        Self {
            print, bands, fonts, clock, dpi, before: 0, total: print.plan.page_count(), screen_grid: None,
            cells: print.cells.cells.iter().map(|cell| (cell.at, cell)).collect(),
            layout: calc_skin::worksheet_metrics(&print.geometry),
        }
    }

    pub(crate) fn normal(&self) -> &CellFace {
        self.print.geometry.normal_face.as_ref().unwrap_or(&NORMAL)
    }

    /// The number on the page at `index`. Sheets printed together count on, unless a sheet names its first page.
    fn number(&self, index: usize) -> u32 {
        let own = self.print.plan.page_number(index);
        if self.print.settings.flag("pageSetup", "useFirstPageNumber", false) { own } else { own + self.before as u32 }
    }

    pub(crate) fn gray(&self) -> bool {
        self.print.settings.flag("pageSetup", "blackAndWhite", false)
    }

    /// A colour as it prints: gray in black and white.
    pub(crate) fn color(&self, rgb: Color) -> Color {
        if !self.gray() {
            return rgb;
        }
        let [red, green, blue] = rgb.map(f64::from);
        [(0.2126 * red + 0.7152 * green + 0.0722 * blue).round() as u8; 3]
    }

    /// The height of a font of `points` in device pixels. Excel's fonts are whole printer pixels high: Aptos Narrow 11
    /// is 92 of them, 11.04 points.
    pub(crate) fn em(&self, points: f64, scaled: bool) -> f64 {
        let scale = if scaled { self.print.plan.scale } else { 1. };
        (points * scale * PRINTER_DPI / 72.).round().max(1.) * self.dpi / PRINTER_DPI
    }

    /// Screen pixels at 96 to an inch in device pixels.
    fn px(&self, value: f64) -> f64 {
        value * self.dpi / 96.
    }
}

/// The page at `index` of the sheet's plan as a drawing list. An error says what cannot be printed whole.
pub fn page(paper: &Paper<'_>, index: usize) -> Result<DrawingList, String> {
    let plan = &paper.print.plan;
    if index >= plan.page_count() {
        return Err(format!("There is no page {} to print.", index + 1));
    }
    let (mut faces, mut items) = (Vec::new(), Vec::new());
    for footer in [false, true] {
        header(paper, index, footer, &mut faces, &mut items)?;
    }
    match plan.pages.get(index) {
        Some(page) => cells(paper, page, &mut faces, &mut items)?,
        None => notes(paper, index - plan.pages.len(), &mut faces, &mut items)?,
    }
    let device = |px: f64| paper.px(px).round() as f32;
    Ok(DrawingList { width: device(plan.paper_width), height: device(plan.paper_height), dpi: paper.dpi as f32, faces, items })
}

fn cells(paper: &Paper<'_>, page: &PrintPage, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) -> Result<(), String> {
    let print = paper.print;
    let bands = paper.bands;
    let headings = print.settings.flag("printOptions", "headings", false);
    let (left, top) = if headings { (bands.header_w, bands.header_h) } else { (0., 0.) };
    // The plan counts in screen pixels. What stands before a region is as wide as its own printed columns.
    let wide = |area: calc_skin::grid::Area| bands.col_start(area.1.3 + 1) - bands.col_start(area.0.3);
    let high = |area: calc_skin::grid::Area| bands.row_start(area.1.2 + 1) - bands.row_start(area.0.2);
    let place = |at: &calc_skin::print::PrintRegion| {
        let x: f64 = page.regions.iter().filter(|other| other.y == at.y && other.x < at.x).map(|other| wide(other.area)).sum();
        let y: f64 = page.regions.iter().filter(|other| other.x == at.x && other.y < at.y).map(|other| high(other.area)).sum();
        (left + x, top + y)
    };
    let (mut width, mut height) = (0f64, 0f64);
    for region in &page.regions {
        let (x, y) = place(region);
        (width, height) = (width.max(x + wide(region.area)), height.max(y + high(region.area)));
    }
    let margins = print.plan.margins.map(|margin| margin * PRINTER_DPI / 96.);
    let start = |centered: &str, size: f64, before: f64, after: f64, used: f64| {
        let whole = size * PRINTER_DPI / 96.;
        before + if print.settings.flag("printOptions", centered, false) { (whole - before - after - used) / 2. } else { START }
    };
    let origin = (
        start("horizontalCentered", print.plan.paper_width, margins[0], margins[1], width),
        start("verticalCentered", print.plan.paper_height, margins[2], margins[3], height),
    );
    for at in &page.regions {
        let (x, y) = place(at);
        let region = Region { paper, cells: &paper.cells, layout: &paper.layout, region: at, origin: (origin.0 + x, origin.1 + y) };
        region.draw(faces, out);
        region.objects(faces, out)?;
        if headings {
            let unit = paper.dpi / PRINTER_DPI;
            labels(paper, &region, (x == left).then_some(left * unit), (y == top).then_some(top * unit), faces, out);
        }
    }
    Ok(())
}

/// The column letters over a region and the row numbers beside it, in strips of the given width and height.
fn labels(paper: &Paper<'_>, region: &Region<'_>, wide: Option<f64>, high: Option<f64>, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) {
    let face = paper.normal();
    let style = Style { face, size: paper.em(face.size, true), bold: false, italic: false };
    let look = Look { style, color: [0; 3], underline: None, strike: false };
    let area = region.region.area;
    let mut write = |text: String, x0: f64, x1: f64, y0: f64, y1: f64| {
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let line = paper.fonts.line(style, &text);
        let clip = Rect::between(x0, y0, x1, y1);
        let baseline = (y0 + y1 + style.ascent() - style.descent()) / 2.;
        text::place(&line, &look, Place { x: (x0 + x1 - line.width) / 2., baseline, clip: Some(clip), turn: None, stretch: 0. }, faces, out);
        // Excel draws a line of eight of 600 dots around each, at every scale.
        let dot = paper.dpi / PRINTER_DPI;
        let (wide, half) = ((8. * dot).round().max(1.), (4. * dot).round());
        for (x, y, w, h) in [(x0, y0, x1 - x0 + wide, wide), (x0, y1, x1 - x0 + wide, wide), (x0, y0, wide, y1 - y0 + wide), (x1, y0, wide, y1 - y0 + wide)] {
            out.push(Item::Fill { rect: Rect::between(x - half, y - half, x - half + w, y - half + h), color: [0; 3] });
        }
    };
    if let Some(high) = high {
        let bottom = region.y(area.0.2);
        for column in area.0.3..=area.1.3 {
            write(address::column_letters(column), region.x(column), region.x(column + 1), bottom - high, bottom);
        }
    }
    if let Some(wide) = wide {
        let right = region.x(area.0.3);
        for row in area.0.2..=area.1.2 {
            write(row.to_string(), right - wide, right, region.y(row), region.y(row + 1));
        }
    }
}

fn header(paper: &Paper<'_>, index: usize, footer: bool, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) -> Result<(), String> {
    let print = paper.print;
    let plan = &print.plan;
    let context = HeaderContext {
        page: paper.number(index), pages: paper.total, sheet: &print.sheet, book: &print.book, path: &print.path, theme: &print.theme,
        date: &paper.clock.date, time: &paper.clock.time,
    };
    let sections = header_runs(page_header(&print.settings, index, context.page, footer), &context)?;
    let scaled = print.settings.flag("headerFooter", "scaleWithDoc", true);
    let (from, to) = if print.settings.flag("headerFooter", "alignWithMargins", true) {
        (plan.margins[0], plan.margins[1])
    } else {
        (67.2, 67.2)
    };
    let (from, to) = (paper.px(from), paper.px(plan.paper_width - to));
    let size = |picture: &calc_skin::PrintHeaderPicture| {
        let by = if scaled { plan.scale } else { 1. };
        (paper.px(picture.width * by), paper.px(picture.height * by))
    };
    for (section, runs) in sections.into_iter().enumerate() {
        let picture = print.header_picture(index, footer, section);
        // The lines of the section, each of runs of one look.
        let mut lines: Vec<Vec<(CellFace, calc_skin::print::HeaderRun)>> = vec![Vec::new()];
        for run in runs {
            let face = CellFace { name: run.font.clone(), size: run.points };
            for (index, part) in run.text.split('\n').enumerate() {
                if index > 0 {
                    lines.push(Vec::new());
                }
                if let Some(line) = lines.last_mut() {
                    line.push((face.clone(), calc_skin::print::HeaderRun { text: part.trim_end_matches('\r').to_owned(), ..run.clone() }));
                }
            }
        }
        let height = |line: &[(CellFace, calc_skin::print::HeaderRun)]| line.iter()
            .map(|(face, run)| match picture.filter(|_| run.picture) {
                Some(picture) => size(picture).1,
                None => face.line() * run.points / face.size * paper.dpi / 96. * if scaled { plan.scale } else { 1. },
            })
            .fold(0., f64::max);
        let total: f64 = lines.iter().map(|line| height(line)).sum();
        let mut y = if footer { paper.px(plan.paper_height - plan.margins[5]) - total } else { paper.px(plan.margins[4]) };
        for line in &lines {
            let styles: Vec<_> = line.iter()
                .map(|(face, run)| Style { face, size: paper.em(run.points, scaled), bold: run.bold, italic: run.italic }).collect();
            let written: Vec<Line> = line.iter().zip(&styles).map(|((_, run), style)| paper.fonts.line(*style, &run.text)).collect();
            // A picture stands in the line like a letter, on the line that the text stands on.
            let shown = |run: &calc_skin::print::HeaderRun| picture.filter(|_| run.picture).map(size);
            let width: f64 = line.iter().zip(&written).map(|((_, run), written)| shown(run).map_or(written.width, |(width, _)| width)).sum();
            let ascent = line.iter().zip(&styles).map(|((_, run), style)| shown(run).map_or_else(|| style.ascent(), |(_, height)| height))
                .fold(0., f64::max);
            let mut x = match section { 0 => from, 1 => (from + to - width) / 2., _ => to - width };
            for (((_, run), style), written) in line.iter().zip(&styles).zip(&written) {
                if run.picture {
                    let Some(picture) = picture else { continue };
                    let (width, height) = size(picture);
                    let place = Rect::between(x, y + ascent - height, x + width, y + ascent);
                    let page = Rect::between(0., 0., paper.px(plan.paper_width), paper.px(plan.paper_height));
                    out.push(crate::objects::picture(paper.fonts, &picture.image, place, page, paper.gray())
                        .ok_or("A picture of the header or footer cannot be read for printing.")?);
                    x += width;
                    continue;
                }
                let part = |at: usize| run.color.get(at..at + 2).and_then(|part| u8::from_str_radix(part, 16).ok()).unwrap_or(0);
                let look = Look {
                    style: *style, color: paper.color([part(1), part(3), part(5)]), strike: run.strike,
                    underline: match run.underline { 0 => None, 2 => Some(UnderlineStyle::Double), _ => Some(UnderlineStyle::Single) },
                };
                let baseline = y + ascent - f64::from(run.script) * style.size / 3.;
                text::place(written, &look, Place { x, baseline, clip: None, turn: None, stretch: 0. }, faces, out);
                x += written.width;
            }
            y += height(line);
        }
    }
    Ok(())
}

/// A page of the notes that print at the end of the sheet, in the lines the plan broke them into.
fn notes(paper: &Paper<'_>, page: usize, faces: &mut Vec<Arc<Face>>, out: &mut Vec<Item>) -> Result<(), String> {
    let print = paper.print;
    let plan = &print.plan;
    let before: usize = plan.note_pages[..page].iter().map(Vec::len).sum();
    let entries = &plan.note_pages[page];
    if print.notes.len() < before + entries.len() || print.note_marks.len() < before + entries.len() {
        return Err("The notes of the sheet are missing.".into());
    }
    let face = CellFace { name: "Aptos Narrow".into(), size: 11. };
    let style = |bold| Style { face: &face, size: paper.em(face.size, false), bold, italic: false };
    // The labels of every page are as wide as the widest one on the sheet.
    let widest = |label: &str| paper.fonts.width(style(true), label);
    let comments = print.note_marks.iter().flat_map(|marks| &marks.labels).any(|(_, label)| label == "Comment:");
    let labels = if comments { widest("Comment:") } else { widest("Note:").max(widest("Cell:")) };
    let (left, step) = (paper.px(plan.margins[0]), paper.px(20.));
    let mut y = paper.px(plan.margins[2]);
    let mut write = |label: Option<&str>, text: &str, y: f64| {
        let baseline = y + (step + style(false).ascent() - style(false).descent()) / 2.;
        let mut put = |bold: bool, text: &str, right: bool, x: f64| {
            let line = paper.fonts.line(style(bold), text);
            let look = Look { style: style(bold), color: [0; 3], underline: None, strike: false };
            let x = if right { x - line.width } else { x };
            text::place(&line, &look, Place { x, baseline, clip: None, turn: None, stretch: 0. }, faces, out);
        };
        if let Some(label) = label {
            put(true, label, true, left + labels);
        }
        put(false, text, false, left + labels + paper.px(3.));
    };
    for (index, at) in entries.iter().enumerate() {
        let (text, marks) = (&print.notes[before + index], &print.note_marks[before + index]);
        if index > 0 {
            y += step;
        }
        if !marks.continued {
            write(Some("Cell:"), &address::address(at.2, at.3), y);
            y += step;
        }
        for (line, text) in (0u32..).zip(text.split('\n')) {
            let label = marks.labels.iter().find(|(at, _)| *at == line).map(|(_, label)| label.as_str());
            let time = marks.times.contains(&line).then(|| (paper.clock.note)(text));
            write(label, time.as_deref().unwrap_or(text), y);
            y += step;
        }
    }
    Ok(())
}
