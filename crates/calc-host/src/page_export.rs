//! Sheets as pages of a file, for `ExportAsFixedFormat` (dc-3zb90). Drawing a page needs the fonts of the computer and
//! the painter, which are built on calc-host, so the application installs them ([`set_page_exporter`]);
//! calc-page-export's `install` is the one implementation.
use crate::HostSession;
use calc_value::{GridArea, SheetId};

/// What of a sheet is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PagePart {
    /// What the sheet prints: its print area, or else all of it.
    Sheet,
    /// All of the sheet, whatever its print area is.
    IgnoreArea,
    /// These cells.
    Areas(Vec<GridArea>),
    /// One object alone on a landscape page, as large as the page allows.
    Object(PagedObject),
}

/// An object of a sheet that is drawn by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PagedObject {
    /// A picture, shape or group by its number.
    Shape(u32),
    /// A chart by its name.
    Chart(String),
}

/// The pages of one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageExport {
    /// The title of the document.
    pub title: String,
    /// The sheets in their order.
    pub sheets: Vec<(SheetId, PagePart)>,
    /// The first page to write, counted from 1 over all sheets.
    pub first: Option<u32>,
    /// The last page to write.
    pub last: Option<u32>,
}

/// Lays out the pages of an open workbook and gives the bytes of a PDF file.
pub type PageExporter = fn(&HostSession, &PageExport) -> Result<Vec<u8>, String>;

static EXPORTER: std::sync::OnceLock<PageExporter> = std::sync::OnceLock::new();

/// Install the painter; the first installation stays.
pub fn set_page_exporter(exporter: PageExporter) {
    let _ = EXPORTER.set(exporter);
}

/// The installed painter, if any.
pub fn page_exporter() -> Option<PageExporter> {
    EXPORTER.get().copied()
}

/// Cells as a web page (`PublishObject.Publish`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebPage {
    /// The cells.
    pub cells: GridArea,
    /// What names the part of the page that holds them, and the number at the end of it.
    pub id: String,
    /// The number that keeps the page's styles apart from those of other pages.
    pub number: u32,
    /// The heading above the cells; none where it is empty.
    pub title: String,
}

/// Gives the bytes of the page.
pub type WebPageWriter = fn(&HostSession, &WebPage) -> Result<Vec<u8>, String>;

static WEB_PAGES: std::sync::OnceLock<WebPageWriter> = std::sync::OnceLock::new();

/// Install the writer; the first installation stays.
pub fn set_web_page_writer(writer: WebPageWriter) {
    let _ = WEB_PAGES.set(writer);
}

/// The installed writer, if any.
pub fn web_page_writer() -> Option<WebPageWriter> {
    WEB_PAGES.get().copied()
}

/// A picture of cells for `Range.CopyPicture`, or of an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellPicture {
    pub sheet: SheetId,
    pub cells: GridArea,
    /// Only this object, with `cells` anywhere on its sheet.
    pub object: Option<PagedObject>,
    /// As the cells look on the screen, with its grid lines, and not as they print.
    pub screen: bool,
    /// The pixels in an inch.
    pub dpi: u32,
}

/// Draws cells of an open workbook and gives the bytes of a PNG file.
pub type CellPainter = fn(&HostSession, &CellPicture) -> Result<Vec<u8>, String>;

static CELL_PAINTER: std::sync::OnceLock<CellPainter> = std::sync::OnceLock::new();

/// Install the painter of cells; the first installation stays.
pub fn set_cell_painter(painter: CellPainter) {
    let _ = CELL_PAINTER.set(painter);
}

/// The installed painter of cells, if any.
pub fn cell_painter() -> Option<CellPainter> {
    CELL_PAINTER.get().copied()
}
