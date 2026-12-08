//! BIFF8 PivotTable views (MS-XLS 2.1.7.20.5 PIVOTVIEW) written as pivotTableDefinition parts
//! over the caches the converter retained (pivot_cache.rs): SxView (2.4.313), Sxvd (2.4.309),
//! SXVI (2.4.312), SXVDEx (2.4.310), SxIvd (2.4.292), SXPI (2.4.298), SXDI (2.4.278), SXLI
//! (2.4.293), SXEx (2.4.282), QsiSXTag (2.4.211) and SXViewEx9 (2.4.315).
//!
//! A view is written only when every record of its core is read completely: an OLAP view, a view
//! with Excel 2007 additions (SXAddl), calculated items or fields, blank or block-total lines, or
//! a cache the converter did not keep stays unread and counted. The view's formats (SxFormat and
//! its rules) and selections (SxSelect) are not converted; those records stay counted, while
//! the cells they formatted keep their own cell formats.
use super::records::Record;
use super::strings::Pieces;
use crate::save::text::xstring_attribute;
use std::collections::BTreeMap;

pub(crate) const SXVIEW: u16 = 0x00B0;
const SXVD: u16 = 0x00B1;
const SXVI: u16 = 0x00B2;
const SXIVD: u16 = 0x00B4;
const SXLI: u16 = 0x00B5;
const SXPI: u16 = 0x00B6;
const SXDI: u16 = 0x00C5;
const SXEX: u16 = 0x00F1;
const SXRULE: u16 = 0x00F0;
const SXFILT: u16 = 0x00F2;
const SXDXF: u16 = 0x00F4;
const SXITM: u16 = 0x00F5;
const SXSELECT: u16 = 0x00F7;
const SXFORMAT: u16 = 0x00FB;
const SXVDEX: u16 = 0x0100;
const QSISXTAG: u16 = 0x0802;
const SXVIEWEX9: u16 = 0x0810;
const SXADDL: u16 = 0x0864;
const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

/// What a retained cache offers a view: the number of shared items of each cache field.
pub(crate) struct CacheShape {
    pub(crate) items: Vec<usize>,
}

/// A written view: its pivotTableDefinition part, the cache it uses and the record types it read.
pub(crate) struct Written {
    pub(crate) xml: Vec<u8>,
    pub(crate) cache: usize,
    pub(crate) read: Vec<u16>,
}

struct Item {
    kind: i16,
    flags: u16,
    cache: i16,
    name: Option<Vec<u16>>,
}

struct Field {
    axis: u16,
    subtotals: u16,
    name: Option<Vec<u16>>,
    items: Vec<Item>,
    ex: u32,
    sort_by: i16,
    rank_by: i16,
    format: u16,
    subtotal_name: Option<Vec<u16>>,
}

struct DataItem {
    field: i16,
    function: i16,
    show_as: i16,
    base_field: i16,
    base_item: i16,
    format: u16,
    name: Option<Vec<u16>>,
}

struct Line {
    same: usize,
    kind: u16,
    data: u16,
    indexes: Vec<i16>,
}

struct Extra {
    flags: [u16; 2],
    page_rows: u16,
    page_columns: u16,
    error: Option<Vec<u16>>,
    null: Option<Vec<u16>>,
    tag: Option<Vec<u16>>,
    page_style: Option<Vec<u16>>,
    table_style: Option<Vec<u16>>,
    vacated_style: Option<Vec<u16>>,
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// An XLUnicodeStringNoCch of `count` characters (0xFFFF: none).
fn no_cch(p: &mut Pieces<'_>, count: u16) -> Option<Option<Vec<u16>>> {
    if count == 0xFFFF {
        return Some(None);
    }
    let flags = p.u8("a pivot string").ok()?;
    if flags & !1 != 0 {
        return None;
    }
    Some(Some(p.characters(usize::from(count), flags & 1 != 0, "a pivot string").ok()?))
}

fn field(records: &[Record<'_>], at: &mut usize, cache_items: usize) -> Option<Field> {
    let vd = records.get(*at)?;
    if vd.id != SXVD {
        return None;
    }
    let mut p = Pieces::new(vd);
    let axis = p.u16("Sxvd").ok()?;
    let count_sub = p.u16("Sxvd").ok()?;
    let subtotals = p.u16("Sxvd").ok()?;
    let items = p.u16("Sxvd").ok()? as i16;
    let length = p.u16("Sxvd").ok()?;
    let name = no_cch(&mut p, length)?;
    // The reserved bits of sxaxis and grbitSub are ignored, as MS-XLS says.
    let (axis, subtotals) = (axis & 0x000F, subtotals & 0x0FFF);
    if !p.done() || u32::from(count_sub) != subtotals.count_ones() || items < 0
        || name.as_ref().is_some_and(|n| n.is_empty() || n.len() > 255) {
        return None;
    }
    *at += 1;
    let mut list = Vec::with_capacity(items as usize);
    for _ in 0..items {
        let vi = records.get(*at)?;
        if vi.id != SXVI {
            return None;
        }
        let mut p = Pieces::new(vi);
        let kind = p.u16("SXVI").ok()? as i16;
        let flags = p.u16("SXVI").ok()?;
        let cache = p.u16("SXVI").ok()? as i16;
        let length = p.u16("SXVI").ok()?;
        let name = no_cch(&mut p, length)?;
        // fFormula (a calculated item) is not converted; the reserved bits are ignored.
        let flags = flags & 0x001B;
        if !p.done() || !(0..=12).contains(&kind) || flags & 0x0008 != 0
            || (kind == 0) != (cache >= 0) || (kind != 0 && flags != 0)
            || (kind == 0 && cache as usize >= cache_items)
            || name.as_ref().is_some_and(|n| n.len() > 254) {
            return None;
        }
        list.push(Item { kind, flags, cache, name });
        *at += 1;
    }
    let data_items = list.iter().filter(|i| i.kind == 0).count();
    if data_items != 0 && data_items != cache_items {
        return None;
    }
    let mut cache_seen = vec![false; cache_items];
    for item in list.iter().filter(|i| i.kind == 0) {
        if std::mem::replace(&mut cache_seen[item.cache as usize], true) {
            return None;
        }
    }
    let ex = records.get(*at)?;
    if ex.id != SXVDEX {
        return None;
    }
    let mut p = Pieces::new(ex);
    let flags = p.u32("SXVDEx").ok()?;
    let sort_by = p.u16("SXVDEx").ok()? as i16;
    let rank_by = p.u16("SXVDEx").ok()? as i16;
    let format = p.u16("SXVDEx").ok()?;
    let subtotal_name = if p.done() {
        None
    } else {
        let count = p.u16("SXVDEx_Opt").ok()?;
        p.skip(8, "SXVDEx_Opt").ok()?;
        no_cch(&mut p, count)?
    };
    // fServerBased (no server source here), fCalculatedField and fHideNewItems (OLAP only) are
    // not converted; the reserved bits are ignored.
    let flags = flags & !0x001F_0140;
    if !p.done() || flags & 0x0000_A080 != 0 {
        return None;
    }
    *at += 1;
    Some(Field { axis, subtotals, name, items: list, ex: flags, sort_by, rank_by, format, subtotal_name })
}

fn lines(record: &Record<'_>, count: u16, depth: u16) -> Option<Vec<Line>> {
    let bytes = record.joined();
    let size = 8 + 2 * usize::from(depth);
    if bytes.len() != usize::from(count) * size {
        return None;
    }
    let mut out = Vec::with_capacity(usize::from(count));
    for chunk in bytes.chunks_exact(size) {
        let same = word(chunk, 0)? as i16;
        let kind = word(chunk, 2)? & 0x7FFF;
        let shown = word(chunk, 4)? as i16;
        let flags = word(chunk, 6)?;
        let grand = flags & 0x0800 != 0;
        // fBlock lines and blank lines have no conversion here.
        if flags & 0x0400 != 0 || kind == 14 || kind > 14 || grand != (kind == 13)
            || same < 0 || shown < 0 || shown as u16 > depth.max(1) || same > shown
            || (grand && (same != 0 || shown != 1)) {
            return None;
        }
        let indexes: Vec<i16> = (0..usize::from(depth)).map(|k| word(chunk, 8 + 2 * k).map(|w| w as i16))
            .collect::<Option<_>>()?;
        let shown = shown as usize;
        let shown_indexes = if grand { vec![indexes.first().copied().unwrap_or(0)] } else { indexes[..shown].to_vec() };
        // 0x7FFF (an entry with no pivot item) has no conversion here.
        if !grand && shown_indexes.iter().any(|&x| !(0..=0x7EF4).contains(&x)) {
            return None;
        }
        out.push(Line { same: same as usize, kind, data: (flags >> 1) & 0xFF, indexes: shown_indexes });
    }
    Some(out)
}

fn extra(record: &Record<'_>) -> Option<Extra> {
    let mut p = Pieces::new(record);
    let mut w = [0u16; 12];
    for slot in &mut w {
        *slot = p.u16("SXEx").ok()?;
    }
    // csxformat and csxselect count the SxFormat and SxSelect records after this one.
    let [_, error, null, tag, _, page_rows, page_columns, layout, options, page_style, table_style, vacated_style] = w;
    let error = no_cch(&mut p, error)?;
    let null = no_cch(&mut p, null)?;
    let tag = no_cch(&mut p, tag)?;
    let page_style = no_cch(&mut p, page_style)?;
    let table_style = no_cch(&mut p, table_style)?;
    let vacated_style = no_cch(&mut p, vacated_style)?;
    if !p.done() {
        return None;
    }
    // The reserved and unused bits are ignored.
    let (layout, options) = (layout & 0x01FF, options & 0x00FF);
    Some(Extra { flags: [layout, options], page_rows, page_columns, error, null, tag, page_style, table_style, vacated_style })
}

/// The view that starts at `records[start]`, and the index after its last record.
fn view(records: &[Record<'_>], start: usize, caches: &BTreeMap<usize, CacheShape>, formats: &dyn Fn(u16) -> bool)
    -> Option<(Written, usize)> {
    let head = records.get(start)?;
    if head.id != SXVIEW {
        return None;
    }
    let mut p = Pieces::new(head);
    let mut w = [0u16; 22];
    for slot in &mut w {
        *slot = p.u16("SxView").ok()?;
    }
    let [first_row, last_row, first_col, last_col, first_head, first_data, first_data_col, cache, _, data_axis, data_position,
        dims, row_dims, col_dims, page_dims, data_dims, row_lines, col_lines, flags, auto_format, table_len, data_len] = w;
    let table_name = no_cch(&mut p, table_len)?;
    let data_name = no_cch(&mut p, data_len)?;
    let cache = cache as i16;
    let shape = caches.get(&usize::try_from(cache).ok()?)?;
    let (data_position, dims, data_dims) = (data_position as i16, dims as i16, data_dims as i16);
    if !p.done() || first_row > last_row || first_col > last_col || last_col > 255 || dims < 0 || data_dims < 0
        || dims as usize != shape.items.len() || table_name.as_ref().is_none_or(|n| n.is_empty() || n.len() > 255)
        || data_name.as_ref().is_none_or(|n| n.is_empty()) || !(data_axis == 1 || data_axis == 2)
        || data_position < -1 || row_dims > 0x7FFF || col_dims > 0x7FFF || page_dims > 0x7FFF {
        return None;
    }
    let mut at = start + 1;
    let mut fields = Vec::with_capacity(dims as usize);
    for items in &shape.items {
        fields.push(field(records, &mut at, *items)?);
    }
    let axis_fields = |count: u16, at: &mut usize| -> Option<Vec<i16>> {
        if count == 0 {
            return Some(Vec::new());
        }
        let record = records.get(*at).filter(|r| r.id == SXIVD)?;
        let bytes = record.joined();
        if bytes.len() != 2 * usize::from(count) {
            return None;
        }
        *at += 1;
        Some(bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
    };
    let row_fields = axis_fields(row_dims, &mut at)?;
    let col_fields = axis_fields(col_dims, &mut at)?;
    for (list, bit) in [(&row_fields, 1u16), (&col_fields, 2)] {
        let data_here = list.iter().filter(|&&x| x == -2).count();
        let on_axis = fields.iter().filter(|f| f.axis & bit != 0).count();
        if data_here > usize::from(data_axis == bit) || list.len() - data_here != on_axis
            || list.iter().any(|&x| x != -2 && (x < 0 || x >= dims || fields[x as usize].axis & bit == 0)) {
            return None;
        }
    }
    if fields.iter().filter(|f| f.axis & 4 != 0).count() != usize::from(page_dims) {
        return None;
    }
    let mut pages = Vec::new();
    if page_dims > 0 {
        let record = records.get(at).filter(|r| r.id == SXPI)?;
        let bytes = record.joined();
        if bytes.len() != 6 * usize::from(page_dims) {
            return None;
        }
        for chunk in bytes.chunks_exact(6) {
            let (field, item) = (word(chunk, 0)? as i16, word(chunk, 2)?);
            if field < 0 || field >= dims || fields[field as usize].axis & 4 == 0
                || (item != 0x7FFD && usize::from(item) >= fields[field as usize].items.len()) {
                return None;
            }
            pages.push((field, item));
        }
        at += 1;
    }
    let mut data = Vec::with_capacity(data_dims as usize);
    for _ in 0..data_dims {
        let record = records.get(at).filter(|r| r.id == SXDI)?;
        let mut p = Pieces::new(record);
        let mut v = [0u16; 7];
        for slot in &mut v {
            *slot = p.u16("SXDI").ok()?;
        }
        let name = no_cch(&mut p, v[6])?;
        let item = DataItem { field: v[0] as i16, function: v[1] as i16, show_as: v[2] as i16, base_field: v[3] as i16,
            base_item: v[4] as i16, format: v[5], name };
        let valid_base = match item.show_as {
            1..=3 => item.base_field >= 0 && item.base_field < dims && (matches!(item.base_item, 0x7FFB | 0x7FFC)
                || (item.base_item >= 0 && (item.base_item as usize) < fields[item.base_field as usize].items.len())),
            4 => item.base_field >= 0 && item.base_field < dims,
            _ => true,
        };
        if !p.done() || item.field < 0 || item.field >= dims || fields[item.field as usize].axis & 8 == 0
            || !(0..=10).contains(&item.function) || !(0..=8).contains(&item.show_as) || !valid_base
            || item.name.as_ref().is_none_or(|n| n.is_empty()) || (item.format != 0 && !formats(item.format)) {
            return None;
        }
        data.push(item);
        at += 1;
    }
    let (rows, cols) = if row_lines > 0 || col_lines > 0 {
        let rows = lines(records.get(at).filter(|r| r.id == SXLI)?, row_lines, row_dims)?;
        let cols = lines(records.get(at + 1).filter(|r| r.id == SXLI)?, col_lines, col_dims)?;
        at += 2;
        (rows, cols)
    } else {
        (Vec::new(), Vec::new())
    };
    // Each pivot line entry is an item of the field at its position, or a data item index.
    for (list, axis) in [(&rows, &row_fields), (&cols, &col_fields)] {
        for line in list.iter().filter(|l| l.kind != 13) {
            for (k, &v) in line.indexes.iter().enumerate() {
                let limit = match *axis.get(k)? {
                    -2 => data_dims as usize,
                    field => fields[field as usize].items.len(),
                };
                if v as usize >= limit {
                    return None;
                }
            }
        }
    }
    let ex = extra(records.get(at).filter(|r| r.id == SXEX)?)?;
    at += 1;
    let mut read = vec![SXVIEW, SXVD, SXVI, SXVDEX, SXIVD, SXPI, SXDI, SXLI, SXEX];
    let mut formatted = false;
    while let Some(r) = records.get(at).filter(|r| matches!(r.id, SXSELECT | SXFORMAT | SXDXF | SXRULE | SXFILT | SXITM)) {
        if r.id == SXFORMAT {
            formatted = true;
        }
        at += 1;
    }
    if formatted {
        // The SXEx record also counts the formats this view does not convert.
        read.retain(|id| *id != SXEX);
    }
    let mut versions = None;
    let mut grand_caption = None;
    let mut auto_format = auto_format;
    let mut print = 0u32;
    if let Some(tag) = records.get(at).filter(|r| r.id == QSISXTAG) {
        let b = tag.body;
        let name_at = usize::from(*b.get(14)?);
        // fSx = 1 (a PivotTable view), not OLAP (fTensorEx), naming this view.
        if !tag.continues.is_empty() || word(b, 0)? != QSISXTAG || word(b, 4)? != 1 || word(b, 6)? & 0x0004 != 0
            || name_at != 16 {
            return None;
        }
        let count = usize::from(word(b, 16)?);
        let wide = *b.get(18)? & 1 != 0;
        let end = 19 + count * if wide { 2 } else { 1 };
        let units: Vec<u16> = if wide {
            b.get(19..end)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
        } else {
            b.get(19..end)?.iter().map(|&c| u16::from(c)).collect()
        };
        if Some(&units) != table_name.as_ref() || b.len() < end {
            return None;
        }
        versions = Some((b[12], b[13]));
        at += 1;
        read.push(SXVIEWEX9);
        let ex9 = records.get(at).filter(|r| r.id == SXVIEWEX9)?;
        let b = ex9.body;
        if !ex9.continues.is_empty() || word(b, 0)? != SXVIEWEX9 || b.len() < 17 {
            return None;
        }
        // fPrintTitles, fLineMode and fRepeatItemsOnEachPrintedPage; the rest is reserved.
        print = u32::from_le_bytes(b[8..12].try_into().ok()?) & 0x0000_0026;
        let override_format = word(b, 12)?;
        if override_format != 1 {
            auto_format = override_format;
        }
        let count = usize::from(word(b, 14)?);
        let wide = *b.get(16)? & 1 != 0;
        let end = 17 + count * if wide { 2 } else { 1 };
        let units: Vec<u16> = if wide {
            b.get(17..end)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
        } else {
            b.get(17..end)?.iter().map(|&c| u16::from(c)).collect()
        };
        if b.len() != end {
            return None;
        }
        grand_caption = (!units.is_empty()).then_some(units);
        at += 1;
    }
    // PIVOTADDL limited to SXAddl_SXCView_SXDId naming this view, an optional
    // SXAddl_SXCView_SXDVer10Info (2.4.273.108) and SXAddl_SXCView_SXDEnd.
    let mut version10 = None;
    if versions.is_some() && records.get(at).is_some_and(|r| r.id == SXADDL) {
        let class = |r: &Record<'_>, sxd: u8| r.id == SXADDL && r.continues.is_empty() && word(r.body, 0) == Some(SXADDL)
            && r.body.get(4..6) == Some(&[0u8, sxd][..]);
        let id = records.get(at).filter(|r| class(r, 0x00))?;
        let b = id.body;
        let total = usize::try_from(u32::from_le_bytes(b.get(6..10)?.try_into().ok()?)).ok()?;
        let count = usize::from(word(b, 12)?);
        let wide = *b.get(14)? & 1 != 0;
        let end = 15 + count * if wide { 2 } else { 1 };
        let units: Vec<u16> = if wide {
            b.get(15..end)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect()
        } else {
            b.get(15..end)?.iter().map(|&c| u16::from(c)).collect()
        };
        if count != total || b.len() != end || Some(&units) != table_name.as_ref() {
            return None;
        }
        at += 1;
        if let Some(info) = records.get(at).filter(|r| class(r, 0x02)) {
            // fReenterOnLoadOnce (recalculate on the next open) has no conversion here.
            if info.body.len() != 12 || info.body[7] & 0x08 != 0 {
                return None;
            }
            version10 = Some((info.body[6], info.body[7], info.body[8]));
            at += 1;
        }
        let end = records.get(at).filter(|r| class(r, 0xFF))?;
        if end.body.len() != 12 {
            return None;
        }
        at += 1;
        read.push(SXADDL);
    }
    // Excel 2007 additions (SXAddl), OLAP view extensions and query records describe a layout
    // this reader does not convert.
    if records.get(at).is_some_and(|r| matches!(r.id, 0x0864 | 0x0803 | 0x080C | 0x080E | 0x080F | 0x0802 | 0x0810)) {
        return None;
    }
    for f in &fields {
        if f.format != 0 && !formats(f.format) {
            return None;
        }
        if f.ex & 0x0800 != 0 && (f.rank_by < 0 || f.rank_by >= data_dims) {
            return None;
        }
        if f.ex & 0x0200 != 0 && (f.sort_by < -1 || f.sort_by >= data_dims) {
            return None;
        }
    }
    let first_head = first_head.checked_sub(first_row)?;
    let first_data = first_data.checked_sub(first_row)?;
    let first_data_col = first_data_col.checked_sub(first_col)?;
    let mut x = Vec::with_capacity(4096);
    x.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n");
    open(&mut x, "pivotTableDefinition");
    attr(&mut x, "xmlns", MAIN);
    text_attr(&mut x, "name", table_name.as_deref()?);
    attr(&mut x, "cacheId", &cache.to_string());
    if data_axis == 1 {
        attr(&mut x, "dataOnRows", "1");
    }
    if data_position >= 0 {
        attr(&mut x, "dataPosition", &data_position.to_string());
    }
    if flags & 0x0008 != 0 {
        attr(&mut x, "autoFormatId", &auto_format.to_string());
    }
    for (name, bit) in [("applyNumberFormats", 0x0010), ("applyBorderFormats", 0x0080), ("applyFontFormats", 0x0020),
        ("applyPatternFormats", 0x0100), ("applyAlignmentFormats", 0x0040), ("applyWidthHeightFormats", 0x0200)] {
        attr(&mut x, name, if flags & bit != 0 { "1" } else { "0" });
    }
    text_attr(&mut x, "dataCaption", data_name.as_deref()?);
    if let Some(caption) = &grand_caption {
        text_attr(&mut x, "grandTotalCaption", caption);
    }
    let [layout, options] = ex.flags;
    if let Some(error) = &ex.error {
        text_attr(&mut x, "errorCaption", error);
    }
    if options & 0x0020 != 0 {
        attr(&mut x, "showError", "1");
    }
    if let Some(null) = &ex.null {
        text_attr(&mut x, "missingCaption", null);
    }
    if options & 0x0040 == 0 {
        attr(&mut x, "showMissing", "0");
    }
    for (name, value) in [("pageStyle", &ex.page_style), ("pivotTableStyle", &ex.table_style), ("vacatedStyle", &ex.vacated_style),
        ("tag", &ex.tag)] {
        if let Some(value) = value {
            text_attr(&mut x, name, value);
        }
    }
    if let Some((updated, minimum)) = versions {
        if updated != 0 {
            attr(&mut x, "updatedVersion", &updated.to_string());
        }
        if minimum != 0 {
            attr(&mut x, "minRefreshableVersion", &minimum.to_string());
        }
    }
    if let Some((created, flags, more)) = version10 {
        // fNotViewCalculatedMembers, fNotVisualTotals and fTensorFillCv apply to OLAP views only.
        if created != 0 {
            attr(&mut x, "createdVersion", &created.to_string());
        }
        if flags & 0x01 == 0 {
            attr(&mut x, "showItems", "0");
        }
        if flags & 0x02 != 0 {
            attr(&mut x, "editData", "1");
        }
        if flags & 0x04 != 0 {
            attr(&mut x, "disableFieldList", "1");
        }
        if flags & 0x40 == 0 {
            attr(&mut x, "showMultipleLabel", "0");
        }
        if more & 0x01 != 0 {
            attr(&mut x, "showDataDropDown", "0");
        }
    }
    for (name, bit) in [("enableWizard", 0x0001), ("enableDrill", 0x0002), ("enableFieldProperties", 0x0004),
        ("preserveFormatting", 0x0008)] {
        if options & bit == 0 {
            attr(&mut x, name, "0");
        }
    }
    if flags & 0x0008 != 0 {
        attr(&mut x, "useAutoFormatting", "1");
    }
    let wrap = (layout >> 1) & 0xFF;
    if wrap != 0 {
        attr(&mut x, "pageWrap", &wrap.to_string());
    }
    if layout & 0x0001 != 0 {
        attr(&mut x, "pageOverThenDown", "1");
    }
    if options & 0x0080 != 0 {
        attr(&mut x, "subtotalHiddenItems", "1");
    }
    if flags & 0x0001 == 0 {
        attr(&mut x, "rowGrandTotals", "0");
    }
    if flags & 0x0002 == 0 {
        attr(&mut x, "colGrandTotals", "0");
    }
    if print & 0x0002 != 0 {
        attr(&mut x, "fieldPrintTitles", "1");
    }
    if print & 0x0020 != 0 {
        attr(&mut x, "itemPrintTitles", "1");
    }
    if options & 0x0010 != 0 {
        attr(&mut x, "mergeItem", "1");
    }
    // BIFF8 uses classic in-grid drop zones and lays fields out in their own columns.
    attr(&mut x, "gridDropZones", "1");
    attr(&mut x, "compact", "0");
    attr(&mut x, "compactData", "0");
    x.push(b'>');
    let cell = |row: u16, col: u16| format!("{}{}", super::sheet::column_name(u32::from(col)), u32::from(row) + 1);
    open(&mut x, "location");
    attr(&mut x, "ref", &format!("{}:{}", cell(first_row, first_col), cell(last_row, last_col)));
    attr(&mut x, "firstHeaderRow", &first_head.to_string());
    attr(&mut x, "firstDataRow", &first_data.to_string());
    attr(&mut x, "firstDataCol", &first_data_col.to_string());
    if page_dims > 0 {
        attr(&mut x, "rowPageCount", &ex.page_rows.to_string());
        attr(&mut x, "colPageCount", &ex.page_columns.to_string());
    }
    x.extend_from_slice(b"/>");
    count_open(&mut x, "pivotFields", fields.len());
    for f in &fields {
        open(&mut x, "pivotField");
        if let Some(name) = &f.name {
            text_attr(&mut x, "name", name);
        }
        match f.axis & 7 {
            0 => {}
            1 => attr(&mut x, "axis", "axisRow"),
            2 => attr(&mut x, "axis", "axisCol"),
            4 => attr(&mut x, "axis", "axisPage"),
            _ => return None,
        }
        if f.axis & 8 != 0 {
            attr(&mut x, "dataField", "1");
        }
        if let Some(name) = &f.subtotal_name {
            text_attr(&mut x, "subtotalCaption", name);
        }
        attr(&mut x, "compact", "0");
        if f.format != 0 {
            attr(&mut x, "numFmtId", &f.format.to_string());
        }
        let flag = |bit: u32| f.ex & (1 << bit) != 0;
        if !flag(21) {
            attr(&mut x, "outline", "0");
        }
        if !flag(23) {
            attr(&mut x, "subtotalTop", "0");
        }
        for (name, bit) in [("dragToRow", 1), ("dragToCol", 2), ("dragToPage", 3)] {
            if !flag(bit) {
                attr(&mut x, name, "0");
            }
        }
        if flag(5) {
            attr(&mut x, "dragToData", "0");
        }
        if !flag(4) {
            attr(&mut x, "dragOff", "0");
        }
        if !flag(0) {
            attr(&mut x, "showAll", "0");
        }
        if flag(22) {
            attr(&mut x, "insertBlankRow", "1");
        }
        if flag(14) {
            attr(&mut x, "insertPageBreak", "1");
        }
        if flag(11) {
            attr(&mut x, "autoShow", "1");
            if !flag(12) {
                attr(&mut x, "topAutoShow", "0");
            }
            let count = f.ex >> 24;
            if count != 10 {
                attr(&mut x, "itemPageCount", &count.to_string());
            }
        }
        if flag(9) {
            attr(&mut x, "sortType", if flag(10) { "ascending" } else { "descending" });
        }
        if flag(11) {
            attr(&mut x, "rankBy", &f.rank_by.to_string());
        }
        if f.subtotals & 1 == 0 {
            attr(&mut x, "defaultSubtotal", "0");
        }
        for (k, name) in ["sumSubtotal", "countASubtotal", "avgSubtotal", "maxSubtotal", "minSubtotal", "productSubtotal",
            "countSubtotal", "stdDevSubtotal", "stdDevPSubtotal", "varSubtotal", "varPSubtotal"].iter().enumerate() {
            if f.subtotals & (2 << k) != 0 {
                attr(&mut x, name, "1");
            }
        }
        let sorted_by_data = flag(9) && f.sort_by >= 0;
        if f.items.is_empty() && !sorted_by_data {
            x.extend_from_slice(b"/>");
            continue;
        }
        x.push(b'>');
        if !f.items.is_empty() {
            count_open(&mut x, "items", f.items.len());
            for item in &f.items {
                open(&mut x, "item");
                if let Some(name) = &item.name {
                    text_attr(&mut x, "n", name);
                }
                if item.kind == 0 {
                    if item.flags & 0x0001 != 0 {
                        attr(&mut x, "h", "1");
                    }
                    if item.flags & 0x0002 != 0 {
                        attr(&mut x, "sd", "0");
                    }
                    if item.flags & 0x0010 != 0 {
                        attr(&mut x, "m", "1");
                    }
                    attr(&mut x, "x", &item.cache.to_string());
                } else {
                    let kind = ["default", "sum", "countA", "avg", "max", "min", "product", "count", "stdDev", "stdDevP", "var",
                        "varP"][item.kind as usize - 1];
                    attr(&mut x, "t", kind);
                }
                x.extend_from_slice(b"/>");
            }
            x.extend_from_slice(b"</items>");
        }
        if sorted_by_data {
            x.extend_from_slice(b"<autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\">\
                <reference field=\"4294967294\" count=\"1\" selected=\"0\">");
            x.extend_from_slice(format!("<x v=\"{}\"/></reference></references></pivotArea></autoSortScope>", f.sort_by).as_bytes());
        }
        x.extend_from_slice(b"</pivotField>");
    }
    x.extend_from_slice(b"</pivotFields>");
    let axis = |x: &mut Vec<u8>, name: &str, list: &[i16]| {
        if !list.is_empty() {
            count_open(x, name, list.len());
            for field in list {
                x.extend_from_slice(format!("<field x=\"{field}\"/>").as_bytes());
            }
            x.extend_from_slice(format!("</{name}>").as_bytes());
        }
    };
    let items = |x: &mut Vec<u8>, name: &str, list: &[Line]| {
        if list.is_empty() {
            return;
        }
        count_open(x, name, list.len());
        for line in list {
            open(x, "i");
            if line.kind != 0 {
                let kind = ["default", "sum", "countA", "count", "avg", "max", "min", "product", "stdDev", "stdDevP", "var",
                    "varP", "grand"][usize::from(line.kind) - 1];
                attr(x, "t", kind);
            }
            if line.same != 0 {
                attr(x, "r", &line.same.to_string());
            }
            if line.data != 0 {
                attr(x, "i", &line.data.to_string());
            }
            let shown = if line.kind == 13 { &line.indexes[..] } else { &line.indexes[line.same..] };
            if shown.is_empty() {
                x.extend_from_slice(b"/>");
                continue;
            }
            x.push(b'>');
            for v in shown {
                if *v == 0 {
                    x.extend_from_slice(b"<x/>");
                } else {
                    x.extend_from_slice(format!("<x v=\"{v}\"/>").as_bytes());
                }
            }
            x.extend_from_slice(b"</i>");
        }
        x.extend_from_slice(format!("</{name}>").as_bytes());
    };
    axis(&mut x, "rowFields", &row_fields);
    items(&mut x, "rowItems", &rows);
    axis(&mut x, "colFields", &col_fields);
    items(&mut x, "colItems", &cols);
    if !pages.is_empty() {
        count_open(&mut x, "pageFields", pages.len());
        for (field, item) in &pages {
            open(&mut x, "pageField");
            attr(&mut x, "fld", &field.to_string());
            if *item != 0x7FFD {
                attr(&mut x, "item", &item.to_string());
            }
            x.extend_from_slice(b"/>");
        }
        x.extend_from_slice(b"</pageFields>");
    }
    if !data.is_empty() {
        count_open(&mut x, "dataFields", data.len());
        for item in &data {
            open(&mut x, "dataField");
            text_attr(&mut x, "name", item.name.as_deref()?);
            attr(&mut x, "fld", &item.field.to_string());
            if item.function != 0 {
                attr(&mut x, "subtotal", ["sum", "count", "average", "max", "min", "product", "countNums", "stdDev", "stdDevp",
                    "var", "varp"][item.function as usize]);
            }
            if item.show_as != 0 {
                attr(&mut x, "showDataAs", ["normal", "difference", "percent", "percentDiff", "runTotal", "percentOfRow",
                    "percentOfCol", "percentOfTotal", "index"][item.show_as as usize]);
            }
            if (1..=4).contains(&item.show_as) {
                attr(&mut x, "baseField", &item.base_field.to_string());
            }
            if (1..=3).contains(&item.show_as) {
                let base = match item.base_item {
                    0x7FFB => 1_048_828u32,
                    0x7FFC => 1_048_829,
                    other => other as u32,
                };
                attr(&mut x, "baseItem", &base.to_string());
            }
            if item.format != 0 {
                attr(&mut x, "numFmtId", &item.format.to_string());
            }
            x.extend_from_slice(b"/>");
        }
        x.extend_from_slice(b"</dataFields>");
    }
    x.extend_from_slice(b"</pivotTableDefinition>");
    Some((Written { xml: x, cache: cache as usize, read }, at))
}

fn open(x: &mut Vec<u8>, name: &str) {
    x.push(b'<');
    x.extend_from_slice(name.as_bytes());
}

fn attr(x: &mut Vec<u8>, name: &str, value: &str) {
    x.extend_from_slice(format!(" {name}=\"{value}\"").as_bytes());
}

fn text_attr(x: &mut Vec<u8>, name: &str, units: &[u16]) {
    x.push(b' ');
    x.extend_from_slice(name.as_bytes());
    x.push(b'=');
    xstring_attribute(units, x);
}

fn count_open(x: &mut Vec<u8>, name: &str, count: usize) {
    x.extend_from_slice(format!("<{name} count=\"{count}\">").as_bytes());
}

/// The views of one worksheet substream that this reader converts completely, with the type of
/// each record they read. `formats` says whether a number format id exists in the workbook.
pub(crate) fn read(records: &[Record<'_>], caches: &BTreeMap<usize, CacheShape>, formats: &dyn Fn(u16) -> bool) -> Vec<(Written, usize, usize)> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut at = 0;
    while at < records.len() {
        let record = &records[at];
        match record.id {
            super::workbook::BOF => depth += 1,
            super::workbook::EOF => depth = depth.saturating_sub(1),
            SXVIEW if depth == 1 => {
                if let Some((written, end)) = view(records, at, caches, formats) {
                    out.push((written, at, end));
                    at = end;
                    continue;
                }
            }
            _ => {}
        }
        at += 1;
    }
    out
}

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../tests/xls_kit/mod.rs"]
mod kit;

#[cfg(test)]
mod tests {
    use crate::xls::cfb_write::{self, Node};
    use calc_doc_model::value::{IdAllocator, SheetId};
    use std::sync::Arc;
    use super::kit;

    fn string(text: &str) -> Vec<u8> {
        let mut b = kit::u16s(&[text.len() as u16]);
        b.push(0);
        b.extend(text.bytes());
        b
    }

    /// Region (shared items East, West) and Sales (inline numbers), three source rows.
    fn cache() -> Vec<u8> {
        let mut header = 3i32.to_le_bytes().to_vec();
        header.extend(kit::u16s(&[7, 0x21, 0, 2, 2, 3, 1, 0xFFFF]));
        let mut region = kit::u16s(&[1, 0, 0, 0, 0, 0, 2]);
        region.extend(string("Region"));
        let mut sales = kit::u16s(&[0, 0, 0, 0, 0, 0, 0]);
        sales.extend(string("Sales"));
        let mut out = [kit::record(0x00C6, &header), kit::record(0x0122, &[0; 12]), kit::record(0x00C7, &region),
            kit::record(0x01BB, &[0, 0]), kit::record(0x00CD, &string("East")), kit::record(0x00CD, &string("West")),
            kit::record(0x00C7, &sales), kit::record(0x01BB, &[0, 0])].concat();
        for (index, value) in [(0u8, 10.0f64), (1, 20.0), (0, 5.0)] {
            out.extend(kit::record(0x00C8, &[index]));
            out.extend(kit::record(0x00C9, &value.to_le_bytes()));
        }
        out.extend(kit::record(0x000A, &[]));
        out
    }

    fn line(same: u16, kind: u16, shown: u16, flags: u16, indexes: &[u16]) -> Vec<u8> {
        let mut b = kit::u16s(&[same, kind, shown, flags]);
        b.extend(kit::u16s(indexes));
        b
    }

    /// Region on rows and the sum of Sales at D1:E5 (the caption row, the header row, East, West
    /// and the grand total), as Excel 2002/2003 saves a view with its QsiSXTag and SXViewEx9.
    fn view(region_item_flags: u16) -> Vec<u8> {
        let mut head = kit::u16s(&[0, 4, 3, 4, 2, 2, 4, 0, 0, 1, 0xFFFF, 2, 1, 0, 0, 1, 3, 1, 0x020B, 1, 11, 12]);
        head.extend([0]);
        head.extend(b"PivotTable1");
        head.extend([0]);
        head.extend(b"Sum of Sales");
        let sub_name = [kit::u16s(&[0xFFFF]), vec![0; 8]].concat();
        let field_ex = |flags: u32| [flags.to_le_bytes().to_vec(), kit::u16s(&[0xFFFF, 0xFFFF, 0]), sub_name.clone()].concat();
        let mut data = kit::u16s(&[1, 0, 0, 0, 0, 0, 12]);
        data.extend([0]);
        data.extend(b"Sum of Sales");
        let rows = [line(0, 0, 1, 0, &[0]), line(0, 0, 1, 0, &[1]), line(0, 13, 1, 0x0A00, &[0])].concat();
        let extra = kit::u16s(&[0, 0xFFFF, 0xFFFF, 0xFFFF, 0, 0, 0, 0, 0x000F, 0xFFFF, 0xFFFF, 0xFFFF]);
        let mut tag = vec![0x02, 0x08, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0x10, 0];
        tag.extend(string("PivotTable1"));
        tag.extend([0, 0]);
        let ex9 = [vec![0x10, 0x08, 0, 0, 0, 0, 0, 0, 0x20, 0, 0, 0, 1, 0], kit::u16s(&[0]), vec![0]].concat();
        let mut addl_id = vec![0x64, 0x08, 0, 0, 0, 0, 11, 0, 0, 0, 0, 0];
        addl_id.extend(string("PivotTable1"));
        [kit::record(0x00B0, &head),
            kit::record(0x00B1, &kit::u16s(&[1, 1, 1, 3, 0xFFFF])),
            kit::record(0x00B2, &kit::u16s(&[0, region_item_flags, 0, 0xFFFF])),
            kit::record(0x00B2, &kit::u16s(&[0, 0, 1, 0xFFFF])),
            kit::record(0x00B2, &kit::u16s(&[1, 0, 0xFFFF, 0xFFFF])),
            kit::record(0x0100, &field_ex(0x0A00_001E)),
            kit::record(0x00B1, &kit::u16s(&[8, 1, 1, 0, 0xFFFF])),
            kit::record(0x0100, &field_ex(0x0A00_001E)),
            kit::record(0x00B4, &kit::u16s(&[0])),
            kit::record(0x00C5, &data),
            kit::record(0x00B5, &rows),
            kit::record(0x00B5, &line(0, 0, 0, 0, &[])),
            kit::record(0x00F1, &extra),
            kit::record(0x0802, &tag),
            kit::record(0x0810, &ex9),
            kit::record(0x0864, &addl_id),
            kit::record(0x0864, &[0x64, 0x08, 0, 0, 0, 0x02, 1, 0x41, 0, 0, 0, 0]),
            kit::record(0x0864, &[0x64, 0x08, 0, 0, 0, 0xFF, 0, 0, 0, 0, 0, 0])].concat()
    }

    fn workbook(view: Vec<u8>) -> Vec<u8> {
        workbook_with_cache(view, cache())
    }

    fn workbook_with_cache(view: Vec<u8>, cache: Vec<u8>) -> Vec<u8> {
        let mut source = kit::u16s(&[0, 3]);
        source.extend([0, 1]);
        source.extend(kit::u16s(&[2]));
        source.extend([0, 2, b'S', 0]);
        let globals = [kit::record(0x00D5, &kit::u16s(&[7])), kit::record(0x00E3, &kit::u16s(&[1])),
            kit::record(0x0051, &source)].concat();
        let cells = [kit::number(1, 0, 10.0), kit::number(2, 0, 20.0), kit::number(3, 0, 5.0)].concat();
        let workbook = kit::workbook_stream(false, &globals, &[kit::Sheet::worksheet("S", [cells, view].concat())]);
        cfb_write::write(vec![("Workbook".into(), Node::Stream(workbook)),
            ("_SX_DB_CUR".into(), Node::Storage(vec![("0007".into(), Node::Stream(cache))]))]).unwrap()
    }

    fn source(bytes: &[u8]) -> Arc<dyn crate::PackageRead> {
        Arc::new(crate::MemorySource::new(bytes.to_vec()))
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_complete_view_becomes_a_pivot_table_that_saves_and_reopens() {
        let bytes = workbook(view(0));
        let report = crate::legacy_workbook_report(source(&bytes), &crate::OpenPolicy::default()).unwrap().unwrap();
        assert_eq!(report.pivot_tables(), 0);
        for id in [0x00B0u16, 0x00B1, 0x00B2, 0x0100, 0x00B4, 0x00C5, 0x00B5, 0x00F1, 0x0810, 0x0864] {
            assert_eq!(report.unknown_records.get(&id), None, "record {id:#06x}");
        }
        // The QsiSXTag also carries the cache's refresh state, which the view does not convert.
        assert_eq!(report.unknown_records.get(&0x0802), Some(&1));
        let check = |doc: &crate::OpenedDocument| {
            let mut ids = IdAllocator::<SheetId>::new();
            let loaded = crate::load(doc, &mut ids).unwrap();
            let pivots = loaded.sheets()[0].pivots();
            assert!(pivots.issues.is_empty(), "{:?}", pivots.issues);
            assert_eq!(pivots.tables.len(), 1);
            let table = &pivots.tables[0];
            assert_eq!((table.name.as_str(), table.cache_id), ("PivotTable1", 0));
            assert_eq!(table.location.get("ref").map(String::as_str), Some("D1:E5"));
            for (key, value) in [("firstHeaderRow", "2"), ("firstDataRow", "2"), ("firstDataCol", "1")] {
                assert_eq!(table.location.get(key).map(String::as_str), Some(value), "{key}");
            }
            assert_eq!(table.attributes.get("dataCaption").map(String::as_str), Some("Sum of Sales"));
            assert_eq!(table.attributes.get("compact").map(String::as_str), Some("0"));
            assert_eq!(table.attributes.get("gridDropZones").map(String::as_str), Some("1"));
            assert_eq!(table.attributes.get("createdVersion").map(String::as_str), Some("1"));
            assert_eq!(table.attributes.get("updatedVersion").map(String::as_str), Some("1"));
            assert_eq!(table.attributes.get("itemPrintTitles").map(String::as_str), Some("1"));
            assert_eq!(table.attributes.get("useAutoFormatting").map(String::as_str), Some("1"));
            assert_eq!(table.attributes.get("applyWidthHeightFormats").map(String::as_str), Some("1"));
            assert_eq!(table.attributes.get("applyNumberFormats").map(String::as_str), Some("0"));
            assert_eq!((table.row_fields.clone(), table.column_fields.clone()), (vec![0], vec![]));
            assert!(table.page_fields.is_empty());
            assert_eq!(table.fields.len(), 2);
            assert_eq!(table.fields[0].attributes.get("axis").map(String::as_str), Some("axisRow"));
            assert_eq!(table.fields[1].attributes.get("dataField").map(String::as_str), Some("1"));
            assert_eq!(table.fields[0].items.iter().map(|i| (i.index, i.kind.as_str())).collect::<Vec<_>>(),
                [(Some(0), "data"), (Some(1), "data"), (None, "default")]);
            assert_eq!(table.row_items.iter().map(|i| (i.kind.as_str(), i.indexes.clone())).collect::<Vec<_>>(),
                [("data", vec![0]), ("data", vec![1]), ("grand", vec![0])]);
            assert_eq!(table.col_items.len(), 1);
            assert_eq!(table.data_fields.len(), 1);
            let data = &table.data_fields[0];
            assert_eq!((data.name.as_deref(), data.field, data.subtotal.as_str()), (Some("Sum of Sales"), 1, "sum"));
            assert!(table.unsupported.is_empty(), "{:?}", table.unsupported);
        };
        let document = crate::open(source(&bytes), &crate::OpenPolicy::default()).unwrap();
        check(&document);
        let plan = crate::prepare_save(&document.snapshot(), &crate::SavePolicy::default()).unwrap();
        let mut saved = Vec::new();
        crate::write(plan, &mut saved).unwrap();
        check(&crate::open(source(&saved), &crate::OpenPolicy::default()).unwrap());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_view_keeps_its_shared_items_when_source_records_are_not_saved() {
        let mut cache = cache();
        cache[4..8].copy_from_slice(&65535i32.to_le_bytes()); // SXDB.crdbdb is ignored.
        cache[10] &= !1; // SXDB.fSaveData
        cache.truncate(cache.len() - 3 * (5 + 12) - 4);
        cache.extend(kit::record(0x000A, &[]));
        let bytes = workbook_with_cache(view(0), cache);
        let report = crate::legacy_workbook_report(source(&bytes), &crate::OpenPolicy::default()).unwrap().unwrap();
        assert_eq!(report.pivot_tables(), 0);
        let check = |doc: &crate::OpenedDocument| {
            let mut ids = IdAllocator::<SheetId>::new();
            let loaded = crate::load(doc, &mut ids).unwrap();
            let cache = &loaded.pivot_caches().caches[&0];
            assert_eq!(cache.attributes.get("saveData").map(String::as_str), Some("0"));
            assert!(cache.records_part.is_none());
            assert!(cache.record_count.is_none());
            assert!(cache.snapshot.is_none());
            assert!(loaded.pivot_records(0, 10).is_err());
            assert_eq!(cache.fields[0].items, [
                calc_doc_model::pivot::PivotItem::Text("East".into()),
                calc_doc_model::pivot::PivotItem::Text("West".into()),
            ]);
            assert!(cache.fields[0].unused_items.is_empty());
            let table = &loaded.sheets()[0].pivots().tables[0];
            assert_eq!(table.name, "PivotTable1");
            assert_eq!(table.fields[0].items[1].index, Some(1));
        };
        let document = crate::open(source(&bytes), &crate::OpenPolicy::default()).unwrap();
        check(&document);
        let plan = crate::prepare_save(&document.snapshot(), &crate::SavePolicy::default()).unwrap();
        let mut saved = Vec::new();
        crate::write(plan, &mut saved).unwrap();
        check(&crate::open(source(&saved), &crate::OpenPolicy::default()).unwrap());
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_reserved_item_bit_is_ignored() {
        // SXVI reserved1, which MS-XLS says to ignore; a real Excel file (EUSES
        // burials_arlington.xls) sets it on one item.
        let bytes = workbook(view(0x0004));
        let report = crate::legacy_workbook_report(source(&bytes), &crate::OpenPolicy::default()).unwrap().unwrap();
        assert_eq!(report.pivot_tables(), 0);
        let document = crate::open(source(&bytes), &crate::OpenPolicy::default()).unwrap();
        let mut ids = IdAllocator::<SheetId>::new();
        let loaded = crate::load(&document, &mut ids).unwrap();
        let table = &loaded.sheets()[0].pivots().tables[0];
        assert_eq!(table.fields[0].items.iter().map(|i| (i.index, i.hidden)).collect::<Vec<_>>(),
            [(Some(0), false), (Some(1), false), (None, false)]);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_view_with_a_calculated_item_stays_unread() {
        // SXVI fFormula: a calculated item, which this reader does not convert.
        let bytes = workbook(view(0x0008));
        let report = crate::legacy_workbook_report(source(&bytes), &crate::OpenPolicy::default()).unwrap().unwrap();
        assert_eq!(report.pivot_tables(), 1);
        assert_eq!(report.unknown_records.get(&0x00B2), Some(&3));
        let document = crate::open(source(&bytes), &crate::OpenPolicy::default()).unwrap();
        let mut ids = IdAllocator::<SheetId>::new();
        let loaded = crate::load(&document, &mut ids).unwrap();
        assert!(loaded.sheets()[0].pivots().tables.is_empty());
        assert_eq!(loaded.pivot_caches().caches.len(), 1);
    }
}
