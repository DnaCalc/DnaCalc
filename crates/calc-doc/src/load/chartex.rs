//! Excel 2016's charts (dc-zjsg.6): the `cx:chart` frames of a drawing part (a frame Excel writes in a block of
//! alternatives, whole anchors or the object inside one, with a text-box fallback for older readers), and each
//! `cx:chartSpace` part they name, read into the chart model: a plot of kind `cx:<layoutId>` (`cx:waterfall`,
//! `cx:funnel`, `cx:clusteredColumn` for a histogram, `cx:treemap`, ...) whose series carry the formulas and cached
//! points of their data. The parts stay in the package as stored.

use super::drawing::{Node, alternate_content_branch, part_tree, point};
use super::chart::PointBudget;
use crate::opc::Package;
use calc_doc_model::{Chart, ChartAnchor, ChartAxis, ChartPaint, ChartBorder, ChartData, ChartLabels, ChartPlot, ChartSeries, ChartTextStyle};

pub(super) const CHARTEX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
const CHARTEX_URI: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";

/// Whether `frame` (an `xdr:graphicFrame`) holds an Excel 2016 chart.
pub(super) fn is_chartex_frame(frame: &Node) -> bool {
    frame.child("graphic").and_then(|g| g.child("graphicData")).and_then(|d| d.attribute("uri")) == Some(CHARTEX_URI)
}

fn anchor_of(node: &Node) -> Option<ChartAnchor> {
    let ext = |n: &Node| (n.number("cx").unwrap_or(0), n.number("cy").unwrap_or(0));
    Some(match node.local.as_str() {
        "twoCellAnchor" => ChartAnchor::TwoCell { from: point(node.child("from")?), to: point(node.child("to")?) },
        "oneCellAnchor" => {
            let (width, height) = node.child("ext").map(ext).unwrap_or_default();
            ChartAnchor::OneCell { from: point(node.child("from")?), width, height }
        }
        "absoluteAnchor" => {
            let pos = node.child("pos")?;
            let (width, height) = node.child("ext").map(ext).unwrap_or_default();
            ChartAnchor::Absolute { x: pos.number("x").unwrap_or(0), y: pos.number("y").unwrap_or(0), width, height }
        }
        _ => return None,
    })
}

/// The chart frames of an anchor: its object, or the chosen alternative's.
fn anchor_frame(anchor: &Node, out: &mut Vec<super::chart::Frame>) {
    let Some(place) = anchor_of(anchor) else { return };
    for object in &anchor.children {
        let object = match object.local.as_str() {
            "AlternateContent" => match alternate_content_branch(object).and_then(|b| b.children.first()) {
                Some(chosen) => chosen,
                None => continue,
            },
            _ => object,
        };
        if object.local == "graphicFrame" && is_chartex_frame(object) {
            let cnv = object.child("nvGraphicFramePr").and_then(|n| n.child("cNvPr"));
            let name = cnv.and_then(|c| c.attribute("name")).unwrap_or_default();
            let hidden = cnv.and_then(|c| c.attribute("hidden")).is_some_and(|v| matches!(v, "1" | "true"));
            let id = object
                .child("graphic")
                .and_then(|g| g.child("graphicData"))
                .and_then(|d| d.child("chart"))
                .and_then(|c| c.attribute("r:id"));
            if let Some(id) = id {
                out.push(super::chart::Frame {
                    name: name.to_owned(),
                    macro_name: object.attribute("macro").unwrap_or_default().to_owned(),
                    description: cnv.and_then(|c| c.attribute("descr")).map(str::to_owned),
                    anchor: place,
                    id: id.to_owned(),
                    edit_as: anchor.attribute("editAs").map(str::to_owned),
                    hidden,
                    prints: super::drawing::client_flag(anchor, "fPrintsWithSheet"),
                    locked: super::drawing::client_flag(anchor, "fLocksWithSheet"),
                });
            }
        }
    }
}

/// The Excel 2016 chart frames of the drawing part `part`, in its order: each frame's name, anchor and relationship.
pub(super) fn frames(package: &Package, part: &str) -> Vec<super::chart::Frame> {
    let Some(root) = super::read_xml(package, part).ok().and_then(|xml| super::drawing::xml_tree(&super::identities::distinct(xml))) else { return Vec::new() };
    let mut out = Vec::new();
    for child in &root.children {
        match child.local.as_str() {
            "AlternateContent" => {
                if let Some(branch) = alternate_content_branch(child) {
                    for anchor in &branch.children {
                        anchor_frame(anchor, &mut out);
                    }
                }
            }
            _ => anchor_frame(child, &mut out),
        }
    }
    out
}

/// A level's points by index, their slots taken from the workbook's `budget`: `None` when it runs
/// out (dc-pun36).
fn points(level: &Node, budget: &mut PointBudget) -> Option<Vec<Option<String>>> {
    let count = level.number("ptCount").and_then(|n| usize::try_from(n).ok()).unwrap_or(0).min(1_000_000);
    if !budget.take(count) {
        return None;
    }
    let mut out = vec![None; count];
    for pt in level.children.iter().filter(|c| c.local == "pt") {
        if let Some(i) = pt.number("idx").and_then(|i| usize::try_from(i).ok()).filter(|i| *i < 1_000_000) {
            if i >= out.len() {
                if !budget.take(i + 1 - out.len()) {
                    return None;
                }
                out.resize(i + 1, None);
            }
            out[i] = Some(pt.text.clone());
        }
    }
    Some(out)
}

/// A dimension's formula and its first level's points, by index.
fn dimension(node: &Node, numeric: bool, budget: &mut PointBudget) -> Option<ChartData> {
    let formula = node.child("f").map(|f| f.text.trim().to_owned());
    let cache = match node.child("lvl") {
        Some(level) => points(level, budget)?,
        None => Vec::new(),
    };
    Some(ChartData { formula, cache, numeric })
}

fn text_of(node: &Node) -> String {
    let mut out = node.text.clone();
    for child in &node.children {
        out.push_str(&text_of(child));
    }
    out
}

/// A series' `<cx:dataLabels>` settings (dc-zjsg.15): position, `<cx:visibility>` flags, `<cx:separator>`,
/// `<cx:dataLabelHidden>` deletions and `<cx:dataLabel>` per-point overrides.
fn data_labels(node: &Node) -> ChartLabels {
    let flag = |v: &Node, name: &str| v.attribute(name).is_some_and(|a| matches!(a, "1" | "true"));
    let mut labels = ChartLabels {
        position: node.attribute("pos").map(str::to_owned),
        separator: node.child("separator").map(|s| s.text.clone()),
        ..ChartLabels::default()
    };
    if let Some(v) = node.child("visibility") {
        labels.series = flag(v, "seriesName");
        labels.category = flag(v, "categoryName");
        labels.value = flag(v, "value");
    }
    for hidden in node.children.iter().filter(|c| c.local == "dataLabelHidden") {
        if let Some(idx) = hidden.number("idx").and_then(|v| u32::try_from(v).ok()) {
            labels.points.push((idx, ChartLabels { deleted: true, ..ChartLabels::default() }));
        }
    }
    for pt in node.children.iter().filter(|c| c.local == "dataLabel") {
        let Some(idx) = pt.number("idx").and_then(|v| u32::try_from(v).ok()) else { continue };
        let vis = pt.child("visibility");
        let own = |name: &str, inherited: bool| {
            vis.and_then(|v| v.attribute(name)).map_or(inherited, |a| matches!(a, "1" | "true"))
        };
        let resolved = ChartLabels {
            value: own("value", labels.value),
            category: own("categoryName", labels.category),
            series: own("seriesName", labels.series),
            percent: false,
            position: pt.attribute("pos").map(str::to_owned).or_else(|| labels.position.clone()),
            separator: pt.child("separator").map(|s| s.text.clone()).or_else(|| labels.separator.clone()),
            deleted: false,
            number_format: None,
            points: Vec::new(),
            text: Default::default(),
            paint: Default::default(),
            source: None,
            moved: None,
            leaders: false,
            leader_paint: Default::default(),
            turn: None,
            ..Default::default()
        };
        labels.points.push((idx, resolved));
    }
    labels
}

/// Gridlines, with the line they state in RGB.
fn gridlines(node: &Node) -> ChartPaint {
    let line = node.child("spPr").and_then(|p| p.child("ln"));
    ChartPaint {
        no_line: line.is_some_and(|l| l.child("noFill").is_some()),
        line: line.and_then(|l| l.child("solidFill")?.child("srgbClr")?.attribute("val")).map(str::to_owned),
        width: line.and_then(|l| l.number("w")).and_then(|w| u32::try_from(w).ok()),
        dash: line.and_then(|l| l.child("prstDash")?.attribute("val")).map(str::to_owned),
        ..ChartPaint::default()
    }
}

/// The axes of a plot area ([MS-ODRAWXML] 2.24.3.3). Where they stand follows from the kind: names lie below but for a
/// funnel's, values stand at the left, and a second axis of values at the right.
fn axes(area: &Node, kind: &str) -> Vec<ChartAxis> {
    let mut found: Vec<ChartAxis> = Vec::new();
    for node in area.children.iter().filter(|c| c.local == "axis") {
        let Some(id) = node.number("id").and_then(|id| u32::try_from(id).ok()) else { continue };
        let values = node.child("valScaling");
        let position = match values {
            Some(_) if found.iter().any(|axis| axis.kind == "valAx") => "r",
            Some(_) => "l",
            None if kind == "cx:funnel" => "l",
            None => "b",
        };
        // `auto` stands for no number.
        let number = |name: &str| values.and_then(|v| v.attribute(name)).filter(|v| v.parse::<f64>().is_ok()).map(str::to_owned);
        let title = node.child("title").map(|title| {
            let text = |child: &str| title.child(child).map(text_of).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
            text("tx").or_else(|| text("txPr")).unwrap_or_else(|| "Axis Title".into())
        });
        let format = node.child("numFmt").filter(|f| !matches!(f.attribute("sourceLinked"), Some("1" | "true")));
        found.push(ChartAxis {
            id,
            kind: if values.is_some() { "valAx" } else { "catAx" }.into(),
            position: Some(position.into()),
            deleted: matches!(node.attribute("hidden"), Some("1" | "true")),
            major_gridlines: node.child("majorGridlines").map(gridlines),
            minor_gridlines: node.child("minorGridlines").map(gridlines),
            tick_labels_hidden: node.child("tickLabels").is_none(),
            number_format: format.and_then(|f| f.attribute("formatCode")).map(str::to_owned),
            title,
            minimum: number("min"),
            maximum: number("max"),
            major_unit: number("majorUnit"),
            minor_unit: number("minorUnit"),
            ..ChartAxis::default()
        });
    }
    let names = found.iter().find(|axis| axis.kind == "catAx").map(|axis| axis.id);
    let values = found.iter().find(|axis| axis.kind == "valAx").map(|axis| axis.id);
    for axis in &mut found {
        axis.cross_axis = if axis.kind == "catAx" { values } else { names };
    }
    found
}

/// The `cx:chartSpace` part `part` as a chart, its caches taken from the workbook's `budget`.
pub(super) fn read(
    package: &Package,
    part: &str,
    name: String,
    anchor: ChartAnchor,
    budget: &mut PointBudget,
) -> Option<Chart> {
    read_tree(&part_tree(package, part)?, part, name, anchor, budget)
}

fn read_tree(root: &Node, part: &str, name: String, anchor: ChartAnchor, budget: &mut PointBudget) -> Option<Chart> {
    if root.local != "chartSpace" {
        return None;
    }
    let data = root.child("chartData")?;
    let mut dimensions = |id: &str| -> Option<(Option<ChartData>, Option<ChartData>, Vec<Vec<Option<String>>>)> {
        let set = data.children.iter().find(|d| d.local == "data" && d.attribute("id") == Some(id))?;
        let category_node = set.children.iter().find(|d| d.local == "strDim" || (d.local == "numDim" && d.attribute("type") == Some("cat")));
        // The levels in one pass (each found again by position made many levels quadratic).
        let levels: Vec<&Node> = category_node.map_or_else(Vec::new, |d| d.children.iter().filter(|c| c.local == "lvl").collect());
        let outer = levels.iter().skip(1).map(|level| points(level, budget)).collect::<Option<Vec<_>>>()?;
        // The formula of several levels spans all their cells; the host reads each level from it.
        let categories = match category_node {
            Some(d) => Some(dimension(d, d.local == "numDim", budget)?),
            None => None,
        };
        let values = set
            .children
            .iter()
            .find(|d| d.local == "numDim" && matches!(d.attribute("type"), Some("val" | "size") | None));
        let values = match values {
            Some(d) => Some(dimension(d, true, budget)?),
            None => None,
        };
        Some((categories, values, outer))
    };
    let chart_node = root.child("chart")?;
    // The text stands in cx:tx, and again in cx:txPr where that states a look. A title without either is Excel's own.
    // A title that shows a cell has its formula beside its text.
    let title_formula = chart_node.child("title")
        .and_then(|title| title.child("tx")?.child("txData")?.child("f")).map(|f| f.text.trim().to_owned()).filter(|f| !f.is_empty());
    let title = chart_node.child("title").map(|title| {
        let stated = title.child("tx").and_then(|tx| tx.child("txData")).and_then(|data| data.child("v"));
        if let Some(text) = stated.map(|v| v.text.trim().to_owned()).filter(|t| !t.is_empty()) {
            return text;
        }
        if title_formula.is_some() {
            return String::new();
        }
        let text = |child: &str| title.child(child).map(text_of).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        text("tx").or_else(|| text("txPr")).unwrap_or_else(|| "Chart Title".into())
    });
    let properties = chart_node
        .child("title")
        .and_then(|t| t.child("txPr")?.child("p")?.child("pPr")?.child("defRPr"));
    let title_style = ChartTextStyle {
        size: properties.and_then(|p| p.number("sz")).and_then(|size| u32::try_from(size).ok()),
        bold: properties.and_then(|p| p.attribute("b")).map(|b| matches!(b, "1" | "true")),
        ..ChartTextStyle::default()
    };
    let element_text = (title_style != ChartTextStyle::default()).then(|| ("title".to_owned(), title_style)).into_iter().collect();
    // The chart area's fill and outline, where they state an RGB color.
    let area_fill = root.child("spPr").and_then(|p| p.child("solidFill")?.child("srgbClr")?.attribute("val")).map(str::to_owned);
    let line = root.child("spPr").and_then(|p| p.child("ln"));
    let area_border = ChartBorder {
        none: line.is_some_and(|l| l.child("noFill").is_some()),
        color: line.and_then(|l| l.child("solidFill")?.child("srgbClr")?.attribute("val")).map(str::to_owned),
        dash: None,
        width: line.and_then(|l| l.number("w")).and_then(|w| u32::try_from(w).ok()),
    };
    let legend = chart_node.child("legend").map(|l| l.attribute("pos").unwrap_or("r").to_owned());
    let region = chart_node.child("plotArea")?.child("plotAreaRegion")?;
    let mut plot = ChartPlot::default();
    for (index, series) in region.children.iter().filter(|c| c.local == "series").enumerate() {
        let layout = series.attribute("layoutId").unwrap_or("clusteredColumn");
        if plot.kind.is_empty() {
            plot.kind = format!("cx:{layout}");
        }
        if layout == "paretoLine" {
            plot.pareto = true;
            continue;
        }
        let id = series.child("dataId").and_then(|d| d.attribute("val")).unwrap_or("0");
        let (categories, values, outer_levels) = dimensions(id)?;
        let name = series.child("tx").and_then(|t| t.child("txData")).map(|t| ChartData {
            formula: t.child("f").map(|f| f.text.trim().to_owned()),
            cache: vec![t.child("v").map(|v| v.text.clone())],
            numeric: false,
        });
        if let Some(statistics) = series.child("layoutPr").and_then(|l| l.child("statistics")) {
            plot.box_inclusive = statistics.attribute("quartileMethod") == Some("inclusive");
        }
        if let Some(v) = series.child("layoutPr").and_then(|l| l.child("visibility")) {
            let on = |name: &str, default: bool| v.attribute(name).map_or(default, |a| matches!(a, "1" | "true"));
            plot.box_visibility = Some([on("meanMarker", true), on("meanLine", false), on("outliers", true), on("nonoutliers", false)]);
        }
        if let Some(b) = series.child("layoutPr").and_then(|l| l.child("binning")) {
            // The schema gives the size and the number as text, and the outer bins as attributes ([MS-ODRAWXML]
            // 2.24.3.7).
            let val = |name: &str| {
                let child = b.child(name);
                child.and_then(|n| n.attribute("val")).or_else(|| b.attribute(name))
                    .or_else(|| child.map(|n| n.text.trim()).filter(|text| !text.is_empty()))
                    .map(str::to_owned)
            };
            plot.binning = Some(calc_doc_model::Binning {
                size: val("binSize"),
                count: val("binCount"),
                closed_left: b.attribute("intervalClosed") == Some("l"),
                underflow: val("underflow"),
                overflow: val("overflow"),
            });
        }
        if let Some(subtotals) = series.child("layoutPr").and_then(|l| l.child("subtotals")) {
            plot.subtotals = subtotals.children.iter().filter_map(|i| i.number("val")).filter_map(|v| u32::try_from(v).ok()).collect();
        }
        let labels = series.child("dataLabels").map(data_labels);
        plot.series.push(ChartSeries { index: index as u32, name, categories, values, outer_levels, labels, ..ChartSeries::default() });
    }
    plot.gap_width = chart_node
        .child("plotArea")
        .and_then(|a| a.children.iter().filter(|c| c.local == "axis").find_map(|a| a.child("catScaling")))
        .and_then(|c| c.attribute("gapWidth"))
        .map(str::to_owned);
    if plot.series.is_empty() {
        return None;
    }
    let axes = axes(chart_node.child("plotArea")?, &plot.kind);
    plot.axis_ids = axes.iter().map(|axis| axis.id).collect();
    Some(Chart {
        shapes: Vec::new(),
        edit_as: None,
        looks: Default::default(),
        part: part.to_owned(),
        name,
        description: None,
        hidden: false,
        prints: true,
        locked: true,
        anchor,
        drawing_id: None,
        made: false,
        followed_edits: 0,
        copy_of: None,
        lang: None,
        unique_next: 0,
        title,
        title_formula,
        // Without a title of its own such a chart shows none.
        auto_title_deleted: chart_node.child("title").is_none(),
        plot_visible_only: false,
        legend,
        plots: vec![plot],
        axes,
        text_style: Default::default(),
        element_text,
        area_fill,
        area_paint: Default::default(),
        plot_paint: Default::default(),
        data_table: None,
        plot_fill: None,
        area_border,
        plot_border: Default::default(),
        element_text_complex: Default::default(),
        element_paint: Default::default(),
        element_turn: Default::default(),
        element_place: Default::default(),
        legend_hidden: Default::default(),
        kept_formulas: Vec::new(),
        settings: Default::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::{XmlLimits, XmlPart};

    /// A chartex of `series` funnel series all naming data 0, whose categories have `levels`
    /// levels and whose values cache `points` slots.
    fn chartex(series: usize, levels: usize, points: usize) -> Node {
        let xml = format!(
            concat!(
                "<cx:chartSpace xmlns:cx=\"{CHARTEX_URI}\">",
                "<cx:chartData><cx:data id=\"0\">",
                "<cx:strDim type=\"cat\">{levels}</cx:strDim>",
                "<cx:numDim type=\"val\"><cx:lvl ptCount=\"{points}\"><cx:pt idx=\"0\">10</cx:pt></cx:lvl></cx:numDim>",
                "</cx:data></cx:chartData>",
                "<cx:chart><cx:plotArea><cx:plotAreaRegion>{series}</cx:plotAreaRegion></cx:plotArea></cx:chart></cx:chartSpace>"
            ),
            CHARTEX_URI = CHARTEX_URI,
            levels = "<cx:lvl ptCount=\"1\"><cx:pt idx=\"0\">Mon</cx:pt></cx:lvl>".repeat(levels),
            points = points,
            series = "<cx:series layoutId=\"funnel\"><cx:dataId val=\"0\"/></cx:series>".repeat(series),
        );
        let part = XmlPart::new("xl/charts/chartEx1.xml".into(), xml.into_bytes(), XmlLimits::default());
        super::super::drawing::xml_tree(&part).unwrap()
    }

    /// dc-pun36: every series naming the same data reads its points again, each from the
    /// workbook's one budget; past it the chart is not read. Many category levels are read in
    /// one pass (each found again by position was quadratic in their number).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_pun36_chartex_caches_take_the_workbook_budget() {
        let anchor = || ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 };
        // Three series of 1 category slot and 300 value slots: 903 of 1,000.
        let mut budget = PointBudget::new(1_000);
        let chart = read_tree(&chartex(3, 1, 300), "chartEx1.xml", "A".into(), anchor(), &mut budget).expect("within");
        assert_eq!(chart.plots[0].series.len(), 3);
        assert_eq!(chart.plots[0].series[2].values.as_ref().unwrap().cache.len(), 300);
        assert!(read_tree(&chartex(1, 1, 300), "chartEx1.xml", "B".into(), anchor(), &mut budget).is_none());
        let levels = 30_000;
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();
        let chart = read_tree(&chartex(1, levels, 1), "chartEx1.xml", "D".into(), anchor(), &mut PointBudget::default()).expect("levels");
        assert_eq!(chart.plots[0].series[0].outer_levels.len(), levels - 1);
        #[cfg(not(target_arch = "wasm32"))]
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    }

    fn parse_funnel(labels_xml: &str) -> Chart {
        let xml = format!(
            concat!(
                "<cx:chartSpace xmlns:cx=\"{CHARTEX_URI}\">",
                "<cx:chartData><cx:data id=\"0\">",
                "<cx:strDim type=\"cat\"><cx:lvl ptCount=\"3\"><cx:pt idx=\"0\">Mon</cx:pt><cx:pt idx=\"1\">Tue</cx:pt><cx:pt idx=\"2\">Wed</cx:pt></cx:lvl></cx:strDim>",
                "<cx:numDim type=\"val\"><cx:lvl ptCount=\"3\"><cx:pt idx=\"0\">10</cx:pt><cx:pt idx=\"1\">12</cx:pt><cx:pt idx=\"2\">9</cx:pt></cx:lvl></cx:numDim>",
                "</cx:data></cx:chartData>",
                "<cx:chart><cx:plotArea><cx:plotAreaRegion>",
                "<cx:series layoutId=\"funnel\">{labels_xml}<cx:dataId val=\"0\"/></cx:series>",
                "</cx:plotAreaRegion></cx:plotArea></cx:chart></cx:chartSpace>"
            ),
            CHARTEX_URI = CHARTEX_URI,
            labels_xml = labels_xml,
        );
        let part = XmlPart::new("xl/charts/chartEx2.xml".into(), xml.into_bytes(), XmlLimits::default());
        let root = super::super::drawing::xml_tree(&part).unwrap();
        read_tree(&root, "xl/charts/chartEx2.xml", "Funnel".into(), ChartAnchor::Absolute { x: 0, y: 0, width: 100, height: 100 }, &mut PointBudget::default()).unwrap()
    }

    /// dc-zjsg.15: `<cx:dataLabels>` on a chartEx series is read into `ChartSeries::labels`; absent stays `None`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    #[allow(non_snake_case)]
    fn dw5_dc_zjsg_15__chartex_reads_data_labels_and_visibility_flags() {
        let plain = parse_funnel("");
        assert_eq!(plain.plots[0].series[0].labels, None);

        // Excel's default funnel (`dw2/windows-results/chartex-excel.xlsx` `chartEx2.xml`).
        let excel = parse_funnel(r#"<cx:dataLabels><cx:visibility seriesName="0" categoryName="0" value="1"/></cx:dataLabels>"#);
        let labels = excel.plots[0].series[0].labels.as_ref().unwrap();
        assert_eq!((labels.series, labels.category, labels.value, labels.deleted), (false, false, true, false));
        assert_eq!((labels.position.as_deref(), labels.separator.as_deref()), (None, None));
        assert!(labels.points.is_empty());

        // Position, separator, hidden point and per-point override.
        let custom = parse_funnel(concat!(
            r#"<cx:dataLabels pos="ctr"><cx:visibility seriesName="1" categoryName="0" value="1"/><cx:separator>; </cx:separator>"#,
            r#"<cx:dataLabelHidden idx="2"/>"#,
            r#"<cx:dataLabel idx="1" pos="inEnd"><cx:visibility categoryName="1" seriesName="0"/><cx:separator>: </cx:separator></cx:dataLabel>"#,
            r#"</cx:dataLabels>"#
        ));
        let labels = custom.plots[0].series[0].labels.as_ref().unwrap();
        assert_eq!((labels.series, labels.category, labels.value), (true, false, true));
        assert_eq!((labels.position.as_deref(), labels.separator.as_deref()), (Some("ctr"), Some("; ")));
        assert_eq!(labels.points.len(), 2);
        assert_eq!(labels.points[0].0, 2);
        assert!(labels.points[0].1.deleted);
        assert_eq!(labels.points[1].0, 1);
        assert_eq!(
            (labels.points[1].1.series, labels.points[1].1.category, labels.points[1].1.value),
            (false, true, true)
        );
        assert_eq!(
            (labels.points[1].1.position.as_deref(), labels.points[1].1.separator.as_deref()),
            (Some("inEnd"), Some(": "))
        );
    }
}
