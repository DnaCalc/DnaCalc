//! Measured built-in layers for captured worksheet pivot layouts.
//! These layers are presentation only; cell formats and saved pivot records remain unchanged.
use crate::HostState;
use calc_doc_model::{BorderEdge, StyleColor};
use calc_value::CellKey;

/// The supported pivot style additions, before conditional formatting.
#[derive(Clone, Debug, Default)]
pub struct PivotStyleLook {
    /// Pivot style override for font weight.
    pub bold: Option<bool>,
    /// Pivot style override for font color.
    pub font_color: Option<StyleColor>,
    /// Pivot style override for the cell fill color.
    pub fill: Option<StyleColor>,
    /// Left, top, bottom, right. An absent edge leaves the cell's own edge in place.
    pub borders: [Option<BorderEdge>; 4],
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Preset {
    Light1,
    Light8,
    Light12,
    Light16,
    Light21,
    Medium1,
    Medium2,
    Medium9,
    Medium14,
    Medium28,
    Dark1,
    Dark6,
    Dark11,
    /// A table with no style name: Excel's DisplayFormat draws grid-style rules (measured, M2 style-none).
    Bare,
}

fn theme(index: u32, tint: &str) -> StyleColor {
    StyleColor {
        theme: Some(index.to_string()),
        tint: Some(tint.into()),
        ..Default::default()
    }
}
fn rgb(color: &str) -> StyleColor {
    StyleColor {
        rgb: Some(color.into()),
        ..Default::default()
    }
}
fn pivot_tint(host: &HostState, index: u32, percent: i8) -> Option<StyleColor> {
    let base = calc_doc::look::rgb_triple(&theme(index, "0"), host.theme_colours())?;
    let (r, g, b) = calc_doc::look::pivot_style_tint(base, percent);
    Some(rgb(&format!("FF{r:02X}{g:02X}{b:02X}")))
}
fn edge(style: &str, color: StyleColor) -> BorderEdge {
    BorderEdge {
        style: Some(style.into()),
        color: Some(color),
    }
}
/// The page filter block: one page field sits two rows above the table, in its first two columns.
fn in_page_block(table: &calc_doc_model::pivot::PivotTable, at: CellKey) -> bool {
    let first = table.area.first();
    table.page_fields.len() == 1
        && table.location.get("rowPageCount").map(String::as_str) == Some("1")
        && at.sheet() == first.sheet()
        && first.row() >= 2
        && at.row() == first.row() - 2
        && (at.column() == first.column() || at.column() == first.column() + 1)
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

    /// The supported preset's style layer for this cell. Unsupported shapes and area formats
    /// leave the stored appearance alone until their precedence is modelled.
    pub fn pivot_style_look(&self, at: CellKey) -> Option<PivotStyleLook> {
        let state = self.model().definitions().pivots();
        let mut tables = state
            .sheet(at.sheet())?
            .tables
            .iter()
            .filter(|table| table.area.contains(at) || in_page_block(table, at));
        let table = tables.next()?;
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
        if tables.next().is_some()
            || (!column_layout && !row_layout && !crossed_layout && !rows_layout)
            || !(table.page_fields.is_empty() || rows_layout && table.page_fields.len() == 1)
            || !table.filters.is_empty()
            || !table.unsupported.is_empty()
        {
            return None;
        }
        let style = table.style.as_ref()?;
        let preset = match style.attributes.get("name").map_or("", String::as_str) {
            "" => Preset::Bare,
            "PivotStyleLight1" => Preset::Light1,
            "PivotStyleLight8" => Preset::Light8,
            "PivotStyleLight12" => Preset::Light12,
            "PivotStyleLight16" => Preset::Light16,
            "PivotStyleLight21" => Preset::Light21,
            "PivotStyleMedium1" => Preset::Medium1,
            "PivotStyleMedium2" => Preset::Medium2,
            "PivotStyleMedium9" => Preset::Medium9,
            "PivotStyleMedium14" => Preset::Medium14,
            "PivotStyleMedium28" => Preset::Medium28,
            "PivotStyleDark1" => Preset::Dark1,
            "PivotStyleDark6" => Preset::Dark6,
            "PivotStyleDark11" => Preset::Dark11,
            _ => return None,
        };
        if !table.page_fields.is_empty() && preset != Preset::Medium2 {
            return None;
        }
        if !table.area.contains(at) {
            // The page filter cell (Medium2, measured): a thin accent rule above and below.
            let rule = || pivot_tint(self, 4, 80).map(|color| edge("thin", color));
            let mut look = PivotStyleLook::default();
            look.borders[1] = rule();
            look.borders[2] = rule();
            return Some(look);
        }
        let light = matches!(
            preset,
            Preset::Light1 | Preset::Light8 | Preset::Light12 | Preset::Light16 | Preset::Light21
        );
        let dark = matches!(preset, Preset::Dark1 | Preset::Dark6 | Preset::Dark11);
        let header = flag(style, "showColHeaders")?;
        let row_headers = flag(style, "showRowHeaders")?;
        let rows = flag(style, "showRowStripes")?;
        let columns = flag(style, "showColStripes")?;
        let _last_column = flag(style, "showLastColumn")?;
        if rows && columns && preset != Preset::Medium9
            || (row_layout || crossed_layout || rows_layout)
                && (rows || columns || !header || !row_headers)
        {
            return None;
        }
        if !matches!(preset, Preset::Light16 | Preset::Medium9) && (rows || columns) {
            return None;
        }
        if (dark || preset == Preset::Light12) && (!header || !row_headers) {
            return None;
        }
        // The fixed neutral colours below are measured with a white background and black text.
        let neutral = matches!(
            preset,
            Preset::Light1 | Preset::Light8 | Preset::Medium1 | Preset::Dark1 | Preset::Dark11
        );
        if (neutral || preset == Preset::Light16 && (rows || columns))
            && self
                .resolved_style_color(&StyleColor {
                    theme: Some("0".into()),
                    ..Default::default()
                })
                .is_none_or(|color| !color.eq_ignore_ascii_case("#ffffff"))
        {
            return None;
        }
        if neutral
            && self
                .resolved_style_color(&StyleColor {
                    theme: Some("1".into()),
                    ..Default::default()
                })
                .is_none_or(|color| !color.eq_ignore_ascii_case("#000000"))
        {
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
        let styles = self.styles();
        let xf = styles.cell_formats.get(self.cell_style(at) as usize)?;
        let parent = xf
            .xf_id
            .and_then(|id| styles.cell_style_formats.get(id as usize));
        let font = xf
            .font_id
            .or_else(|| parent.and_then(|p| p.font_id))
            .unwrap_or(0);
        let fill = xf
            .fill_id
            .or_else(|| parent.and_then(|p| p.fill_id))
            .unwrap_or(0);
        let border = xf
            .border_id
            .or_else(|| parent.and_then(|p| p.border_id))
            .unwrap_or(0);
        let mut look = PivotStyleLook::default();
        let row = at.row();
        let last = table.area.last();
        if preset == Preset::Bare {
            if !header || !row_headers || rows || columns {
                return None;
            }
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
            keep_own_edges(&mut look, styles.borders.get(border as usize));
            return Some(look);
        }
        let is_header = row < data_row && header;
        let is_total = row == last.row();
        let subtotal_at = |row| {
            (row_layout || rows_layout || column_layout)
                && (data_row..last.row()).contains(&row)
                && {
                    let item = &table.row_items[(row - data_row) as usize];
                    item.kind != "blank"
                        && (item.repeat as usize)
                            .checked_add(item.indexes.len())
                            .is_some_and(|depth| depth < table.row_fields.len())
                }
        };
        let is_subtotal = subtotal_at(row);
        // Tabular form, two row fields: a "Total" row of a group, and the label cell that starts a group.
        let item_at = |row: u32| {
            (rows_layout && (data_row..last.row()).contains(&row))
                .then(|| &table.row_items[(row - data_row) as usize])
        };
        let is_group_total = item_at(row).is_some_and(|item| item.kind == "default");
        let group_start_at = |row: u32| {
            table.row_fields.len() == 2
                && at.column() == first.column()
                && item_at(row).is_some_and(|item| {
                    item.kind == "data" && item.repeat == 0 && item.indexes.len() == 2
                })
        };
        let muted = matches!(preset, Preset::Medium1 | Preset::Medium2);
        // A pivot-area format whose font leaves bold unset: Excel saves the cell with a full font, but the
        // preset's bold still shows (M2 area-column-range, area-data-body, area-label-range).
        let row_axis = (row >= data_row).then(|| axis_path(&table.row_items, (row - data_row) as usize)).flatten();
        let col_axis = (at.column() >= data_col)
            .then(|| axis_path(&table.col_items, (at.column() - data_col) as usize))
            .flatten();
        let region = AreaRegion {
            label: row < data_row || at.column() < data_col,
            data: row >= data_row && at.column() >= data_col,
            grand_row: is_total,
            grand_col: at.column() == table.area.last().column(),
            row_fields: &table.row_fields,
            column_fields: &table.column_fields,
            row_data: row_axis.as_ref().map(|(_, d)| *d),
            row_path: row_axis.map(|(p, _)| p),
            col_data: col_axis.as_ref().map(|(_, d)| *d),
            col_path: col_axis.map(|(p, _)| p),
        };
        let area_font_leaves_bold = table.formats.iter().any(|format| {
            format.area.as_ref().is_none_or(|area| area_may_cover(area, &region))
                && format
                .attributes
                .get("dxfId")
                .and_then(|id| id.parse::<usize>().ok())
                .and_then(|id| styles.differential_formats.get(id))
                .and_then(|dxf| dxf.font.as_ref())
                .is_some_and(|font| !font.bold && !font.bold_off)
        }) && styles
            .fonts
            .get(font as usize)
            .is_some_and(|f| !f.bold && !f.bold_off);
        if (font == 0 || area_font_leaves_bold)
            && (is_total
                || is_header && (!muted || column_layout && at == first)
                || is_subtotal && !muted
                || is_group_total && preset == Preset::Medium2
                || preset == Preset::Medium28 && at.column() == first.column())
        {
            look.bold = Some(true);
        }
        if !light
            && font == 0
            && (is_header
                || muted && is_subtotal
                || preset == Preset::Medium2 && group_start_at(row)
                || dark && is_total)
        {
            look.font_color = Some(theme(0, "0"));
        }
        if preset == Preset::Medium28 && font == 0 {
            // Captured Medium28 (M2 style-rows/style-cols): accent-6 text, black on subtotal rows.
            look.font_color = Some(if is_subtotal {
                theme(1, "0")
            } else {
                theme(9, "-0.249977111117893")
            });
        }
        if preset == Preset::Light12 && font == 0 && !is_header && !is_total && !is_subtotal {
            look.font_color = pivot_tint(self, 7, -25);
        }
        if fill == 0 {
            if preset == Preset::Light16 && (is_header || is_total) {
                look.fill = Some(theme(4, "0.7999816888943144"));
            } else if preset == Preset::Light21 && (is_header || is_total) {
                look.fill = Some(theme(9, "0.7999816888943144"));
            } else if preset == Preset::Light1 && is_total {
                look.fill = Some(theme(0, "0"));
            } else if preset == Preset::Light8 && is_subtotal {
                look.fill = Some(rgb("FFD9D9D9"));
            } else if preset == Preset::Light12 && is_subtotal {
                look.fill = pivot_tint(self, 7, 80);
            } else if preset == Preset::Dark1 {
                look.fill = Some(rgb(if is_header || is_total {
                    "FF808080"
                } else if is_subtotal {
                    "FFD9D9D9"
                } else {
                    "FFBFBFBF"
                }));
            } else if preset == Preset::Dark6 {
                look.fill = Some(theme(
                    8,
                    if is_header || is_total {
                        "-0.499984740745262"
                    } else if is_subtotal {
                        "0.7999816888943144"
                    } else {
                        "0.5999938962981048"
                    },
                ));
            } else if preset == Preset::Dark11 {
                look.fill = if is_header || is_total {
                    Some(rgb("FF404040"))
                } else if is_subtotal {
                    pivot_tint(self, 6, 60)
                } else {
                    pivot_tint(self, 6, 80)
                };
            } else if preset == Preset::Medium28 {
                look.fill = Some(if at.column() == first.column() {
                    theme(9, "0.5999938962981048")
                } else {
                    theme(9, "0.7999816888943144")
                });
            } else if preset == Preset::Medium1 && is_header {
                look.fill = Some(rgb("FF808080"));
            } else if preset == Preset::Medium1 && is_subtotal {
                look.fill = Some(rgb("FFA6A6A6"));
            } else if preset == Preset::Medium2 && is_header {
                look.fill = Some(theme(4, "-0.249977111117893"));
            } else if preset == Preset::Medium2 && (is_subtotal || group_start_at(row)) {
                look.fill = pivot_tint(self, 4, 40);
            } else if matches!(preset, Preset::Medium9 | Preset::Medium14) && is_header {
                look.fill = Some(theme(if preset == Preset::Medium14 { 9 } else { 4 }, "0"));
            } else if matches!(preset, Preset::Medium9 | Preset::Medium14) && is_subtotal {
                look.fill = Some(theme(
                    if preset == Preset::Medium14 { 9 } else { 4 },
                    "0.7999816888943144",
                ));
            } else if preset == Preset::Light16
                && at.row() >= data_row
                && at.row() < table.area.last().row()
            {
                let row_band = rows && (at.row() - data_row) % 2 == 0;
                let col_band = columns
                    && at.column() >= data_col
                    && at.column() < table.area.last().column()
                    && (at.column() - data_col) % 2 == 0;
                if row_band || col_band {
                    look.fill = Some(rgb("FFD9D9D9"));
                }
            }
        }
        {
            match preset {
                Preset::Bare => unreachable!("handled above"),
                Preset::Light12 => {
                    let col = at.column();
                    let outline = || Some(edge("medium", theme(7, "0")));
                    let label_divider = || Some(edge("thin", theme(7, "0")));
                    let header_divider = || Some(edge("thin", theme(0, "0")));
                    let body_divider = pivot_tint(self, 7, 80).map(|color| edge("thin", color));
                    let last_header = is_header && row + 1 == data_row;
                    if col == data_col {
                        look.borders[0] = label_divider();
                    } else if col == first.column() && (is_header || is_total) {
                        look.borders[0] = outline();
                    }
                    if col == first.column() {
                        look.borders[3] = label_divider();
                    } else if col == last.column() && (last_header || is_total) {
                        look.borders[3] = outline();
                    }
                    look.borders[1] = if row == first.row() || row == data_row || is_total {
                        outline()
                    } else if is_header {
                        header_divider()
                    } else {
                        body_divider.clone()
                    };
                    look.borders[2] = if last_header || row + 1 >= last.row() {
                        outline()
                    } else if is_header {
                        header_divider()
                    } else {
                        body_divider
                    };
                }
                Preset::Light16 => {
                    let rule_below = |row| {
                        (header && row + 1 == data_row) || row + 1 == last.row() || subtotal_at(row)
                    };
                    for (side, upper_row) in [(1, row - 1), (2, row)] {
                        if rule_below(upper_row) {
                            look.borders[side] =
                                pivot_tint(self, 4, 40).map(|color| edge("thin", color));
                        }
                    }
                    if columns && row >= data_row {
                        let vertical = edge("thin", rgb("FFBFBFBF"));
                        if at.column() >= data_col {
                            look.borders[0] = Some(vertical.clone());
                        }
                        if at.column() < last.column() {
                            look.borders[3] = Some(vertical);
                        }
                    }
                }
                Preset::Dark6 => {
                    let rule_below = |upper_row| {
                        if !(first.row()..last.row()).contains(&upper_row) {
                            return None;
                        }
                        let tint = if upper_row + 1 < data_row {
                            -50
                        } else if upper_row + 1 == data_row {
                            0
                        } else if subtotal_at(upper_row) || subtotal_at(upper_row + 1) {
                            40
                        } else {
                            80
                        };
                        pivot_tint(self, 8, tint).map(|color| edge("thin", color))
                    };
                    look.borders[1] = rule_below(row - 1);
                    look.borders[2] = rule_below(row);
                }
                Preset::Dark11 => {
                    let outer = edge("medium", rgb("FF808080"));
                    for (side, on_perimeter) in [
                        at.column() == first.column(),
                        row == first.row(),
                        is_total,
                        at.column() == last.column(),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if on_perimeter {
                            look.borders[side] = Some(outer.clone());
                        }
                    }
                    if subtotal_at(row - 1) {
                        look.borders[1] =
                            pivot_tint(self, 6, 80).map(|color| edge("medium", color));
                    }
                    if is_subtotal {
                        look.borders[2] =
                            pivot_tint(self, 6, 80).map(|color| edge("medium", color));
                    }
                }
                Preset::Medium9 | Preset::Medium14 => {
                    // Captured Medium9/Medium14 rules (M2 style-rows/style-cols): the accent's
                    // darker shade draws a medium rule over the first row (with column headers),
                    // a thin rule above the grand total row and a medium rule under it.
                    let color = || {
                        theme(
                            if preset == Preset::Medium14 { 9 } else { 4 },
                            "-0.249977111117893",
                        )
                    };
                    if preset == Preset::Medium9 {
                        // Stripes (M2 option-medium9-row/column-stripes): thin tint-40 rules between the
                        // header and the data rows, between data rows, and beside data columns.
                        let stripe = || pivot_tint(self, 4, 40).map(|color| edge("thin", color));
                        if rows {
                            for (side, upper_row) in [(1, row.wrapping_sub(1)), (2, row)] {
                                if upper_row.wrapping_add(1) >= data_row
                                    && upper_row + 2 <= last.row()
                                {
                                    look.borders[side] = stripe();
                                }
                            }
                        }
                        if columns && row >= data_row {
                            if at.column() >= data_col {
                                look.borders[0] = stripe();
                            }
                            if at.column() < last.column() {
                                look.borders[3] = stripe();
                            }
                        }
                    }
                    if header && row == first.row() {
                        look.borders[1] = Some(edge("medium", color()));
                    }
                    if row + 1 == last.row() {
                        look.borders[2] = Some(edge("thin", color()));
                    }
                    if is_total {
                        look.borders[1] = Some(edge("thin", color()));
                        look.borders[2] = Some(edge("medium", color()));
                    }
                }
                Preset::Medium1 | Preset::Medium2 => {
                    // Captured Medium1/Medium2 rules (M2 style-rows/style-cols): every horizontal
                    // boundary inside the table is a thin light rule; the boundary under a
                    // non-final header row is the dark colour; Medium2 draws the boundary between the
                    // last header row and the data body in tint-60 over the measured data columns;
                    // the one above the grand total row is a dark double rule.
                    let col = at.column();
                    let medium1 = preset == Preset::Medium1;
                    let rule_below = |upper_row: u32| {
                        if !(first.row()..last.row()).contains(&upper_row) {
                            return None;
                        }
                        let dark = if medium1 {
                            rgb("FF808080")
                        } else {
                            theme(4, "-0.249977111117893")
                        };
                        if upper_row + 1 == last.row() {
                            Some(edge("double", dark))
                        } else if upper_row + 1 < data_row {
                            Some(edge("thin", dark))
                        } else if !medium1
                            && group_start_at(upper_row)
                            && item_at(upper_row + 1).is_none_or(|item| item.kind != "default")
                        {
                            pivot_tint(self, 4, 40).map(|color| edge("thin", color))
                        } else if medium1 {
                            Some(edge("thin", rgb("FFD9D9D9")))
                        } else {
                            let measured = upper_row + 1 == data_row
                                && col >= data_col
                                && (row_layout || col < last.column());
                            pivot_tint(self, 4, if measured { 60 } else { 80 })
                                .map(|color| edge("thin", color))
                        }
                    };
                    look.borders[1] = rule_below(row.wrapping_sub(1));
                    look.borders[2] = rule_below(row);
                }
                Preset::Medium28 => {
                    // White thin rules between the data columns and under the header block.
                    let white = || Some(edge("thin", rgb("FFFFFFFF")));
                    if at.column() >= data_col {
                        look.borders[0] = white();
                    }
                    if at.column() < last.column() {
                        look.borders[3] = white();
                    }
                    if row.wrapping_add(1) == data_row {
                        look.borders[2] = white();
                    }
                    if row == data_row {
                        look.borders[1] = white();
                    }
                }
                Preset::Light8 => {
                    // Captured Light8 rules (M2 style-rows/style-cols): medium 808080 around the header block
                    // and the total row, thin white between header rows, thin D9D9D9 between body rows, and a
                    // thin 808080 divider between the label column and the data.
                    let dark = || rgb("FF808080");
                    let rule_below = |upper_row: u32| {
                        if upper_row.wrapping_add(1) == first.row() || upper_row == last.row() {
                            Some(edge("medium", dark()))
                        } else if !(first.row()..last.row()).contains(&upper_row) {
                            None
                        } else if upper_row + 1 == data_row || upper_row + 1 == last.row() {
                            Some(edge("medium", dark()))
                        } else if upper_row + 1 < data_row {
                            Some(edge("thin", rgb("FFFFFFFF")))
                        } else {
                            Some(edge("thin", rgb("FFD9D9D9")))
                        }
                    };
                    look.borders[1] = rule_below(row.wrapping_sub(1));
                    look.borders[2] = rule_below(row);
                    let col = at.column();
                    if col == data_col {
                        look.borders[0] = Some(edge("thin", dark()));
                    } else if col == first.column() && (is_header || is_total) {
                        look.borders[0] = Some(edge("medium", dark()));
                    }
                    if col + 1 == data_col {
                        look.borders[3] = Some(edge("thin", dark()));
                    } else if col == last.column() && (is_header || is_total) {
                        look.borders[3] = Some(edge("medium", dark()));
                    }
                }
                Preset::Light1 | Preset::Light21 | Preset::Dark1 => {
                    // Captured horizontal rules (M2 style-rows/style-cols). Light1: thin 808080 around
                    // the table, under the last header row and above the total row, thin D9D9D9
                    // elsewhere. Light21: thin accent-6 tint-40 under the last header row, under each
                    // subtotal row and above the total row. Dark1: A6A6A6 next to subtotal rows,
                    // 808080 under a non-final header row, D9D9D9 elsewhere.
                    let rule_below = |upper_row: u32| {
                        let inside = (first.row()..last.row()).contains(&upper_row);
                        match preset {
                            Preset::Light1 => {
                                let dark = rgb("FF808080");
                                if upper_row.wrapping_add(1) == first.row()
                                    || upper_row == last.row()
                                {
                                    Some(edge("thin", dark))
                                } else if !inside {
                                    None
                                } else if upper_row + 1 == last.row() || upper_row + 1 == data_row {
                                    Some(edge("thin", dark))
                                } else {
                                    Some(edge("thin", rgb("FFD9D9D9")))
                                }
                            }
                            Preset::Light21 => (inside
                                && (upper_row + 1 == data_row
                                    || upper_row + 1 == last.row()
                                    || subtotal_at(upper_row)))
                            .then(|| pivot_tint(self, 9, 40))
                            .flatten()
                            .map(|color| edge("thin", color)),
                            _ => inside.then(|| {
                                let color = if subtotal_at(upper_row) || subtotal_at(upper_row + 1)
                                {
                                    "FFA6A6A6"
                                } else if upper_row + 1 < data_row {
                                    "FF808080"
                                } else {
                                    "FFD9D9D9"
                                };
                                edge("thin", rgb(color))
                            }),
                        }
                    };
                    look.borders[1] = rule_below(row.wrapping_sub(1));
                    look.borders[2] = rule_below(row);
                }
            }
        }
        keep_own_edges(&mut look, styles.borders.get(border as usize));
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
