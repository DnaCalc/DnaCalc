//! How the style of a PivotTable meets the formats of its cells. calc-doc's `pivot_style` holds the styles.
//! These layers are presentation only; cell formats and saved pivot records remain unchanged.
use crate::HostState;
use calc_doc::pivot_style::PivotDress;
use calc_doc_model::pivot::PivotTable;
use calc_doc_model::{BorderEdge, StyleColor};
use calc_value::{CellKey, GridArea, SheetId};

pub use calc_doc::pivot_style::PivotStyleLook;

/// Which part of the table a cell is in, for the pivot-area coverage check.
#[derive(Clone, Default)]
struct AreaRegion<'a> {
    /// A row or column label cell (left of the data body or above it).
    label: bool,
    /// A data body cell.
    data: bool,
    /// The cell is in the grand-total row.
    grand_row: bool,
    /// The cell is in the grand-total column.
    grand_col: bool,
    /// The table's row and column field indexes (-2 is the data-field slot).
    row_fields: &'a [i32],
    column_fields: &'a [i32],
    /// For a cell at or below the first data row: the item index chosen in each row field down to the cell's depth
    /// (None on a grand-total row). Likewise `col_path` for a cell at or right of the first data column.
    row_path: Option<Vec<u32>>,
    col_path: Option<Vec<u32>>,
    /// The data-field index of the cell's row item / column item.
    row_data: Option<u32>,
    col_data: Option<u32>,
}

/// A cell whose own border (for example from a pivot-area format) sets an edge keeps it: the look drops its edge
/// there. The look still draws the others (dc-osvug: this holds for pivots with no style too).
fn keep_own_edges(look: &mut PivotStyleLook, own: Option<&calc_doc_model::Border>) {
    let Some(own) = own else { return };
    for (index, own_edge) in [&own.left, &own.top, &own.bottom, &own.right].into_iter().enumerate() {
        if own_edge.as_ref().is_some_and(|e| e.style.as_deref().is_some_and(|s| s != "none")) {
            look.borders[index] = None;
        }
    }
}

/// The pivot-field index a reference or area uses for the data-field slot.
const DATA_FIELD_SLOT: u32 = 4_294_967_294;

/// The item path (field position -> item index) of axis item `at`, built from the repeat counts, and its data index.
fn axis_path(items: &[calc_doc_model::pivot::PivotAxisItem], at: usize) -> Option<(Vec<u32>, u32)> {
    let mut path: Vec<u32> = Vec::new();
    for item in items.get(..=at)? {
        path.truncate(item.repeat as usize);
        path.extend(item.indexes.iter().copied());
    }
    (items[at].kind != "grand").then(|| (path, items[at].data_index))
}

/// Whether a saved pivot-area reference selects the cell: its field must be on an axis the cell lies under, and when
/// the reference lists items, the cell's item for that field must be one of them. Position-based references
/// (byPosition) are not resolved and select everything of their kind.
fn reference_selects(reference: &calc_doc::pivot::PivotFormatReference, region: &AreaRegion) -> bool {
    let Some(field) = reference.attributes.get("field").and_then(|v| v.parse::<u32>().ok()) else {
        return true;
    };
    let by_position = reference.attributes.get("byPosition").is_some_and(|v| v == "1" || v == "true");
    let listed = |index: u32| by_position || reference.items.is_empty() || reference.items.contains(&index);
    if field == DATA_FIELD_SLOT {
        let data = if region.column_fields.contains(&-2) { region.col_data } else { region.row_data };
        return data.is_some_and(listed);
    }
    let on = |fields: &[i32]| fields.iter().position(|f| *f == field as i32);
    if let Some(depth) = on(region.row_fields) {
        return region.row_path.as_ref().and_then(|path| path.get(depth)).is_some_and(|i| listed(*i));
    }
    if let Some(depth) = on(region.column_fields) {
        return region.col_path.as_ref().and_then(|path| path.get(depth)).is_some_and(|i| listed(*i));
    }
    true
}

/// Whether a saved pivot-area selection can cover a cell in this region: its kind (labels, data, grand totals) and
/// every field/item reference it lists.
fn area_may_cover(area: &calc_doc::pivot::PivotFormatArea, region: &AreaRegion) -> bool {
    let attr = |name: &str| area.attributes.get(name).map(String::as_str);
    let flag = |name: &str, default: bool| attr(name).map_or(default, |v| v == "1" || v == "true");
    if attr("type") == Some("all") {
        return true;
    }
    if !area.references.iter().all(|reference| reference_selects(reference, region)) {
        return false;
    }
    if flag("grandRow", false) && !region.grand_row || flag("grandCol", false) && !region.grand_col {
        return false;
    }
    let label_only = flag("labelOnly", false);
    let data_only = flag("dataOnly", true);
    let kind = attr("type").unwrap_or("normal");
    if matches!(kind, "button" | "topLeft" | "topRight" | "origin" | "topEnd") {
        return region.label && !region.data;
    }
    match (label_only, data_only) {
        (true, true) => region.label || region.data,
        (true, false) => region.label,
        (false, true) => region.data,
        (false, false) => region.label || region.data,
    }
}

fn rgb(color: &str) -> StyleColor {
    StyleColor {
        rgb: Some(color.into()),
        ..Default::default()
    }
}
fn edge(style: &str, color: StyleColor) -> BorderEdge {
    BorderEdge {
        style: Some(style.into()),
        color: Some(color),
    }
}
fn flag(style: &calc_doc_model::pivot::PivotStyle, name: &str) -> Option<bool> {
    match style.attributes.get(name).map(String::as_str)? {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

// Excel's displayed format spelling omits escapes for these captured literal characters.
// Escaped dollars and commas remain; unmeasured escape and padding syntax is refused.
fn display_number_code(code: &str) -> Option<(String, bool)> {
    let mut result = String::new();
    let mut chars = code.chars();
    let mut quoted = false;
    let mut bracketed = false;
    let mut changed = false;
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            let next = chars.next()?;
            if quoted || bracketed {
                return None;
            }
            match next {
                '-' | '(' | ')' | ' ' => changed = true,
                '$' | ',' => result.push('\\'),
                _ => return None,
            }
            result.push(next);
        } else {
            if !quoted && !bracketed && matches!(ch, '_' | '*') {
                return None;
            }
            if ch == '"' && !bracketed {
                quoted = !quoted;
            }
            if !quoted && ch == '[' {
                if bracketed {
                    return None;
                }
                bracketed = true;
            } else if !quoted && ch == ']' {
                if !bracketed {
                    return None;
                }
                bracketed = false;
            }
            result.push(ch);
        }
    }
    (!quoted && !bracketed).then_some((result, changed))
}

impl HostState {
    /// A measured DisplayFormat number code for the captured value-field layouts. This is
    /// separate from the cell format used to render text: Excel reports General on these grand
    /// total cells even when their displayed text uses the value-field format.
    pub fn pivot_display_number_format(&self, at: CellKey) -> Option<String> {
        let definitions = self.model().definitions();
        if definitions.cell_format(at).is_some()
            || !definitions.conditional_rules(at.sheet()).is_empty()
        {
            return None;
        }
        let state = definitions.pivots();
        let sheet = state.sheet(at.sheet())?;
        if !state.caches.issues.is_empty() || !sheet.issues.is_empty() {
            return None;
        }
        let mut tables = sheet.tables.iter().filter(|table| table.area.contains(at));
        let table = tables.next()?;
        if tables.next().is_some()
            || table.row_fields.iter().any(|field| *field < 0)
            || !table.page_fields.is_empty()
            || !table.filters.is_empty()
            || !table.unsupported.is_empty()
        {
            return None;
        }
        let cache = state.caches.caches.get(&table.cache_id)?;
        if cache.source_type != "worksheet"
            || !cache.unsupported.is_empty()
            || !cache.calculated_items.is_empty()
            || cache
                .fields
                .iter()
                .any(|field| field.group.is_some() || !field.formula_items.is_empty())
        {
            return None;
        }
        let first = table.area.first();
        let header: u32 = table.location.get("firstHeaderRow")?.parse().ok()?;
        let row_offset: u32 = table.location.get("firstDataRow")?.parse().ok()?;
        let col_offset: u32 = table.location.get("firstDataCol")?.parse().ok()?;
        let styles = self.styles();
        let xf = styles.cell_formats.get(self.cell_style(at) as usize)?;
        let parent = xf
            .xf_id
            .and_then(|id| styles.cell_style_formats.get(id as usize));
        let cell_id = xf
            .number_format_id
            .or_else(|| parent.and_then(|p| p.number_format_id))
            .unwrap_or(0);
        // In the captured date-axis layout Excel reports General for the header's
        // DisplayFormat while retaining the date format for its visible label text.
        if table.row_fields.len() == 2
            && table.row_fields[0] != table.row_fields[1]
            && table.column_fields.len() == 1
            && table.column_fields[0] >= 0
            && !table.row_fields.contains(&table.column_fields[0])
            && table.data_fields.len() == 1
            && header == 1
            && row_offset == 2
            && col_offset == 1
            && at.row() == first.row().checked_add(1)?
        {
            let style = table.style.as_ref()?;
            if style.attributes.get("name")?.as_str() != "PivotStyleMedium9"
                || !flag(style, "showRowHeaders")?
                || !flag(style, "showColHeaders")?
                || !flag(style, "showRowStripes")?
                || !flag(style, "showColStripes")?
            {
                return None;
            }
            let field = cache.fields.get(table.column_fields[0] as usize)?;
            if field.group.is_some()
                || !field.formula_items.is_empty()
                || field.items.is_empty()
                || field
                    .items
                    .iter()
                    .any(|item| !matches!(item, calc_doc_model::pivot::PivotItem::Date(_)))
            {
                return None;
            }
            let id: u32 = field.attributes.get("numFmtId")?.parse().ok()?;
            if id != cell_id {
                return None;
            }
            display_number_code(self.number_format(at)?)?;
            let columns = table
                .area
                .last()
                .column()
                .checked_sub(first.column().checked_add(col_offset)?)?
                .checked_add(1)?;
            if table.col_items.len() != columns as usize
                || table
                    .col_items
                    .last()
                    .is_none_or(|item| item.kind != "grand")
                || table.col_items[..table.col_items.len() - 1]
                    .iter()
                    .any(|item| item.kind != "data")
            {
                return None;
            }
            let col =
                at.column()
                    .checked_sub(first.column().checked_add(col_offset)?)? as usize;
            let item = table.col_items.get(col)?;
            if !matches!(item.kind.as_str(), "data" | "grand") {
                return None;
            }
            return Some("General".into());
        }
        if table.row_fields.len() != 1 {
            return None;
        }
        let style = table.style.as_ref()?;
        if style.attributes.get("name")?.as_str() != "PivotStyleLight16"
            || !flag(style, "showRowHeaders")?
            || !flag(style, "showColHeaders")?
            || flag(style, "showRowStripes")?
            || flag(style, "showColStripes")?
        {
            return None;
        }
        let data_fields = table.data_fields.len();
        let shape = match data_fields {
            1 => {
                table.column_fields.len() == 1
                    && table.column_fields[0] >= 0
                    && table.column_fields[0] != table.row_fields[0]
            }
            2 => {
                table.column_fields.len() == 2
                    && table.column_fields[0] >= 0
                    && table.column_fields[0] != table.row_fields[0]
                    && table.column_fields[1] == -2
            }
            _ => false,
        };
        if !shape {
            return None;
        }
        if header != 1 || row_offset != data_fields as u32 + 1 || col_offset != 1 {
            return None;
        }
        let row = at.row().checked_sub(first.row().checked_add(row_offset)?)? as usize;
        let col = at
            .column()
            .checked_sub(first.column().checked_add(col_offset)?)? as usize;
        let row_count = table
            .area
            .last()
            .row()
            .checked_sub(first.row().checked_add(row_offset)?)?
            .checked_add(1)?;
        let col_count = table
            .area
            .last()
            .column()
            .checked_sub(first.column().checked_add(col_offset)?)?
            .checked_add(1)?;
        if table.row_items.len() != row_count as usize
            || table.col_items.len() != col_count as usize
            || table
                .row_items
                .last()
                .is_none_or(|item| item.kind != "grand")
            || table.row_items[..table.row_items.len() - 1]
                .iter()
                .any(|item| item.kind != "data")
        {
            return None;
        }
        if data_fields == 1 {
            if table
                .col_items
                .last()
                .is_none_or(|item| item.kind != "grand")
                || table.col_items[..table.col_items.len() - 1]
                    .iter()
                    .any(|item| item.kind != "data" || item.data_index != 0)
            {
                return None;
            }
        } else {
            if table.col_items.len() < 2 || table.col_items.len() % 2 != 0 {
                return None;
            }
            let pairs = table.col_items.len() / 2;
            if table
                .col_items
                .chunks_exact(2)
                .enumerate()
                .any(|(index, pair)| {
                    let kind = if index + 1 == pairs { "grand" } else { "data" };
                    pair[0].kind != kind
                        || pair[1].kind != kind
                        || pair[0].data_index != 0
                        || pair[1].data_index != 1
                })
            {
                return None;
            }
        }
        let row_item = table.row_items.get(row)?;
        if !matches!(row_item.kind.as_str(), "data" | "grand") {
            return None;
        }
        let column = table.col_items.get(col)?;
        if !matches!(column.kind.as_str(), "data" | "grand") {
            return None;
        }
        let field = table.data_fields.get(column.data_index as usize)?;
        let id: u32 = field.attributes.get("numFmtId")?.parse().ok()?;
        if cell_id != id {
            return None;
        }
        let (code, changed) = display_number_code(self.number_format(at)?)?;
        if row_item.kind == "grand" {
            Some("General".into())
        } else {
            changed.then_some(code)
        }
    }

    /// What the style of the PivotTable at `at` gives this cell. [`HostState::table_looks`] answers the same for many
    /// cells of a sheet without reading the PivotTable again for each.
    pub fn pivot_style_look(&self, at: CellKey) -> Option<PivotStyleLook> {
        PivotLooks::new(self, at.sheet()).look(self, at)
    }

    /// The gray and white rules of a PivotTable without a style, in the layouts Excel was asked about.
    fn bare_pivot_look(&self, table: &PivotTable, at: CellKey) -> Option<PivotStyleLook> {
        let style = table.style.as_ref()?;
        if table.collapsed || !style.attributes.get("name").map_or("", String::as_str).is_empty()
            || !table.unsupported.is_empty() || !table.page_fields.is_empty()
            || !flag(style, "showColHeaders")? || !flag(style, "showRowHeaders")?
            || flag(style, "showRowStripes")? || flag(style, "showColStripes")?
        {
            return None;
        }
        let column_layout = (table.row_fields.len() == 1
            || table.row_fields.len() == 2 && table.row_fields[0] != table.row_fields[1])
            && table.row_fields.iter().all(|field| *field >= 0)
            && table.column_fields.len() == 1
            && table.column_fields[0] >= 0
            && table.data_fields.len() == 1;
        let row_layout = table.row_fields.len() == 2
            && table.row_fields.iter().all(|field| *field >= 0)
            && table.row_fields[0] != table.row_fields[1]
            && table.column_fields.as_slice() == [-2]
            && table.data_fields.len() == 2;
        // One row field with Values alone on the columns (two measures), and one row field with a source field
        // above Values on the columns (ww10 numfmt stages).
        let values_layout = table.row_fields.len() == 1
            && table.row_fields[0] >= 0
            && table.column_fields.as_slice() == [-2]
            && table.data_fields.len() == 2;
        let crossed_layout = table.row_fields.len() == 1
            && table.row_fields[0] >= 0
            && table.column_fields.len() == 2
            && table.column_fields[0] >= 0
            && table.column_fields[1] == -2
            && table.data_fields.len() == 2;
        let row_layout = row_layout || values_layout;
        // Row fields only (one or two), one measure, one header row (compact, outline and tabular forms).
        let rows_layout = table.column_fields.is_empty()
            && table.data_fields.len() == 1
            && (1..=2).contains(&table.row_fields.len())
            && table.row_fields.iter().all(|field| *field >= 0);
        if !column_layout && !row_layout && !crossed_layout && !rows_layout {
            return None;
        }
        let first = table.area.first();
        let data_row = first
            .row()
            .checked_add(table.location.get("firstDataRow")?.parse::<u32>().ok()?)?;
        let data_col = first
            .column()
            .checked_add(table.location.get("firstDataCol")?.parse::<u32>().ok()?)?;
        let header_offset = table.location.get("firstHeaderRow")?.parse::<u32>().ok()?;
        if column_layout
            && (header_offset != 1 || data_row - first.row() != 2 || data_col - first.column() != 1)
            || rows_layout && (header_offset != 1 || data_row - first.row() != 1)
            || crossed_layout
                && (header_offset != 1
                    || data_row - first.row() != 3
                    || data_col - first.column() != 1)
            || row_layout
                && (header_offset != 0
                    || data_row - first.row() != 1
                    || data_col - first.column() != 1)
        {
            return None;
        }
        if data_row <= first.row()
            || data_col <= first.column()
            || data_row > table.area.last().row()
            || data_col > table.area.last().column()
            || table.row_items.len() != (table.area.last().row() - data_row + 1) as usize
            // One measure and no column field is one column, also in a file that does not list it.
            || table.col_items.len() != (table.area.last().column() - data_col + 1) as usize
                && !(rows_layout && table.col_items.is_empty() && data_col == table.area.last().column())
            || table
                .row_items
                .last()
                .is_none_or(|item| item.kind != "grand")
            || table.row_items[..table.row_items.len() - 1]
                .iter()
                .any(|item| {
                    item.kind != "data"
                        && !(rows_layout && matches!(item.kind.as_str(), "default" | "blank"))
                })
            || column_layout
                && (table
                    .col_items
                    .last()
                    .is_none_or(|item| item.kind != "grand")
                    || table.col_items[..table.col_items.len() - 1]
                        .iter()
                        .any(|item| item.kind != "data"))
            || crossed_layout
                && (table.col_items.len() < 3
                    || table.col_items[table.col_items.len() - 2..]
                        .iter()
                        .any(|item| item.kind != "grand")
                    || table.col_items[..table.col_items.len() - 2]
                        .iter()
                        .any(|item| item.kind != "data"))
            || row_layout
                && (table.col_items.len() != 2
                    || table.col_items.iter().enumerate().any(|(index, item)| {
                        item.kind != "data" || item.data_index as usize != index
                    })
                    || table.row_items[..table.row_items.len() - 1]
                        .iter()
                        .any(|item| {
                            (item.repeat as usize)
                                .checked_add(item.indexes.len())
                                .is_none_or(|depth| depth == 0 || depth > table.row_fields.len())
                        }))
        {
            return None;
        }
        let mut look = PivotStyleLook::default();
        let (row, last) = (at.row(), table.area.last());
        let grey = || Some(edge("thin", rgb("FFABABAB")));
        let white = || Some(edge("thin", rgb("FFFFFFFF")));
        let wide = column_layout || crossed_layout;
        let top_of = |row: u32| {
            if row == first.row() || row <= data_row || row == last.row() {
                grey()
            } else {
                white()
            }
        };
        let col = at.column();
        look.borders[1] = top_of(row);
        look.borders[2] = if row == last.row() { grey() } else { top_of(row + 1) };
        if col == first.column() || col == data_col || wide && col == last.column() {
            look.borders[0] = grey();
        }
        if col == last.column() || col + 1 == data_col || wide && col + 1 == last.column() {
            look.borders[3] = grey();
        } else if column_layout && row == first.row() && col >= data_col {
            look.borders[3] = white();
        }
        Some(look)
    }

    /// Whether a format that the PivotTable gives an area of its own holds `at` and says nothing of bold: Excel saves
    /// the cell with a full font, but the style's bold still shows (M2 area-column-range, area-data-body,
    /// area-label-range).
    fn area_format_leaves_bold(&self, table: &PivotTable, at: CellKey) -> bool {
        if table.formats.is_empty() {
            return false;
        }
        let offset = |name: &str| table.location.get(name).and_then(|value| value.parse::<u32>().ok()).unwrap_or(0);
        let (first, last) = (table.area.first(), table.area.last());
        let (data_row, data_col) = (first.row() + offset("firstDataRow"), first.column() + offset("firstDataCol"));
        let row_axis = at.row().checked_sub(data_row).and_then(|row| axis_path(&table.row_items, row as usize));
        let col_axis = at.column().checked_sub(data_col).and_then(|column| axis_path(&table.col_items, column as usize));
        let grand = |items: &[calc_doc_model::pivot::PivotAxisItem]| items.last().is_some_and(|item| item.kind == "grand");
        let region = AreaRegion {
            label: at.row() < data_row || at.column() < data_col,
            data: at.row() >= data_row && at.column() >= data_col,
            grand_row: at.row() == last.row() && grand(&table.row_items),
            grand_col: at.column() == last.column() && grand(&table.col_items),
            row_fields: &table.row_fields,
            column_fields: &table.column_fields,
            row_data: row_axis.as_ref().map(|(_, data)| *data),
            row_path: row_axis.map(|(path, _)| path),
            col_data: col_axis.as_ref().map(|(_, data)| *data),
            col_path: col_axis.map(|(path, _)| path),
        };
        table.formats.iter().any(|format| {
            format.area.as_ref().is_none_or(|area| area_may_cover(area, &region))
                && format.attributes.get("dxfId").and_then(|id| id.parse::<usize>().ok())
                    .and_then(|id| self.styles().differential_formats.get(id))
                    .and_then(|dxf| dxf.font.as_ref())
                    .is_some_and(|font| !font.bold && !font.bold_off)
        })
    }
}

/// The styles of a sheet's PivotTables, prepared for one revision. In the order of the sheet's PivotTables.
pub(crate) struct PivotLooks(Vec<(GridArea, Option<PivotDress>)>);

impl PivotLooks {
    pub(crate) fn new(host: &HostState, sheet: SheetId) -> Self {
        let tables = host.model().definitions().pivots().sheet(sheet).map(|sheet| sheet.tables.as_slice()).unwrap_or_default();
        Self(tables.iter().map(|table| (crate::pivot::output_extent(table), PivotDress::new(table, host.styles()))).collect())
    }

    /// What the style of the PivotTable whose cells or report filters hold `at` gives it.
    pub(crate) fn look(&self, host: &HostState, at: CellKey) -> Option<PivotStyleLook> {
        let place = self.0.iter().position(|(area, _)| area.contains(at))?;
        let table = host.model().definitions().pivots().sheet(at.sheet())?.tables.get(place)?;
        let mut look = match &self.0[place].1 {
            Some(dress) => dress.look(at, host.theme_colours())?,
            None => host.bare_pivot_look(table, at)?,
        };
        // A format that the cell has itself stays.
        let styles = host.styles();
        let format = styles.cell_formats.get(host.cell_style(at) as usize)?;
        let parent = format.xf_id.and_then(|id| styles.cell_style_formats.get(id as usize));
        let part = |own: Option<u32>, parents: Option<u32>| own.or(parents).unwrap_or(0);
        let font = part(format.font_id, parent.and_then(|parent| parent.font_id));
        if font != 0 {
            let plain = styles.fonts.get(font as usize).is_some_and(|font| !font.bold && !font.bold_off);
            (look.font_color, look.italic) = (None, None);
            look.bold = look.bold.filter(|_| plain && host.area_format_leaves_bold(table, at));
        }
        if part(format.fill_id, parent.and_then(|parent| parent.fill_id)) != 0 {
            look.fill = None;
        }
        keep_own_edges(&mut look, styles.borders.get(part(format.border_id, parent.and_then(|parent| parent.border_id)) as usize));
        Some(look)
    }
}

#[cfg(test)]
mod tests {
    use super::{AreaRegion, PivotStyleLook, area_may_cover, display_number_code, edge, keep_own_edges, rgb};
    use calc_doc::pivot::PivotFormatArea;

    fn area(pairs: &[(&str, &str)]) -> PivotFormatArea {
        PivotFormatArea {
            attributes: pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            references: Vec::new(),
        }
    }

    /// A format whose pivotArea covers only part of the table does not apply to cells outside it (dc-8wp.12).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8wp_12__area_coverage_is_partial() {
        let header = AreaRegion { label: true, data: false, grand_row: false, grand_col: false, ..Default::default() };
        let body = AreaRegion { label: false, data: true, grand_row: false, grand_col: false, ..Default::default() };
        let grand_row = AreaRegion { label: false, data: true, grand_row: true, grand_col: false, ..Default::default() };
        // Default area: the data body only.
        let data = area(&[("outline", "0")]);
        assert!(area_may_cover(&data, &body));
        assert!(!area_may_cover(&data, &header));
        // Label-only area.
        let labels = area(&[("dataOnly", "0"), ("labelOnly", "1")]);
        assert!(area_may_cover(&labels, &header));
        assert!(!area_may_cover(&labels, &body));
        // The grand-total row alone.
        let grand = area(&[("dataOnly", "0"), ("labelOnly", "1"), ("grandRow", "1")]);
        assert!(!area_may_cover(&grand, &header));
        assert!(area_may_cover(&grand, &AreaRegion { label: true, ..grand_row.clone() }));
        // The whole table.
        assert!(area_may_cover(&area(&[("type", "all")]), &header));
        assert!(area_may_cover(&area(&[("type", "all")]), &body));
    }

    /// A no-style pivot's drawn edges give way to the cell's own thin border (dc-osvug).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_osvug__own_edges_win_over_drawn_edges() {
        let mut look = PivotStyleLook::default();
        for side in 0..4 {
            look.borders[side] = Some(edge("thin", rgb("FFABABAB")));
        }
        let own = calc_doc_model::Border {
            top: Some(calc_doc_model::BorderEdge { style: Some("thin".into()), color: None }),
            left: Some(calc_doc_model::BorderEdge { style: Some("none".into()), color: None }),
            ..Default::default()
        };
        keep_own_edges(&mut look, Some(&own));
        assert!(look.borders[1].is_none(), "own top edge kept");
        assert!(look.borders[0].is_some() && look.borders[2].is_some() && look.borders[3].is_some());
    }

    /// A reference that lists one item of a field covers only the cells under that item (dc-bqxei).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bqxei__reference_selects_one_item() {
        use calc_doc::pivot::PivotFormatReference;
        let reference = |field: &str, items: &[u32]| PivotFormatReference {
            attributes: [("field".to_string(), field.to_string())].into(),
            items: items.to_vec(),
        };
        let mut one_item = area(&[("dataOnly", "0"), ("labelOnly", "1")]);
        one_item.references.push(reference("0", &[2]));
        let row_fields = [0, 1];
        let cell = |item: u32| AreaRegion {
            label: true,
            row_fields: &row_fields,
            row_path: Some(vec![item]),
            ..Default::default()
        };
        assert!(area_may_cover(&one_item, &cell(2)));
        assert!(!area_may_cover(&one_item, &cell(1)));
        // A header cell has no row item: a row-field reference does not select it.
        assert!(!area_may_cover(&one_item, &AreaRegion { label: true, row_fields: &row_fields, ..Default::default() }));
        // A data-field reference selects by the cell's data index.
        let columns = [-2];
        let mut measure = area(&[]);
        measure.references.push(reference("4294967294", &[1]));
        let data = |index: u32| AreaRegion { data: true, column_fields: &columns, col_data: Some(index), ..Default::default() };
        assert!(area_may_cover(&measure, &data(1)));
        assert!(!area_may_cover(&measure, &data(0)));
    }

    /// Format constructs without captured spelling evidence must not acquire an inferred override.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_8wp_12__unmeasured_number_code_syntax_is_refused() {
        for code in [r"0*\-", r"0_)", r"0\a", "0\\", "[Red", "\"unfinished"] {
            assert!(display_number_code(code).is_none(), "{code}");
        }
    }
}
