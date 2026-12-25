//! Preserve shape/line attributes and unrelated DrawingML while replacing an authored colour.
use super::*;

/// In the place of a color: a fill that is stated to be none.
pub(super) const NO_FILL: &str = "none";

pub(super) fn fill(color: Option<&str>) -> Vec<u8> {
    if color == Some(NO_FILL) {
        return format!("<a:noFill xmlns:a=\"{A}\"/>").into_bytes();
    }
    color
        .map(|c| {
            format!("<a:solidFill xmlns:a=\"{A}\"><a:srgbClr val=\"{c}\"/></a:solidFill>")
                .into_bytes()
        })
        .unwrap_or_default()
}

pub(super) fn fresh(color: Option<&str>) -> Vec<u8> {
    let Some(color) = color else {
        return Vec::new();
    };
    let f = String::from_utf8(fill(Some(color))).expect("RGB XML");
    format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\">{f}<a:ln>{f}</a:ln></c:spPr>").into_bytes()
}

/// A series' `c:spPr`: [`fresh`] when the series states no outline of its own, else its fill and that outline.
pub(super) fn fresh_series(color: Option<&str>, line: &ChartBorder) -> Vec<u8> {
    if *line == ChartBorder::default() {
        return fresh(color);
    }
    let f = String::from_utf8(fill(color)).expect("RGB XML");
    let ln = String::from_utf8(border_xml(line)).expect("XML");
    format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\">{f}{ln}</c:spPr>").into_bytes()
}

/// The `c:spPr` of a series that lets through what lies behind it, in a color of the theme.
pub(super) fn see_through(series: &ChartSeries) -> Vec<u8> {
    let color = series.paint.fill.as_deref().and_then(|color| color.split('+').next())
        .filter(|color| color.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    let (None, Some(color), Some(alpha)) = (&series.fill, color, series.paint.alpha) else { return Vec::new() };
    format!(
        "<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\"><a:solidFill><a:schemeClr val=\"{color}\"><a:alpha val=\"{alpha}\"/></a:schemeClr></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr>"
    ).into_bytes()
}

// `outline` distinguishes a:ln from c:spPr. Only fills are replaced; pen width, dash,
// joins, effects, transforms, extensions and the source's namespace spelling stay intact.
pub(super) fn replace(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    color: Option<&str>,
    outline: bool,
) -> Result<(usize, Vec<u8>), SaveRefusal> {
    replace_with(xml, reader, span, color, outline, None)
}

/// What a chart area's or plot area's `c:spPr` is to say afterwards: `fill` (`None` leaves the stored one,
/// `Some(None)` removes it) and `border`, the outline as it was and as it is to be (`None` leaves the stored one)
/// (dc-oxh8w.31, dc-oxh8w.61).
pub(super) struct AreaEdit<'a> {
    pub fill: Option<Option<&'a str>>,
    pub border: Option<(&'a ChartBorder, &'a ChartBorder)>,
}

/// [`replace`] for the fill and outline of a chart or plot area; everything else stays as stored.
pub(super) fn replace_area(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    edit: AreaEdit<'_>,
) -> Result<(usize, Vec<u8>), SaveRefusal> {
    let color = edit.fill.flatten();
    replace_with(xml, reader, span, color, false, Some(edit))
}

/// The `a:ln` of a chart area's or plot area's outline; empty for a border that states nothing.
pub(super) fn border_xml(border: &ChartBorder) -> Vec<u8> {
    if *border == ChartBorder::default() {
        return Vec::new();
    }
    let mut out = format!("<a:ln xmlns:a=\"{A}\"");
    if let Some(width) = border.width {
        out.push_str(&format!(" w=\"{width}\""));
    }
    out.push('>');
    if border.none {
        out.push_str("<a:noFill/>");
    } else if let Some(color) = &border.color {
        out.push_str(&format!("<a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill>"));
    }
    if let Some(dash) = &border.dash {
        out.push_str(&format!("<a:prstDash val=\"{dash}\"/>"));
    }
    out.push_str("</a:ln>");
    out.into_bytes()
}

/// A whole `c:spPr` holding only a solid fill.
pub(super) fn fresh_fill(color: Option<&str>, border: &ChartBorder) -> Vec<u8> {
    let f = String::from_utf8(fill(color)).expect("RGB XML");
    let ln = String::from_utf8(border_xml(border)).expect("XML");
    if f.is_empty() && ln.is_empty() {
        return Vec::new();
    }
    format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\">{f}{ln}</c:spPr>").into_bytes()
}

/// The stored `a:ln` that starts at `span` with what differs between `before` and `after`: its cap, its joins, its ends
/// and its extensions stay. An outline that states nothing any more goes.
fn stated_outline(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    before: &ChartBorder,
    after: &ChartBorder,
) -> Result<(usize, Vec<u8>), SaveRefusal> {
    let (mut fill_at, mut dash_at) = (None, None);
    let (mut after_fill, mut after_dash) = (None, None);
    let (close, end) = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), s) => {
                let at = (s.0, reader.element_end()?);
                let name = if e.name.namespace.as_deref() == Some(A) { e.name.local.as_str() } else { "" };
                match name {
                    "noFill" | "solidFill" | "gradFill" | "pattFill" => fill_at = Some(at),
                    "prstDash" | "custDash" => {
                        after_fill.get_or_insert(s.0);
                        dash_at = Some(at);
                    }
                    _ => {
                        after_fill.get_or_insert(s.0);
                        after_dash.get_or_insert(s.0);
                    }
                }
            }
            (XmlEvent::End(_), (close, end)) => break (close, end),
            _ => {}
        }
    };
    if *after == ChartBorder::default() {
        return Ok((end, Vec::new()));
    }
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    if tag.is_empty() {
        return Ok((end, border_xml(after)));
    }
    let mut patches = Vec::<Patch>::new();
    if before.width != after.width {
        let width = after.width.map(|width| width.to_string());
        patches.push(((span.0, span.1), tag.rebuilt(&[("w", width.as_deref())], false)));
    }
    if (before.none, &before.color) != (after.none, &after.color) {
        let bytes = if after.none { format!("<a:noFill xmlns:a=\"{A}\"/>").into_bytes() } else { fill(after.color.as_deref()) };
        let at = after_fill.unwrap_or(close);
        patches.push((fill_at.unwrap_or((at, at)), bytes));
    }
    if before.dash != after.dash {
        let bytes = after.dash.as_deref().map(|dash| format!("<a:prstDash xmlns:a=\"{A}\" val=\"{dash}\"/>").into_bytes());
        let at = after_dash.unwrap_or(close);
        patches.push((dash_at.unwrap_or((at, at)), bytes.unwrap_or_default()));
    }
    let mut splice = Splice::new(&xml.bytes()[span.0..end]);
    patches.sort_by_key(|(at, _)| *at);
    for ((from, to), bytes) in patches {
        splice.replace((from - span.0, to - span.0), &bytes);
    }
    Ok((end, splice.finish()))
}

fn replace_with(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    color: Option<&str>,
    outline: bool,
    area: Option<AreaEdit<'_>>,
) -> Result<(usize, Vec<u8>), SaveRefusal> {
    let keep_line = area.is_some();
    let mut line_span = None;
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let mut children = Vec::new();
    let mut patches = Vec::new();
    let mut line = false;
    let (close, end) = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), s) => {
                let end = if keep_line && e.name.is(A, "ln") {
                    if line_span.is_some() {
                        return Err(reader.invalid("The chart area has duplicate outline records (dc-zjsg)"));
                    }
                    let border = area.as_ref().and_then(|area| area.border);
                    let (end, bytes) = match border {
                        Some((before, after)) => stated_outline(xml, reader, s, before, after)?,
                        None => (reader.element_end()?, Vec::new()),
                    };
                    if border.is_some() {
                        patches.push(((s.0, end), bytes));
                    }
                    line_span = Some((s.0, end));
                    end
                } else if !outline && !keep_line && e.name.is(A, "ln") {
                    if line {
                        return Err(reader.invalid("Duplicate series outline records (dc-zjsg)"));
                    }
                    line = true;
                    let (end, bytes) = replace_with(xml, reader, s, color, true, None)?;
                    patches.push(((s.0, end), bytes));
                    end
                } else {
                    reader.element_end()?
                };
                children.push((e.name, (s.0, end)));
            }
            (XmlEvent::End(_), s) => break s,
            _ => {}
        }
    };
    let fill_kind = |n: &crate::xml::XmlName| {
        n.namespace.as_deref() == Some(A)
            && matches!(
                n.local.as_str(),
                "solidFill" | "noFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill"
            )
    };
    let fills = children
        .iter()
        .filter(|(n, _)| fill_kind(n))
        .collect::<Vec<_>>();
    // A deliberately hidden outline stays hidden when its series colour changes.
    if outline && fills.iter().any(|(n, _)| n.is(A, "noFill")) {
        return Ok((end, xml.bytes()[span.0..end].to_vec()));
    }
    if fills.len() > 1 {
        return Err(reader.invalid("Duplicate series fill records (dc-zjsg)"));
    }
    let fill_at = children
        .iter()
        .find(|(n, _)| {
            outline
                || n.namespace.as_deref() != Some(A)
                || !matches!(n.local.as_str(), "xfrm" | "custGeom" | "prstGeom")
        })
        .map_or(close, |(_, s)| s.0);
    let line_at = children
        .iter()
        .find(|(n, _)| {
            n.namespace.as_deref() != Some(A)
                || (!matches!(n.local.as_str(), "xfrm" | "custGeom" | "prstGeom") && !fill_kind(n))
        })
        .map_or(close, |(_, s)| s.0);
    let mut inserts = std::collections::BTreeMap::<usize, Vec<u8>>::new();
    if area.as_ref().is_none_or(|a| a.fill.is_some()) {
        if let Some((_, s)) = fills.first() {
            patches.push((*s, fill(color)));
        } else {
            inserts.entry(fill_at).or_default().extend(fill(color));
        }
    }
    if let Some((_, border)) = area.as_ref().and_then(|a| a.border).filter(|_| line_span.is_none()) {
        inserts.entry(line_at).or_default().extend(border_xml(border));
    }
    if !outline && !line && !keep_line && color.is_some() {
        let bytes = inserts.entry(line_at).or_default();
        bytes.extend(format!("<a:ln xmlns:a=\"{A}\">").as_bytes());
        bytes.extend(fill(color));
        bytes.extend(b"</a:ln>");
    }
    if tag.is_empty() {
        let mut bytes = tag.rebuilt(&[], false);
        for inserted in inserts.values() {
            bytes.extend(inserted);
        }
        bytes.extend(b"</");
        bytes.extend(tag.qualified_name());
        bytes.extend(b">");
        return Ok((end, bytes));
    }
    for (at, bytes) in inserts {
        if !bytes.is_empty() {
            patches.push(((at, at), bytes));
        }
    }
    patches.sort_by_key(|(s, _)| *s);
    let mut splice = Splice::new(&xml.bytes()[span.0..end]);
    for ((a, b), bytes) in patches {
        splice.replace((a - span.0, b - span.0), &bytes);
    }
    Ok((end, splice.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn replaces_fills_and_keeps_shape_outline_and_extension_records() {
        let xml=XmlPart::new("chart.xml".into(),format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\" custom=\"retained\"><a:xfrm rot=\"12\"/><a:gradFill><a:gsLst/></a:gradFill><a:ln w=\"19050\"><a:solidFill><a:schemeClr val=\"accent3\"/></a:solidFill><a:prstDash val=\"dash\"/><a:round/></a:ln><a:effectLst/><a:extLst><a:ext uri=\"keep\"/></a:extLst></c:spPr>").into_bytes(),crate::xml::XmlLimits::default());
        let mut r = Reader::new(&xml);
        let (_, span) = r.expect().unwrap();
        let (_, bytes) = replace(&xml, &mut r, span, Some("123ABC"), false).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        for retained in [
            "custom=\"retained\"",
            "<a:xfrm rot=\"12\"/>",
            "<a:ln w=\"19050\">",
            "<a:prstDash val=\"dash\"/>",
            "<a:round/>",
            "<a:effectLst/>",
            "<a:extLst><a:ext uri=\"keep\"/></a:extLst>",
        ] {
            assert!(text.contains(retained), "{text}");
        }
        assert!(!text.contains("gradFill"));
        assert!(!text.contains("noFill"));
        assert_eq!(text.matches("123ABC").count(), 2);
        let xml = xml.with_bytes(text.into_bytes());
        let mut r = Reader::new(&xml);
        let (_, span) = r.expect().unwrap();
        let (_, bytes) = replace(&xml, &mut r, span, None, false).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(!text.contains("solidFill"));
        assert!(text.contains("<a:prstDash val=\"dash\"/>"));
    }
    /// dc-oxh8w.31: a chart or plot area's fill is replaced (or added) and its outline stays as stored.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn area_fill_replacement_leaves_the_outline_alone() {
        let line = "<a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln>";
        for (inner, fills) in [
            (format!("<a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill>{line}<a:effectLst/>"), "<a:solidFill><a:srgbClr val=\"123ABC\"/></a:solidFill>"),
            (format!("{line}<a:effectLst/>"), "<a:solidFill><a:srgbClr val=\"123ABC\"/></a:solidFill>"),
        ] {
            let xml = XmlPart::new(
                "chart.xml".into(),
                format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\">{inner}</c:spPr>").into_bytes(),
                crate::xml::XmlLimits::default(),
            );
            let mut r = Reader::new(&xml);
            let (_, span) = r.expect().unwrap();
            let (_, bytes) = replace_area(&xml, &mut r, span, AreaEdit { fill: Some(Some("123ABC")), border: None }).unwrap();
            let text = String::from_utf8(bytes).unwrap().replace(&format!("<a:solidFill xmlns:a=\"{A}\">"), "<a:solidFill>");
            assert!(text.contains(line), "{text}");
            assert!(text.contains(fills) && text.find(fills) < text.find("<a:ln"), "{text}");
            assert_eq!(text.matches("123ABC").count(), 1, "{text}");
        }
    }
    /// dc-oxh8w.61: an area's outline is replaced or added without touching its fill.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn area_outline_replacement_leaves_the_fill_alone() {
        let fill = "<a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill>";
        let before = ChartBorder { color: Some("D9D9D9".into()), width: Some(9525), ..ChartBorder::default() };
        let border = ChartBorder { color: Some("123ABC".into()), dash: Some("dash".into()), width: Some(19050), none: false };
        for inner in [
            format!("{fill}<a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill><a:round/></a:ln><a:effectLst/>"),
            format!("{fill}<a:effectLst/>"),
        ] {
            let xml = XmlPart::new(
                "chart.xml".into(),
                format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\">{inner}</c:spPr>").into_bytes(),
                crate::xml::XmlLimits::default(),
            );
            let mut r = Reader::new(&xml);
            let (_, span) = r.expect().unwrap();
            let edit = AreaEdit { fill: None, border: Some((&before, &border)) };
            let (_, bytes) = replace_area(&xml, &mut r, span, edit).unwrap();
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.contains(fill) && text.contains("<a:effectLst/>"), "{text}");
            assert_eq!(text.matches("<a:ln").count(), 1, "{text}");
            assert!(text.contains("w=\"19050\"") && text.contains("val=\"123ABC\"") && text.contains("val=\"dash\"/>"), "{text}");
            assert!(!text.contains("D9D9D9") && text.contains("<a:round/>") == inner.contains("<a:round/>"), "{text}");
            assert!(text.find("<a:ln").unwrap() > text.find(fill).unwrap() && text.find("<a:ln").unwrap() < text.find("<a:effectLst/>").unwrap(), "{text}");
        }
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn missing_outlines_follow_fill_and_empty_source_tags_expand() {
        let hidden=XmlPart::new("hidden.xml".into(),format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\"><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr>").into_bytes(),crate::xml::XmlLimits::default());
        let mut r = Reader::new(&hidden);
        let (_, span) = r.expect().unwrap();
        let (_, bytes) = replace(&hidden, &mut r, span, Some("123ABC"), false).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.contains("<a:ln w=\"19050\"><a:noFill/></a:ln>"));
        assert_eq!(text.matches("123ABC").count(), 1);
        for inner in [
            "",
            "<a:solidFill><a:schemeClr val=\"accent2\"/></a:solidFill>",
        ] {
            let source =
                format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\">{inner}<a:effectLst/></c:spPr>");
            let xml = XmlPart::new(
                "chart.xml".into(),
                source.into_bytes(),
                crate::xml::XmlLimits::default(),
            );
            let mut r = Reader::new(&xml);
            let (_, span) = r.expect().unwrap();
            let (_, bytes) = replace(&xml, &mut r, span, Some("123ABC"), false).unwrap();
            let text = String::from_utf8(bytes).unwrap();
            assert!(text.find("solidFill").unwrap() < text.find("<a:ln").unwrap());
            assert!(
                text.find("<a:ln").unwrap() < text.find("effectLst").unwrap(),
                "{text}"
            );
        }
        let xml = XmlPart::new(
            "chart.xml".into(),
            format!("<c:spPr xmlns:c=\"{C}\"/>").into_bytes(),
            crate::xml::XmlLimits::default(),
        );
        let mut r = Reader::new(&xml);
        let (_, span) = r.expect().unwrap();
        let (_, bytes) = replace(&xml, &mut r, span, Some("123ABC"), false).unwrap();
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(text.matches("123ABC").count(), 2);
        assert!(text.ends_with("</c:spPr>"));
    }
}
