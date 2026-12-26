//! Physical dimensions written through the existing worksheet XML reader and raw-tag writer.
use crate::load::manifest::is_true;
use super::{SaveRefusal, reader::Reader, text::RawTag};
use crate::{
    load::MAIN_NAMESPACE,
    xml::{XmlElement, XmlEvent, XmlPart},
};
use calc_doc_model::value::{MAX_COLUMNS, MAX_ROWS, SheetId};
use calc_doc_model::{Axis, AxisFormat, AxisLayouts};
use std::collections::BTreeMap;

fn attributes(format: AxisFormat, row: bool) -> Vec<(&'static str, Option<String>)> {
    vec![
        (
            if row { "ht" } else { "width" },
            format.size().map(|n| n.to_string()),
        ),
        (
            if row { "customHeight" } else { "customWidth" },
            format.custom().then(|| "1".to_owned()),
        ),
        ("hidden", format.hidden().then(|| "1".to_owned())),
        (
            "outlineLevel",
            (format.outline_level() != 0).then(|| format.outline_level().to_string()),
        ),
        ("collapsed", (format.collapsed() != 0).then(|| "1".into())),
    ]
}
fn row_tag(
    raw: &[u8],
    format: AxisFormat,
    empty: bool,
    height_changed: bool,
    styles: Option<&super::styles::SheetStyles>,
    index: u32,
) -> Vec<u8> {
    let mut attrs = attributes(format, true);
    if height_changed {
        attrs[1].1 = format.size().filter(|_| !format.best_fit()).map(|_| "1".to_owned());
    } else {
        attrs.remove(1);
    }
    if let Some(styles) = styles {
        let style = styles.row(index);
        attrs.push(("s", style.map(|n| n.to_string())));
        attrs.push(("customFormat", style.map(|_| "1".into())));
    }
    RawTag::parse(raw).rebuilt(
        &attrs
            .iter()
            .map(|(n, v)| (*n, v.as_deref()))
            .collect::<Vec<_>>(),
        empty,
    )
}
fn new_row(
    prefix: &str,
    index: u32,
    format: AxisFormat,
    styles: Option<&super::styles::SheetStyles>,
) -> Vec<u8> {
    let raw = format!("<{prefix}row r=\"{index}\"/>");
    row_tag(raw.as_bytes(), format, true, true, styles, index)
}
fn data(
    reader: &mut Reader<'_>,
    xml: &XmlPart,
    span: (usize, usize),
    sheet: SheetId,
    layout: &AxisLayouts,
    styles: Option<&super::styles::SheetStyles>,
) -> Result<Vec<u8>, SaveRefusal> {
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let prefix = String::from_utf8_lossy(tag.prefix());
    let mut out = tag.rebuilt(&[], false);
    let mut rows: BTreeMap<_, _> = layout.bands(sheet, Axis::Rows).collect();
    if let Some(styles) = styles {
        for &(first, last, _) in &styles.rows {
            for row in first..=last {
                rows.entry(row)
                    .or_insert_with(|| layout.get(sheet, Axis::Rows, row));
            }
        }
    }
    let mut pending = rows.iter().peekable();
    let mut previous = 0;
    loop {
        match reader.expect()? {
            (XmlEvent::Start(child), start) if child.name.is(MAIN_NAMESPACE, "row") => {
                let index = child
                    .attribute("r")
                    .map_or(Some(previous + 1), |n| n.parse::<u32>().ok())
                    .filter(|n| *n > previous && *n <= MAX_ROWS)
                    .ok_or_else(|| {
                        reader.invalid("row indices are outside the ordered worksheet")
                    })?;
                previous = index;
                while pending.peek().is_some_and(|(r, _)| **r < index) {
                    let (r, f) = pending.next().unwrap();
                    out.extend(new_row(&prefix, *r, *f, styles));
                }
                if pending.peek().is_some_and(|(r, _)| **r == index) {
                    pending.next();
                }
                let raw = &xml.bytes()[start.0..start.1];
                let empty = RawTag::parse(raw).is_empty();
                let end = reader.element_end()?;
                let format = layout.get(sheet, Axis::Rows, index);
                let old_height = child.attribute("ht").and_then(|s| s.parse::<f64>().ok());
                out.extend(row_tag(
                    raw,
                    format,
                    empty,
                    old_height != format.size(),
                    styles,
                    index,
                ));
                out.extend_from_slice(&xml.bytes()[start.1..end]);
            }
            (XmlEvent::Start(_), start) => {
                let end = reader.element_end()?;
                out.extend_from_slice(&xml.bytes()[start.0..end]);
            }
            (XmlEvent::Text(_), start) => out.extend_from_slice(&xml.bytes()[start.0..start.1]),
            (XmlEvent::End(_), _) => break,
        }
    }
    for (r, f) in pending {
        out.extend(new_row(&prefix, *r, *f, styles));
    }
    out.extend_from_slice(format!("</{prefix}sheetData>").as_bytes());
    Ok(out)
}
/// The width of a column that has none of its own, from the sheet's `sheetFormatPr`: `defaultColWidth`, or the one of
/// `baseColWidth` characters of 7 pixels, rounded up to 8 pixels (64 of them for Excel's 8 characters).
pub(super) fn default_width(format: Option<&XmlElement>) -> String {
    let number = |name| format.and_then(|f| f.attribute(name)).and_then(|text| text.trim().parse::<f64>().ok());
    let width = number("defaultColWidth").unwrap_or_else(|| {
        let pixels = ((number("baseColWidth").unwrap_or(8.0) * 7.0 + 5.0) / 8.0).ceil() * 8.0;
        (pixels / 7.0 * 256.0).trunc() / 256.0
    });
    width.to_string()
}

/// Excel shows a `<col>` without a width as one of width 0, so each that is written gets one.
fn columns(
    prefix: &str,
    source: &[Option<(usize, usize)>],
    xml: &XmlPart,
    sheet: SheetId,
    layout: &AxisLayouts,
    styles: Option<&super::styles::SheetStyles>,
    default_width: &str,
) -> Vec<u8> {
    let mut spans: Vec<(u32, u32, Option<(usize, usize)>, AxisFormat, Option<u32>)> = Vec::new();
    for index in 1..=MAX_COLUMNS {
        let raw = source.get(index as usize).copied().flatten();
        let format = layout.get(sheet, Axis::Columns, index);
        let style = styles.map(|s| s.column(index));
        if raw.is_none() && format == AxisFormat::default() && style.unwrap_or(0) == 0 {
            continue;
        }
        if let Some((_, last, prev, fmt, old_style)) = spans.last_mut()
            && *last + 1 == index
            && *prev == raw
            && *fmt == format
            && *old_style == style
        {
            *last = index;
        } else {
            spans.push((index, index, raw, format, style));
        }
    }
    let mut out = Vec::new();
    for (first, last, raw, format, style) in spans {
        let new = format!("<{prefix}col/>");
        let tag = raw.map_or_else(
            || RawTag::parse(new.as_bytes()),
            |r| RawTag::parse(&xml.bytes()[r.0..r.1]),
        );
        let mut attrs = attributes(format, false);
        attrs[0].1.get_or_insert_with(|| default_width.to_owned());
        attrs.push(("bestFit", format.best_fit().then(|| "1".to_owned())));
        if let Some(style) = style {
            attrs.push(("style", (style != 0).then(|| style.to_string())));
        }
        attrs.push(("min", Some(first.to_string())));
        attrs.push(("max", Some(last.to_string())));
        out.extend(
            tag.rebuilt(
                &attrs
                    .iter()
                    .map(|(n, v)| (*n, v.as_deref()))
                    .collect::<Vec<_>>(),
                true,
            ),
        );
    }
    out
}
fn cols(
    reader: &mut Reader<'_>,
    xml: &XmlPart,
    span: (usize, usize),
    sheet: SheetId,
    layout: &AxisLayouts,
    styles: Option<&super::styles::SheetStyles>,
    default_width: &str,
) -> Result<Vec<u8>, SaveRefusal> {
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let prefix = String::from_utf8_lossy(tag.prefix());
    let mut source = vec![None; (MAX_COLUMNS + 1) as usize];
    let mut other = Vec::new();
    loop {
        match reader.expect()? {
            (XmlEvent::Start(child), start) => {
                let end = reader.element_end()?;
                let range = child
                    .attribute("min")
                    .and_then(|n| n.parse::<u32>().ok())
                    .zip(child.attribute("max").and_then(|n| n.parse::<u32>().ok()))
                    .filter(|(a, b)| *a >= 1 && *a <= *b && *b <= MAX_COLUMNS);
                if child.name.is(MAIN_NAMESPACE, "col")
                    && let Some((first, last)) = range
                {
                    for index in first..=last {
                        source[index as usize].get_or_insert(start);
                    }
                } else {
                    other.extend_from_slice(&xml.bytes()[start.0..end]);
                }
            }
            (XmlEvent::Text(_), start) => other.extend_from_slice(&xml.bytes()[start.0..start.1]),
            (XmlEvent::End(_), _) => break,
        }
    }
    let mut out = tag.rebuilt(&[], false);
    out.extend(columns(&prefix, &source, xml, sheet, layout, styles, default_width));
    out.extend(other);
    out.extend_from_slice(format!("</{prefix}cols>").as_bytes());
    Ok(out)
}
pub(super) fn rewrite(
    xml: &XmlPart,
    sheet: SheetId,
    layout: &AxisLayouts,
    styles: Option<&super::styles::SheetStyles>,
) -> Result<Vec<u8>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let (_, span) = reader.root("worksheet")?;
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let prefix = String::from_utf8_lossy(tag.prefix());
    let mut out = xml.bytes()[..span.1].to_vec();
    let mut have_cols = false;
    let default_height = layout
        .default_row_height(sheet)
        .map(|height| height.get().to_string());
    let default_width = layout
        .default_column_width(sheet)
        .map(|width| width.get().to_string());
    let mut column_width = default_width.clone().unwrap_or_else(|| self::default_width(None));
    let rows_hidden = layout.rows_hidden_by_default(sheet);
    let mut pending_default = (default_height.is_some() || default_width.is_some() || rows_hidden)
        .then_some((default_height.as_deref(), default_width.as_deref()));
    loop {
        match reader.expect()? {
            (XmlEvent::Start(child), start) if child.name.is(MAIN_NAMESPACE, "sheetFormatPr") => {
                if default_width.is_none() {
                    column_width = self::default_width(Some(&child));
                }
                let tag = RawTag::parse(&xml.bytes()[start.0..start.1]);
                let end = reader.element_end()?;
                let (height, width) = pending_default.take().unwrap_or_default();
                let mut changes = Vec::new();
                if height.is_some() {
                    changes.extend([("defaultRowHeight", height), ("customHeight", Some("1"))]);
                }
                if width.is_some() {
                    changes.push(("defaultColWidth", width));
                }
                if is_true(child.attribute("zeroHeight")) != rows_hidden {
                    changes.push(("zeroHeight", rows_hidden.then_some("1")));
                }
                out.extend(tag.rebuilt(&changes, tag.is_empty()));
                out.extend_from_slice(&xml.bytes()[start.1..end]);
            }
            (XmlEvent::Start(child), start) if child.name.is(MAIN_NAMESPACE, "cols") => {
                if let Some((height, width)) = pending_default.take() {
                    out.extend(defaults_tag(&prefix, height, width, rows_hidden));
                }
                out.extend(cols(&mut reader, xml, start, sheet, layout, styles, &column_width)?);
                have_cols = true;
            }
            (XmlEvent::Start(child), start) if child.name.is(MAIN_NAMESPACE, "sheetData") => {
                if let Some((height, width)) = pending_default.take() {
                    out.extend(defaults_tag(&prefix, height, width, rows_hidden));
                }
                if !have_cols
                    && (layout.bands(sheet, Axis::Columns).next().is_some()
                        || styles.is_some_and(|s| s.columns.iter().any(|(_, _, n)| *n != 0)))
                {
                    out.extend_from_slice(format!("<{prefix}cols>").as_bytes());
                    out.extend(columns(&prefix, &[], xml, sheet, layout, styles, &column_width));
                    out.extend_from_slice(format!("</{prefix}cols>").as_bytes());
                }
                out.extend(data(&mut reader, xml, start, sheet, layout, styles)?);
            }
            (XmlEvent::Start(_), start) => {
                let end = reader.element_end()?;
                out.extend_from_slice(&xml.bytes()[start.0..end]);
            }
            (XmlEvent::Text(_), start) => out.extend_from_slice(&xml.bytes()[start.0..start.1]),
            (XmlEvent::End(_), start) => {
                out.extend_from_slice(&xml.bytes()[start.0..]);
                break;
            }
        }
    }
    Ok(out)
}

/// The element for a sheet that has none. The file format requires a row height, so a width alone comes with 15 points.
fn defaults_tag(prefix: &str, height: Option<&str>, width: Option<&str>, rows_hidden: bool) -> Vec<u8> {
    let width = width.map(|width| format!(" defaultColWidth=\"{width}\"")).unwrap_or_default();
    let custom = if height.is_some() { " customHeight=\"1\"" } else { "" };
    let height = height.unwrap_or("15");
    let zero = if rows_hidden { " zeroHeight=\"1\"" } else { "" };
    format!("<{prefix}sheetFormatPr{width} defaultRowHeight=\"{height}\"{custom}{zero}/>").into_bytes()
}
