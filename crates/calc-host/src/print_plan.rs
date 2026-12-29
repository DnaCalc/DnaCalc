//! The one pagination route (dc-oxh8w.11): the sheet's stored page setup, geometry and print ranges go through
//! `calc_host::printing::paginate`, the route print preview, Page Break Preview and PDF print take, and
//! `Worksheet.HPageBreaks`, `VPageBreaks` and `PageSetup.Pages` read the same plan. The positions of the
//! automatic breaks are calibrated against the Excel PB1 answers (`crates/calc-host/src/printing/pb1.rs`).

use crate::HostState;
use crate::printing::{Geometry, PageBreak as ModelBreak, PageSettings, PrintLimits, PrintPlan, paginate_within};
use crate::value::{CellKey, GridArea};
use calc_session_types::grid::Area;
use calc_session_types::metrics::GridMetrics;
use calc_value::SheetId;
use std::collections::BTreeMap;

/// The geometry pagination reads: sizes, the default font's rates and the merges.
pub fn print_geometry(host: &HostState, sheet: SheetId) -> Geometry {
    let mut print = Geometry {
        default_digit_px: Some(host.default_digit_px()),
        default_font: host.default_font_name().map(str::to_owned),
        merges: host.merged_areas(sheet).into_iter().map(Area::of).collect(),
        ..Geometry::default()
    };
    if let Some(geometry) = host.sheet_geometry(sheet) {
        print.default_row_height = geometry.default_row_height;
        print.default_column_width = geometry.default_column_width;
        print.rows_hidden = geometry.rows_hidden;
        print.base_column_width = geometry.base_column_width;
        print.columns = geometry
            .columns
            .iter()
            .map(|span| (span.first, span.last, span.width, span.hidden))
            .collect();
        print.rows = geometry
            .rows
            .iter()
            .map(|(&row, format)| (row, format.height, format.hidden))
            .collect();
    }
    print
        .default_row_height
        .get_or_insert(host.default_font_row_points());
    print
}

/// The sheet's stored page setup as the pagination reads it.
pub fn page_settings(host: &HostState, sheet: SheetId) -> PageSettings {
    let mut setup = host.model().definitions().page_setup(sheet);
    // A chart sheet prints on landscape paper unless it says otherwise.
    if crate::chart::is_chart_sheet(host, sheet) && setup.get("pageSetup", "orientation").is_none() {
        setup.sections.entry("pageSetup".into()).or_default().insert("orientation".into(), "landscape".into());
    }
    let brk = |b: crate::PageBreak| ModelBreak {
        id: b.id,
        min: b.min,
        max: b.max,
        manual: b.manual,
        pivot: b.pivot,
    };
    PageSettings {
        sections: setup.sections,
        headers: setup
            .headers
            .into_iter()
            .map(|(k, v)| (k, v.to_string_lossy()))
            .collect(),
        row_breaks: setup.row_breaks.into_iter().map(brk).collect(),
        column_breaks: setup.column_breaks.into_iter().map(brk).collect(),
    }
}

/// Whether cells with the format `format` show something without a value: a fill or a border.
fn shows(styles: &calc_doc_model::StyleTable, format: u32) -> bool {
    let Some(own) = styles.cell_formats.get(format as usize) else { return false };
    let parent = own.xf_id.and_then(|id| styles.cell_style_formats.get(id as usize));
    let fill = own.fill_id.or_else(|| parent.and_then(|parent| parent.fill_id)).and_then(|id| styles.fills.get(id as usize));
    let border = own.border_id.or_else(|| parent.and_then(|parent| parent.border_id)).and_then(|id| styles.borders.get(id as usize));
    let named = |name: &Option<String>| name.as_deref().is_some_and(|name| name != "none");
    fill.is_some_and(|fill| fill.gradient.is_some() || named(&fill.pattern_type))
        || border.is_some_and(|border| {
            [&border.left, &border.right, &border.top, &border.bottom, &border.diagonal].into_iter().flatten().any(|edge| named(&edge.style))
        })
}

/// Rows or columns, by the format that they have to the edge of the sheet.
#[derive(Default)]
struct Spans(BTreeMap<u32, Vec<(u32, u32)>>);

impl Spans {
    fn add(&mut self, format: u32, first: u32, last: u32) {
        self.0.entry(format).or_default().push((first, last));
    }

    fn hold(&self, format: u32, first: u32, last: u32) -> bool {
        self.0.get(&format).is_some_and(|spans| spans.iter().any(|span| span.0 <= first && last <= span.1))
    }
}

/// The last row and column of `area` that aren't hidden; `None` where no cell of it shows.
pub(crate) fn last_shown(metrics: &GridMetrics, area: GridArea) -> Option<(u32, u32)> {
    let (first, last) = (area.first(), area.last());
    // Asked for each cell of the sheet: only an area of more rows or columns needs a search.
    let row = if first.row() == last.row() { last.row() } else { metrics.visible_row(last.row(), false, last.row()) };
    let column = if first.column() == last.column() { last.column() } else { metrics.visible_col(last.column(), false, last.column()) };
    (row >= first.row() && column >= first.column() && metrics.height(row) > 0. && metrics.width(column) > 0.).then_some((row, column))
}

/// The print ranges: the print area, else the used area, formatted cells, merges and the columns that text runs into, extended to
/// `extent` (the last row and column a drawing reaches; `(0, 0)` for none).
pub fn print_areas(
    host: &HostState,
    sheet: SheetId,
    print_area: &str,
    geometry: &Geometry,
    extent: (u32, u32),
) -> Result<Vec<GridArea>, String> {
    if !print_area.is_empty() {
        return crate::print_references(host, sheet, print_area);
    }
    let (mut bottom, mut right) = extent;
    // Charts, pictures, shapes and controls can extend beyond the last populated cell.
    // Read only the frames so break queries need no rendering or calculation.
    // Objects hidden in the whole workbook, one by one or from printing add no pages (Excel, dc-971p.57).
    let shown = host.display_objects() != crate::DisplayObjects::Hidden;
    let charts = host.model().definitions().charts(sheet).iter()
        .filter(|c| c.prints && !c.hidden).map(|c| (&c.anchor, c.edit_as.as_deref(), c.made));
    let shapes = host.shapes(sheet).iter()
        .filter(|s| s.prints && !s.hidden)
        .map(|s| (&s.anchor, s.edit_as.as_deref(), s.made));
    let controls = host.model().definitions().controls(sheet).iter()
        .filter(|c| c.prints && !c.hidden)
        .map(|c| (&c.anchor, c.edit_as.as_deref(), false));
    let mut frames = charts.chain(shapes).chain(controls).filter(|_| shown).peekable();
    if frames.peek().is_some() {
        let metrics = calc_session_types::metrics::sheet_metrics(Some(geometry.bands()));
        let corner = |point: crate::ChartCorner| (
            metrics.col_start(point.cell.column()) + point.dx,
            metrics.row_start(point.cell.row()) + point.dy,
        );
        for (anchor, edit_as, made) in frames {
            let Some(place) = host.frame_place(sheet, anchor, edit_as, made) else {
                continue;
            };
            let (x, y) = match place {
                crate::ChartPlace::Cells { to, .. } => corner(to),
                crate::ChartPlace::Sized { from, width, height } => {
                    let (x, y) = corner(from);
                    (x + width, y + height)
                }
                crate::ChartPlace::Absolute { x, y, width, height } => (x + width, y + height),
            };
            // A frame ending exactly on a grid line does not reach the next cell.
            bottom = bottom.max(metrics.row_at(y - 1e-7, calc_value::MAX_ROWS));
            right = right.max(metrics.col_at(x - 1e-7, calc_value::MAX_COLUMNS));
        }
    }
    // Notes that print where they stand open are objects of the sheet too.
    let setup = host.model().definitions().page_setup(sheet);
    if setup.get("pageSetup", "cellComments") == Some("asDisplayed") && shown {
        let metrics = std::cell::OnceCell::new();
        for note in host.model().definitions().review_notes(sheet).iter().filter(|note| note.shown) {
            let metrics = metrics.get_or_init(|| calc_session_types::metrics::sheet_metrics(Some(geometry.bands())));
            let [.., right_cell, dx, bottom_cell, dy] = crate::note_frame(note).anchor(note.at);
            let (x, y) = (metrics.col_start(right_cell + 1) + f64::from(dx), metrics.row_start(bottom_cell + 1) + f64::from(dy));
            bottom = bottom.max(metrics.row_at(y - 1e-7, calc_value::MAX_ROWS));
            right = right.max(metrics.col_at(x - 1e-7, calc_value::MAX_COLUMNS));
        }
    }
    // Nothing in a hidden row or column adds pages, and of a larger area only the part that shows does (Excel for Mac 16.118:
    // tests/fixtures/print-hidden).
    let layout = calc_session_types::metrics::sheet_metrics(Some(geometry.bands()));
    let mut take = |area: GridArea| {
        if let Some((row, column)) = last_shown(&layout, area) {
            bottom = bottom.max(row);
            right = right.max(column);
        }
    };
    let used = host.occupied_areas(sheet);
    used.iter().copied().for_each(&mut take);
    for line in host.model().definitions().sparklines(sheet).iter().flat_map(|group| &group.sparklines) {
        if let Some(cell) = host.sparkline_cell(sheet, &line.cell) {
            take(GridArea::cell(cell));
        }
    }
    // Only a fill (white too) or a border adds pages: of a cell of its own, or of whole columns, which count to the right
    // alone. Whole rows and the whole sheet add none (Excel 16.0.20729, 28 December 2026: printing/print-extent.tsv).
    let mut regions = crate::format_regions(host, GridArea::full_sheet(sheet))?;
    let mut shown = BTreeMap::new();
    regions.retain(|region| *shown.entry(region.format).or_insert_with(|| shows(host.styles(), region.format)));
    // Where columns and rows cross, their format comes in pieces, of which only the last reaches the edge.
    let corner = regions.iter().find(|region| (region.area.last().row(), region.area.last().column()) == (calc_value::MAX_ROWS, calc_value::MAX_COLUMNS));
    let background = corner.map(|region| region.format);
    let mut rows = Spans::default();
    let mut columns = Spans::default();
    let mut filled = 0;
    for (area, format) in regions.iter().map(|region| (region.area, region.format)) {
        if area.last().column() == calc_value::MAX_COLUMNS {
            rows.add(format, area.first().row(), area.last().row());
        } else if area.last().row() == calc_value::MAX_ROWS {
            columns.add(format, area.first().column(), area.last().column());
            // Columns that look as the sheet does to its last cell are its background.
            if background != Some(format) && let Some((_, column)) = last_shown(&layout, area) {
                filled = filled.max(column);
            }
        }
    }
    for (area, format) in regions.iter().map(|region| (region.area, region.format)) {
        if rows.hold(format, area.first().row(), area.last().row()) || columns.hold(format, area.first().column(), area.last().column()) {
            continue;
        }
        take(area);
    }
    let mut merges = host.merged_areas(sheet);
    merges.retain(|&merge| last_shown(&layout, merge).is_some());
    merges.iter().copied().for_each(&mut take);
    right = right.max(filled);
    // Text goes on over the empty cells beside it to its end.
    let metrics = crate::printing::printer_metrics(geometry, 1., 1);
    right = crate::text_reach::last_column(host, sheet, &metrics, &used, &merges, right);
    if bottom == 0 || right == 0 {
        return Ok(Vec::new());
    }
    let area = GridArea::new(
        CellKey::new(sheet, 1, 1).unwrap(),
        CellKey::new(sheet, bottom, right).unwrap(),
    );
    Ok(area.into_iter().collect())
}

/// The print-title bands: one whole-row band and one whole-column band.
pub fn print_titles(
    host: &HostState,
    sheet: SheetId,
    titles: &str,
) -> Result<(Option<(u32, u32)>, Option<(u32, u32)>), String> {
    let (mut rows, mut cols) = (None, None);
    if !titles.is_empty() {
        for a in crate::print_references(host, sheet, titles)? {
            let (first, last) = (a.first(), a.last());
            if first.column() == 1 && last.column() == 16384 && rows.is_none() {
                rows = Some((first.row(), last.row()));
            } else if first.row() == 1 && last.row() == 1048576 && cols.is_none() {
                cols = Some((first.column(), last.column()));
            } else {
                return Err(
                    "Print titles need one whole-row and one whole-column band (dc-971p.57)".into(),
                );
            }
        }
    }
    Ok((rows, cols))
}

/// The page of a chart sheet, which its chart fills; `None` for a worksheet, and no page for a sheet without its chart.
pub fn chart_page(host: &HostState, sheet: SheetId, geometry: &Geometry) -> Option<Result<PrintPlan, String>> {
    crate::chart::is_chart_sheet(host, sheet).then(|| {
        let layout = calc_session_types::metrics::sheet_metrics(Some(geometry.bands()));
        let mut plan = crate::printing::filled_page(&page_settings(host, sheet), &layout)?;
        let (area, corner) = (&mut plan.pages[0], |row, column| CellKey::new(sheet, row, column).map_err(|error| error.to_string()));
        let last = area.body.1;
        let cells = Area::of(GridArea::new(corner(1, 1)?, corner(last.2, last.3)?).map_err(|error| error.to_string())?);
        area.body = cells;
        area.regions[0].area = cells;
        if !host.model().definitions().charts(sheet).iter().any(|chart| chart.prints && !chart.hidden) {
            plan.pages.clear();
        }
        Ok(plan)
    })
}

/// The pagination of one sheet, from its stored setup.
pub fn print_plan(
    host: &HostState,
    sheet: SheetId,
    geometry: &Geometry,
    extent: (u32, u32),
    limits: PrintLimits,
) -> Result<PrintPlan, String> {
    if let Some(page) = chart_page(host, sheet, geometry) {
        return page;
    }
    let area = crate::print_name(host, sheet, "_xlnm.Print_Area").unwrap_or_default();
    let areas = print_areas(host, sheet, &area, geometry, extent)?;
    plan_for_areas(host, sheet, geometry, &areas, limits)
}

/// Print Selection substitutes the chosen rectangles for Print_Area only.
/// Titles, breaks, scaling and page numbering still come from this sheet.
pub fn plan_for_areas(
    host: &HostState,
    sheet: SheetId,
    geometry: &Geometry,
    areas: &[GridArea],
    limits: PrintLimits,
) -> Result<PrintPlan, String> {
    if areas.iter().any(|a| a.sheet() != sheet) {
        return Err("Choose print ranges on one worksheet".into());
    }
    let settings = page_settings(host, sheet);
    let titles = crate::print_name(host, sheet, "_xlnm.Print_Titles").unwrap_or_default();
    let (rows, cols) = print_titles(host, sheet, &titles)?;
    let mut plan = paginate_within(
        &settings,
        geometry,
        &areas.iter().copied().map(Area::of).collect::<Vec<_>>(),
        rows,
        cols,
        limits,
    )?;
    if settings.get("pageSetup", "cellComments") == Some("atEnd") && !plan.pages.is_empty() {
        append_note_pages(host, sheet, areas, &mut plan, limits)?;
    }
    Ok(plan)
}

/// Widths of the characters from the space to the tilde, in thousandths of the type size (Helvetica's metrics).
/// The page's note font, Aptos Narrow or Calibri, is narrower, and its fallback has these widths, so a line
/// cut to them always fits.
const NOTE_WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556,
    556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
/// 11 points in page pixels.
const NOTE_TYPE: f64 = 11. * 96. / 72.;
/// The height of a line on a notes page.
const NOTE_LINE: f64 = 20.;
/// The labels "Cell:" and "Note:" with the gap after them.
const NOTE_LABELS: f64 = 44.;
/// The same with "Comment:", which is the widest label where a thread prints.
const COMMENT_LABELS: f64 = 78.;

fn note_width(c: char) -> f64 {
    character_width(c, NOTE_TYPE)
}

/// The width of a character in type of that size.
pub(crate) fn character_width(c: char, size: f64) -> f64 {
    let thousandths = match c {
        ' '..='~' => NOTE_WIDTHS[c as usize - 32],
        '\u{80}'..='\u{24f}' => 800,
        '\u{10000}'.. => 1400,
        _ => 1000,
    };
    f64::from(thousandths) / 1000. * size
}

/// The lines of a note on a notes page: its own line breaks, and a break at a space, or inside a word longer than the
/// line, where the text is wider than the page.
fn note_lines(text: &str, width: f64) -> Vec<String> {
    lines_within(text, width, NOTE_TYPE)
}

/// As [`note_lines`], in type of `size`.
pub(crate) fn lines_within(text: &str, width: f64, size: f64) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut rest = paragraph;
        loop {
            let (mut used, mut space, mut cut) = (0., None, None);
            for (at, c) in rest.char_indices() {
                // Spaces at the end of a line take no room.
                if c == ' ' {
                    space = Some(at);
                    used += character_width(c, size);
                    continue;
                }
                used += character_width(c, size);
                if used > width && at > 0 {
                    cut = Some(at);
                    break;
                }
            }
            let Some(cut) = cut else {
                lines.push(rest.to_owned());
                break;
            };
            // An indent is not a place to break: the line would be empty.
            let at = space.filter(|at| !rest[..*at].trim().is_empty()).map_or(cut, |at| at + 1);
            lines.push(rest[..at].trim_end().to_owned());
            rest = &rest[at..];
        }
    }
    lines
}

/// One line of a notes page, under the address line of its cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteLine {
    /// Stands bold and right-aligned before the text.
    pub label: Option<&'static str>,
    pub text: String,
    /// The line is this time, in UTC, which the reader's clock and region write.
    pub time: Option<String>,
}

/// What one notes page says of a cell: its note, or its thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteEntry {
    pub at: CellKey,
    /// It began on an earlier page, so its address is not repeated.
    pub continued: bool,
    pub lines: Vec<NoteLine>,
}

fn is_thread(note: &crate::ReviewNote) -> bool {
    note.source.as_ref().is_some_and(crate::ReviewSource::threaded)
}

/// The lines of a cell's note, or of its thread: who wrote each comment, its text and its time.
fn cell_lines(notes: &[&crate::ReviewNote], width: f64) -> Vec<NoteLine> {
    let say = |label: Option<&'static str>, text: &str| {
        note_lines(text, width).into_iter().enumerate()
            .map(move |(index, text)| NoteLine { label: label.filter(|_| index == 0), text, time: None })
    };
    let mut lines = Vec::new();
    for note in notes {
        if let Some(crate::ReviewSource::Thread { parent, timestamp, .. }) = &note.source {
            lines.extend(say(Some(if parent.is_some() { "Reply:" } else { "Comment:" }), &note.author));
            lines.extend(say(None, &note.text));
            lines.extend(timestamp.iter().map(|time| NoteLine { label: None, text: time.clone(), time: Some(time.clone()) }));
        } else {
            lines.extend(say(Some("Note:"), &note.text));
        }
    }
    lines
}

/// The notes pages of the cells `prints` chooses, by row and then by column, laid out as Excel does (dc-971p.57,
/// 23 December 2026): the address line, the text beside its label, and an empty line between two cells. What does not
/// fit on the rest of a page goes on over the next one, without its labels. Excel stops after 79 lines of a note (seen on Letter) and
/// says nothing of the rest; here the whole note prints.
pub fn note_pages(
    host: &HostState,
    sheet: SheetId,
    plan: &PrintPlan,
    limits: PrintLimits,
    prints: impl Fn(CellKey) -> bool,
) -> Result<Vec<Vec<NoteEntry>>, String> {
    use crate::printing::MAX_PRINT_CELLS;

    let mut notes = Vec::new();
    for note in host.model().definitions().review_notes(sheet) {
        if note.compatibility || !prints(note.at) {
            continue;
        }
        if notes.len() == MAX_PRINT_CELLS {
            return Err("Too many notes to print (dc-971p.57)".into());
        }
        notes.push(note);
    }
    if notes.is_empty() {
        return Ok(Vec::new());
    }
    // A reply may stand before its comment in the file.
    notes.sort_by_key(|note| (note.at.row(), note.at.column(),
        matches!(&note.source, Some(crate::ReviewSource::Thread { parent: Some(_), .. }))));
    let labels = if notes.iter().any(|note| is_thread(note)) { COMMENT_LABELS } else { NOTE_LABELS };
    let [left, right, top, bottom, ..] = plan.margins;
    let width = plan.paper_width - left - right - labels;
    let room = ((plan.paper_height - top - bottom) / NOTE_LINE).floor();
    if room < 2. || width < 2. * NOTE_TYPE {
        return Err("The margins leave no room for the notes. Make them smaller, or print without notes.".into());
    }
    let room = room as usize;
    let mut pages: Vec<Vec<NoteEntry>> = Vec::new();
    let mut remaining = 0;
    for cell in notes.chunk_by(|a, b| a.at == b.at) {
        let mut lines = cell_lines(cell, width).into_iter().peekable();
        let mut continued = false;
        while lines.peek().is_some() {
            let address = usize::from(!continued);
            if continued || address >= remaining {
                if plan.pages.len() + pages.len() >= limits.pages {
                    return Err(format!("Notes exceed the {}-page print limit (dc-971p.57)", limits.pages));
                }
                pages.push(Vec::new());
                remaining = room;
            }
            let lines: Vec<_> = lines.by_ref().take(remaining - address).collect();
            remaining = remaining.saturating_sub(address + lines.len() + 1);
            pages.last_mut().expect("allocated a notes page").push(NoteEntry { at: cell[0].at, continued, lines });
            continued = true;
        }
    }
    Ok(pages)
}

// Keep the note text out of geometry queries.
fn append_note_pages(
    host: &HostState,
    sheet: SheetId,
    areas: &[GridArea],
    plan: &mut PrintPlan,
    limits: PrintLimits,
) -> Result<(), String> {
    let pages = note_pages(host, sheet, plan, limits, |at| areas.iter().any(|area| area.contains(at)))?;
    plan.note_pages = pages.iter()
        .map(|page| page.iter().map(|entry| calc_session_types::grid::Key::of(entry.at)).collect())
        .collect();
    Ok(())
}

/// `PageSetup.Pages.Count`: the pages of the sheet's pagination (Excel PB1 `pages` lines).
pub fn page_count(host: &HostState, sheet: SheetId) -> Result<u32, String> {
    let geometry = print_geometry(host, sheet);
    print_plan(host, sheet, &geometry, (0, 0), PrintLimits::FILE).map(|plan| plan.page_count() as u32)
}

#[cfg(test)]
mod note_tests {
    use super::note_lines;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_971p_57__a_note_wraps_at_spaces_and_inside_a_long_word() {
        // Ten figures of 556 thousandths at 11 points are 81.5 pixels.
        assert_eq!(note_lines("1111111111 2222222222", 82.), ["1111111111", "2222222222"]);
        assert_eq!(note_lines("11111111112222222222333", 82.), ["1111111111", "2222222222", "333"]);
        assert_eq!(note_lines("one\r\ntwo\n\nthree", 82.), ["one", "two", "", "three"]);
        assert_eq!(note_lines("", 82.), [""]);
        assert_eq!(note_lines("   11111111112", 95.2), ["   1111111111", "2"]);
        // No text is lost when a line has room for less than one character.
        assert_eq!(note_lines("ab", 1.), ["a", "b"]);
    }
}
