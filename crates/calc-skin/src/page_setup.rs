//! Page Setup: the settings of Excel's four-tab dialog for one worksheet.
//!
//! One type serves both directions, as Format Cells does: a change leaves a `None` setting as
//! it is, and the facts a host returns state every setting.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

/// The Page tab's Scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageScaling {
    /// Adjust to a percentage of normal size, 10 to 400.
    AdjustTo(u16),
    /// Fit to this many pages wide by this many tall. `None` leaves a dimension free.
    FitTo { wide: Option<u16>, tall: Option<u16> },
}

/// First page number: Auto, or the number the first page carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirstPageNumber {
    Auto,
    Number(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageOrder {
    DownThenOver,
    OverThenDown,
}

/// The Sheet tab's Comments box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrintComments {
    None,
    AtEndOfSheet,
    AsDisplayed,
}

/// The Sheet tab's Cell errors as box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrintErrors {
    Displayed,
    Blank,
    Dashes,
    NotAvailable,
}

/// The six margins, in inches.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageMargins {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
    pub header: f64,
    pub footer: f64,
}

impl PageMargins {
    /// Excel's Normal margins.
    pub const NORMAL: Self = Self {
        top: 0.75,
        bottom: 0.75,
        left: 0.7,
        right: 0.7,
        header: 0.3,
        footer: 0.3,
    };
    /// The Wide and Narrow entries of Excel's Margins menu, as published guides to Excel 2010 give them.
    pub const WIDE: Self = Self { top: 1.0, bottom: 1.0, left: 1.0, right: 1.0, header: 0.5, footer: 0.5 };
    pub const NARROW: Self = Self { left: 0.25, right: 0.25, ..Self::NORMAL };
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_header: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_footer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub even_header: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub even_footer: Option<String>,
    /// One-based row and column numbers where a new page starts. None leaves
    /// the axis unchanged. An empty list clears only its manual breaks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_breaks: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column_breaks: Option<Vec<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<PageOrientation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scaling: Option<PageScaling>,
    /// The paper's code in the workbook file: 1 is Letter, 9 is A4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper_size: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_page_number: Option<FirstPageNumber>,
    /// All six margins: the file holds them together.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margins: Option<PageMargins>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center_horizontally: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center_vertically: Option<bool>,
    /// The header, in Excel's header codes: `&L` left, `&C` centre, `&R` right section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub different_odd_even: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub different_first_page: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_with_document: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align_with_margins: Option<bool>,
    /// Print area, as the box holds it. Empty prints the whole sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_area: Option<String>,
    /// Rows to repeat at top (`$1:$2`) and columns to repeat at left (`$A:$B`), joined by a
    /// comma when both are given. Empty repeats none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_titles: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gridlines: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub black_and_white: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_quality: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headings: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<PrintComments>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<PrintErrors>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_order: Option<PageOrder>,
}

impl PageSettings {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
