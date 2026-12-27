//! A worksheet's row and column geometry as the file states it: the default row height and column
//! width (`<sheetFormatPr>`), the widths and hidden flags of column spans (`<cols><col>`), and each
//! row's height and hidden flag (`<row ht hidden>`). A skin lays the grid out with it (dc-09v);
//! calculation never reads it. Heights are in points and widths in characters of the default
//! font's maximum digit width, as the file writes them.

use super::sheet::collapsed;
use crate::xml::XmlElement;
use std::collections::BTreeMap;

/// One `<col>` element: the columns `first` to `last` (1-based, inclusive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnSpan {
    /// First row or column index in the run.
    pub first: u32,
    /// Last row or column index in the run.
    pub last: u32,
    /// The width, in characters; `None` when the element states none.
    pub width: Option<f64>,
    /// Whether the rows or columns in the run are hidden.
    pub hidden: bool,
    /// `customWidth`: the span's width is its own rather than the sheet's default (dc-uar:
    /// CELL("width") reports it).
    pub custom_width: bool,
    /// The stored width was fitted and can grow on entry.
    pub best_fit: bool,
    /// Outline nesting level for the run.
    pub outline_level: u8,
    /// Whether the run marks a collapsed outline.
    pub collapsed: bool,
}

/// The worksheet window's display mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetViewMode {
    /// Standard worksheet view.
    Normal,
    /// Worksheet view showing page breaks.
    PageBreakPreview,
    /// Worksheet view showing the printed page layout.
    PageLayout,
}
impl SheetViewMode {
    /// The worksheet views that each retain a separate magnification.
    pub const ALL: [Self; 3] = [Self::Normal, Self::PageBreakPreview, Self::PageLayout];

    pub(crate) const fn zoom_attribute(self) -> &'static str {
        match self {
            Self::Normal => "zoomScaleNormal",
            Self::PageBreakPreview => "zoomScaleSheetLayoutView",
            Self::PageLayout => "zoomScalePageLayoutView",
        }
    }

    /// The scale Excel uses before the window supplies one for this view.
    pub const fn default_zoom(self) -> u16 {
        match self {
            Self::PageBreakPreview => 60,
            Self::Normal | Self::PageLayout => 100,
        }
    }

    pub(crate) fn from_xml(value: &str) -> Option<Self> {
        match value {
            "normal" => Some(Self::Normal),
            "pageBreakPreview" => Some(Self::PageBreakPreview),
            "pageLayout" => Some(Self::PageLayout),
            _ => None,
        }
    }

    pub(crate) fn as_xml(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::PageBreakPreview => "pageBreakPreview",
            Self::PageLayout => "pageLayout",
        }
    }
}

/// Magnification remembered separately by each worksheet view mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SheetZooms([Option<u16>; 3]);

impl SheetZooms {
    /// The stored percentage for this mode, or the automatic setting.
    pub fn get(self, mode: SheetViewMode) -> Option<u16> {
        self.0[mode as usize]
    }

    /// Set the stored percentage for this mode.
    pub fn set(&mut self, mode: SheetViewMode, percent: u16) {
        self.0[mode as usize] = Some(percent);
    }
}

/// What a worksheet's first window (`<sheetView>`) shows as the file states it (dc-uar): its top
/// left cell (`topLeftCell`) and its active cell (the `activeCell` of the selection in the active
/// pane), each as (row, column). INFO("origin") and CELL without a reference read them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SheetView {
    /// The first window's stored mode. An absent or unknown mode leaves the source attribute alone.
    pub mode: Option<SheetViewMode>,
    /// Saved zoom percentage, if supplied.
    pub zoom: Option<u16>,
    /// Saved magnifications for the individual worksheet view modes.
    pub zooms: SheetZooms,
    /// Saved top-left cell coordinate, if supplied.
    pub top_left: Option<(u32, u32)>,
    /// Saved active cell coordinate, if supplied.
    pub active_cell: Option<(u32, u32)>,
    /// The stored `sqref` of the active pane's selection as (top, left, bottom, right), when it
    /// is one area larger than a cell that has the active cell at a corner.
    pub selection: Option<(u32, u32, u32, u32)>,
    /// Saved frozen pane configuration, if any.
    pub frozen: Option<calc_doc_model::FrozenPanes>,
    /// The bottom-right pane's first visible cell, independent of the first pane's origin.
    pub pane_top_left: Option<(u32, u32)>,
    /// Separate split positions in twips, stored as finite binary64 bits.
    pub split: Option<(u64, u64)>,
    /// Column bit 0, row bit 1.
    pub active_pane: u8,
    /// A separate split window, whose positions are stored in twips rather than band counts.
    pub split_window: bool,
    /// Whether gridlines are shown (`showGridLines`; Excel defaults to true).
    pub show_grid_lines: Option<bool>,
    /// Whether row and column headers are shown (`showRowColHeaders`; Excel defaults to true).
    pub show_row_col_headers: Option<bool>,
    /// Whether formulas rather than their results are shown (`showFormulas`; Excel defaults to false).
    pub show_formulas: Option<bool>,
    /// Whether zero values are shown (`showZeros`; Excel defaults to true).
    pub show_zeros: Option<bool>,
    /// Whether the first column stands at the right (`rightToLeft`). It is kept; the grid draws every sheet from the left.
    pub right_to_left: Option<bool>,
    /// Whether outline symbols are shown (`showOutlineSymbols`; Excel defaults to true).
    pub show_outline_symbols: Option<bool>,
    /// The colour of the gridlines as an index of the workbook's colours (`colorId`); none where it is automatic.
    pub grid_color: Option<u8>,
    /// A chart sheet fits its window (`zoomToFit`) rather than having a zoom of its own.
    pub zoom_to_fit: bool,
}
impl SheetView {
    /// The active mode, using Normal for an omitted mode.
    pub fn active_mode(self) -> SheetViewMode {
        self.mode.unwrap_or(SheetViewMode::Normal)
    }

    /// The displayed scale, using Excel's default for an unspecified zoom.
    pub fn display_zoom(self) -> u16 {
        self.zoom.unwrap_or(self.active_mode().default_zoom())
    }

    /// Switch modes and restore the destination mode's magnification.
    pub fn set_mode(&mut self, mode: SheetViewMode) {
        let current = self.active_mode();
        if current != mode {
            if let Some(percent) = self.zoom
                && (percent != current.default_zoom() || self.zooms.get(current).is_some())
            {
                self.zooms.set(current, percent);
            }
            self.zoom = self.zooms.get(mode);
        }
        self.mode = Some(mode);
    }

    /// Return the geometry of the worksheet's pane layout.
    pub fn pane_layout(self) -> Option<calc_doc_model::PaneLayout> {
        use calc_doc_model::{PaneLayout, SplitPanes};
        if let Some(p) = self.frozen {
            return Some(PaneLayout::Frozen(p));
        }
        let (x, y) = self.split?;
        let (r, c) = self.pane_top_left.unwrap_or((1, 1));
        SplitPanes::new(f64::from_bits(x), f64::from_bits(y), r, c).map(PaneLayout::Split)
    }
    /// Set the pane layout and return the updated view.
    pub fn with_pane_layout(mut self, layout: Option<calc_doc_model::PaneLayout>) -> Self {
        use calc_doc_model::PaneLayout;
        self.frozen = None;
        self.split = None;
        self.split_window = false;
        match layout {
            Some(PaneLayout::Frozen(p)) => {
                self.frozen = Some(p);
                self.top_left = Some((1, 1));
                self.pane_top_left = Some((p.rows() + 1, p.columns() + 1));
                let (r, c) = self.active_cell.unwrap_or((1, 1));
                self.active_pane = u8::from(c > p.columns() && p.columns() > 0)
                    | (u8::from(r > p.rows() && p.rows() > 0) << 1);
            }
            Some(PaneLayout::Split(p)) => {
                self.split = Some(p.positions());
                self.split_window = true;
                self.pane_top_left = Some(p.origin());
                let (x, y) = p.positions();
                self.active_pane &=
                    u8::from(f64::from_bits(x) > 0.) | (u8::from(f64::from_bits(y) > 0.) << 1);
            }
            None => {
                self.top_left = Some((1, 1));
                self.pane_top_left = None;
                self.active_pane = 0;
            }
        }
        self
    }
}

/// One row's `ht` and `hidden`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowFormat {
    /// The height in points; `None` when the row states none.
    pub height: Option<f64>,
    /// Whether a person gave it (`customHeight`); another height is that of the row's letters.
    pub custom_height: bool,
    /// Whether the row or column is hidden.
    pub hidden: bool,
    /// Outline nesting level.
    pub outline_level: u8,
    /// Whether this entry marks a collapsed outline.
    pub collapsed: bool,
}

/// A worksheet's geometry as the file states it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetGeometry {
    /// `sheetFormatPr`'s `defaultRowHeight`, in points.
    pub default_row_height: Option<f64>,
    /// `sheetFormatPr`'s `defaultColWidth`, in characters.
    pub default_column_width: Option<f64>,
    /// `sheetFormatPr`'s `baseColWidth`, in characters (Excel's default is 8).
    pub base_column_width: Option<f64>,
    /// Whether the rows that `rows` doesn't hold are hidden (`sheetFormatPr`'s `zeroHeight`). Every row the
    /// file has an element for is in `rows` then.
    pub rows_hidden: bool,
    /// The `<col>` spans, in file order.
    pub columns: Vec<ColumnSpan>,
    /// The rows that state a height or are hidden.
    pub rows: BTreeMap<u32, RowFormat>,
    /// Whether outline summaries appear below their detail rows, when declared.
    pub summary_below: Option<bool>,
    /// Whether the worksheet contains unsupported outline settings.
    pub outline_unsupported: bool,
    /// Whether outline summaries appear to the right of their detail columns, when declared.
    pub summary_right: Option<bool>,
    pub(crate) outline_state: Option<super::outline::OutlineState>,
}

impl SheetGeometry {
    /// The span that holds `column`, when one does.
    pub fn column(&self, column: u32) -> Option<&ColumnSpan> {
        self.columns
            .iter()
            .find(|span| (span.first..=span.last).contains(&column))
    }

    /// Whether `row` is hidden, by its own format or by the sheet's default.
    pub fn row_hidden(&self, row: u32) -> bool {
        self.rows.get(&row).map_or(self.rows_hidden, |format| format.hidden)
    }

    /// The row's format, when it states a height or is hidden.
    pub fn row(&self, row: u32) -> Option<&RowFormat> {
        self.rows.get(&row)
    }
}

/// Whether an outline attribute says something unreadable; an empty one says nothing.
fn invalid_outline(element: &XmlElement) -> bool {
    element
        .attribute("outlineLevel")
        .is_some_and(|s| !s.is_empty() && s.parse::<u8>().ok().is_none_or(|n| n > 7))
        || element
            .attribute("collapsed")
            .is_some_and(|s| !matches!(s, "" | "0" | "1" | "false" | "true"))
}

fn number(element: &XmlElement, name: &str) -> Option<f64> {
    element
        .attribute(name)
        .and_then(|text| collapsed(text).parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
}

fn index(element: &XmlElement, name: &str) -> Option<u32> {
    element
        .attribute(name)
        .and_then(|text| collapsed(text).parse::<u32>().ok())
        .filter(|value| (1..=calc_doc_model::value::MAX_COLUMNS).contains(value))
}

impl SheetGeometry {
    /// Reads `<sheetFormatPr>`'s defaults.
    pub(crate) fn read_format(&mut self, element: &XmlElement) {
        self.default_row_height = number(element, "defaultRowHeight");
        self.default_column_width = number(element, "defaultColWidth");
        self.base_column_width = number(element, "baseColWidth");
        self.rows_hidden = super::manifest::is_true(element.attribute("zeroHeight"));
    }

    /// Reads one `<col>`; an element without a valid span is passed over.
    pub(crate) fn read_column(&mut self, element: &XmlElement) {
        self.outline_unsupported |= invalid_outline(element);
        let (Some(first), Some(last)) = (index(element, "min"), index(element, "max")) else {
            return;
        };
        if first > last {
            return;
        }
        let width = number(element, "width");
        self.columns.push(ColumnSpan {
            first,
            last,
            width,
            // Excel shows a column without a width as one of width 0.
            hidden: width.is_none() || super::manifest::is_true(element.attribute("hidden")),
            custom_width: super::manifest::is_true(element.attribute("customWidth")),
            best_fit: super::manifest::is_true(element.attribute("bestFit")),
            outline_level: element
                .attribute("outlineLevel")
                .and_then(|n| n.parse::<u8>().ok())
                .unwrap_or(0)
                .min(7),
            collapsed: super::manifest::is_true(element.attribute("collapsed")),
        });
    }

    /// Reads one `<row>`'s height and hidden flag.
    pub(crate) fn read_row(&mut self, row: u32, element: &XmlElement) {
        self.outline_unsupported |= invalid_outline(element);
        let format = RowFormat {
            height: number(element, "ht"),
            custom_height: super::manifest::is_true(element.attribute("customHeight")),
            hidden: super::manifest::is_true(element.attribute("hidden")),
            outline_level: element
                .attribute("outlineLevel")
                .and_then(|n| n.parse::<u8>().ok())
                .unwrap_or(0)
                .min(7),
            collapsed: super::manifest::is_true(element.attribute("collapsed")),
        };
        if format != RowFormat::default() || self.rows_hidden {
            self.rows.insert(row, format);
        }
    }
}

impl SheetGeometry {
    /// The geometry after `edit` inserts or deletes rows or columns of the sheet: rows and column
    /// spans after the edit's first position shift with it, deleted ones go, a span the edit cuts
    /// shrinks or is split around the inserted columns, and each inserted row or column takes the
    /// height or width of the one before the inserted band, as Excel's insertion does by default
    /// (measured, calc-host's tests/fixtures/d2/structural-excel.json: heights and widths, not
    /// the hidden flag). An inserted band at the start of the axis takes none.
    pub fn moved(&self, edit: calc_doc_model::AxisEdit) -> SheetGeometry {
        use calc_doc_model::{Axis, AxisChange, moved_position};
        let mut moved = self.clone();
        let (first, last, count) = (edit.first(), edit.last(), edit.count());
        match edit.axis() {
            Axis::Rows => {
                let mut rows = BTreeMap::new();
                for (&row, format) in &self.rows {
                    if let Some(to) = moved_position(edit, row) {
                        rows.insert(to, *format);
                    }
                }
                if edit.change() == AxisChange::Insert
                    && first > 1
                    && let Some((height, custom_height)) = self.rows.get(&(first - 1)).and_then(|row| row.height.map(|height| (height, row.custom_height)))
                {
                    for row in first..=last {
                        rows.insert(
                            row,
                            RowFormat {
                                height: Some(height),
                                custom_height,
                                hidden: false,
                                ..RowFormat::default()
                            },
                        );
                    }
                }
                if edit.change() == AxisChange::Insert && self.rows_hidden {
                    for row in first..=last {
                        rows.entry(row).or_default();
                    }
                }
                moved.rows = rows;
            }
            Axis::Columns => {
                let max = calc_doc_model::value::MAX_COLUMNS;
                let mut columns = Vec::new();
                for span in &self.columns {
                    match edit.change() {
                        AxisChange::Insert => {
                            if span.last < first {
                                columns.push(*span);
                            } else if span.first >= first {
                                if span.first + count <= max {
                                    columns.push(ColumnSpan {
                                        first: span.first + count,
                                        last: (span.last + count).min(max),
                                        ..*span
                                    });
                                }
                            } else {
                                columns.push(ColumnSpan {
                                    last: first - 1,
                                    ..*span
                                });
                                if last < max {
                                    columns.push(ColumnSpan {
                                        first: last + 1,
                                        last: (span.last + count).min(max),
                                        ..*span
                                    });
                                }
                            }
                        }
                        AxisChange::Delete => {
                            // The span's columns before the deleted band, and those after it
                            // moved back by the band.
                            let before = (span.first < first)
                                .then(|| (span.first, span.last.min(first - 1)));
                            let after = (span.last > last)
                                .then(|| (span.first.max(last + 1) - count, span.last - count));
                            match (before, after) {
                                (Some((a, _)), Some((_, d))) => columns.push(ColumnSpan {
                                    first: a,
                                    last: d,
                                    ..*span
                                }),
                                (Some((a, b)), None) | (None, Some((a, b))) => {
                                    columns.push(ColumnSpan {
                                        first: a,
                                        last: b,
                                        ..*span
                                    })
                                }
                                (None, None) => {}
                            }
                        }
                    }
                }
                if edit.change() == AxisChange::Insert
                    && first > 1
                    && let Some(source) = self.column(first - 1)
                    && source.width.is_some()
                {
                    columns.push(ColumnSpan {
                        first,
                        last,
                        width: source.width,
                        hidden: false,
                        custom_width: source.custom_width,
                        best_fit: source.best_fit,
                        outline_level: source.outline_level,
                        collapsed: false,
                    });
                }
                columns.sort_by_key(|span| span.first);
                moved.columns = columns;
            }
        }
        moved
    }
}

impl SheetGeometry {
    /// Physical dimensions in the canonical authored model; defaults stay with the worksheet.
    pub fn authored(
        &self,
        sheet: calc_doc_model::value::SheetId,
        layouts: &calc_doc_model::AxisLayouts,
    ) -> Self {
        use calc_doc_model::Axis;
        let rows = layouts
            .bands(sheet, Axis::Rows)
            .map(|(index, format)| {
                (
                    index,
                    RowFormat {
                        height: format.size(),
                        custom_height: format.size().is_some() && !format.best_fit(),
                        hidden: format.hidden(),
                        outline_level: format.outline_level(),
                        collapsed: format.collapsed() != 0,
                    },
                )
            })
            .collect();
        let mut columns: Vec<ColumnSpan> = Vec::new();
        for (index, format) in layouts.bands(sheet, Axis::Columns) {
            let span = ColumnSpan {
                first: index,
                last: index,
                width: format.size(),
                hidden: format.hidden(),
                custom_width: format.custom(),
                best_fit: format.best_fit(),
                outline_level: format.outline_level(),
                collapsed: format.collapsed() != 0,
            };
            if let Some(last) = columns.last_mut()
                && last.last + 1 == index
                && last.width == span.width
                && last.hidden == span.hidden
                && last.custom_width == span.custom_width
                && last.best_fit == span.best_fit
                && last.outline_level == span.outline_level
                && last.collapsed == span.collapsed
            {
                last.last = index;
            } else {
                columns.push(span);
            }
        }
        Self {
            default_row_height: layouts
                .default_row_height(sheet)
                .map(calc_doc_model::FiniteNumber::get)
                .or(self.default_row_height),
            default_column_width: layouts
                .default_column_width(sheet)
                .map(calc_doc_model::FiniteNumber::get)
                .or(self.default_column_width),
            base_column_width: self.base_column_width,
            rows_hidden: layouts.rows_hidden_by_default(sheet),
            columns,
            rows,
            summary_below: Some(layouts.summary_after(sheet, calc_doc_model::Axis::Rows)),
            summary_right: Some(layouts.summary_after(sheet, calc_doc_model::Axis::Columns)),
            outline_state: None,
            outline_unsupported: self.outline_unsupported,
        }
    }
    pub(crate) fn add_to_model(
        &self,
        sheet: calc_doc_model::value::SheetId,
        layouts: &mut calc_doc_model::AxisLayouts,
    ) {
        use calc_doc_model::{Axis, AxisFormat, AxisFormatEdit};
        layouts.set_rows_hidden_by_default(sheet, self.rows_hidden);
        for (&index, row) in &self.rows {
            let format = AxisFormat::new(row.height, row.hidden, false)
                .expect("finite loaded row dimensions")
                .with_best_fit(row.height.is_some() && !row.custom_height)
                .with_outline(row.outline_level, 0)
                .unwrap();
            layouts
                .set(AxisFormatEdit::new(sheet, Axis::Rows, index, format).expect("a loaded row"));
        }
        // The loader resolves overlapping spans by the first one, as `column` does.
        let mut seen = std::collections::BTreeSet::new();
        for span in &self.columns {
            for index in span.first..=span.last {
                if seen.insert(index) {
                    let format = AxisFormat::new(span.width, span.hidden, span.custom_width)
                        .expect("finite loaded column dimensions")
                        .with_best_fit(span.best_fit)
                        .with_outline(span.outline_level, 0)
                        .unwrap();
                    layouts.set(
                        AxisFormatEdit::new(sheet, Axis::Columns, index, format)
                            .expect("a loaded column"),
                    );
                }
            }
        }
        for (axis, after) in [
            (Axis::Rows, self.summary_below.unwrap_or(true)),
            (Axis::Columns, self.summary_right.unwrap_or(true)),
        ] {
            let f = layouts.get(sheet, axis, 1);
            layouts.set(
                AxisFormatEdit::new(sheet, axis, 1, f)
                    .unwrap()
                    .with_summary_after(after),
            );
            let mut markers = std::collections::BTreeSet::new();
            match axis {
                Axis::Rows => markers.extend(
                    self.rows
                        .iter()
                        .filter(|(_, f)| f.collapsed)
                        .map(|(i, _)| *i),
                ),
                Axis::Columns => markers.extend(
                    self.columns
                        .iter()
                        .filter(|f| f.collapsed)
                        .flat_map(|f| f.first..=f.last),
                ),
            }
            if markers.is_empty() {
                continue;
            }
            let groups = layouts.outline_groups(sheet, axis);
            // A foreign XLSX has one collapsed flag per summary. Select the outermost group
            // sharing that control; DNA's source-checked extension can restore every bit.
            for index in markers {
                if let Some(group) = groups
                    .iter()
                    .filter(|g| {
                        g.summary == index
                            && (g.first..=g.last).all(|i| match axis {
                                Axis::Rows => self.rows.get(&i).is_some_and(|f| f.hidden),
                                Axis::Columns => self.column(i).is_some_and(|f| f.hidden),
                            })
                    })
                    .min_by_key(|g| g.level)
                {
                    let f = layouts.get(sheet, axis, index);
                    layouts.set(
                        AxisFormatEdit::new(
                            sheet,
                            axis,
                            index,
                            f.with_outline(f.outline_level(), 1 << (group.level - 1))
                                .unwrap(),
                        )
                        .unwrap(),
                    );
                    // Foreign files record the outline's physical hiding on its detail bands.
                    // The authored manual flags come from the independent extension when present.
                    if self.outline_state.is_none() {
                        for detail in group.first..=group.last {
                            let format = layouts.get(sheet, axis, detail);
                            if format.hidden() {
                                layouts.set(
                                    AxisFormatEdit::new(
                                        sheet,
                                        axis,
                                        detail,
                                        format.with_hidden(false),
                                    )
                                    .expect("outline band"),
                                );
                            }
                        }
                    }
                }
            }
        }
        if let Some(state) = &self.outline_state {
            state.restore(sheet, layouts);
        }
    }
}
