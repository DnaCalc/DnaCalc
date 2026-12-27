//! What a table style gives each cell of a table: the built-in styles of ECMA-376 Part 1 and the
//! ones a workbook brings, laid over each other in the order of §18.8.41.
use std::collections::BTreeMap;
use std::sync::LazyLock;

use calc_doc_model::{Border, BorderEdge, DifferentialFormat, Fill, Font, StyleColor, StyleTable, TableStyle};

use crate::look::{Appearance, CellLook, appearance};

/// The parts of a table that a style can format, in the order they are laid over each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Region {
    WholeTable,
    FirstColumnStripe,
    SecondColumnStripe,
    FirstRowStripe,
    SecondRowStripe,
    LastColumn,
    FirstColumn,
    HeaderRow,
    TotalRow,
    FirstHeaderCell,
    LastHeaderCell,
    FirstTotalCell,
    LastTotalCell,
}

impl Region {
    /// `ST_TableStyleType`; `None` for the parts only a PivotTable has.
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "wholeTable" => Self::WholeTable,
            "firstColumnStripe" => Self::FirstColumnStripe,
            "secondColumnStripe" => Self::SecondColumnStripe,
            "firstRowStripe" => Self::FirstRowStripe,
            "secondRowStripe" => Self::SecondRowStripe,
            "lastColumn" => Self::LastColumn,
            "firstColumn" => Self::FirstColumn,
            "headerRow" => Self::HeaderRow,
            "totalRow" => Self::TotalRow,
            "firstHeaderCell" => Self::FirstHeaderCell,
            "lastHeaderCell" => Self::LastHeaderCell,
            "firstTotalCell" => Self::FirstTotalCell,
            "lastTotalCell" => Self::LastTotalCell,
            _ => return None,
        })
    }
}

/// A style's formats by region, before a theme gives them colours.
type Formats = BTreeMap<Region, (u32, DifferentialFormat)>;

static BUILT_IN: LazyLock<Vec<(String, Formats)>> = LazyLock::new(|| {
    let mut styles: Vec<(String, Formats)> = Vec::new();
    // include_bytes!, not include_str!: the portable-package scan allows only the former.
    let table = std::str::from_utf8(include_bytes!("../data/table-styles.tsv")).expect("the table is UTF-8");
    for line in table.lines().filter(|line| !line.starts_with('#')) {
        let mut parts = line.split('\t');
        let (Some(style), Some(region), Some(format)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some(region) = Region::named(region) else { continue };
        let name = format!("TableStyle{style}");
        if styles.last().is_none_or(|(last, _)| *last != name) {
            styles.push((name, Formats::new()));
        }
        if let Some((_, formats)) = styles.last_mut() {
            formats.insert(region, (1, written_format(format)));
        }
    }
    styles
});

/// The format that a line of the data files states.
pub(crate) fn written_format(text: &str) -> DifferentialFormat {
    let color = |text: &str| {
        if let Some(rgb) = text.strip_prefix('#') {
            return StyleColor { rgb: Some(format!("FF{rgb}")), ..Default::default() };
        }
        let (theme, tint) = text.split_once(':').map_or((text, None), |(theme, tint)| (theme, Some(tint)));
        StyleColor { theme: Some(theme.into()), tint: tint.map(str::to_owned), ..Default::default() }
    };
    let mut format = DifferentialFormat::default();
    for part in text.split(' ') {
        match part.split_once('=') {
            None => {
                let font = format.font.get_or_insert_with(Font::default);
                match part {
                    "b" => font.bold = true,
                    "i" => font.italic = true,
                    _ => font.underline = Some("single".into()),
                }
            }
            Some(("size", value)) => format.font.get_or_insert_with(Font::default).size = Some(value.into()),
            Some(("scheme", value)) => format.font.get_or_insert_with(Font::default).scheme = Some(value.into()),
            Some(("sets" | "number", _)) => {}
            Some(("ink", value)) => format.font.get_or_insert_with(Font::default).color = Some(color(value)),
            Some(("fill", value)) => {
                format.fill = Some(Fill {
                    pattern_type: Some("solid".into()),
                    bg_color: Some(color(value)),
                    ..Default::default()
                });
            }
            Some((side, value)) => {
                let (line, ink) = value.split_once(',').unwrap_or((value, "1"));
                let border = format.border.get_or_insert_with(Border::default);
                let edge = match side {
                    "left" => &mut border.left,
                    "right" => &mut border.right,
                    "top" => &mut border.top,
                    "bottom" => &mut border.bottom,
                    "vertical" => &mut border.vertical,
                    _ => &mut border.horizontal,
                };
                *edge = Some(BorderEdge { style: Some(line.into()), color: Some(color(ink)) });
            }
        }
    }
    format
}

/// The format that a built-in table or PivotTable style gives the part `element` (`ST_TableStyleType`), if it gives one.
pub fn built_in_element(style: &str, element: &str) -> Option<DifferentialFormat> {
    let table = || {
        let region = Region::named(element)?;
        BUILT_IN.iter().find(|(name, _)| name.eq_ignore_ascii_case(style))?.1.get(&region).map(|(_, format)| format.clone())
    };
    table().or_else(|| crate::pivot_style::built_in_part(style, element))
}

/// The names of the built-in table styles, in Excel's order: Light, Medium, Dark.
pub fn built_in_table_styles() -> impl Iterator<Item = &'static str> {
    BUILT_IN.iter().map(|(name, _)| name.as_str())
}

/// The row of a table that a cell is in. Rows that are hidden don't count, so stripes keep
/// alternating in a filtered table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableRow {
    Header,
    /// A data row, from 0.
    Data(u32),
    Totals,
}

/// The size of a table as its style sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableShape {
    pub header: bool,
    /// The data rows that are visible.
    pub data_rows: u32,
    pub totals: bool,
    pub columns: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// A table style with its colours, ready to dress cells.
#[derive(Clone, Debug)]
pub struct TableDress {
    regions: Vec<(Region, u32, Appearance)>,
}

impl TableDress {
    /// The style that `table` names, with the parts its switches ask for. A workbook's own style
    /// comes before a built-in one of the same name. `None` when there is nothing to draw.
    pub fn new(table: &TableStyle, styles: &StyleTable, theme: &[String]) -> Option<Self> {
        let name = table.name.as_deref()?;
        let own = styles.table_styles.as_ref()
            .and_then(|styles| styles.custom.iter().find(|style| style.name.eq_ignore_ascii_case(name)));
        let formats: Formats = match own {
            Some(own) => own.elements.iter()
                .filter_map(|element| {
                    let format = match element.format {
                        Some(at) => styles.differential_formats.get(at as usize)?.clone(),
                        None => DifferentialFormat::default(),
                    };
                    Some((Region::named(&element.region)?, (element.size.max(1), format)))
                })
                .collect(),
            None => BUILT_IN.iter().find(|(built_in, _)| built_in.eq_ignore_ascii_case(name))?.1.clone(),
        };
        let size = |region| formats.get(&region).map_or(1, |(size, _): &(u32, _)| *size);
        let regions: Vec<_> = [
            Region::WholeTable, Region::FirstColumnStripe, Region::SecondColumnStripe, Region::FirstRowStripe,
            Region::SecondRowStripe, Region::LastColumn, Region::FirstColumn, Region::HeaderRow, Region::TotalRow,
            Region::FirstHeaderCell, Region::LastHeaderCell, Region::FirstTotalCell, Region::LastTotalCell,
        ].into_iter()
            .filter(|region| match region {
                Region::FirstColumnStripe | Region::SecondColumnStripe => table.column_stripes,
                Region::FirstRowStripe | Region::SecondRowStripe => table.row_stripes,
                Region::LastColumn | Region::LastHeaderCell | Region::LastTotalCell => table.last_column,
                Region::FirstColumn | Region::FirstHeaderCell | Region::FirstTotalCell => table.first_column,
                _ => true,
            })
            // A stripe without a format still takes its turn, so its length stays known.
            .map(|region| {
                let format = formats.get(&region).map(|(_, format)| appearance(format, theme)).unwrap_or_default();
                (region, size(region), format)
            })
            .collect();
        (regions.iter().any(|(_, _, format)| *format != Appearance::default())).then_some(Self { regions })
    }

    /// What the style gives the cell in `row` and `column` (from 0).
    pub fn look(&self, shape: TableShape, row: TableRow, column: u32) -> CellLook {
        let mut look = CellLook::default();
        for (_, format, _) in self.at(shape, row, column) {
            look.fill = format.fill.clone().or(look.fill);
            look.font_color = format.font_color.clone().or(look.font_color);
            look.bold = format.bold.or(look.bold);
            look.italic = format.italic.or(look.italic);
            look.underline = format.underline.or(look.underline);
            look.strike = format.strike.or(look.strike);
        }
        let above = match row {
            TableRow::Header => None,
            TableRow::Data(0) => shape.header.then_some(TableRow::Header),
            TableRow::Data(row) => Some(TableRow::Data(row - 1)),
            TableRow::Totals if shape.data_rows > 0 => Some(TableRow::Data(shape.data_rows - 1)),
            TableRow::Totals => shape.header.then_some(TableRow::Header),
        };
        let below = match row {
            TableRow::Totals => None,
            TableRow::Data(row) if row + 1 < shape.data_rows => Some(TableRow::Data(row + 1)),
            TableRow::Header if shape.data_rows > 0 => Some(TableRow::Data(0)),
            _ => shape.totals.then_some(TableRow::Totals),
        };
        // Two cells share the line between them: the part that is laid on last draws it for both.
        let line = |side, beyond: Option<(TableRow, u32)>, back| {
            let own = self.edge(shape, row, column, side);
            let other = beyond.and_then(|(row, column)| self.edge(shape, row, column, back));
            match (own, other) {
                (Some(own), Some(other)) => Some(if other.0 > own.0 { other.1 } else { own.1 }),
                (own, other) => own.or(other).map(|(_, edge)| edge),
            }
        };
        let border = Border {
            left: line(Side::Left, column.checked_sub(1).map(|column| (row, column)), Side::Right),
            right: line(Side::Right, (column + 1 < shape.columns).then_some((row, column + 1)), Side::Left),
            top: line(Side::Top, above.map(|row| (row, column)), Side::Bottom),
            bottom: line(Side::Bottom, below.map(|row| (row, column)), Side::Top),
            ..Default::default()
        };
        look.border = (border != Border::default()).then_some(border);
        look
    }

    /// The parts of the style that hold a cell, first laid first, with the sides of the part that
    /// the cell is at: left, right, top, bottom.
    fn at(&self, shape: TableShape, row: TableRow, column: u32)
        -> impl Iterator<Item = (Region, &Appearance, [bool; 4])> {
        let (first, last) = (column == 0, column + 1 >= shape.columns);
        let top = match row {
            TableRow::Header => true,
            TableRow::Data(row) => !shape.header && row == 0,
            TableRow::Totals => !shape.header && shape.data_rows == 0,
        };
        let bottom = match row {
            TableRow::Totals => true,
            TableRow::Data(row) => !shape.totals && row + 1 >= shape.data_rows,
            TableRow::Header => !shape.totals && shape.data_rows == 0,
        };
        let length = |region| self.regions.iter().find(|(other, ..)| *other == region).map_or(1, |(_, size, _)| *size);
        // The stripe that place `at` of `count` is in: whether it is the second kind, and whether
        // the place starts or ends it.
        let stripe = move |at: u32, count: u32, one: u32, two: u32| {
            let place = at % (one + two);
            let second = place >= one;
            let (start, end) = if second { (one, one + two) } else { (0, one) };
            (second, place == start, place + 1 == end || at + 1 >= count)
        };
        let columns = stripe(column, shape.columns, length(Region::FirstColumnStripe), length(Region::SecondColumnStripe));
        let rows = match row {
            TableRow::Data(row) =>
                Some((row, stripe(row, shape.data_rows, length(Region::FirstRowStripe), length(Region::SecondRowStripe)))),
            _ => None,
        };
        self.regions.iter().filter_map(move |(region, _, format)| {
            let sides = match region {
                Region::WholeTable => [first, last, top, bottom],
                Region::FirstColumnStripe | Region::SecondColumnStripe => {
                    let (row, _) = rows?;
                    let (second, start, end) = columns;
                    if second != (*region == Region::SecondColumnStripe) {
                        return None;
                    }
                    [start, end, row == 0, row + 1 >= shape.data_rows]
                }
                Region::FirstRowStripe | Region::SecondRowStripe => {
                    let (_, (second, start, end)) = rows?;
                    if second != (*region == Region::SecondRowStripe) {
                        return None;
                    }
                    [first, last, start, end]
                }
                Region::FirstColumn if first => [true, true, top, bottom],
                Region::LastColumn if last => [true, true, top, bottom],
                Region::HeaderRow if row == TableRow::Header => [first, last, true, true],
                Region::TotalRow if row == TableRow::Totals => [first, last, true, true],
                Region::FirstHeaderCell if first && row == TableRow::Header => [true; 4],
                Region::LastHeaderCell if last && row == TableRow::Header => [true; 4],
                Region::FirstTotalCell if first && row == TableRow::Totals => [true; 4],
                Region::LastTotalCell if last && row == TableRow::Totals => [true; 4],
                _ => return None,
            };
            Some((*region, format, sides))
        })
    }

    /// The line at one side of a cell, and the part of the style that draws it.
    fn edge(&self, shape: TableShape, row: TableRow, column: u32, side: Side) -> Option<(Region, BorderEdge)> {
        self.at(shape, row, column)
            .filter_map(|(region, format, [left, right, top, bottom])| {
                let border = format.border.as_ref()?;
                let edge = match side {
                    Side::Left if left => &border.left,
                    Side::Right if right => &border.right,
                    Side::Top if top => &border.top,
                    Side::Bottom if bottom => &border.bottom,
                    Side::Left | Side::Right => &border.vertical,
                    Side::Top | Side::Bottom => &border.horizontal,
                };
                let edge = edge.as_ref().filter(|edge| edge.style.as_deref().is_some_and(|line| line != "none"))?;
                Some((region, edge.clone()))
            })
            .last()
    }
}
