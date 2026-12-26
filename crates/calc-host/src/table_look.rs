//! What the style of a table or PivotTable gives the cells in it.
use calc_doc::look::CellLook;
use calc_doc::table_style::{TableDress, TableRow, TableShape};
use calc_doc_model::Table;
use calc_doc_model::value::{CellKey, GridArea, SheetId};

use crate::pivot_style::PivotLooks;
use crate::state::HostState;

/// How a style's look meets the cell's own format.
#[derive(Clone, Debug, PartialEq)]
pub enum StyleLook {
    /// A table's: the cell's own format wins.
    Under(CellLook),
    /// A PivotTable's: they stand over the format the cell was given when the
    /// PivotTable was laid out.
    Over(CellLook),
}

struct Dressed {
    area: GridArea,
    shape: TableShape,
    first_data: u32,
    last_data: u32,
    /// The hidden data rows, in order.
    hidden: Vec<u32>,
    dress: TableDress,
}

/// The styles of a sheet's tables, prepared for one revision ([`HostState::table_looks`]).
pub struct TableLooks {
    tables: Vec<Dressed>,
    pivots: PivotLooks,
}

impl TableLooks {
    /// The cells of the tables.
    pub(crate) fn areas(&self) -> impl Iterator<Item = GridArea> + '_ {
        self.tables.iter().map(|table| table.area)
    }

    /// What the style of the table or PivotTable that holds `at` gives it.
    pub fn look(&self, host: &HostState, at: CellKey) -> Option<StyleLook> {
        if let Some(table) = self.tables.iter().find(|table| table.area.contains(at)) {
            let look = table.look(at);
            return (!look.is_empty()).then_some(StyleLook::Under(look));
        }
        let pivot = self.pivots.look(host, at)?;
        let color = |color: Option<_>| color.and_then(|color| crate::conditional::resolve(host, &color));
        let [left, top, bottom, right] = pivot.borders;
        let border = calc_doc_model::Border { left, top, bottom, right, ..Default::default() };
        let look = CellLook {
            bold: pivot.bold,
            italic: pivot.italic,
            font_color: color(pivot.font_color),
            fill: color(pivot.fill),
            border: (border != Default::default()).then_some(border),
            ..Default::default()
        };
        (!look.is_empty()).then_some(StyleLook::Over(look))
    }
}

impl Dressed {
    fn new(host: &HostState, table: &Table) -> Option<Self> {
        let dress = TableDress::new(&table.style, host.styles(), host.theme_colours())?;
        let (first, last) = (table.area.first(), table.area.last());
        let first_data = first.row() + table.header_rows;
        let last_data = last.row().saturating_sub(table.totals_rows);
        let hidden: Vec<_> = if first_data <= last_data {
            host.model().definitions().hidden_rows(table.sheet, first_data, last_data).map(|(row, _)| row).collect()
        } else {
            Vec::new()
        };
        Some(Self {
            area: table.area,
            shape: TableShape {
                header: table.header_rows > 0,
                data_rows: (last_data + 1).saturating_sub(first_data).saturating_sub(hidden.len() as u32),
                totals: table.totals_rows > 0,
                columns: last.column() - first.column() + 1,
            },
            first_data,
            last_data,
            hidden,
            dress,
        })
    }

    fn look(&self, at: CellKey) -> CellLook {
        let row = if at.row() < self.first_data {
            TableRow::Header
        } else if at.row() > self.last_data {
            TableRow::Totals
        } else {
            let hidden = self.hidden.partition_point(|row| *row < at.row()) as u32;
            TableRow::Data(at.row() - self.first_data - hidden)
        };
        self.dress.look(self.shape, row, at.column() - self.area.first().column())
    }
}

/// What the style of `table` gives each of its cells when no filter hides a row.
pub(crate) fn unfiltered_look(host: &HostState, table: &Table) -> Option<impl Fn(CellKey) -> CellLook + use<>> {
    let mut dressed = Dressed::new(host, table)?;
    dressed.shape.data_rows += dressed.hidden.len() as u32;
    dressed.hidden.clear();
    Some(move |at| dressed.look(at))
}

impl HostState {
    /// Whether tables can use the style `name`: one of the workbook's own or a built-in one.
    pub fn has_table_style(&self, name: &str) -> bool {
        calc_doc::table_style::built_in_table_styles().any(|style| style == name)
            || self.styles().table_styles.iter().flat_map(|styles| &styles.custom).any(|style| style.name == name)
    }

    /// The table styles of `sheet`, prepared to dress its cells.
    pub fn table_looks(&self, sheet: SheetId) -> TableLooks {
        let definitions = self.model().definitions();
        TableLooks {
            tables: definitions.tables().iter()
                .filter(|table| table.sheet == sheet)
                .filter_map(|table| Dressed::new(self, table))
                .collect(),
            pivots: PivotLooks::new(self, sheet),
        }
    }
}
