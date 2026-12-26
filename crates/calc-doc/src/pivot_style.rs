//! What a PivotTable style gives each cell of a PivotTable and of its report filters: the built-in styles and the ones a
//! workbook brings, laid over each other as Excel 16.0.20625 does (dc-j9amg). The rules come from 7,224 cells of 31
//! layouts in six styles, which crates/calc-host/tests/fixtures/pivot/styles holds.
use std::collections::BTreeMap;
use std::sync::LazyLock;

use calc_doc_model::pivot::{PivotAxisItem, PivotTable};
use calc_doc_model::value::CellKey;
use calc_doc_model::{BorderEdge, DifferentialFormat, StyleColor, StyleTable};

use crate::look::rgb_triple;
use crate::table_style::written_format;

/// The parts of a PivotTable that a style can format, in the order they are laid over each other. A part named three
/// times is that of the outermost field, the one within it, and the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    WholeTable,
    ColumnStripe(u8),
    RowStripe(u8),
    FirstColumn,
    BlankRow,
    RowSubheading(u8),
    ColumnSubheading(u8),
    HeaderRow,
    FirstHeaderCell,
    SubtotalColumn(u8),
    GrandTotalColumn,
    GrandTotalRow,
    SubtotalRow(u8),
    FilterLabels,
    FilterValues,
}

impl Part {
    /// `ST_TableStyleType`; `None` for the parts that Excel leaves out of a PivotTable.
    fn named(name: &str) -> Option<Self> {
        let numbered = |rest: &str| ["first", "second", "third"].iter().position(|number| rest == *number).map(|at| at as u8);
        Some(match name {
            "wholeTable" => Self::WholeTable,
            "headerRow" => Self::HeaderRow,
            "totalRow" => Self::GrandTotalRow,
            "firstColumn" => Self::FirstColumn,
            "lastColumn" => Self::GrandTotalColumn,
            "firstHeaderCell" => Self::FirstHeaderCell,
            "blankRow" => Self::BlankRow,
            "pageFieldLabels" => Self::FilterLabels,
            "pageFieldValues" => Self::FilterValues,
            _ => {
                let kinds: [(&str, fn(u8) -> Self); 6] = [
                    ("ColumnStripe", Self::ColumnStripe),
                    ("RowStripe", Self::RowStripe),
                    ("SubtotalColumn", Self::SubtotalColumn),
                    ("SubtotalRow", Self::SubtotalRow),
                    ("ColumnSubheading", Self::ColumnSubheading),
                    ("RowSubheading", Self::RowSubheading),
                ];
                return kinds.iter().find_map(|(kind, part)| Some(part(numbered(name.strip_suffix(kind)?)?)));
            }
        })
    }
}

/// A style's formats by part, each with the rows or columns of one stripe.
type Formats = BTreeMap<Part, (u32, DifferentialFormat)>;

static BUILT_IN: LazyLock<Vec<(String, Formats)>> = LazyLock::new(|| {
    let mut styles: Vec<(String, Formats)> = Vec::new();
    // include_bytes!, not include_str!: the portable-package scan allows only the former.
    let table = std::str::from_utf8(include_bytes!("../data/pivot-styles.tsv")).expect("the table is UTF-8");
    for line in table.lines().filter(|line| !line.starts_with('#')) {
        let mut parts = line.split('\t');
        let (Some(style), Some(part), Some(format)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some(part) = Part::named(part) else { continue };
        let name = format!("PivotStyle{style}");
        if styles.last().is_none_or(|(last, _)| *last != name) {
            styles.push((name, Formats::new()));
        }
        if let Some((_, formats)) = styles.last_mut() {
            formats.insert(part, (1, written_format(format)));
        }
    }
    styles
});

/// The format that the built-in PivotTable style `style` gives `part` (`ST_TableStyleType`).
pub(crate) fn built_in_part(style: &str, part: &str) -> Option<DifferentialFormat> {
    let part = Part::named(part)?;
    BUILT_IN.iter().find(|(name, _)| name.eq_ignore_ascii_case(style))?.1.get(&part).map(|(_, format)| format.clone())
}

/// The names of the built-in PivotTable styles, in Excel's order: Light, Medium, Dark.
pub fn built_in_pivot_styles() -> impl Iterator<Item = &'static str> {
    BUILT_IN.iter().map(|(name, _)| name.as_str())
}

/// What a PivotTable style gives a cell, before conditional formatting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PivotStyleLook {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub font_color: Option<StyleColor>,
    pub fill: Option<StyleColor>,
    /// Left, top, bottom, right. An absent edge leaves the cell's own edge in place.
    pub borders: [Option<BorderEdge>; 4],
}

/// The block of cells under one item's label on an axis: whether a line is its first and its last.
type Block = Option<[bool; 2]>;

/// What a row right of the labels, or a column under them, holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Data,
    /// The subtotal of a field, by its place on the axis.
    Subtotal(u8),
    Grand,
    Blank,
}

/// A row or column of the table's body.
#[derive(Clone, Debug, Default)]
struct Line {
    kind: Kind,
    /// For the first three fields of the axis, the block of the item that the line belongs to. On rows, only of an item
    /// that stands beside the first one within it.
    blocks: [Block; 3],
    /// The field whose label the line holds as its only one, when others stand within it.
    heading: Option<u8>,
}

const FIELDS: usize = 3;

fn lines(items: &[PivotAxisItem]) -> Vec<Line> {
    let mut lines: Vec<Line> = items.iter().map(|item| Line {
        kind: match item.kind.as_str() {
            "data" => Kind::Data,
            "grand" => Kind::Grand,
            "blank" => Kind::Blank,
            _ => Kind::Subtotal(item.repeat.min(u32::from(u8::MAX)) as u8),
        },
        ..Default::default()
    }).collect();
    for level in 0..FIELDS {
        let mut open = false;
        for (at, item) in items.iter().enumerate() {
            let first = item.repeat as usize;
            let starts = lines[at].kind == Kind::Data && (first..first + item.indexes.len()).contains(&level);
            let within = lines[at].kind != Kind::Blank && lines[at].kind != Kind::Grand && first > level;
            if !starts && !within && open {
                lines[at - 1].blocks[level].iter_mut().for_each(|block| block[1] = true);
            }
            if starts && open {
                lines[at - 1].blocks[level].iter_mut().for_each(|block| block[1] = true);
            }
            open = starts || open && within;
            if open {
                lines[at].blocks[level] = Some([starts, false]);
            }
        }
        if let Some(block) = lines.last_mut().and_then(|line| line.blocks[level].as_mut()) {
            block[1] = true;
        }
    }
    lines
}

/// A PivotTable with its style, ready to dress cells.
#[derive(Clone, Debug)]
pub struct PivotDress {
    formats: Formats,
    /// The table's first and last row and column.
    rows: [u32; 2],
    columns: [u32; 2],
    /// The first row and column of the body.
    body: (u32, u32),
    /// The row of the outermost column field's labels.
    labels: u32,
    /// The rows of the header that the style's first header cell covers end before this one.
    first_header_end: u32,
    row_lines: Vec<Line>,
    column_lines: Vec<Line>,
    /// The column of the labels of each of the first three row fields.
    label_columns: Vec<u32>,
    /// How many column fields have labels.
    column_fields: usize,
    /// The rows of the report filters, and the first column of each of their columns.
    filters: Option<([u32; 2], Vec<u32>)>,
    row_headers: bool,
    column_headers: bool,
    row_stripes: bool,
    column_stripes: bool,
    last_column: bool,
}

/// The sides of a part that a cell is at: left, top, bottom, right.
type Sides = [bool; 4];

/// The formats of the style `name`. A workbook's own style comes before a built-in one of the same name.
fn formats(name: &str, styles: &StyleTable) -> Option<Formats> {
    let own = styles.table_styles.as_ref()
        .and_then(|styles| styles.custom.iter().find(|style| style.pivot && style.name.eq_ignore_ascii_case(name)));
    Some(match own {
        Some(own) => own.elements.iter()
            .filter_map(|element| {
                let format = styles.differential_formats.get(element.format? as usize)?;
                Some((Part::named(&element.region)?, (element.size.max(1), format.clone())))
            })
            .collect(),
        None => BUILT_IN.iter().find(|(built_in, _)| built_in.eq_ignore_ascii_case(name))?.1.clone(),
    })
}

/// What the style `name` gives a sample: the header, an item, two items within it and the grand total, in a column of
/// values. `None` for a style that is not known.
pub fn style_sample(name: &str, styles: &StyleTable, theme: &[String]) -> Option<Vec<PivotStyleLook>> {
    let item = |heading| Line { heading, ..Default::default() };
    let dress = PivotDress {
        formats: formats(name, styles)?,
        rows: [1, 5],
        columns: [1, 3],
        body: (2, 2),
        labels: 2,
        first_header_end: 1,
        row_lines: vec![item(Some(0)), item(None), item(None), Line { kind: Kind::Grand, ..Default::default() }],
        column_lines: vec![item(None), item(None)],
        label_columns: vec![1, 1],
        column_fields: 0,
        filters: None,
        row_headers: true,
        column_headers: true,
        row_stripes: false,
        column_stripes: false,
        last_column: true,
    };
    Some((1..=5).filter_map(|row| dress.look_at(row, 2, theme)).collect())
}

impl PivotDress {
    /// The style that `table` names. A workbook's own style comes before a built-in one of the same name. `None` when
    /// the table names no style that is known, or shows no more than one cell for want of room.
    pub fn new(table: &PivotTable, styles: &StyleTable) -> Option<Self> {
        let style = table.style.as_ref().filter(|_| !table.collapsed)?;
        let name = style.attributes.get("name")?;
        let formats = formats(name, styles)?;
        let on = |name: &str| style.attributes.get(name).is_some_and(|value| value == "1" || value == "true");
        let number = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok());
        let (first, last) = (table.area.first(), table.area.last());
        let body = (first.row() + number("firstDataRow")?, first.column() + number("firstDataCol")?);
        let mut row_lines = lines(&table.row_items);
        // Without row fields the one row of values is the grand total's, when a field stands on the columns.
        if table.row_fields.is_empty() && table.column_fields.iter().any(|&field| field >= 0) {
            row_lines.iter_mut().for_each(|line| line.kind = Kind::Grand);
        }
        for (line, item) in row_lines.iter_mut().zip(&table.row_items) {
            let innermost = (item.repeat as usize + item.indexes.len()).checked_sub(1);
            line.heading = innermost.filter(|&level| line.kind == Kind::Data && level < FIELDS && level + 1 < table.row_fields.len())
                .map(|level| level as u8);
        }
        // An item that has its first row for itself heads that row alone.
        for level in 0..FIELDS {
            let mut beside = false;
            for line in &mut row_lines {
                if line.blocks[level].is_some_and(|[starts, _]| starts) {
                    beside = line.heading != Some(level as u8);
                }
                if !beside {
                    line.blocks[level] = None;
                }
            }
        }
        let mut next = first.column();
        let label_columns = table.row_fields.iter().map(|&field| {
            let column = next;
            let compact = usize::try_from(field).ok().and_then(|field| table.fields.get(field)).is_none_or(|field| {
                ["compact", "outline"].iter().all(|flag| field.attributes.get(*flag).is_none_or(|value| value != "0" && value != "false"))
            });
            next += u32::from(!compact);
            column
        }).collect();
        let filters = (!table.page_fields.is_empty()).then(|| {
            let rows = number("rowPageCount").unwrap_or(table.page_fields.len() as u32);
            let columns = number("colPageCount").unwrap_or(1).max(1);
            // A blank row stands between the filters and the table, and a gap between two columns of filters.
            let top = first.row().checked_sub(rows + 1)?;
            Some(([top, first.row() - 2], (0..columns).map(|at| first.column() + 3 * at).collect()))
        }).flatten();
        Some(Self {
            formats,
            rows: [first.row(), last.row()],
            columns: [first.column(), last.column()],
            body,
            labels: first.row() + number("firstHeaderRow")?,
            // The row with the captions of the row fields is not the first header cell's.
            first_header_end: body.0 - u32::from(!table.row_fields.is_empty()),
            row_lines,
            column_lines: lines(&table.col_items),
            label_columns,
            column_fields: table.column_fields.len(),
            filters,
            row_headers: on("showRowHeaders"),
            column_headers: on("showColHeaders"),
            row_stripes: on("showRowStripes"),
            column_stripes: on("showColStripes"),
            last_column: on("showLastColumn"),
        })
    }

    /// What the style gives the cell `at`, with the colors of `theme` to weigh two lines that meet. `None` outside the
    /// PivotTable and its report filters.
    pub fn look(&self, at: CellKey, theme: &[String]) -> Option<PivotStyleLook> {
        self.look_at(at.row(), at.column(), theme)
    }

    fn look_at(&self, row: u32, column: u32, theme: &[String]) -> Option<PivotStyleLook> {
        let parts = self.parts(row, column);
        if parts.is_empty() {
            return None;
        }
        let mut look = PivotStyleLook::default();
        for (part, _) in &parts {
            let Some((_, format)) = self.formats.get(part) else { continue };
            if let Some(fill) = &format.fill {
                look.fill = fill.bg_color.clone().or(fill.fg_color.clone()).or(look.fill);
            }
            if let Some(font) = &format.font {
                look.font_color = font.color.clone().or(look.font_color);
                look.bold = font.bold.then_some(true).or(font.bold_off.then_some(false)).or(look.bold);
                look.italic = font.italic.then_some(true).or(font.italic_off.then_some(false)).or(look.italic);
            }
        }
        // Each cell has its own line on the side two cells share, and the stronger of the two is drawn.
        let beyond = [
            column.checked_sub(1).map(|column| (row, column)),
            row.checked_sub(1).map(|row| (row, column)),
            Some((row + 1, column)),
            Some((row, column + 1)),
        ];
        for (side, beyond) in beyond.into_iter().enumerate() {
            let own = self.edge(&parts, side);
            let other = beyond.and_then(|(row, column)| self.edge(&self.parts(row, column), 3 - side));
            look.borders[side] = match (own, other) {
                (Some(own), Some(other)) if strength(other, theme) > strength(own, theme) => Some(other.clone()),
                (own, other) => own.or(other).cloned(),
            };
        }
        Some(look)
    }

    /// The line that the parts of one cell draw at one of its sides: the one laid on last.
    fn edge(&self, parts: &[(Part, Sides)], side: usize) -> Option<&BorderEdge> {
        parts.iter().rev().find_map(|(part, sides)| {
            let border = self.formats.get(part)?.1.border.as_ref()?;
            let edge = match (side, sides[side]) {
                (0, true) => &border.left,
                (1, true) => &border.top,
                (2, true) => &border.bottom,
                (3, true) => &border.right,
                (0 | 3, _) => &border.vertical,
                _ => &border.horizontal,
            };
            edge.as_ref().filter(|edge| edge.style.as_deref().is_some_and(|line| line != "none"))
        })
    }

    /// The parts of the PivotTable that hold a cell, first laid first, with the sides of the part that the cell is at.
    fn parts(&self, row: u32, column: u32) -> Vec<(Part, Sides)> {
        let mut parts = Vec::new();
        let [top, bottom] = self.rows;
        let [left, right] = self.columns;
        if !(top..=bottom).contains(&row) || !(left..=right).contains(&column) {
            if let Some(([top, bottom], columns)) = &self.filters
                && (*top..=*bottom).contains(&row)
                && let Some(value) = columns.iter().find_map(|&first| column.checked_sub(first).filter(|&place| place < 2))
            {
                let (start, end) = (row == *top, row == *bottom);
                parts.push((Part::WholeTable, [value == 0, start, end, value == 1]));
                let part = if value == 0 { Part::FilterLabels } else { Part::FilterValues };
                parts.push((part, [true, start, end, true]));
            }
            return parts;
        }
        let (first, last, start, end) = (column == left, column == right, row == top, row == bottom);
        let across = |[start, end]: [bool; 2]| [first, start, end, last];
        parts.push((Part::WholeTable, [first, start, end, last]));
        let (body_row, body_column) = self.body;
        let header = row < body_row;
        let labels = column < body_column;
        let row_line = row.checked_sub(body_row).and_then(|at| self.row_lines.get(at as usize));
        let column_line = column.checked_sub(body_column).and_then(|at| self.column_lines.get(at as usize));
        let stripe = |at: u32, count: usize, part: fn(u8) -> Part| {
            let size = |part| self.formats.get(&part).map_or(1, |(size, _)| *size);
            let (one, two) = (size(part(0)), size(part(1)));
            let place = at % (one + two);
            let second = place >= one;
            (part(u8::from(second)), if second { place == one } else { place == 0 },
                place + 1 == if second { one + two } else { one } || at as usize + 1 >= count)
        };
        if self.column_stripes && !header && column_line.is_some() {
            let (part, starts, ends) = stripe(column - body_column, self.column_lines.len(), Part::ColumnStripe);
            parts.push((part, [starts, row == body_row, end, ends]));
        }
        if self.row_stripes && row_line.is_some() {
            let (part, starts, ends) = stripe(row - body_row, self.row_lines.len(), Part::RowStripe);
            parts.push((part, across([starts, ends])));
        }
        if self.row_headers && labels {
            parts.push((Part::FirstColumn, [first, start, end, column + 1 == body_column]));
        }
        if let Some(line) = row_line {
            if line.kind == Kind::Blank {
                parts.push((Part::BlankRow, across([true; 2])));
            }
            if self.row_headers {
                for level in 0..FIELDS.min(self.label_columns.len().saturating_sub(1)) {
                    // An item alone on its row heads the whole row. One with others beside it heads the column of its
                    // own labels, down to the last row within it.
                    if line.heading == Some(level as u8) {
                        parts.push((Part::RowSubheading(level as u8), across([true; 2])));
                    } else if let Some(sides) = line.blocks[level].filter(|_| column == self.label_columns[level]) {
                        parts.push((Part::RowSubheading(level as u8), [true, sides[0], sides[1], true]));
                    }
                }
            }
        }
        if header && self.column_headers {
            if let Some(level) = row.checked_sub(self.labels).filter(|&level| (level as usize) < FIELDS.min(self.column_fields))
                && let Some([starts, ends]) = column_line.and_then(|line| line.blocks[level as usize])
            {
                parts.push((Part::ColumnSubheading(level as u8), [starts, true, true, ends]));
            }
            parts.push((Part::HeaderRow, [first, start, row + 1 == body_row, last]));
            if self.row_headers && labels && row < self.first_header_end {
                parts.push((Part::FirstHeaderCell, [first, start, row + 1 == self.first_header_end, column + 1 == body_column]));
            }
        }
        match column_line.map(|line| line.kind) {
            Some(Kind::Subtotal(level)) if row >= self.labels =>
                parts.push((Part::SubtotalColumn(level), [true, row == self.labels, end, true])),
            Some(Kind::Grand) if self.last_column => parts.push((Part::GrandTotalColumn, [true, start, end, true])),
            _ => {}
        }
        match row_line.map(|line| line.kind) {
            Some(Kind::Grand) => {
                let grand = |row: Option<u32>| row.and_then(|row| row.checked_sub(body_row))
                    .and_then(|at| self.row_lines.get(at as usize)).is_some_and(|line| line.kind == Kind::Grand);
                parts.push((Part::GrandTotalRow, across([!grand(row.checked_sub(1)), !grand(Some(row + 1))])));
            }
            // An inner field's subtotal starts at the column of its labels.
            Some(Kind::Subtotal(level)) => {
                let from = self.label_columns.get(usize::from(level)).copied().unwrap_or(left);
                if column >= from {
                    parts.push((Part::SubtotalRow(level), [column == from, true, true, last]));
                }
            }
            _ => {}
        }
        parts
    }
}

/// How strong a line is beside another: the heavier one, then the darker one.
fn strength(edge: &BorderEdge, theme: &[String]) -> (u8, std::cmp::Reverse<u32>) {
    let weight = match edge.style.as_deref().unwrap_or_default() {
        "hair" => 0,
        "double" => 4,
        "thick" => 3,
        line if line.starts_with("medium") || line == "slantDashDot" => 2,
        _ => 1,
    };
    let (r, g, b) = edge.color.as_ref().and_then(|color| rgb_triple(color, theme)).unwrap_or_default();
    (weight, std::cmp::Reverse(u32::from(r) + u32::from(g) + u32::from(b)))
}
