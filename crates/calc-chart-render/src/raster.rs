//! Pixels for a chart (dc-oxh8w.22): the SVG of [`crate::chart_svg`] rendered by resvg and tiny-skia,
//! text set in the bundled Carlito (metric-compatible with Calibri, SIL Open Font License; the licence
//! is `fonts/OFL-Carlito.txt`). A page's program has the font files beside it and fetches them when they are first
//! needed ([`set_font_source`]), because they would make up 2.7 MB of it. No system font is read, so the same chart draws the same pixels on
//! every host. Excel's own pixels (its fonts and anti-aliasing) are not reproduced.

use crate::chart_svg;
use calc_host::chart::ExportFormat;
use calc_host::ChartView;
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, Mutex, OnceLock};

/// The font files' names, in the order of `FONTS`.
pub const FONT_FILES: [&str; 4] = ["Carlito-Regular.ttf", "Carlito-Bold.ttf", "Carlito-Italic.ttf", "Carlito-BoldItalic.ttf"];

/// Carlito, regular, bold, italic and bold italic, for what draws text where Calibri is missing.
#[cfg(any(test, not(target_arch = "wasm32")))]
pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../fonts/Carlito-Regular.ttf"),
    include_bytes!("../fonts/Carlito-Bold.ttf"),
    include_bytes!("../fonts/Carlito-Italic.ttf"),
    include_bytes!("../fonts/Carlito-BoldItalic.ttf"),
];

/// The fonts a program brings along, by family, for a computer that has them not. Morrow Sans is as wide as Aptos, which
/// only Office has, and Carlito as Calibri (SIL Open Font License: `fonts/OFL-Morrow.txt`, with the files of
/// github.com/open-metric-fonts/open-metric-fonts at 491434e, and `fonts/OFL-Carlito.txt`).
#[cfg(any(test, not(target_arch = "wasm32")))]
pub const BROUGHT: [(&str, &[&[u8]]); 4] = [
    ("Carlito", &FONTS),
    ("Morrow Sans Narrow", &[
        include_bytes!("../fonts/MorrowSansNarrow-Regular.ttf"),
        include_bytes!("../fonts/MorrowSansNarrow-Bold.ttf"),
        include_bytes!("../fonts/MorrowSansNarrow-Italic.ttf"),
        include_bytes!("../fonts/MorrowSansNarrow-BoldItalic.ttf"),
    ]),
    ("Morrow Sans", &[include_bytes!("../fonts/MorrowSans-Regular.ttf"), include_bytes!("../fonts/MorrowSans-Bold.ttf")]),
    ("Morrow Sans Display", &[
        include_bytes!("../fonts/MorrowSansDisplay-Regular.ttf"),
        include_bytes!("../fonts/MorrowSansDisplay-Bold.ttf"),
    ]),
];

static SOURCE: OnceLock<fn(&str) -> Result<Vec<u8>, String>> = OnceLock::new();

/// Where a program without the fonts in it gets the file of that name, one of [`FONT_FILES`].
pub fn set_font_source(fetch: fn(&str) -> Result<Vec<u8>, String>) {
    let _ = SOURCE.set(fetch);
}

fn font_files() -> Result<Vec<Vec<u8>>, String> {
    if let Some(fetch) = SOURCE.get() {
        return FONT_FILES.iter().map(|name| fetch(name)).collect();
    }
    #[cfg(any(test, not(target_arch = "wasm32")))]
    return Ok(FONTS.iter().map(|font| font.to_vec()).collect());
    #[cfg(not(any(test, not(target_arch = "wasm32"))))]
    Err("the program has no fonts to draw with".into())
}

/// The fonts. When they could not be fetched they are asked for again at the next drawing.
fn fonts() -> Result<Arc<usvg::fontdb::Database>, String> {
    static DB: Mutex<Option<Arc<usvg::fontdb::Database>>> = Mutex::new(None);
    let mut held = DB.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if held.is_none() {
        let mut db = usvg::fontdb::Database::new();
        for font in font_files()? {
            db.load_font_data(font);
        }
        for set in [
            usvg::fontdb::Database::set_sans_serif_family,
            usvg::fontdb::Database::set_serif_family,
            usvg::fontdb::Database::set_cursive_family,
            usvg::fontdb::Database::set_fantasy_family,
            usvg::fontdb::Database::set_monospace_family,
        ] {
            set(&mut db, "Carlito");
        }
        *held = Some(Arc::new(db));
    }
    Ok(held.clone().expect("the fonts were just loaded"))
}

/// The most pixels one picture here holds, 256 MiB of them.
const MOST_PIXELS: u64 = 1 << 26;

fn options() -> Result<usvg::Options<'static>, String> {
    // A drawing names no files.
    let image_href_resolver = usvg::ImageHrefResolver { resolve_string: Box::new(|_, _| None), ..Default::default() };
    Ok(usvg::Options { fontdb: fonts()?, font_family: "Carlito".into(), image_href_resolver, ..Default::default() })
}

/// The chart drawn `width` by `height` pixels on white.
pub fn raster(chart: &ChartView, width: u32, height: u32) -> Result<tiny_skia::Pixmap, String> {
    if width == 0 || height == 0 {
        return Err("an empty picture".into());
    }
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err("a picture too large to draw".into());
    }
    let svg = chart_svg(chart, f64::from(width), f64::from(height)).replace("Calibri,", "Carlito,");
    let tree = usvg::Tree::from_str(&svg, &options()?).map_err(|e| e.to_string())?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("a picture too large to draw")?;
    pixmap.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixmap.as_mut());
    Ok(pixmap)
}

/// The box of every named element of a drawing: left, top, width and height.
pub(crate) fn boxes(svg: &str) -> std::collections::BTreeMap<String, [f64; 4]> {
    fn read(group: &usvg::Group, found: &mut std::collections::BTreeMap<String, [f64; 4]>) {
        for node in group.children() {
            if !node.id().is_empty() && let Some(place) = node.abs_bounding_box() {
                let place = [place.left(), place.top(), place.width(), place.height()].map(f64::from);
                found.entry(node.id().to_owned()).or_insert(place);
            }
            if let usvg::Node::Group(group) = node {
                read(group, found);
            }
        }
    }
    let mut found = Default::default();
    if let Ok(options) = options()
        && let Ok(tree) = usvg::Tree::from_str(&svg.replace("Calibri,", "Carlito,"), &options)
    {
        read(tree.root(), &mut found);
    }
    found
}

/// The picture's file bytes in `format`.
pub fn export(chart: &ChartView, width: u32, height: u32, format: ExportFormat) -> Result<Vec<u8>, String> {
    let sides = || Ok::<_, String>((u16::try_from(width).map_err(|e| e.to_string())?, u16::try_from(height).map_err(|e| e.to_string())?));
    if format != ExportFormat::Png {
        sides()?;
    }
    let pixmap = raster(chart, width, height)?;
    match format {
        ExportFormat::Png => pixmap.encode_png().map_err(|e| e.to_string()),
        ExportFormat::Jpg => {
            let rgb: Vec<u8> = pixmap.pixels().iter().flat_map(|p| [p.red(), p.green(), p.blue()]).collect();
            let mut out = Vec::new();
            let (w, h) = sides()?;
            jpeg_encoder::Encoder::new(&mut out, 90)
                .encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb)
                .map_err(|e| e.to_string())?;
            Ok(out)
        }
        ExportFormat::Gif => {
            let mut rgb: Vec<u8> = pixmap.pixels().iter().flat_map(|p| [p.red(), p.green(), p.blue()]).collect();
            let (w, h) = sides()?;
            let mut out = Vec::new();
            {
                let mut encoder = gif::Encoder::new(&mut out, w, h, &[]).map_err(|e| e.to_string())?;
                let frame = gif::Frame::from_rgb(w, h, &mut rgb);
                encoder.write_frame(&frame).map_err(|e| e.to_string())?;
            }
            Ok(out)
        }
    }
}

/// Install this rasteriser as the one `Chart.Export` calls.
pub fn install() {
    calc_host::chart::set_chart_exporter(export);
    calc_host::chart::set_chart_measurer(crate::svg::places);
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_host::{HostOptions, HostSession, MemorySource, OpenPolicy, SkinIntent, WorkbookCommand};

    fn column_chart() -> ChartView {
        let mut book = HostSession::open(
            Arc::new(MemorySource::new(calc_host::blank_package())),
            &OpenPolicy::default(),
            HostOptions::default(),
        )
        .unwrap();
        let sheet = book.host().sheets()[0].id();
        for (row, name, value) in [(1, "Region", "Sales"), (2, "North", "10"), (3, "South", "30"), (4, "East", "50")] {
            for (column, text) in [(1, name), (2, value)] {
                let at = calc_host::value::CellKey::new(sheet, row, column).unwrap();
                assert!(book.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
            }
        }
        let area = calc_host::value::GridArea::new(
            calc_host::value::CellKey::new(sheet, 1, 1).unwrap(),
            calc_host::value::CellKey::new(sheet, 4, 2).unwrap(),
        )
        .unwrap();
        let command = WorkbookCommand::ChartCreate {
            revision: book.host().revision().get(),
            area,
            kind: "column".into(),
            rows: false,
            headers: true,
            categories: true,
        };
        assert!(book.dispatch(SkinIntent::Command(command)).accepted());
        let views = book.host().charts(sheet).0;
        assert_eq!(views.len(), 1);
        views.into_iter().next().unwrap()
    }

    /// dc-oxh8w.22: the exported PNG has the requested size, draws marks and text in more than white,
    /// and the same chart draws the same bytes; GIF and JPEG carry their signatures and the same size.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_oxh8w_22__a_chart_exports_as_png_gif_and_jpg_of_the_requested_size() {
        let chart = column_chart();
        let png = export(&chart, 400, 267, ExportFormat::Png).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!((u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap())), (400, 267));
        assert_eq!(png, export(&chart, 400, 267, ExportFormat::Png).unwrap(), "deterministic");

        let pixmap = raster(&chart, 400, 267).unwrap();
        let ink = pixmap.pixels().iter().filter(|p| (p.red(), p.green(), p.blue()) != (255, 255, 255)).count();
        assert!(ink > 2_000, "marks, gridlines and text are drawn: {ink} pixels");
        let colours: std::collections::HashSet<_> = pixmap.pixels().iter().map(|p| (p.red(), p.green(), p.blue())).collect();
        assert!(colours.len() > 8, "anti-aliased text and a coloured series: {} colours", colours.len());
        // The plot's bars lie in the lower middle; the text rows at the very top are not all white (title area is empty
        // here, so look for the category labels near the bottom instead).
        let bottom_ink = (240..267).flat_map(|y| (0..400).map(move |x| (x, y)))
            .filter(|&(x, y)| { let p = pixmap.pixel(x, y).unwrap(); (p.red(), p.green(), p.blue()) != (255, 255, 255) })
            .count();
        assert!(bottom_ink > 50, "category labels are set in the bundled font: {bottom_ink}");

        let gif = export(&chart, 400, 267, ExportFormat::Gif).unwrap();
        assert_eq!(&gif[..6], b"GIF89a");
        assert_eq!((u16::from_le_bytes([gif[6], gif[7]]), u16::from_le_bytes([gif[8], gif[9]])), (400, 267));

        let jpg = export(&chart, 400, 267, ExportFormat::Jpg).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        let sof = jpg.windows(2).position(|w| w == [0xFF, 0xC0]).expect("a baseline frame header");
        let (h, w) = (u16::from_be_bytes([jpg[sof + 5], jpg[sof + 6]]), u16::from_be_bytes([jpg[sof + 7], jpg[sof + 8]]));
        assert_eq!((w, h), (400, 267));
        assert!(raster(&chart, 0, 10).is_err());
        assert!(raster(&chart, 20_000, 20_000).is_err());
        assert!(export(&chart, 70_000, 1, ExportFormat::Jpg).is_err());
    }
}
