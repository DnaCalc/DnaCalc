//! Preserve shape/line attributes and unrelated DrawingML while replacing an authored colour.
use super::*;
use calc_doc_model::{ChartPaint, ShapeShadow};

/// In the place of a color: a fill that is stated to be none.
pub(super) const NO_FILL: &str = "none";

/// In the place of a gradient's angle: a pattern's preset.
const PATTERN: &str = "pattern=";
/// In the same place: a gradient from elsewhere than the middle, its left, top, right and bottom.
const FOCUS: &str = "path=";

pub(super) fn fill(color: Option<&str>) -> Vec<u8> {
    if color == Some(NO_FILL) {
        return format!("<a:noFill xmlns:a=\"{A}\"/>").into_bytes();
    }
    let Some(color) = color else { return Vec::new() };
    if let Some(stops) = color.strip_prefix(GRADIENT) {
        let (angle, stops) = stops.split_once('|').unwrap_or(("", stops));
        if let Some(preset) = angle.strip_prefix(PATTERN) {
            let mut colors = stops.split('|').filter_map(|stop| Some(color_xml(stop.split_once(':')?.1)));
            let (lines, ground) = (colors.next().unwrap_or_default(), colors.next().unwrap_or_default());
            return format!("<a:pattFill xmlns:a=\"{A}\" prst=\"{}\"><a:fgClr>{lines}</a:fgClr><a:bgClr>{ground}</a:bgClr></a:pattFill>", plain_text(preset)).into_bytes();
        }
        let mut out = format!("<a:gradFill xmlns:a=\"{A}\" rotWithShape=\"1\"><a:gsLst>");
        for (at, color) in stops.split('|').filter_map(|stop| stop.split_once(':')) {
            out += &format!("<a:gs pos=\"{at}\">{}</a:gs>", color_xml(color));
        }
        out += "</a:gsLst>";
        out += &match angle {
            "" => String::new(),
            "path" => "<a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path>".into(),
            path if path.starts_with(FOCUS) => {
                let mut sides = path[FOCUS.len()..].split(',').map(|side| side.parse::<u32>().unwrap_or(0));
                let sides = ["l", "t", "r", "b"].map(|name| (name, sides.next().unwrap_or(0)));
                let sides: String = sides.iter().filter(|(_, side)| *side != 0).map(|(name, side)| format!(" {name}=\"{side}\"")).collect();
                format!("<a:path path=\"rect\"><a:fillToRect{sides}/></a:path>")
            }
            angle => format!("<a:lin ang=\"{angle}\" scaled=\"0\"/>"),
        };
        return (out + "</a:gradFill>").into_bytes();
    }
    format!("<a:solidFill xmlns:a=\"{A}\">{}</a:solidFill>", color_xml(color)).into_bytes()
}

/// In the place of a color: a gradient, its angle and then each stop's place and color.
const GRADIENT: &str = "gradient:";

/// What a paint is filled with, as [`fill`] takes it.
pub(super) fn of_paint(paint: &calc_doc_model::ChartPaint) -> Option<String> {
    if paint.no_fill {
        return Some(NO_FILL.into());
    }
    match &paint.gradient {
        Some(gradient) => {
            let angle = if let Some(preset) = &gradient.pattern { format!("{PATTERN}{preset}") } else if let Some([left, top, right, bottom]) = gradient.focus.filter(|_| gradient.path) {
                format!("{FOCUS}{left},{top},{right},{bottom}")
            } else if gradient.path { "path".into() } else { gradient.angle.map(|angle| angle.to_string()).unwrap_or_default() };
            let stops = gradient.stops.iter().filter_map(|(at, color)| Some(format!("|{at}:{}", color.as_ref()?)));
            Some(format!("{GRADIENT}{angle}{}", stops.collect::<String>()))
        }
        None => paint.fill.clone(),
    }
}

fn is_rgb(color: &str) -> bool {
    color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The names of a theme's colors in a drawing.
const THEME: [&str; 17] = [
    "dk1", "lt1", "dk2", "lt2", "tx1", "tx2", "bg1", "bg2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink", "phClr",
];

/// Whether the text is a color this module writes: RGB, or a color of the theme with its modifiers as the loader gives it.
pub(super) fn known(color: &str) -> bool {
    is_rgb(color) || {
        let mut parts = color.split('+');
        let letters = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric());
        parts.next().is_some_and(|name| THEME.contains(&name))
            && parts.all(|part| part.split_once('=').is_some_and(|(name, value)| letters(name) && value.parse::<i64>().is_ok()))
    }
}

/// A color as DrawingML writes it.
pub(super) fn color_xml(color: &str) -> String {
    if is_rgb(color) {
        return format!("<a:srgbClr val=\"{color}\"/>");
    }
    let mut parts = color.split('+');
    let own = parts.next().unwrap_or_default();
    let name = plain_text(own);
    let element = if is_rgb(own) { "srgbClr" } else { "schemeClr" };
    let modifiers: String = parts.filter_map(|part| part.split_once('=')).map(|(name, value)| format!("<a:{} val=\"{}\"/>", plain_text(name), plain_text(value))).collect();
    if modifiers.is_empty() { format!("<a:{element} val=\"{name}\"/>") } else { format!("<a:{element} val=\"{name}\">{modifiers}</a:{element}>") }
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
    /// The shadow it is to have (`None` leaves the stored one, `Some(None)` takes it away).
    pub shadow: Option<Option<&'a ShapeShadow>>,
}

/// The change from one shadow to the other, for an [`AreaEdit`].
pub(super) fn shadow_edit<'a>(before: &ChartPaint, after: &'a ChartPaint) -> Option<Option<&'a ShapeShadow>> {
    (before.shadow != after.shadow).then_some(after.shadow.as_ref())
}

/// The `a:outerShdw` of a shadow, with the namespace it needs.
fn shadow_xml(shadow: &ShapeShadow) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    crate::save::shapes::outer_shadow(shadow, &mut out)?;
    let tag = b"<a:outerShdw";
    debug_assert!(out.starts_with(tag));
    out.splice(tag.len()..tag.len(), format!(" xmlns:a=\"{A}\"").into_bytes());
    Ok(out)
}

/// A whole `a:effectLst` with this shadow alone; empty where it can't be written.
fn effects_xml(shadow: &ShapeShadow) -> Vec<u8> {
    let Ok(own) = shadow_xml(shadow) else { return Vec::new() };
    let mut out = format!("<a:effectLst xmlns:a=\"{A}\">").into_bytes();
    out.extend(own);
    out.extend(b"</a:effectLst>");
    out
}

/// A whole `c:spPr` as [`fresh_fill`] and its like write it, or nothing, with the shadow added.
pub(super) fn with_shadow(mut bytes: Vec<u8>, shadow: Option<&ShapeShadow>) -> Vec<u8> {
    let Some(effects) = shadow.map(effects_xml).filter(|effects| !effects.is_empty()) else { return bytes };
    let close = b"</c:spPr>";
    if bytes.is_empty() {
        bytes = format!("<c:spPr xmlns:c=\"{C}\" xmlns:a=\"{A}\"></c:spPr>").into_bytes();
    }
    debug_assert!(bytes.ends_with(close));
    let at = bytes.len() - close.len();
    bytes.splice(at..at, effects);
    bytes
}

/// The stored `a:effectLst` that starts at `span` with this shadow in the place of its own; its other effects stay.
fn stated_shadow(
    xml: &XmlPart, reader: &mut Reader<'_>, span: (usize, usize), shadow: Option<&ShapeShadow>,
) -> Result<(usize, Vec<u8>), SaveRefusal> {
    let (found, (close, end)) = looks::children(reader, |_, _, _| Ok(None))?;
    if looks::empty(xml, span) {
        return Ok((end, shadow.map_or_else(|| xml.bytes()[span.0..span.1].to_vec(), effects_xml)));
    }
    let own = match shadow {
        Some(shadow) => shadow_xml(shadow).map_err(|detail| reader.invalid(detail))?,
        None => Vec::new(),
    };
    let held = found.iter().find(|(name, _)| name.is(A, "outerShdw")).map(|(_, at)| *at);
    let (from, to) = held.unwrap_or_else(|| {
        let at = found.iter().find(|(name, _)| ["prstShdw", "reflection", "softEdge"].iter().any(|next| name.is(A, next))).map_or(close, |(_, at)| at.0);
        (at, at)
    });
    let mut splice = Splice::new(&xml.bytes()[span.0..end]);
    splice.replace((from - span.0, to - span.0), &own);
    Ok((end, splice.finish()))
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
        out.push_str(&String::from_utf8(fill(Some(color))).expect("XML"));
    }
    if let Some(dash) = &border.dash {
        out.push_str(&format!("<a:prstDash val=\"{dash}\"/>"));
    }
    out.push_str("</a:ln>");
    out.into_bytes()
}

/// What the chart's or the plot's area is filled with, as [`fill`] takes it: its color, or a gradient or nothing stated.
pub(super) fn of_area(color: &Option<String>, paint: &calc_doc_model::ChartPaint) -> Option<String> {
    color.clone().or_else(|| of_paint(paint).filter(|_| paint.no_fill || paint.gradient.is_some()))
}

/// A whole `c:spPr` holding only a fill and an outline.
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
    let mut effects_seen = false;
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
                } else if let Some(shadow) = area.as_ref().and_then(|area| area.shadow).filter(|_| e.name.is(A, "effectLst")) {
                    let (end, bytes) = stated_shadow(xml, reader, s, shadow)?;
                    patches.push(((s.0, end), bytes));
                    effects_seen = true;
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
    if let Some(shadow) = area.as_ref().and_then(|area| area.shadow).flatten().filter(|_| !effects_seen) {
        let at = children
            .iter()
            .find(|(n, _)| ["scene3d", "sp3d", "extLst"].iter().any(|next| n.is(A, next)) || n.namespace.as_deref() != Some(A))
            .map_or(close, |(_, s)| s.0);
        inserts.entry(at).or_default().extend(effects_xml(shadow));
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
            let (_, bytes) = replace_area(&xml, &mut r, span, AreaEdit { fill: Some(Some("123ABC")), border: None, shadow: None }).unwrap();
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
            let edit = AreaEdit { fill: None, border: Some((&before, &border)), shadow: None };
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
