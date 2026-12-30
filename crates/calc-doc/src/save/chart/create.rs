//! New chart parts and frames, composed with the existing retained-package writer.
use super::super::parts;
use super::*;
use crate::load::{
    LoadedSheet, MAIN_NAMESPACE,
    chart::filtered_series_element, identities::distinct,
};
use crate::opc::TargetMode;
use calc_doc_model::{ChartAnchor, ChartAxis, DrawingPoint};
use std::borrow::Cow;
use std::collections::BTreeSet;
const XDR: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DRAWING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
const IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const HYPERLINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const CHART: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const CHARTEX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";

/// The kind of the relationship from a drawing to the part of `chart`.
fn relationship(chart: &Chart) -> &'static str {
    if modern::is_modern(chart) { CHARTEX } else { CHART }
}

fn invalid(part: &str, detail: &str) -> SaveRefusal {
    SaveRefusal::ChartNotModelled {
        part: part.into(),
        detail: detail.into(),
        owner: "dc-zjsg",
    }
}

/// The GUID of the series `counter` of `chart`: the counter, and a rest fixed by the part.
pub(super) fn guid(chart: &Chart, counter: u32) -> String {
    series_guid(&chart.part, chart.drawing_id, counter)
}

fn series_guid(part: &str, drawing_id: Option<u32>, counter: u32) -> String {
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for b in part.bytes().chain(drawing_id.unwrap_or(0).to_le_bytes()).chain(*b"uniqueId") {
        h = (h ^ u128::from(b)).wrapping_mul(0x0000000001000000000000000000013b);
    }
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        counter,
        (h >> 80) as u16,
        // Version 4, variant 10 bits, as Excel's GUIDs carry.
        ((h >> 64) as u16 & 0x0fff) | 0x4000,
        ((h >> 48) as u16 & 0x3fff) | 0x8000,
        (h & 0xffff_ffff_ffff) as u64
    )
}

/// `<c:extLst>` with the series' `c16:uniqueId` (`{counter-GUID}`, the GUID fixed by the part).
fn series_unique_id(part: &str, drawing_id: Option<u32>, counter: u32) -> Vec<u8> {
    let id = series_guid(part, drawing_id, counter);
    format!("<c:extLst><c:ext uri=\"{{C3380CC4-5D6E-409C-BE32-E72D297353CC}}\" xmlns:c16=\"http://schemas.microsoft.com/office/drawing/2014/chart\"><c16:uniqueId val=\"{id}\"/></c:ext></c:extLst>")
        .into_bytes()
}

/// The `c:spPr` of an axis or its gridlines: `color`, else the color of `paint`, in its width; empty where neither says
/// anything.
fn outline(color: Option<&str>, paint: &calc_doc_model::ChartPaint) -> Vec<u8> {
    let border = ChartBorder {
        none: paint.no_line,
        color: color.or(paint.line.as_deref()).map(str::to_owned),
        dash: None,
        width: paint.width,
    };
    colour::fresh_fill(None, &border)
}

/// The major or minor gridlines of an axis; `namespace` is the declaration they need where they are spliced in.
pub(super) fn gridlines(minor: bool, color: Option<&str>, paint: &calc_doc_model::ChartPaint, namespace: &str) -> Vec<u8> {
    lines(if minor { "minorGridlines" } else { "majorGridlines" }, color, paint, namespace)
}

/// The lines of this name in a plot or an axis.
pub(super) fn lines(name: &str, color: Option<&str>, paint: &calc_doc_model::ChartPaint, namespace: &str) -> Vec<u8> {
    let look = outline(color, paint);
    if look.is_empty() {
        return format!("<c:{name}{namespace}/>").into_bytes();
    }
    let mut bytes = format!("<c:{name}{namespace}>").into_bytes();
    bytes.extend(look);
    bytes.extend(format!("</c:{name}>").into_bytes());
    bytes
}

/// The table under a plot; `namespace` as for [`gridlines`].
pub(super) fn data_table(table: &calc_doc_model::ChartDataTable, namespace: &str) -> Vec<u8> {
    let mut bytes = format!("<c:dTable{namespace}>").into_bytes();
    for (name, on) in [
        ("showHorzBorder", table.horizontal),
        ("showVertBorder", table.vertical),
        ("showOutline", table.outline),
        ("showKeys", table.keys),
    ] {
        bytes.extend(format!("<c:{name} val=\"{}\"/>", u8::from(on)).into_bytes());
    }
    if table.paint.fill.is_some() || table.paint.no_fill || table.paint.dash.is_some() {
        bytes.extend(super::looks::paint_xml(&table.paint));
    } else {
        bytes.extend(outline(None, &table.paint));
    }
    if table.text != Default::default() {
        bytes.extend(font::fresh(&table.text));
    }
    bytes.extend(b"</c:dTable>");
    bytes
}

/// Whether the plots stand in one chart as a combination: upright columns, lines and areas, each kind once on a pair of
/// axes, of which there are two.
fn combination(plots: &[ChartPlot]) -> bool {
    plots.len() > 1
        && plots.iter().all(|plot| category_kind(&plot.kind) && (plot.kind != "barChart" || plot.bar_direction.as_deref() == Some("col")))
        && plots.iter().map(|plot| &plot.axis_ids).collect::<BTreeSet<_>>().len() <= 2
        && plots.iter().map(|plot| (&plot.kind, &plot.axis_ids)).collect::<BTreeSet<_>>().len() == plots.len()
}

/// New parts have no opaque source records. Validate everything the fresh serializer owns.
pub(crate) fn render(chart: &Chart) -> Result<Vec<u8>, SaveRefusal> {
    let fail = |s| invalid(&chart.part, s);
    font::validate(&chart.text_style).map_err(fail)?;
    let valid_text = |s: &str| {
        s.encode_utf16().count() <= 32767
            && !s.chars().any(|c| {
                (c < ' ' && !matches!(c, '\t' | '\n' | '\r'))
                    || matches!(c, '\u{fffe}' | '\u{ffff}')
            })
    };
    if !valid_text(&chart.name)
        || chart.title.as_deref().is_some_and(|s| !valid_text(s))
        || chart.title_formula.is_some() && (chart.title.is_none() || modern::is_modern(chart))
        || chart.axes.iter().any(|axis| axis.title_formula.is_some() && (axis.title.is_none() || modern::is_modern(chart)))
        // A chart with a title has not had its automatic title deleted; one without may leave
        // Excel to title a one-series chart with the series' name.
        || chart.auto_title_deleted && chart.title.is_some()
    {
        return Err(fail("Use a literal chart title and a valid frame name"));
    }
    if chart
        .legend
        .as_deref()
        .is_some_and(|p| !matches!(p, "r" | "l" | "t" | "b" | "tr"))
    {
        return Err(fail("Choose a supported legend position"));
    }
    if modern::is_modern(chart) {
        return modern::render(chart);
    }
    if super::space::stands(chart) {
        return super::space::render(chart);
    }
    let combo = combination(&chart.plots);
    if chart.plots.len() != 1 && !combo {
        return Err(fail(
            "Use one supported plot, or vertical column, line and area plots with one of each kind on an axis pair (dc-zjsg)",
        ));
    }
    if chart.plots.iter().map(|p| p.series.len()).sum::<usize>() > 255 {
        return Err(fail("Use at most 255 series"));
    }
    let mut indices = BTreeSet::new();
    for p in chart.plots.iter() {
        let pie = pie_kind(&p.kind);
        let bubble = p.kind == "bubbleChart";
        // Both axes of these count numbers.
        let scatter = p.kind == "scatterChart" || bubble;
        let radar = p.kind == "radarChart";
        let stock = p.kind == "stockChart";
        if !category_kind(&p.kind) && !pie && !scatter && !radar && !stock {
            return Err(fail("Choose a supported two-dimensional chart type"));
        }
        if (p.kind == "barChart" && !matches!(p.bar_direction.as_deref(), Some("col" | "bar")))
            || (p.kind != "barChart" && p.bar_direction.is_some())
        {
            return Err(fail("Invalid bar direction"));
        }
        if category_kind(&p.kind)
            && p.grouping.as_deref() != Some("stacked")
            && p.grouping.as_deref() != Some("percentStacked")
            && p.grouping.as_deref()
                != Some(if p.kind == "barChart" {
                    "clustered"
                } else {
                    "standard"
                })
        {
            return Err(fail("Choose Normal, Stacked or 100% stacked grouping"));
        }
        if (pie || scatter || radar || stock) && p.grouping.is_some() {
            return Err(fail("This plot has no grouping"));
        }
        if radar != p.style.is_some() || p.style.as_deref().is_some_and(|style| !matches!(style, "standard" | "marker" | "filled")) {
            return Err(fail("Choose a plain, marked or filled radar"));
        }
        if stock && !matches!(p.series.len(), 0 | 3 | 4) {
            return Err(fail("A stock chart has the series high, low and close, with or without open"));
        }
        if bubble && p.series.iter().any(|s| s.values.is_some() && s.bubble_sizes.is_none()) {
            return Err(fail("Each bubble series needs its sizes"));
        }
        // A chart a macro adds has no series until `SetSourceData` (dc-piw0.2).
        // Excel keeps every series of a source in a pie or doughnut part (Q17, dc-piw0.11).
        if p.series.len() > 255 {
            return Err(fail("Use up to 255 series"));
        }
        for s in &p.series {
            if !indices.insert(s.index)
                || s.fill
                    .as_deref()
                    .is_some_and(|s| !super::colour::known(s))
            {
                return Err(fail("Use distinct series indices and RGB colours"));
            }
            for d in [&s.name, &s.categories, &s.values, &s.bubble_sizes].into_iter().flatten() {
                if d.formula
                    .as_deref()
                    .is_some_and(|f| f.is_empty() || !valid_text(f))
                    || d.cache.len() > 32767
                    || d.cache.iter().flatten().any(|s| !valid_text(s))
                {
                    return Err(fail("The series data exceeds chart text or point limits"));
                }
            }
        }
        if pie {
            if !chart.axes.is_empty() || !p.axis_ids.is_empty() {
                return Err(fail("Pie and doughnut plots have no axes"));
            }
        } else {
            // A combination without a series on the secondary axis has no secondary axes.
            let pairs: BTreeSet<_> = chart.plots.iter().map(|plot| &plot.axis_ids).collect();
            if chart.axes.len() != 2 * pairs.len()
                || p.axis_ids.len() != 2
                || p.axis_ids[0] == p.axis_ids[1]
            {
                return Err(fail("Use one reciprocal axis pair"));
            }
            let a = chart
                .axes
                .iter()
                .find(|a| a.id == p.axis_ids[0])
                .ok_or_else(|| fail("Missing chart axis"))?;
            let b = chart
                .axes
                .iter()
                .find(|a| a.id == p.axis_ids[1])
                .ok_or_else(|| fail("Missing chart axis"))?;
            if a.cross_axis != Some(b.id)
                || b.cross_axis != Some(a.id)
                || a.kind != if scatter { "valAx" } else { "catAx" }
                || b.kind != "valAx"
            {
                return Err(fail(
                    "Use one reciprocal category/value or scatter axis pair",
                ));
            }
            let horizontal = p.kind == "barChart" && p.bar_direction.as_deref() == Some("bar");
            // The secondary pair of a combination is the one whose value axis sits on the right;
            // Excel keeps its category axis deleted at the bottom until HasAxis turns it on at the top.
            let secondary = combo && b.position.as_deref() == Some("r");
            let cat_ok = if secondary && !scatter {
                matches!(a.position.as_deref(), Some("b" | "t"))
            } else {
                a.position.as_deref() == Some(if horizontal { "l" } else { "b" })
            };
            if !cat_ok
                || b.position.as_deref()
                    != Some(if secondary {
                        "r"
                    } else if horizontal {
                        "b"
                    } else {
                        "l"
                    })
            {
                return Err(fail("Invalid chart axis positions"));
            }
            for axis in &chart.axes {
                valid_log_axis(axis).map_err(fail)?;
                for n in [&axis.minimum, &axis.maximum, &axis.major_unit]
                    .into_iter()
                    .flatten()
                {
                    if n.parse::<f64>().ok().is_none_or(|n| !n.is_finite()) {
                        return Err(fail("Use finite axis settings"));
                    }
                }
                if axis
                    .major_unit
                    .as_deref()
                    .and_then(|n| n.parse::<f64>().ok())
                    .is_some_and(|n| n <= 0.)
                {
                    return Err(fail("Use a positive major unit"));
                }
                if let (Some(min), Some(max)) = (&axis.minimum, &axis.maximum) {
                    if min.parse::<f64>().unwrap() >= max.parse::<f64>().unwrap() {
                        return Err(fail("The axis maximum must exceed its minimum"));
                    }
                }
            }
        }
    }
    if chart
        .axes
        .iter()
        .map(|a| a.id)
        .collect::<BTreeSet<_>>()
        .len()
        != chart.axes.len()
    {
        return Err(fail("Use distinct axis identities"));
    }
    // A chart a macro makes (a two-cell anchor, dc-piw0 Q0/Q10) is the chart Excel's object model
    // builds, with the elements Excel writes for it: the language, corner and style header, the
    // data label defaults, outward tick marks, the data display extension and the print settings.
    let excel = matches!(chart.anchor, ChartAnchor::TwoCell { .. }) || chart.plots.iter().all(|plot| plot.series.is_empty());
    let mut bytes = if excel {
        format!(
            "<c:chartSpace xmlns:c=\"{C}\" xmlns:a=\"{A}\" xmlns:r=\"{REL}\" xmlns:c16r2=\"http://schemas.microsoft.com/office/drawing/2015/06/chart\"><c:date1904 val=\"0\"/><c:lang val=\"en-US\"/><c:roundedCorners val=\"0\"/><mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice Requires=\"c14\" xmlns:c14=\"http://schemas.microsoft.com/office/drawing/2007/8/2/chart\"><c14:style val=\"102\"/></mc:Choice><mc:Fallback><c:style val=\"2\"/></mc:Fallback></mc:AlternateContent><c:chart>"
        )
        .into_bytes()
    } else {
        format!("<c:chartSpace xmlns:c=\"{C}\" xmlns:a=\"{A}\"><c:roundedCorners val=\"0\"/><c:chart>").into_bytes()
    };
    if let Some(title) = &chart.title {
        bytes.extend(b"<c:title>");
        let text = tx(title, chart.lang.as_deref());
        if excel {
            bytes.extend(text);
        } else {
            // Empty paragraph properties would make the title bold in Excel (docs/research/charts-2026-12-23).
            bytes.extend(String::from_utf8_lossy(&text).replacen("<a:pPr><a:defRPr/></a:pPr>", "", 1).into_bytes());
        }
        bytes.extend(b"<c:overlay val=\"0\"/></c:title>");
    } else if chart.automatic_title() {
        bytes.extend(b"<c:title><c:overlay val=\"0\"/></c:title>");
    }
    bytes.extend(fresh_number(
        "autoTitleDeleted",
        if chart.auto_title_deleted { "1" } else { "0" },
    ));
    bytes.extend(b"<c:plotArea><c:layout/>");
    for p in &chart.plots {
        let bubble = p.kind == "bubbleChart";
        let scatter = p.kind == "scatterChart" || bubble;
        let stock = p.kind == "stockChart";
        bytes.extend(format!("<c:{}>", p.kind).as_bytes());
        if let Some(dir) = &p.bar_direction {
            bytes.extend(fresh_number("barDir", dir));
        }
        if let Some(grouping) = &p.grouping {
            bytes.extend(fresh_number("grouping", grouping));
        }
        if let Some(style) = &p.style {
            bytes.extend(fresh_number("radarStyle", style));
        }
        if scatter && !bubble {
            // Excel's own scatter chart is `lineMarker` with the line switched off per series (Q17).
            bytes.extend(fresh_number(
                "scatterStyle",
                if excel { "lineMarker" } else { "marker" },
            ));
        }
        if !stock {
            bytes.extend(fresh_number(
                "varyColors",
                if p.vary_colors { "1" } else { "0" },
            ));
        }
        let has_filters = has_filtered_series(p);
        let reordered = p.series.iter().any(|series| series.order.is_some());
        let mut filter_extensions = Vec::new();
        for (position, s) in p.series.iter().enumerate() {
            let (series, wrapper) = if s.filtered {
                let wrapper = filtered_series_element(&p.kind).ok_or_else(|| {
                    SaveRefusal::ChartNotModelled {
                        part: chart.part.clone(),
                        detail: "Saving filtered series in this chart family is not modelled".into(),
                        owner: "dc-oxh8w.3",
                    }
                })?;
                filter::open_extension(&mut filter_extensions, wrapper);
                filter_extensions.extend_from_slice(b"<c15:ser>");
                (&mut filter_extensions, Some(wrapper))
            } else {
                bytes.extend_from_slice(b"<c:ser>");
                (&mut bytes, None)
            };
            series.extend(fresh_number("idx", &s.index.to_string()));
            let order = if has_filters && !reordered { position } else { s.order.unwrap_or(s.index) as usize };
            series.extend(fresh_number("order", &order.to_string()));
            series.extend(data_xml_with("tx", s.name.as_ref(), excel));
            let mut line = s.line.clone();
            // The color of a line series is that of its line.
            if p.kind == "lineChart" && line != ChartBorder::default() && !line.none {
                line.color = line.color.or_else(|| s.fill.clone());
            }
            // A gradient has no place in the series' one color.
            let gradient = s.paint.gradient.as_ref().filter(|_| s.fill.is_none()).and_then(|_| colour::of_paint(&s.paint));
            let mut looks = Vec::new();
            match &gradient {
                Some(fill) => looks.extend(colour::fresh_fill(Some(fill), &line)),
                None => looks.extend(colour::fresh_series(s.fill.as_deref(), &line)),
            }
            if bubble {
                looks.extend(colour::see_through(s));
            }
            series.extend(colour::with_shadow(looks, s.paint.shadow.as_ref()));
            // Excel writes `invertIfNegative` (off) on every bar series, after the fill and before
            // the data (Q0, ~/codex-runs/eng1 excel-report chart1.xml). Its other chart types write
            // (dc-piw0.10 Q17): a line series `marker` (none) before the data and `smooth` (0) after
            // it; a scatter series an `spPr` with the line off before the data and `smooth` (0)
            // after it; area (but its second series, below), pie and doughnut series nothing more.
            // A chart the interface makes writes them too: left out, each of them is on.
            if p.kind == "barChart" || bubble {
                series.extend(fresh_number("invertIfNegative", if s.invert { "1" } else { "0" }));
            }
            // The prices of a stock chart are marks on its high-low lines, without a line of their own.
            if stock && s.paint.shadow.is_none() && s.fill.is_none() && s.line == ChartBorder::default() {
                series.extend(b"<c:spPr><a:ln w=\"28575\"><a:noFill/></a:ln></c:spPr>");
            }
            if scatter && !bubble && s.paint.shadow.is_none() && s.fill.is_none() && s.line == calc_doc_model::ChartBorder::default() {
                series.extend(b"<c:spPr><a:ln w=\"38100\"><a:noFill/></a:ln></c:spPr>");
            }
            // An area chart's second series carries the line off at 25400 (Q17 chart6, two series; a third
            // series was not recorded).
            if excel && p.kind == "areaChart" && position == 1 && s.paint.shadow.is_none() && s.fill.is_none() && s.line == calc_doc_model::ChartBorder::default() {
                series.extend(b"<c:spPr><a:ln w=\"25400\"><a:noFill/></a:ln></c:spPr>");
            }
            if p.kind == "lineChart" && s.marker.is_none() && !p.markers {
                series.extend(b"<c:marker><c:symbol val=\"none\"/></c:marker>");
            }
            if (stock || matches!(p.kind.as_str(), "lineChart" | "radarChart" | "scatterChart")) && let Some(marker) = &s.marker {
                series.extend(looks::marker_xml(marker));
            }
            series.extend(looks::fresh_points(&p.kind, s));
            if let Some(labels) = s.labels.as_ref() {
                series.extend(super::labels_xml(labels, &[]));
            }
            series.extend(analysis::fresh_series(s));
            for (slot, data) in [
                (if scatter { "xVal" } else { "cat" }, s.categories.as_ref()),
                (if scatter { "yVal" } else { "val" }, s.values.as_ref()),
            ] {
                series.extend(data_xml_with(slot, data, excel));
            }
            if bubble {
                series.extend(data_xml_with("bubbleSize", s.bubble_sizes.as_ref(), excel));
                series.extend(fresh_number("bubble3D", "0"));
            } else if scatter || stock || p.kind == "lineChart" {
                series.extend(fresh_number("smooth", if s.smooth { "1" } else { "0" }));
            }
            // Excel gives every series a `c16:uniqueId`: a counter and the chart's GUID. The GUID
            // is fixed by the part name (a save is reproducible); Excel's is random. The counter
            // is the series' idx + 2 in the one recording (Q0: 2, 3), the rule is asked as Q17.
            if excel {
                series.extend(series_unique_id(&chart.part, chart.drawing_id, s.unique_id.unwrap_or(s.index + 2)));
            }
            if let Some(wrapper) = wrapper {
                series.extend_from_slice(b"</c15:ser>");
                filter::close_extension(series, wrapper);
            } else {
                series.extend_from_slice(b"</c:ser>");
            }
        }
        let round = matches!(p.kind.as_str(), "pieChart" | "doughnutChart");
        if excel {
            bytes.extend(b"<c:dLbls><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/>");
            if round {
                bytes.extend(b"<c:showLeaderLines val=\"1\"/>");
            }
            bytes.extend(b"</c:dLbls>");
        }
        bytes.extend(analysis::fresh_plot(p));
        if excel {
            if p.kind == "lineChart" {
                if p.markers {
                    bytes.extend(fresh_number("marker", "1"));
                }
                bytes.extend(fresh_number("smooth", "0"));
            }
        }
        if round && (excel || p.first_slice != 0) {
            bytes.extend(fresh_number("firstSliceAng", &p.first_slice.to_string()));
        }
        if bubble {
            bytes.extend(fresh_number("bubbleScale", &p.bubble_scale.unwrap_or(100).to_string()));
            bytes.extend(fresh_number("showNegBubbles", "0"));
        }
        if p.kind == "barChart" {
            bytes.extend(fresh_number("gapWidth", &p.bar_gap.to_string()));
            // Excel writes overlap only for a stacked or 100% stacked bar plot (UI28, UI30 P10).
            if p.bar_overlap != 0 || matches!(p.grouping.as_deref(), Some("stacked" | "percentStacked")) {
                bytes.extend(fresh_number("overlap", &p.bar_overlap.to_string()));
            }
        }
        if p.kind == "doughnutChart" {
            bytes.extend(fresh_number("holeSize", &if p.hole == 0 { 50 } else { p.hole }.to_string()));
        }
        for id in &p.axis_ids {
            bytes.extend(fresh_number("axId", &id.to_string()));
        }
        if !filter_extensions.is_empty() {
            bytes.extend(b"<c:extLst>");
            bytes.extend(filter_extensions);
            bytes.extend(b"</c:extLst>");
        }
        bytes.extend(format!("</c:{}>", p.kind).as_bytes());
    }
    // Excel writes the primary pair, then the secondary value axis, then the secondary category
    // axis, which is deleted and sits at the bottom (UI28 combos-created.xlsx).
    let secondary_values: BTreeSet<u32> = chart
        .axes
        .iter()
        .filter(|a| a.kind == "valAx" && matches!(a.position.as_deref(), Some("t" | "r")))
        .map(|a| a.id)
        .collect();
    let is_secondary = |a: &ChartAxis| {
        combo
            && (secondary_values.contains(&a.id)
                || a.cross_axis.is_some_and(|c| secondary_values.contains(&c)))
    };
    let secondary_axis = |a: &&ChartAxis| is_secondary(a);
    let mut axes: Vec<&ChartAxis> = chart.axes.iter().collect();
    axes.sort_by_key(|a| {
        if !secondary_axis(a) {
            0
        } else if a.kind == "valAx" {
            1
        } else {
            2
        }
    });
    for a in axes {
        bytes.extend(format!("<c:{}>", a.kind).as_bytes());
        bytes.extend(fresh_number("axId", &a.id.to_string()));
        bytes.extend(fresh_scaling(a));
        let secondary = is_secondary(a);
        // An axis that does not say is gone in Excel (docs/research/charts-2026-12-23).
        bytes.extend(fresh_number("delete", if a.deleted { "1" } else { "0" }));
        bytes.extend(fresh_number("axPos", a.position.as_deref().unwrap()));
        // The spokes of a radar are its category axis' gridlines.
        if a.major_gridlines.is_some() || a.major_gridline_color.is_some() {
            bytes.extend(gridlines(false, a.major_gridline_color.as_deref(), a.major_gridlines.as_ref().unwrap_or(&Default::default()), ""));
        }
        if let Some(paint) = &a.minor_gridlines {
            bytes.extend(gridlines(true, None, paint, ""));
        }
        if let Some(title) = a.title.as_deref() {
            bytes.extend(super::axis_title(title, chart.lang.as_deref()));
        }
        // A value axis of a 100% stacked plot is linked to the percent format Excel gives it
        // (UI30 P10: `0%`, sourceLinked 1, on the secondary value axis too).
        let percent_axis = a.kind == "valAx"
            && chart.plots.iter().any(|p| {
                p.grouping.as_deref() == Some("percentStacked") && p.axis_ids.contains(&a.id)
            });
        // Excel links the axis number format to the source only when there is a source (Q10: an
        // empty chart's axes have no `numFmt`; Q0: with series they have `General`).
        if let Some(code) = a.number_format.as_deref() {
            bytes.extend(super::fresh_num_fmt(Some(code)));
        } else if !excel || chart.plots.iter().any(|p| !p.series.is_empty()) {
            bytes.extend(
                format!(
                    "<c:numFmt formatCode=\"{}\" sourceLinked=\"1\"/>",
                    if percent_axis { "0%" } else { "General" }
                )
                .as_bytes(),
            );
        }
        bytes.extend(
            format!(
                "<c:majorTickMark val=\"{}\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>",
                a.major_tick.as_deref().unwrap_or(if excel { "out" } else { "none" })
            )
            .as_bytes(),
        );
        bytes.extend(outline(a.line_color.as_deref(), &a.paint));
        bytes.extend(fresh_number("crossAx", &a.cross_axis.unwrap().to_string()));
        if !(secondary && a.kind == "catAx") {
            bytes.extend(fresh_number(
                "crosses",
                if secondary { "max" } else { "autoZero" },
            ));
        }
        if a.kind == "catAx" {
            bytes.extend(b"<c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/>");
            if excel {
                bytes.extend(b"<c:noMultiLvlLbl val=\"0\"/>");
            }
        } else {
            bytes.extend(fresh_number(
                "crossBetween",
                a.cross_between.as_deref().unwrap_or("between"),
            ));
            if let Some(unit) = &a.major_unit {
                bytes.extend(fresh_number("majorUnit", unit));
            }
        }
        bytes.extend(format!("</c:{}>", a.kind).as_bytes());
    }
    if let Some(table) = &chart.data_table {
        bytes.extend(data_table(table, ""));
    }
    bytes.extend(colour::with_shadow(colour::fresh_fill(colour::of_area(&chart.plot_fill, &chart.plot_paint).as_deref(), &chart.plot_border), chart.plot_paint.shadow.as_ref()));
    bytes.extend(b"</c:plotArea>");
    if let Some(pos) = &chart.legend {
        bytes.extend(
            format!("<c:legend><c:legendPos val=\"{pos}\"/><c:overlay val=\"0\"/></c:legend>")
                .as_bytes(),
        );
    }
    bytes.extend(fresh_number("plotVisOnly", if chart.plot_visible_only { "1" } else { "0" }));
    bytes.extend(b"<c:dispBlanksAs val=\"gap\"/>");
    if excel {
        bytes.extend(b"<c:showDLblsOverMax val=\"0\"/><c:extLst><c:ext uri=\"{56B9EC1D-385E-4148-901F-78D8002777C0}\" xmlns:c16r3=\"http://schemas.microsoft.com/office/drawing/2017/03/chart\"><c16r3:dataDisplayOptions16><c16r3:dispNaAsBlank val=\"1\"/></c16r3:dataDisplayOptions16></c:ext></c:extLst>");
    }
    bytes.extend(b"</c:chart>");
    bytes.extend(colour::with_shadow(colour::fresh_fill(colour::of_area(&chart.area_fill, &chart.area_paint).as_deref(), &chart.area_border), chart.area_paint.shadow.as_ref()));
    if chart.text_style != Default::default() {
        bytes.extend(font::fresh(&chart.text_style));
    }
    if excel {
        bytes.extend(b"<c:printSettings><c:headerFooter/><c:pageMargins b=\"0.75\" l=\"0.7\" r=\"0.7\" t=\"0.75\" header=\"0.3\" footer=\"0.3\"/><c:pageSetup/></c:printSettings>");
    }
    bytes.extend(b"</c:chartSpace>");
    let part = crate::xml::XmlPart::new(chart.part.clone(), bytes, crate::xml::XmlLimits::default());
    let bytes = font::apply_elements(&part, &Default::default(), &chart.element_text)?;
    let (written, whole) = super::details::created(chart, excel, if excel { "out" } else { "none" }, |axis| {
        let secondary = is_secondary(axis);
        (!(secondary && axis.kind == "catAx")).then(|| if secondary { "max" } else { "autoZero" }.to_owned())
    });
    super::details::apply(&part, bytes, &written, &whole)
}

fn frame(chart: &Chart, id: u32, rel: &str) -> Result<Vec<u8>, SaveRefusal> {
    let point = |p: &DrawingPoint| {
        format!(
            "<xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff>",
            p.column, p.column_offset, p.row, p.row_offset
        )
    };
    let valid = |p: &DrawingPoint| {
        p.column < 16384 && p.row < 1048576 && p.column_offset >= 0 && p.row_offset >= 0
    };
    // A chart a macro makes is a two-cell anchor with no `editAs` and a zero `xfrm`, as Excel
    // writes it (dc-piw0 Q0); a chart the interface makes is a one-cell anchor of fixed size.
    let (tag, anchor, ext) = match chart.anchor {
        ChartAnchor::OneCell {
            from,
            width,
            height,
        } if valid(&from)
            && (1..=100_000_000).contains(&width)
            && (1..=100_000_000).contains(&height) =>
        {
            (
                "oneCellAnchor",
                format!(
                    "<xdr:from>{}</xdr:from><xdr:ext cx=\"{width}\" cy=\"{height}\"/>",
                    point(&from)
                ),
                (width, height),
            )
        }
        ChartAnchor::TwoCell { from, to } if valid(&from) && valid(&to) => (
            "twoCellAnchor",
            format!(
                "<xdr:from>{}</xdr:from><xdr:to>{}</xdr:to>",
                point(&from),
                point(&to)
            ),
            (0, 0),
        ),
        // A chart sheet's chart fills the sheet (dc-oxh8w.23).
        ChartAnchor::Absolute { x, y, width, height }
            if x >= 0 && y >= 0 && (1..=100_000_000).contains(&width) && (1..=100_000_000).contains(&height) =>
        {
            (
                "absoluteAnchor",
                format!("<xdr:pos x=\"{x}\" y=\"{y}\"/><xdr:ext cx=\"{width}\" cy=\"{height}\"/>"),
                (width, height),
            )
        }
        _ => {
            return Err(invalid(
                &chart.part,
                "The chart frame must be a cell anchor that fits the worksheet and has a bounded size",
            ));
        }
    };
    let (width, height) = ext;
    let edit_as = match chart.edit_as.as_deref() {
        Some(kind @ ("oneCell" | "absolute")) if tag == "twoCellAnchor" => format!(" editAs=\"{kind}\""),
        _ => String::new(),
    };
    let open = format!("<xdr:{tag} xmlns:xdr=\"{XDR}\" xmlns:a=\"{A}\" xmlns:r=\"{REL}\"{edit_as}>{anchor}");
    let mut bytes = format!("<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=").into_bytes();
    super::super::text::attribute_value(&chart.name, &mut bytes);
    if let Some(text) = &chart.description {
        bytes.extend(b" descr=");
        super::super::text::attribute_value(text, &mut bytes);
    }
    if chart.hidden {
        bytes.extend(b" hidden=\"1\"");
    }
    // Excel gives a frame it creates a `creationId` (a GUID of its own choosing); the engine's is
    // fixed by the part name and identity, so a save is reproducible.
    let creation = if tag == "twoCellAnchor" {
        let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
        for b in chart.part.bytes().chain(id.to_le_bytes()) {
            h = (h ^ u128::from(b)).wrapping_mul(0x0000000001000000000000000000013b);
        }
        format!(
            "<a:extLst><a:ext uri=\"{{FF2B5EF4-FFF2-40B4-BE49-F238E27FC236}}\"><a16:creationId xmlns:a16=\"http://schemas.microsoft.com/office/drawing/2014/main\" id=\"{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}\"/></a:ext></a:extLst>",
            (h >> 96) as u32,
            (h >> 80) as u16,
            (h >> 64) as u16,
            (h >> 48) as u16,
            (h & 0xffff_ffff_ffff) as u64
        )
    } else {
        String::new()
    };
    let close = if creation.is_empty() {
        "/>".to_owned()
    } else {
        format!(">{creation}</xdr:cNvPr>")
    };
    let xfrm = if tag == "twoCellAnchor" {
        "<a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/>".to_owned()
    } else {
        format!("<a:off x=\"0\" y=\"0\"/><a:ext cx=\"{width}\" cy=\"{height}\"/>")
    };
    let modern = modern::is_modern(chart);
    let (prefix, uri) = if modern { ("cx", modern::FRAME_URI) } else { ("c", C) };
    bytes.extend(format!("{close}<xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm>{xfrm}</xdr:xfrm><a:graphic><a:graphicData uri=\"{uri}\"><{prefix}:chart xmlns:{prefix}=\"{uri}\" r:id=\"{rel}\"/></a:graphicData></a:graphic></xdr:graphicFrame>").as_bytes());
    if modern {
        bytes = modern::alternatives(chart, &String::from_utf8_lossy(&bytes), (width, height)).into_bytes();
    }
    let client = client_data(chart.locked, chart.prints);
    Ok([open.as_bytes(), &bytes, format!("{client}</xdr:{tag}>").as_bytes()].concat())
}

/// Whether a chart sheet would be saved without a chart. Excel does not open such a workbook, nor repair it
/// (dc-ls3gu).
pub(crate) fn without_chart(package: &Package, sheet: &LoadedSheet, model: &ModelRoot) -> bool {
    super::super::sheets::is_chart_sheet_part(sheet.part().name())
        && model.sheet_by_id(sheet.id()).is_some()
        && model.definitions().charts(sheet.id()).is_empty()
        && package
            .relationships_of(Some(sheet.part().name()))
            .is_none_or(|relationships| relationships.items().iter().all(|r| r.kind != DRAWING))
}

/// The chart Excel writes for an empty chart sheet: columns with both axes and no series, filling the sheet.
fn empty(part: String) -> Chart {
    let axis = |id: u32, kind: &str, position: &str| ChartAxis {
        id,
        cross_axis: Some(3 - id),
        kind: kind.into(),
        auto: kind == "catAx",
        position: Some(position.into()),
        cross_between: (kind == "valAx").then(|| "between".into()),
        major_gridlines: (kind == "valAx").then(Default::default),
        ..ChartAxis::default()
    };
    Chart {
        shapes: Vec::new(),
        edit_as: None,
        looks: calc_doc_model::ChartLooks { na_as_blank: true, ..Default::default() },
        part,
        name: "Chart 1".into(),
        description: None,
        hidden: false,
        prints: true,
        locked: true,
        anchor: ChartAnchor::Absolute { x: 0, y: 0, width: 9_293_678, height: 6_000_000 },
        drawing_id: Some(2),
        lang: None,
        unique_next: 0,
        title: None,
        title_formula: None,
        made: true,
        copy_of: None,
        auto_title_deleted: false,
        plot_visible_only: true,
        legend: None,
        plots: vec![calc_doc_model::ChartPlot {
            kind: "barChart".into(),
            bar_direction: Some("col".into()),
            grouping: Some("clustered".into()),
            axis_ids: vec![1, 2],
            ..Default::default()
        }],
        axes: vec![axis(1, "catAx", "b"), axis(2, "valAx", "l")],
        text_style: Default::default(),
        area_fill: None,
        area_paint: Default::default(),
        plot_paint: Default::default(),
        data_table: None,
        plot_fill: None,
        area_border: Default::default(),
        plot_border: Default::default(),
        element_text_complex: Default::default(),
        element_paint: Default::default(),
        element_turn: Default::default(),
        element_place: Default::default(),
        legend_hidden: Default::default(),
        kept_formulas: Vec::new(),
        settings: Default::default(),
        element_text: Default::default(),
    }
}

pub(super) fn finish(
    package: &Package,
    sheets: &[Cow<'_, LoadedSheet>],
    before: &ModelRoot,
    after: &ModelRoot,
    out: &mut Changes,
    structural: Option<&super::super::structural::StructuralEdits>,
    caches: Option<&cache::CacheSource<'_>>,
) -> Result<(), SaveRefusal> {
    let moves = super::moved_charts(before, after);
    let touched: BTreeSet<_> = after
        .definitions()
        .all_charts()
        .map(|(sheet, _)| sheet)
        .chain(after.definitions().all_shapes().map(|(sheet, _)| sheet))
        .chain(before.definitions().all_charts().filter(|(sheet, held)| {
            held.iter().any(|c| super::deleted_chart(after, *sheet, &c.part))
        }).map(|(sheet, _)| sheet))
        .chain(moves.values().map(|(from, _)| *from).filter(|from| after.sheet_by_id(*from).is_some()))
        .chain(sheets.iter().filter(|sheet| without_chart(package, sheet, after)).map(|sheet| sheet.id()))
        // A deleted sheet's frames go with its drawing.
        .filter(|sheet| after.sheet_by_id(*sheet).is_some())
        .collect();
    for sheet in touched {
        let charts = after.definitions().charts(sheet);
        let original = before.definitions().charts(sheet);
        // Source frames keep their identities and order; one the session moved to another sheet leaves (its frame
        // goes) or arrives (its frame is written anew over the same part), and a deleted one goes with its part. Newly authored frames can disappear on
        // Undo.
        let leaves = |c: &Chart| moves.get(&c.part).is_some_and(|(from, _)| *from == sheet) || super::deleted_chart(after, sheet, &c.part);
        let (gone, stays): (Vec<&Chart>, Vec<&Chart>) = original.iter().partition(|c| leaves(c));
        let removed: Vec<String> = gone.iter().map(|c| c.part.clone()).collect();
        let arrived = |c: &Chart| moves.get(&c.part).is_some_and(|(_, to)| *to == sheet);
        let kept: Vec<&Chart> = charts.iter().filter(|c| original.iter().any(|o| o.part == c.part)).collect();
        if kept.len() != stays.len() || !kept.iter().zip(&stays).all(|(a, b)| a.part == b.part) {
            return Err(invalid(
                "charts",
                "Removing or reordering imported chart frames is not modelled",
            ));
        }
        let moved_in: Vec<Chart> = charts.iter().filter(|c| arrived(c)).cloned().collect();
        let new: Vec<Chart> = charts
            .iter()
            .filter(|c| !original.iter().any(|o| o.part == c.part) && !arrived(c))
            .cloned()
            .collect();
        let vacated = !removed.is_empty() && charts.is_empty();
        let new = match sheets.iter().find(|s| s.id() == sheet) {
            Some(source)
                if new.is_empty()
                    && (without_chart(package, source, after)
                        || vacated && super::super::sheets::is_chart_sheet_part(source.part().name())) =>
            {
                let taken: Vec<String> = after
                    .definitions()
                    .all_charts()
                    .flat_map(|(_, charts)| charts)
                    .map(|chart| chart.part.clone())
                    .chain(out.added.iter().map(|(name, _)| name.clone()))
                    .collect();
                vec![empty(super::super::available_part_name(package, "", "xl/charts/dnaChart", "xml", &taken))]
            }
            _ => new,
        };
        let new = &new[..];
        let chart_anchors: Vec<(&Chart, &Chart)> = stays
            .iter()
            .copied()
            .zip(kept.iter().copied())
            .filter(|(old, now)| old.anchor != now.anchor || old.name != now.name || old.hidden != now.hidden || old.description != now.description
                || old.edit_as != now.edit_as || (old.prints, old.locked) != (now.prints, now.locked))
            .collect();
        let mut plan = super::stored::plan(before.definitions().shapes(sheet), after.definitions().shapes(sheet))?;
        plan.sheet_name = after.sheet_by_id(sheet).map(|sheet| sheet.name().text().to_string_lossy());
        if new.is_empty() && plan.is_empty() && chart_anchors.is_empty() && moved_in.is_empty() && removed.is_empty() {
            continue;
        }
        let source = sheets.iter().find(|s| s.id() == sheet).ok_or_else(|| {
            invalid(
                "charts",
                "Creating a chart or shape on a new unsaved sheet needs Save and reopen",
            )
        })?;
        add_with(
            package,
            before,
            source,
            &chart_anchors,
            new,
            &plan.new,
            Some(&plan),
            out,
            structural.map(|edits| (edits, before, after)),
            caches,
            Moves { moved_in: &moved_in, removed: &removed },
        )?;
        for chart in gone.iter().filter(|c| !moves.contains_key(&c.part)) {
            super::remove_chart_part(package, before, &chart.part, out)?;
        }
    }
    Ok(())
}

/// The charts of a sheet that came from or went to another sheet (`Chart.Location`, dc-oxh8w.48): their chart parts
/// are the ones the file holds, so the frames move and no chart part is written.
#[derive(Default)]
pub(crate) struct Moves<'a> {
    /// The charts that arrived: a frame is written over the part the package already holds.
    pub(crate) moved_in: &'a [Chart],
    /// The parts that left: their frames go from the drawing.
    pub(crate) removed: &'a [String],
}

/// The end of an anchor: whether the sheet's protection covers the object, and whether it prints.
pub(crate) fn client_data(locked: bool, prints: bool) -> String {
    let off = |on: bool, name: &str| if on { String::new() } else { format!(" {name}=\"0\"") };
    format!("<xdr:clientData{}{}/>", off(locked, "fLocksWithSheet"), off(prints, "fPrintsWithSheet"))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn add_with(
    package: &Package,
    base: &ModelRoot,
    source: &LoadedSheet,
    chart_anchors: &[(&Chart, &Chart)],
    new: &[Chart],
    new_shapes: &[calc_doc_model::Shape],
    plan: Option<&super::stored::StoredPlan<'_>>,
    out: &mut Changes,
    structural: Option<(&super::super::structural::StructuralEdits, &ModelRoot, &ModelRoot)>,
    caches: Option<&cache::CacheSource<'_>>,
    moves: Moves<'_>,
) -> Result<(), SaveRefusal> {
    let sheet_part = source.part().name();
    let drawings = package
        .relationships_of(Some(sheet_part))
        .into_iter()
        .flat_map(|r| r.items())
        .filter(|r| r.kind == DRAWING)
        .collect::<Vec<_>>();
    if drawings.len() > 1
        || drawings
            .first()
            .is_some_and(|r| r.mode != TargetMode::Internal || r.resolved.is_none())
    {
        return Err(invalid(
            sheet_part,
            "The worksheet has an unsupported drawing relationship",
        ));
    }
    if drawings.is_empty() && (!chart_anchors.is_empty() || !moves.removed.is_empty()) {
        return Err(invalid(
            sheet_part,
            "Rewriting a chart anchor requires an existing drawing part",
        ));
    }
    let drawing = if let Some(r) = drawings.first() {
        r.resolved.clone().unwrap()
    } else {
        let reserved = out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        let folder = new
            .first()
            .and_then(|chart| chart.part.rsplit_once("/charts/").map(|(f, _)| f))
            .unwrap_or("xl");
        super::super::available_part_name(
            package,
            "",
            &format!("{folder}/drawings/dnaDrawing"),
            "xml",
            &reserved,
        )
    };
    if package
        .parts()
        .iter()
        .filter(|p| {
            package.relationships_of(Some(p.name())).is_some_and(|r| {
                r.items()
                    .iter()
                    .any(|r| r.resolved.as_deref() == Some(drawing.as_str()))
            })
        })
        .count()
        > 1
    {
        return Err(invalid(
            &drawing,
            "A drawing shared by worksheets cannot acquire a chart",
        ));
    }
    let mut chart_map: std::collections::BTreeMap<String, super::stored::FrameEdit> = Default::default();
    if !chart_anchors.is_empty() {
        let rels = package.relationships_of(Some(&drawing)).ok_or_else(|| {
            invalid(&drawing, "The drawing has no relationships for the chart frame")
        })?;
        for &(old, now) in chart_anchors {
            super::check_unique_chart_part(base, &old.part)?;
            super::valid_anchor_change(old, now)?;
            let mut matching = rels.items().iter().filter(|r| {
                (r.kind == CHART || r.kind == CHARTEX)
                    && r.mode == TargetMode::Internal
                    && r.resolved.as_deref() == Some(old.part.as_str())
            });
            let (Some(first), None) = (matching.next(), matching.next()) else {
                return Err(invalid(
                    &old.part,
                    "The chart frame relationship was not found uniquely in its drawing",
                ));
            };
            chart_map.insert(
                first.id.clone(),
                super::stored::FrameEdit {
                    anchor: (old.anchor != now.anchor).then_some(now.anchor),
                    name: (old.name != now.name).then(|| now.name.clone()),
                    hidden: (old.hidden != now.hidden).then_some(now.hidden),
                    description: (old.description != now.description).then(|| now.description.clone().unwrap_or_default()),
                    edit_as: (old.edit_as != now.edit_as).then(|| now.edit_as.clone()),
                    prints: (old.prints != now.prints).then_some(now.prints),
                    locked: (old.locked != now.locked).then_some(now.locked),
                },
            );
        }
    }
    let mut deleted: BTreeSet<String> = BTreeSet::new();
    if !moves.removed.is_empty() {
        let rels = package
            .relationships_of(Some(&drawing))
            .ok_or_else(|| invalid(&drawing, "The drawing has no relationships for the chart frame"))?;
        for part in moves.removed {
            let mut matching = rels.items().iter().filter(|r| {
                (r.kind == CHART || r.kind == CHARTEX)
                    && r.mode == TargetMode::Internal
                    && r.resolved.as_deref() == Some(part.as_str())
            });
            let (Some(first), None) = (matching.next(), matching.next()) else {
                return Err(invalid(part, "The chart frame relationship was not found uniquely in its drawing"));
            };
            deleted.insert(first.id.clone());
        }
    }
    let empty = format!("<xdr:wsDr xmlns:xdr=\"{XDR}\"/>");
    let mut xml = distinct(parts::current_part(package, out, &drawing, empty.as_bytes())?);
    let original_xml = xml.with_bytes(xml.bytes().to_vec());
    let shape_edits = plan.map(|p| &p.edits);
    // The relationships of the objects' links.
    let mut names = super::super::shapes::Names::default();
    let mut linked: Vec<&calc_doc_model::Shape> = new_shapes.iter().collect();
    linked.extend(shape_edits.iter().flat_map(|edits| edits.values()).filter_map(|edit| match edit {
        super::stored::StoredEdit::Changed(_, now) => Some(*now),
        super::stored::StoredEdit::Deleted => None,
    }));
    while let Some(shape) = linked.pop() {
        linked.extend(&shape.children);
        // A picture that fills the object. One that the drawing had keeps its relationship.
        if let calc_doc_model::ShapeFill::Picture(own) = &shape.fill
            && shape.kind != calc_doc_model::ShapeKind::Picture && shape.copy_from.is_none()
            && (own.is_empty() || new_shapes.iter().any(|new| std::ptr::eq(new, shape)) && shape.copy_of.is_none())
            && let Some(image) = shape.media.as_ref().and_then(|media| media.image.as_ref())
        {
            names.fills.insert(shape.id, put_image(package, &drawing, image, out)?);
        }
        // One copied from another drawing brings its own.
        let Some(link) = shape.link.as_ref().filter(|_| shape.copy_from.is_none()) else { continue };
        let mode = if link.address.is_some() { TargetMode::External } else { TargetMode::Internal };
        let id = parts::ensure_relationship_target(package, out, &drawing, HYPERLINK, &link.target(), mode)?;
        names.links.insert(link.target(), id);
    }
    if shape_edits.is_some_and(|e| !e.is_empty()) || !chart_map.is_empty() || !deleted.is_empty() {
        // The model holds anchors as they were before the session's row and column edits, which the save moves the
        // stored part through. With such edits on this sheet the stored objects are edited in the part as the file
        // stores it, then the part goes through the same moves (as a new frame does, `finish_body`).
        let empty_edits = std::collections::BTreeMap::new();
        let edits = shape_edits.unwrap_or(&empty_edits);
        let moved = structural.filter(|(edits, ..)| edits.edits().iter().any(|e| e.sheet() == source.id()));
        match moved {
            Some(_) => {
                let stored = distinct(super::super::strings::read_part(package, &drawing)?);
                let edited = super::stored::edit_with_charts(&stored, edits, &chart_map, &deleted, &names)?;
                let moved = crate::xml::XmlPart::new(drawing.clone(), moved_part(edited, &drawing, source, structural)?, crate::xml::XmlLimits::default());
                let body = super::stored::with_current_links(&moved, edits)?;
                xml = xml.with_bytes(body);
            }
            None => {
                let edited = super::stored::edit_with_charts(&xml, edits, &chart_map, &deleted, &names)?;
                xml = xml.with_bytes(edited);
            }
        }
    }
    parts::remove_relationship_ids(package, out, &drawing, &deleted)?;
    let mut ids = BTreeSet::new();
    let mut reader = Reader::new(&xml);
    match reader.expect()? {
        (XmlEvent::Start(e), _) if e.name.is(XDR, "wsDr") => {}
        _ => return Err(reader.invalid("Expected a spreadsheet drawing")),
    }
    while let Some((event, _)) = reader.next()? {
        if let XmlEvent::Start(e) = event {
            if e.name.is(XDR, "cNvPr") {
                if let Some(id) = e.attribute("id").and_then(|s| s.parse::<u32>().ok()) {
                    ids.insert(id);
                }
            }
        }
    }
    let mut frames = Vec::new();
    // Authored shapes keep their ids when the drawing leaves them free; one that collides with
    // an id of the drawing is given the next free one, and the connectors glued to it follow.
    let mut remap = names;
    // A chart a macro made keeps its identity when the drawing leaves it free (its name `Chart N`
    // is that identity less one); the shapes take theirs around it.
    let mut chart_ids: std::collections::BTreeMap<&str, u32> = Default::default();
    for chart in new.iter().chain(moves.moved_in) {
        if let Some(id) = chart.drawing_id.filter(|id| !ids.contains(id)) {
            ids.insert(id);
            chart_ids.insert(chart.part.as_str(), id);
        }
    }
    fn flatten<'a>(shapes: &'a [calc_doc_model::Shape], out: &mut Vec<&'a calc_doc_model::Shape>) {
        for shape in shapes {
            out.push(shape);
            flatten(&shape.children, out);
        }
    }
    let mut every = Vec::new();
    flatten(new_shapes, &mut every);
    for shape in every.iter().copied() {
        let id = if ids.contains(&shape.id) {
            (2..=u32::MAX)
                .find(|i| !ids.contains(i) && !every.iter().any(|s| s.id == *i))
                .ok_or_else(|| invalid(&drawing, "No shape identity is available"))?
        } else {
            shape.id
        };
        ids.insert(id);
        remap.ids.insert(shape.id, id);
    }
    for chart in new {
        let suffix = chart
            .part
            .rsplit_once("/charts/dnaChart")
            .and_then(|(_, s)| s.strip_suffix(".xml"));
        if chart.part.contains("..")
            || suffix.is_none_or(|s| !s.bytes().all(|b| b.is_ascii_digit()))
            || package.part(&chart.part).is_some()
            || out.added.iter().any(|(n, _)| n == &chart.part)
        {
            return Err(invalid(
                &chart.part,
                "A new chart needs a unique DNA chart part",
            ));
        }
        // A macro chart's series carry the caches Excel writes, read from the cells now (dc-piw0.9).
        let filled;
        let chart = match caches {
            Some(source) if chart.copy_of.is_none() && matches!(chart.anchor, ChartAnchor::TwoCell { .. }) => {
                filled = cache::filled(chart, source);
                &filled
            }
            _ => chart,
        };
        let mut bytes = if chart.copy_of.is_some() { super::copied::render(package, base, chart)? } else { render(chart)? };
        // A chart of this session is already where the row and column edits moved it.
        let structural = structural.filter(|_| !chart.made);
        if let Some((edits, _, after)) = structural {
            // Its formulas name the sheets as they are called now.
            for &edit in edits.edits() {
                let xml = crate::xml::XmlPart::new(
                    chart.part.clone(),
                    bytes,
                    crate::xml::XmlLimits::default(),
                );
                let rewrite = super::super::structural::Rewrite {
                    root: after,
                    rewriter: edits.rewriter.as_ref(),
                    change: calc_doc_model::StructuralChange::Axis(edit),
                };
                bytes = super::super::structural::chart_pass(&xml, edit, &rewrite)?
                    .unwrap_or_else(|| xml.bytes().to_vec());
            }
        }
        parts::put_part(package, out, &chart.part, bytes);
        parts::ensure_content_type(
            package,
            out,
            &chart.part,
            if modern::is_modern(chart) {
                modern::CONTENT_TYPE
            } else {
                "application/vnd.openxmlformats-officedocument.drawingml.chart+xml"
            },
        )?;
        if chart.copy_of.is_some() {
            super::copied::companions(package, chart, out)?;
        } else if modern::is_modern(chart) || chart.looks.style > 48 {
            for companion in modern::companions(chart)? {
                parts::put_part(package, out, &companion.part, companion.bytes);
                parts::ensure_content_type(package, out, &companion.part, companion.content_type)?;
                parts::ensure_relationship(package, out, &chart.part, companion.relationship, &companion.part)?;
            }
        }
        let rel = parts::ensure_relationship(package, out, &drawing, relationship(chart), &chart.part)?;
        let id = match chart_ids.get(chart.part.as_str()) {
            Some(id) => *id,
            None => {
                let id = (2..=u32::MAX)
                    .find(|i| !ids.contains(i))
                    .ok_or_else(|| invalid(&drawing, "No frame identity is available"))?;
                ids.insert(id);
                id
            }
        };
        let body = frame(chart, id, &rel)?;
        let body = finish_body(body, &drawing, source, structural)?;
        frames.push((chart.drawing_id, body));
    }
    // A chart that arrived from another sheet keeps its part: only its frame is written here.
    for chart in moves.moved_in {
        if package.part(&chart.part).is_none() {
            return Err(invalid(&chart.part, "A moved chart's part is not in the package"));
        }
        let rel = parts::ensure_relationship(package, out, &drawing, relationship(chart), &chart.part)?;
        let id = match chart_ids.get(chart.part.as_str()) {
            Some(id) => *id,
            None => {
                let id = (2..=u32::MAX)
                    .find(|i| !ids.contains(i))
                    .ok_or_else(|| invalid(&drawing, "No frame identity is available"))?;
                ids.insert(id);
                id
            }
        };
        let body = frame(chart, id, &rel)?;
        frames.push((chart.drawing_id, finish_body(body, &drawing, source, structural)?));
    }
    // The pictures' image parts, each with its relationship from the drawing.
    let mut media = super::super::shapes::MediaRels::new();
    // Objects copied from another sheet are written from its drawing, with their pictures.
    let mut elsewhere: std::collections::BTreeMap<u32, Vec<u8>> = Default::default();
    fn copies<'a>(shapes: &'a [calc_doc_model::Shape], out: &mut Vec<&'a calc_doc_model::Shape>, own: &mut Vec<&'a calc_doc_model::Shape>) {
        for shape in shapes {
            if shape.copy_from.is_some() {
                out.push(shape);
            } else {
                own.push(shape);
                copies(&shape.children, out, own);
            }
        }
    }
    let (mut from_elsewhere, mut own) = (Vec::new(), Vec::new());
    copies(new_shapes, &mut from_elsewhere, &mut own);
    for shape in from_elsewhere {
        let (Some(from), Some(id)) = (&shape.copy_from, shape.copy_of) else { continue };
        let mut held = Vec::new();
        flatten(base.definitions().shapes(from.sheet), &mut held);
        let stored = held.into_iter().find(|held| held.id == id && held.kind == shape.kind)
            .ok_or_else(|| invalid(&from.part, "The object that was copied is not in its drawing"))?;
        let was = base.sheet_by_id(from.sheet).map(|sheet| sheet.name().text().to_string_lossy());
        let renamed = was.as_deref().zip(plan.and_then(|plan| plan.sheet_name.as_deref())).filter(|_| from.whole_sheet);
        elsewhere.insert(shape.id, super::stored::from_another_drawing(package, out, &from.part, &drawing, stored, shape, &remap, renamed)?);
    }
    for shape in own.into_iter().filter(|s| s.kind == calc_doc_model::ShapeKind::Picture) {
        let Some(picture) = shape.media.as_ref() else { continue };
        let put = |item: &calc_doc_model::PictureMedia, out: &mut Changes| put_image(package, &drawing, item, out);
        let Some(image) = picture.image.as_ref() else { continue };
        let first = put(image, out)?;
        let svg = picture.svg.as_ref().map(|s| put(s, out)).transpose()?;
        let link = picture.link.as_deref().map(|to| parts::ensure_external_relationship(package, out, &drawing, IMAGE, to)).transpose()?;
        let id = remap.get(&shape.id).copied().unwrap_or(shape.id);
        media.insert(id, (first, svg, link));
    }
    // A new object that is (or holds) a stored one writes the stored element in its new place.
    let stored_element = |shape: &calc_doc_model::Shape| -> Option<Result<Vec<u8>, SaveRefusal>> {
        if let Some(element) = elsewhere.get(&shape.id).filter(|_| shape.copy_from.is_some()) {
            return Some(Ok(element.clone()));
        }
        // A copied slicer has a name of its own in its frame, which is written anew.
        let plan = plan.filter(|_| shape.kind != calc_doc_model::ShapeKind::Slicer)?;
        // A copy of a stored object is written from that object's element; a stored group's copy rewrites each child's
        // identity (and glue) in it too.
        if let Some(source) = shape.copy_of.and_then(|id| plan.sources.get(&id)) {
            return (source.kind == shape.kind).then(|| super::stored::element(&original_xml, source, shape, &remap));
        }
        let stored = plan.originals.get(&shape.id)?;
        (stored.kind == shape.kind).then(|| super::stored::element(&original_xml, stored, shape, &remap))
    };
    let mut shape_frames = Vec::new();
    for shape in new_shapes {
        let body = super::super::shapes::frame(shape, &remap, &media, &stored_element)?;
        shape_frames.push(finish_body(body, &drawing, source, structural.filter(|_| !shape.made))?);
    }
    let layout = plan.and_then(|p| p.layout.as_deref());
    // A new chart goes among the new shapes that lie over all stored objects.
    let over: Vec<usize> = match layout {
        Some(layout) => {
            let above = layout.iter().rposition(|slot| matches!(slot, super::stored::Slot::Stored(_))).map_or(0, |at| at + 1);
            layout[above..].iter().filter_map(|slot| if let super::stored::Slot::New(n) = slot { Some(*n) } else { None }).collect()
        }
        None => (0..new_shapes.len()).collect(),
    };
    let ids: Vec<u32> = new_shapes.iter().map(|shape| shape.id).collect();
    let tail = put_between(frames, &ids, &over, &mut shape_frames);
    match layout {
        Some(layout) => {
            let kept = |shape: &calc_doc_model::Shape| matches!(shape.kept.as_deref(), Some("ActiveX control" | "OLE object"));
            let legacy = plan.into_iter().flat_map(|plan| &plan.sources).filter(|(_, shape)| kept(shape)).map(|(id, _)| *id).collect();
            xml = xml.with_bytes(super::stored::arrange(&xml, layout, &legacy, &shape_frames, &tail)?)
        }
        None => {
            let mut frames = shape_frames.concat();
            frames.extend(tail);
            if !frames.is_empty() {
                xml = xml.with_bytes(parts::append_root(&xml, &frames)?);
            }
        }
    }
    put_drawing(package, sheet_part, &drawing, xml.bytes().to_vec(), out)
}

/// Writes the drawing part of a sheet and links the sheet with it.
fn put_drawing(package: &Package, sheet_part: &str, drawing: &str, bytes: Vec<u8>, out: &mut Changes) -> Result<(), SaveRefusal> {
    parts::put_part(package, out, drawing, bytes);
    parts::ensure_content_type(
        package,
        out,
        drawing,
        "application/vnd.openxmlformats-officedocument.drawing+xml",
    )?;
    let rel = parts::ensure_relationship(package, out, sheet_part, DRAWING, drawing)?;
    let source_xml = super::super::sheets::read_sheet(package, sheet_part)?;
    let xml = parts::current_part(package, out, sheet_part, source_xml.bytes())?;
    let body = format!("<drawing xmlns=\"{MAIN_NAMESPACE}\" xmlns:r=\"{REL}\" r:id=\"{rel}\"/>");
    let bytes = if super::super::sheets::is_chart_sheet_part(sheet_part) {
        parts::root_child(
            &xml,
            "chartsheet",
            "drawing",
            body.as_bytes(),
            &["legacyDrawing", "legacyDrawingHF", "drawingHF", "picture", "webPublishItems", "extLst"],
        )?
    } else {
        parts::worksheet_child(
            &xml,
            "drawing",
            body.as_bytes(),
            &[
                "legacyDrawing",
                "legacyDrawingHF",
                "picture",
                "oleObjects",
                "controls",
                "webPublishItems",
                "tableParts",
                "extLst",
            ],
        )?
    };
    parts::put_part(package, out, sheet_part, bytes);
    Ok(())
}

/// The order that a session gave the objects of `sheet`: the drawing holds a hidden shape for each Forms control, as
/// Excel writes it, and all its objects in that order.
pub(crate) fn restack(package: &Package, sheet_part: &str, after: &ModelRoot, sheet: calc_doc_model::value::SheetId, controls: &[calc_doc_model::FormControl], out: &mut Changes) -> Result<(), SaveRefusal> {
    use calc_doc_model::DrawnObject;
    let definitions = after.definitions();
    let order: Vec<&DrawnObject> = definitions.stacking(sheet).iter().filter(|object| match object {
        DrawnObject::Chart(part) => definitions.charts(sheet).iter().any(|chart| chart.part == *part),
        DrawnObject::Shape(id) => definitions.shapes(sheet).iter().any(|shape| shape.id == *id),
        DrawnObject::Control(id) => controls.iter().any(|control| control.id == *id),
    }).collect();
    let drawing = parts::relationship_targets(package, out, sheet_part, DRAWING)?.into_iter().next().map(|(_, target)| target);
    // Controls alone, in the order they have in the sheet, need no drawing.
    let own = controls.iter().map(|control| control.id);
    if order.is_empty() || drawing.is_none() && order.iter().copied().eq(&own.map(DrawnObject::Control).collect::<Vec<_>>()) {
        return Ok(());
    }
    let drawing = drawing.unwrap_or_else(|| {
        let reserved = out.added.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        super::super::available_part_name(package, "", "xl/drawings/dnaDrawing", "xml", &reserved)
    });
    let empty = format!("<xdr:wsDr xmlns:xdr=\"{XDR}\"/>");
    let xml = parts::current_part(package, out, &drawing, empty.as_bytes())?;
    let links = parts::relationship_targets(package, out, &drawing, "")?;
    let links: Vec<BTreeSet<String>> = order.iter().map(|object| match object {
        DrawnObject::Chart(part) => links.iter().filter(|(_, target)| target == part).map(|(id, _)| id.clone()).collect(),
        _ => BTreeSet::new(),
    }).collect();
    let placed: Vec<super::stored::Placed<'_>> = order.iter().zip(&links).map(|(object, links)| match object {
        DrawnObject::Chart(_) => super::stored::Placed::Chart(links),
        DrawnObject::Shape(id) | DrawnObject::Control(id) => super::stored::Placed::Object(*id),
    }).collect();
    let bytes = super::stored::restack(&xml, &placed, |at| {
        let DrawnObject::Control(id) = order[at] else { return None };
        controls.iter().find(|control| control.id == *id).map(super::super::controls::twin)
    })?;
    put_drawing(package, sheet_part, &drawing, bytes, out)
}

/// Writes each new chart's frame before the first new shape made after it: the drawing's z-order is its document
/// order, and charts and shapes made in a session take their identities from one counter (dc-jfzn3). `over` are the
/// places in `shapes` that may take one, from the bottom up; a chart without an identity comes before them all. What
/// lies over the last of them is returned.
fn put_between(charts: Vec<(Option<u32>, Vec<u8>)>, ids: &[u32], over: &[usize], shapes: &mut [Vec<u8>]) -> Vec<u8> {
    // The shapes may have been put in another order since they were made: their places stay those of the counter.
    let mut made: Vec<u32> = over.iter().map(|&n| ids[n]).collect();
    made.sort_unstable();
    let mut charts = charts;
    charts.sort_by_key(|(id, _)| *id);
    let mut charts = charts.into_iter().peekable();
    for (&n, made) in over.iter().zip(made) {
        let mut under = Vec::new();
        while let Some((_, frame)) = charts.next_if(|(id, _)| id.is_none_or(|id| id < made)) {
            under.extend(frame);
        }
        shapes[n].splice(..0, under);
    }
    charts.flat_map(|(_, frame)| frame).collect()
}

/// A whole drawing part's bytes moved by the structural edits of its sheet that the save also applies.
fn moved_part(
    mut bytes: Vec<u8>,
    drawing: &str,
    source: &LoadedSheet,
    structural: Option<(&super::super::structural::StructuralEdits, &ModelRoot, &ModelRoot)>,
) -> Result<Vec<u8>, SaveRefusal> {
    if let Some((edits, before, _)) = structural {
        for &edit in edits.edits() {
            let xml = crate::xml::XmlPart::new(drawing.to_owned(), bytes, crate::xml::XmlLimits::default());
            let rewrite = super::super::structural::Rewrite {
                root: before,
                rewriter: edits.rewriter.as_ref(),
                change: calc_doc_model::StructuralChange::Axis(edit),
            };
            bytes = super::super::structural::drawing_pass(&xml, source.id(), edit, &rewrite)?.unwrap_or_else(|| xml.bytes().to_vec());
        }
    }
    Ok(bytes)
}

/// One authored anchor's bytes, moved by the structural edits of its sheet that the save also applies.
fn finish_body(
    mut body: Vec<u8>,
    drawing: &str,
    source: &LoadedSheet,
    structural: Option<(&super::super::structural::StructuralEdits, &ModelRoot, &ModelRoot)>,
) -> Result<Vec<u8>, SaveRefusal> {
    if let Some((edits, _, after)) = structural {
        for &edit in edits.edits() {
            let xml = crate::xml::XmlPart::new(
                drawing.to_owned(),
                [
                    format!("<xdr:wsDr xmlns:xdr=\"{XDR}\">").as_bytes(),
                    &body,
                    b"</xdr:wsDr>",
                ]
                .concat(),
                crate::xml::XmlLimits::default(),
            );
            let rewrite = super::super::structural::Rewrite {
                root: after,
                rewriter: edits.rewriter.as_ref(),
                change: calc_doc_model::StructuralChange::Axis(edit),
            };
            if let Some(bytes) = super::super::structural::drawing_pass(&xml, source.id(), edit, &rewrite)? {
                let xml = xml.with_bytes(bytes);
                let mut r = Reader::new(&xml);
                match r.expect()? {
                    (XmlEvent::Start(e), _) if e.name.is(XDR, "wsDr") => {}
                    _ => return Err(r.invalid("Expected a spreadsheet drawing")),
                }
                let (_, span) = r.expect()?;
                let end = r.element_end()?;
                body = xml.bytes()[span.0..end].to_vec();
            }
        }
    }
    Ok(body)
}

#[cfg(test)]
mod stored_edit_tests {
    use super::*;
    use calc_doc_model::{Shape, ShapeKind};

    /// A moved object stored as `mc:AlternateContent` with two alternatives is moved in both: each alternative's
    /// anchor corners and transform are rewritten alike, and nothing else changes.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn moved_object_rewrites_every_alternative() {
        let point = |c: u32, r: u32| format!("<xdr:col>{c}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>0</xdr:rowOff>");
        let anchor = |tag: &str| {
            format!(
                "<xdr:twoCellAnchor><xdr:from>{}</xdr:from><xdr:to>{}</xdr:to><xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"{tag}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm rot=\"60000\"><a:off x=\"1\" y=\"2\"/><a:ext cx=\"3\" cy=\"4\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>",
                point(1, 1),
                point(3, 4)
            )
        };
        let xml = format!(
            "<xdr:wsDr xmlns:xdr=\"{XDR}\" xmlns:a=\"{A}\" xmlns:mc=\"{MC}\"><mc:AlternateContent><mc:Choice Requires=\"a14\">{}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent></xdr:wsDr>",
            anchor("Choice"),
            anchor("Fallback")
        );
        let part = crate::xml::XmlPart::from_bytes("xl/drawings/drawing1.xml", xml.clone().into_bytes());
        let from = DrawingPoint { column: 5, column_offset: 0, row: 6, row_offset: 0 };
        let to = DrawingPoint { column: 7, column_offset: 0, row: 9, row_offset: 0 };
        let mut shape = Shape::new(2, "Choice".into(), ShapeKind::Shape, ChartAnchor::TwoCell { from, to });
        (shape.offset, shape.extent, shape.rotation) = ((10, 20), (30, 40), 60000);
        let shape = shape;
        let mut before = shape.clone();
        before.anchor = ChartAnchor::TwoCell { from: DrawingPoint { column: 1, column_offset: 0, row: 1, row_offset: 0 }, to: DrawingPoint { column: 3, column_offset: 0, row: 4, row_offset: 0 } };
        (before.offset, before.extent) = ((1, 2), (3, 4));
        let edits = std::collections::BTreeMap::from([(2, super::super::stored::StoredEdit::Changed(&before, &shape))]);
        let out = String::from_utf8(super::super::stored::edit(&part, &edits).unwrap()).unwrap();
        let moved = |tag: &str| {
            format!(
                "<xdr:twoCellAnchor><xdr:from>{}</xdr:from><xdr:to>{}</xdr:to><xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"{tag}\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm rot=\"60000\"><a:off x=\"10\" y=\"20\"/><a:ext cx=\"30\" cy=\"40\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor>",
                point(5, 6),
                point(7, 9)
            )
        };
        let expected = xml.replace(&anchor("Choice"), &moved("Choice")).replace(&anchor("Fallback"), &moved("Fallback"));
        assert_eq!(out, expected);
    }
}

/// Puts an image into the package, with a relationship from the drawing: its id.
fn put_image(package: &Package, drawing: &str, item: &calc_doc_model::PictureMedia, out: &mut Changes) -> Result<String, SaveRefusal> {
    let extension = super::super::shapes::media_extension(&item.content_type)
        .ok_or_else(|| invalid(drawing, "A picture's media type is not one Excel stores"))?;
    let reserved = out.added.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    let part = super::super::available_part_name(package, "", "xl/media/image", extension, &reserved);
    parts::put_part(package, out, &part, item.bytes.to_vec());
    parts::ensure_content_type(package, out, &part, &item.content_type)?;
    parts::ensure_relationship(package, out, drawing, IMAGE, &part)
}
