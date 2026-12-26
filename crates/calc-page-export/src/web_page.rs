//! Cells as a web page, for a macro's `PublishObject.Publish` (dc-3zb90): a table of the look that the cells have on the
//! sheet. Mail macros read the file back and put it in the body of a message, so its frame follows Excel's: a style of
//! its own for each look, and a `div` with `align=center x:publishsource=`, which those macros replace.

use calc_host::HostSession;
use calc_host::page_export::WebPage;
use calc_skin::{
    BorderLine, CellBorder, CellBorders, CellFace, CellFontEffects, FillArt, HorizontalAlignment, HyperlinkTarget, RawValue, TextScript,
    UnderlineStyle, VerticalAlignment, WorkbookCell,
};
use std::collections::HashMap;
use std::fmt::Write as _;

/// The most cells one page takes, those without anything in them included.
const MAX_CELLS: usize = 1_000_000;

/// The text as HTML in plain ASCII, so that the page reads the same whatever encoding a macro opens it with.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("<br>"),
            '\r' => {}
            // A browser shows only the first of several spaces.
            ' ' if space => out.push_str("&nbsp;"),
            ' '..='~' => out.push(letter),
            _ => _ = write!(out, "&#{};", letter as u32),
        }
        space = letter == ' ';
    }
    out
}

fn hex(color: [u8; 3]) -> String {
    let [red, green, blue] = color;
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// The size of letters as Excel writes it, `11.0`.
fn size(points: f64) -> String {
    format!("{points:.2}").strip_suffix('0').map_or_else(|| format!("{points:.2}"), str::to_owned)
}

/// Pixels of the screen as points.
fn points(pixels: f64) -> String {
    format!("{}pt", (pixels * 75.).round() / 100.)
}

fn font(style: &mut String, effects: &CellFontEffects, face: &CellFace, color: Option<[u8; 3]>) {
    let decoration = match (effects.strikethrough, effects.underline.unwrap_or(UnderlineStyle::None)) {
        (false, UnderlineStyle::None) => "none",
        (true, UnderlineStyle::None) => "line-through",
        (false, _) => "underline",
        (true, _) => "underline line-through",
    };
    let _ = write!(
        style, "color:{};font-size:{}pt;font-weight:{};font-style:{};text-decoration:{decoration};",
        color.map_or_else(|| "black".to_owned(), hex), size(face.size), if effects.bold { 700 } else { 400 }, if effects.italic { "italic" } else { "normal" },
    );
    if matches!(effects.underline, Some(UnderlineStyle::Double | UnderlineStyle::DoubleAccounting)) {
        style.push_str("text-decoration-style:double;");
    }
    let _ = write!(style, "font-family:{}, sans-serif;", family(&face.name));
}

/// The name of a font as CSS takes it.
fn family(name: &str) -> String {
    let name: String = name.chars().filter(|letter| !letter.is_control() && !matches!(letter, '"' | '\'' | '<' | '>' | ';' | '{' | '}' | '\\')).collect();
    if name.contains(' ') { format!("\"{name}\"") } else { name }
}

fn border(border: CellBorder) -> String {
    let (line, rgb) = match border {
        CellBorder::Automatic => (BorderLine::Thin, None),
        CellBorder::Rgb(color) => (BorderLine::Thin, Some(color)),
        CellBorder::Thick { rgb } => (BorderLine::Thick, rgb),
        CellBorder::Double { rgb } => (BorderLine::Double, rgb),
        CellBorder::Line { line, rgb } => (line, rgb),
    };
    let look = match line {
        BorderLine::None => return "none".into(),
        BorderLine::Hair | BorderLine::Dotted => ".5pt dotted",
        BorderLine::Thin => ".5pt solid",
        BorderLine::Dashed | BorderLine::DashDot | BorderLine::DashDotDot => ".5pt dashed",
        BorderLine::MediumDashed | BorderLine::MediumDashDot | BorderLine::MediumDashDotDot | BorderLine::SlantDashDot => "1.0pt dashed",
        BorderLine::Medium => "1.0pt solid",
        BorderLine::Thick => "1.5pt solid",
        BorderLine::Double => "2.0pt double",
    };
    format!("{look} {}", rgb.map_or_else(|| "windowtext".to_owned(), hex))
}

fn horizontal(cell: &WorkbookCell) -> &'static str {
    use HorizontalAlignment as H;
    match (cell.alignment.horizontal, &cell.shown.value) {
        (H::General, RawValue::Number { .. }) | (H::Right, _) => "right",
        (H::General, RawValue::Logical(_) | RawValue::Error(_)) | (H::Center | H::CenterAcrossSelection, _) => "center",
        (H::Justify | H::Distributed, _) => "justify",
        (H::General | H::Left | H::Fill, _) => "left",
    }
}

/// The look of a cell as CSS. `borders` are those of the whole merged area.
fn look(cell: &WorkbookCell, borders: CellBorders, normal: &CellFace) -> String {
    let mut style = String::from("padding-top:1px;padding-right:1px;padding-left:1px;");
    font(&mut style, &cell.font_effects, cell.face.as_deref().unwrap_or(normal), cell.font_color);
    let vertical = match cell.alignment.vertical {
        VerticalAlignment::Top | VerticalAlignment::Justify => "top",
        VerticalAlignment::Center | VerticalAlignment::Distributed => "middle",
        VerticalAlignment::Bottom => "bottom",
    };
    let _ = write!(style, "text-align:{};vertical-align:{vertical};", horizontal(cell));
    if cell.alignment.indent > 0 {
        let side = if horizontal(cell) == "right" { "right" } else { "left" };
        let _ = write!(style, "padding-{side}:{}px;", 1 + 9 * u32::from(cell.alignment.indent));
    }
    for (side, line) in [("top", borders.top), ("right", borders.right), ("bottom", borders.bottom), ("left", borders.left)] {
        if let Some(line) = line {
            let _ = write!(style, "border-{side}:{};", border(line));
        }
    }
    let fill = cell.conditional_fill.or(cell.solid_fill).or_else(|| match cell.fill_art.as_deref()? {
        // The color that covers most of the cell.
        FillArt::Pattern { paper, .. } => *paper,
        FillArt::Gradient { stops, .. } => stops.first().map(|stop| stop.1),
    });
    if let Some(fill) = fill {
        let _ = write!(style, "background:{};", hex(fill));
    }
    style.push_str(if cell.wrap_text { "white-space:normal;" } else { "white-space:nowrap;" });
    style
}

fn content(cell: &WorkbookCell, normal: &CellFace) -> String {
    let mut text = String::new();
    for piece in &cell.pieces {
        let mut style = String::new();
        font(&mut style, &piece.effects, piece.face.as_deref().or(cell.face.as_deref()).unwrap_or(normal), piece.color);
        let (open, close) = match piece.script {
            Some(TextScript::Superscript) => ("<sup>", "</sup>"),
            Some(TextScript::Subscript) => ("<sub>", "</sub>"),
            None => ("", ""),
        };
        let _ = write!(text, "<span style='{}'>{open}{}{close}</span>", style.replace('\'', ""), escaped(&piece.text));
    }
    if cell.pieces.is_empty() && cell.draws_text() {
        text = escaped(&cell.text);
    }
    match cell.hyperlink.as_ref().map(|link| &link.target) {
        Some(HyperlinkTarget::External { address, location }) => {
            let place = location.as_ref().map(|place| format!("#{place}")).unwrap_or_default();
            format!("<a href=\"{}\">{text}</a>", escaped(&format!("{address}{place}")))
        }
        _ => text,
    }
}

pub(crate) fn write(session: &HostSession, wanted: &WebPage) -> Result<Vec<u8>, String> {
    let print = calc_skin_host::cells_as_page(session, wanted.cells, false).map_err(super::reason_of)?;
    if !(print.charts.is_empty() && print.pictures.is_empty() && print.controls.is_empty()) {
        return Err("Cells with charts, pictures or controls on them cannot be published yet.".into());
    }
    let layout = calc_skin::worksheet_metrics(&print.geometry);
    let (first, last) = (wanted.cells.first(), wanted.cells.last());
    let columns: Vec<u32> = (first.column()..=last.column()).filter(|column| layout.width(*column) > 0.).collect();
    let rows: Vec<u32> = (first.row()..=last.row()).filter(|row| layout.height(*row) > 0.).collect();
    if rows.len().saturating_mul(columns.len()) > MAX_CELLS {
        return Err("A smaller range can be published: this one has more than a million cells.".into());
    }
    let cells: HashMap<(u32, u32), &WorkbookCell> = print.cells.cells.iter().map(|cell| ((cell.at.2, cell.at.3), cell)).collect();
    // The visible cell that stands for each merged area, with the visible rows and columns it takes, and those it covers.
    let mut merged: HashMap<(u32, u32), Option<(usize, usize, (u32, u32), (u32, u32))>> = HashMap::new();
    for area in &print.geometry.merges {
        let (top, left, bottom, right) = (area.0.2, area.0.3, area.1.2, area.1.3);
        let down: Vec<u32> = rows.iter().copied().filter(|row| (top..=bottom).contains(row)).collect();
        let across: Vec<u32> = columns.iter().copied().filter(|column| (left..=right).contains(column)).collect();
        let (Some(&row), Some(&column)) = (down.first(), across.first()) else { continue };
        for at in down.iter().flat_map(|row| across.iter().map(move |column| (*row, *column))) {
            merged.insert(at, None);
        }
        merged.insert((row, column), Some((down.len(), across.len(), (top, left), (bottom, right))));
    }
    let normal = print.geometry.normal_face.clone().unwrap_or(CellFace { name: "Calibri".into(), size: 11. });
    let mut classes: HashMap<String, usize> = HashMap::new();
    let mut sheet = String::new();
    let mut class_of = |look: String| {
        let next = classes.len();
        *classes.entry(look).or_insert_with_key(|look| {
            // One property to a line, as macros that read the styles expect it.
            let look = look.trim_end_matches(';').replace(';', ";\n\t");
            let _ = write!(sheet, ".xl{}{}\n\t{{{look};}}\n", 65 + next, wanted.number);
            next
        }) + 65
    };
    let plain = {
        let mut style = String::from("padding-top:1px;padding-right:1px;padding-left:1px;");
        font(&mut style, &CellFontEffects::default(), &normal, None);
        class_of(style + "vertical-align:bottom;white-space:nowrap;")
    };
    let mut table = String::new();
    for column in &columns {
        let width = layout.width(*column);
        let _ = write!(table, " <col width={} style='width:{}'>\n", width.round(), points(width));
    }
    for (line, row) in rows.iter().enumerate() {
        let height = layout.height(*row);
        let _ = write!(table, " <tr height={0} style='height:{1}'>\n", height.round(), points(height));
        for (place, column) in columns.iter().enumerate() {
            let (spans, corner, end) = match merged.get(&(*row, *column)) {
                Some(None) => continue,
                Some(Some((down, across, corner, end))) => ((*down, *across), *corner, *end),
                None => ((1, 1), (*row, *column), (*row, *column)),
            };
            table.push_str("  <td");
            if spans.1 > 1 {
                let _ = write!(table, " colspan={}", spans.1);
            }
            if spans.0 > 1 {
                let _ = write!(table, " rowspan={}", spans.0);
            }
            let cell = cells.get(&corner);
            let class = cell.map_or(plain, |cell| {
                let mut borders = cell.borders;
                if let Some(far) = cells.get(&end) {
                    (borders.right, borders.bottom) = (far.borders.right.or(borders.right), far.borders.bottom.or(borders.bottom));
                }
                class_of(look(cell, borders, &normal))
            });
            let _ = write!(table, " class=xl{class}{}", wanted.number);
            // Mail programs that pass over the styles still see where a number stands.
            match cell.map(|cell| horizontal(cell)) {
                Some(side @ ("right" | "center")) if cell.is_some_and(|cell| cell.draws_text()) => _ = write!(table, " align={side}"),
                _ => {}
            }
            // The first row and column carry the sizes for programs that pass over `col`.
            let mut style = String::new();
            if place == 0 {
                let tall: f64 = rows[line..].iter().take(spans.0).map(|row| layout.height(*row)).sum();
                let _ = write!(table, " height={}", tall.round());
                let _ = write!(style, "height:{};", points(tall));
            }
            if line == 0 && spans.1 == 1 {
                let _ = write!(table, " width={}", layout.width(*column).round());
                let _ = write!(style, "width:{};", points(layout.width(*column)));
            }
            // Text runs on over empty cells only.
            let filled = columns.get(place + spans.1).and_then(|next| cells.get(&(*row, *next))).is_some_and(|next| next.draws_text());
            if filled && cell.is_some_and(|cell| !cell.wrap_text && cell.draws_text() && matches!(cell.shown.value, RawValue::Text(_))) {
                style.push_str("overflow:hidden;");
            }
            if !style.is_empty() {
                let _ = write!(table, " style='{}'", style.trim_end_matches(';'));
            }
            let mut inside = cell.map(|cell| content(cell, &normal)).unwrap_or_default();
            // Without anything in it a cell would lose its borders and fill in some mail programs.
            if inside.is_empty() && class != plain {
                inside.push_str("&nbsp;");
            }
            let _ = write!(table, ">{inside}</td>\n");
        }
        table.push_str(" </tr>\n");
    }
    let width: f64 = columns.iter().map(|column| layout.width(*column)).sum();
    let id = escaped(&wanted.id);
    let title = if wanted.title.is_empty() { String::new() } else { format!("<h1 style='color:black;font-family:{};font-size:14.0pt;font-weight:800;font-style:normal'>{}</h1>\n\n", family(&normal.name), escaped(&wanted.title)) };
    let page = format!(
        "<html xmlns:o=\"urn:schemas-microsoft-com:office:office\"\nxmlns:x=\"urn:schemas-microsoft-com:office:excel\"\n\
        xmlns=\"http://www.w3.org/TR/REC-html40\">\n\n<head>\n<meta http-equiv=Content-Type content=\"text/html; charset=windows-1252\">\n\
        <meta name=ProgId content=Excel.Sheet>\n<meta name=Generator content=\"DNA Calc\">\n{head}<style id=\"{id}_Styles\">\n<!--\n{sheet}-->\n</style>\n\
        </head>\n\n<body>\n<!----------------------------->\n<!--START OF OUTPUT FROM EXCEL PUBLISH AS WEB PAGE WIZARD -->\n\
        <!----------------------------->\n\n<div id=\"{id}\" align=center x:publishsource=\"Excel\">\n\n{title}\
        <table border=0 cellpadding=0 cellspacing=0 width={wide} style='border-collapse:\n collapse;table-layout:fixed;width:{size}'>\n\
        {table}</table>\n\n</div>\n\n<!----------------------------->\n<!--END OF OUTPUT FROM EXCEL PUBLISH AS WEB PAGE WIZARD-->\n\
        <!----------------------------->\n</body>\n\n</html>\n",
        head = if wanted.title.is_empty() { String::new() } else { format!("<title>{}</title>\n", escaped(&wanted.title)) },
        wide = width.round(), size = points(width),
    );
    Ok(page.replace('\n', "\r\n").into_bytes())
}

#[cfg(test)]
mod tests {
    #[test]
    fn text_is_plain_ascii_html() {
        assert_eq!(super::escaped("a  <b> & \u{20ac}\nc"), "a &nbsp;&lt;b&gt; &amp; &#8364;<br>c");
        assert_eq!(super::points(64.), "48pt");
        assert_eq!(super::points(20.5), "15.38pt");
    }
}
