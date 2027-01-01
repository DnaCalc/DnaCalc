//! Edit retained chart properties while preserving plots, axes, styles and extension records.
use super::{
    SaveRefusal,
    author::Changes,
    reader::Reader,
    strings::read_part,
    text::{RawTag, Splice},
};
use crate::{
    opc::Package,
    xml::{XmlEvent, XmlPart},
};
use calc_doc_model::{Chart, ChartBorder, ChartData, ChartLabels, ChartPlot, ChartSeries, ModelRoot};
const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
mod analysis;
pub(crate) mod cache;
mod colour;
mod copied;
pub(crate) mod create;
mod details;
mod filter;
pub(crate) mod formulas;
mod orders;
mod points;
mod modern;
mod stored;
mod font;
mod inside;
mod looks;
mod space;
pub(crate) fn check_frames(
    package: &Package,
    base: &ModelRoot,
    source: &crate::load::LoadedSheet,
    chart_anchors: &[(&Chart, &Chart)],
    charts: &[Chart],
    moved_in: &[Chart],
    removed: &[String],
) -> Result<(), SaveRefusal> {
    let moves = create::Moves { moved_in, removed };
    create::add_with(package, base, source, chart_anchors, charts, &[], None, &mut Changes::default(), None, None, moves)
}

/// Preflight a sheet's drawing objects after an edit (dc-zjsg.4): the stored ones moved, resized or deleted and the
/// ones added, through the saver's own matching and writers.
pub(crate) fn check_shapes(
    package: &Package,
    base: &ModelRoot,
    source: &crate::load::LoadedSheet,
    original: &[calc_doc_model::Shape],
    shapes: &[calc_doc_model::Shape],
) -> Result<(), SaveRefusal> {
    let plan = stored::plan(original, shapes)?;
    if plan.is_empty() {
        return Ok(());
    }
    create::add_with(package, base, source, &[], &[], &plan.new, Some(&plan), &mut Changes::default(), None, None, create::Moves::default())
}

/// The charts the session moved from one sheet to another (`Chart.Location`, dc-oxh8w.48): a chart part one sheet
/// held that another sheet holds now, by part, with the sheet it left and the sheet it reached.
pub(crate) fn moved_charts(
    before: &ModelRoot,
    after: &ModelRoot,
) -> std::collections::BTreeMap<String, (calc_doc_model::value::SheetId, calc_doc_model::value::SheetId)> {
    let mut moved = std::collections::BTreeMap::new();
    for (from, charts) in before.definitions().all_charts() {
        for chart in charts {
            if after.definitions().charts(from).iter().any(|c| c.part == chart.part) {
                continue;
            }
            let to = after
                .definitions()
                .all_charts()
                .find(|(to, held)| *to != from && held.iter().any(|c| c.part == chart.part))
                .map(|(to, _)| to);
            if let Some(to) = to
                && !before.definitions().charts(to).iter().any(|c| c.part == chart.part)
            {
                moved.insert(chart.part.clone(), (from, to));
            }
        }
    }
    moved
}

/// Whether a chart the file holds on a sheet that stays is on no sheet any more: it was deleted.
pub(crate) fn deleted_chart(after: &ModelRoot, sheet: calc_doc_model::value::SheetId, part: &str) -> bool {
    after.sheet_by_id(sheet).is_some()
        && !after.definitions().all_charts().any(|(_, held)| held.iter().any(|chart| chart.part == part))
}

/// Takes the part of a deleted chart out of the package, with the parts that only it used: its style, its colors and
/// the workbook it embeds.
fn remove_chart_part(package: &Package, base: &ModelRoot, part: &str, out: &mut Changes) -> Result<(), SaveRefusal> {
    check_unique_chart_part(base, part)?;
    if let Some(own) = package.relationships_of(Some(part)) {
        for used in own.items().iter().filter_map(|r| r.resolved.as_deref()) {
            let shared = package.parts().iter().any(|other| {
                other.name() != part
                    && package.relationships_of(Some(other.name()))
                        .is_some_and(|rels| rels.items().iter().any(|r| r.resolved.as_deref() == Some(used)))
            });
            if !shared && package.part(used).is_some() {
                if let Some(rels) = package.relationships_of(Some(used)) {
                    out.removed.push(rels.part().to_owned());
                }
                super::controls_edit::remove_part(package, out, used)?;
            }
        }
        out.removed.push(own.part().to_owned());
    }
    super::controls_edit::remove_part(package, out, part)
}

pub(crate) fn check_unique_chart_part(base: &ModelRoot, part: &str) -> Result<(), SaveRefusal> {
    if base
        .definitions()
        .all_charts()
        .flat_map(|(_, charts)| charts)
        .filter(|chart| chart.part == part)
        .count()
        != 1
    {
        return Err(SaveRefusal::ChartNotModelled {
            part: part.to_owned(),
            detail: "Editing chart parts shared by drawing frames is not modelled".into(),
            owner: "dc-zjsg",
        });
    }
    Ok(())
}

/// Whether anything on the chart other than its drawing anchor changed (dc-zjsg.14).
pub(crate) fn content_changed(before: &Chart, after: &Chart) -> bool {
    let mut same = after.clone();
    same.anchor = before.anchor;
    // The frame's name, visibility, alternative text and how it follows the cells and prints are patched into the drawing, not the chart part.
    same.name = before.name.clone();
    same.hidden = before.hidden;
    (same.edit_as, same.prints, same.locked) = (before.edit_as.clone(), before.prints, before.locked);
    same.description = before.description.clone();
    // The shapes in the chart have a drawing of their own ([`inside`]).
    same.shapes = before.shapes.clone();
    same != *before
}

/// Validates a chart anchor rewrite (dc-zjsg.14): same anchor variant and bounded worksheet coordinates.
pub(crate) fn valid_anchor_change(before: &Chart, after: &Chart) -> Result<(), SaveRefusal> {
    use calc_doc_model::{ChartAnchor, DrawingPoint};
    let valid_point = |p: &DrawingPoint| {
        p.column < 16384 && p.row < 1_048_576 && p.column_offset >= 0 && p.row_offset >= 0
    };
    let ok = match (&before.anchor, &after.anchor) {
        (ChartAnchor::TwoCell { .. }, ChartAnchor::TwoCell { from, to }) => valid_point(from) && valid_point(to),
        (ChartAnchor::OneCell { .. }, ChartAnchor::OneCell { from, width, height }) => {
            valid_point(from) && (1..=100_000_000).contains(width) && (1..=100_000_000).contains(height)
        }
        (ChartAnchor::Absolute { .. }, ChartAnchor::Absolute { x, y, width, height }) => {
            *x >= 0 && *y >= 0 && (1..=100_000_000).contains(width) && (1..=100_000_000).contains(height)
        }
        _ => false,
    };
    if !ok {
        return Err(SaveRefusal::ChartNotModelled {
            part: before.part.clone(),
            detail: "The chart frame must keep its anchor kind and fit the worksheet".into(),
            owner: "dc-zjsg",
        });
    }
    Ok(())
}
pub(crate) use inside::check as check_inside;
pub(crate) use create::{render as render_new, without_chart};
type Patch = ((usize, usize), Vec<u8>);

pub(crate) fn source(
    package: &Package,
    base: &ModelRoot,
    before: &Chart,
    after: &Chart,
) -> Result<Vec<u8>, SaveRefusal> {
    source_with_xml(package, base, before, after, None)
}

/// One frame of one drawing of one worksheet shows the chart, so an edit of its part changes nothing else.
fn check_one_frame(package: &Package, before: &Chart) -> Result<(), SaveRefusal> {
    let invalid = |detail: &str| SaveRefusal::ChartNotModelled {
        part: before.part.clone(),
        detail: detail.into(),
        owner: "dc-zjsg",
    };
    let drawings: Vec<&str> = package
        .parts()
        .iter()
        .flat_map(|part| {
            package
                .relationships_of(Some(part.name()))
                .into_iter()
                .flat_map(|rels| rels.items())
                .filter(move |r| {
                    (r.kind.ends_with("/chart") || r.kind.ends_with("/chartEx"))
                        && r.resolved.as_deref() == Some(before.part.as_str())
                })
                .map(move |_| part.name())
        })
        .collect();
    if drawings.len() != 1 {
        return Err(invalid(
            "Editing a chart part shared by drawing frames is not modelled",
        ));
    }
    let owners = package
        .parts()
        .iter()
        .flat_map(|part| {
            package
                .relationships_of(Some(part.name()))
                .into_iter()
                .flat_map(|rels| rels.items())
        })
        .filter(|r| r.resolved.as_deref() == Some(drawings[0]))
        .count();
    if owners != 1 {
        return Err(invalid(
            "Editing a drawing part shared by worksheets is not modelled",
        ));
    }
    Ok(())
}

fn source_with_xml(
    package: &Package,
    base: &ModelRoot,
    before: &Chart,
    after: &Chart,
    rewritten: Option<&[u8]>,
) -> Result<Vec<u8>, SaveRefusal> {
    let invalid = |detail: &str| SaveRefusal::ChartNotModelled {
        part: before.part.clone(),
        detail: detail.into(),
        owner: "dc-zjsg",
    };
    check_unique_chart_part(base, &before.part)?;
    let original = read_part(package, &before.part)?;
    let original = match rewritten {
        Some(bytes) => original.with_bytes(bytes.to_vec()),
        None => original,
    };
    let reordered = orders::follow(&original, before, after)?;
    let (original, before) = match &reordered {
        Some((bytes, known)) => (original.with_bytes(bytes.clone()), known),
        None => (original, before),
    };
    let renumbered = points::follow(&original, before, after)?;
    let (original, before) = match &renumbered {
        Some((bytes, known)) => (original.with_bytes(bytes.clone()), known),
        None => (original, before),
    };
    let (followed, mut known) = formulas::follow(&original, before, after)?;
    known.followed_edits = after.followed_edits;
    let (xml, before) = (original.with_bytes(followed), &known);
    if !content_changed(before, after) {
        check_one_frame(package, before)?;
        return Ok(xml.bytes().to_vec());
    }
    if modern::is_modern(before) {
        modern::check_edit(before, after)?;
        check_one_frame(package, before)?;
        return modern::edit(&xml, before, after);
    }
    let mut retained = after.clone();
    retained.anchor = before.anchor;
    retained.name = before.name.clone();
    retained.hidden = before.hidden;
    retained.description = before.description.clone();
    retained.title = before.title.clone();
    retained.title_formula = before.title_formula.clone();
    retained.auto_title_deleted = before.auto_title_deleted;
    retained.plot_visible_only = before.plot_visible_only;
    retained.legend = before.legend.clone();
    retained.plots = before.plots.clone();
    retained.axes = before.axes.clone();
    retained.text_style = before.text_style.clone();
    retained.element_text = before.element_text.clone();
    retained.element_text_complex = before.element_text_complex.clone();
    retained.area_fill = before.area_fill.clone();
    retained.plot_fill = before.plot_fill.clone();
    retained.area_border = before.area_border.clone();
    retained.plot_border = before.plot_border.clone();
    details::retain(before, &mut retained);
    // A fill or an outline that goes takes along how it was read.
    for (paint, held) in [(&mut retained.area_paint, &before.area_paint), (&mut retained.plot_paint, &before.plot_paint)] {
        paint.fill.clone_from(&held.fill);
        paint.gradient.clone_from(&held.gradient);
        paint.line.clone_from(&held.line);
        (paint.alpha, paint.no_fill, paint.no_line) = (held.alpha, held.no_fill, held.no_line);
        paint.shadow.clone_from(&held.shadow);
    }
    // A table under the plot comes and goes; one that stays changes its lines, keys and looks (`table_changes`).
    retained.data_table = before.data_table.clone();
    if after.data_table.is_some() && !calc_doc_model::ChartDataTable::offered(&after.plots) {
        return Err(invalid("This kind of chart has no data table (dc-zjsg)"));
    }
    if retained != *before {
        return Err(invalid("Changes to the chart frame are not modelled"));
    }
    if before.plots.len() != after.plots.len() {
        return Err(invalid(
            "Adding or removing chart plots is not modelled (dc-zjsg)",
        ));
    }
    if before.plots.len() != 1
        && before
            .plots
            .iter()
            .zip(&after.plots)
            .any(|(a, b)| plot_type_changed(a, b))
        && !category_combination(&after.plots)
    {
        return Err(invalid(
            "Choose up to three distinct vertical column, line or area plots with Normal or Stacked grouping (dc-zjsg)",
        ));
    }
    let old_total = before.plots.iter().map(|p| p.series.len()).sum::<usize>();
    let new_total = after.plots.iter().map(|p| p.series.len()).sum::<usize>();
    if new_total > 255 && new_total > old_total {
        return Err(invalid("A chart can have at most 255 series (dc-zjsg)"));
    }
    for (old, new) in before.plots.iter().zip(&after.plots) {
        let mut retained = new.clone();
        retained.series = old.series.clone();
        retained.kind = old.kind.clone();
        retained.bar_direction = old.bar_direction.clone();
        retained.grouping = old.grouping.clone();
        if old.kind != "stockChart" && (new.kind == "lineChart" || !new.high_low_lines && !new.up_down_bars && (new.kind == "areaChart" || !new.drop_lines)) {
            (retained.drop_lines, retained.high_low_lines, retained.up_down_bars) = (old.drop_lines, old.high_low_lines, old.up_down_bars);
        }
        // The gap, the overlap and a doughnut's hole follow a change of type.
        if plot_type_changed(old, new) {
            retained.hole = old.hole;
            (retained.bar_gap, retained.bar_overlap) = (old.bar_gap, old.bar_overlap);
        }
        looks::retain_plot(old, &mut retained).map_err(invalid)?;
        analysis::retain_lines(old, &mut retained).map_err(invalid)?;
        if retained != *old || !valid_plot_type(old, new) {
            return Err(invalid(
                "Changing these plot properties is not modelled (dc-zjsg)",
            ));
        }
        if old.series == new.series {
            continue;
        }
        if pie_kind(&old.kind) && new.series.len() > old.series.len() {
            return Err(invalid(
                "Adding pie or doughnut series is not modelled (dc-zjsg)",
            ));
        }
        if !matches!(
            old.kind.as_str(),
            "barChart" | "lineChart" | "areaChart" | "pieChart" | "doughnutChart" | "scatterChart"
                | "radarChart" | "bubbleChart" | "stockChart" | "bar3DChart" | "line3DChart" | "area3DChart" | "pie3DChart"
                | "ofPieChart" | "surfaceChart" | "surface3DChart"
        ) {
            return Err(invalid(
                "Editing this plot's series is not modelled (dc-zjsg)",
            ));
        }
        if old.kind == "stockChart" && new.series.len() != old.series.len() {
            return Err(invalid("A stock chart keeps its number of series (dc-zjsg)"));
        }
        let mut indices = std::collections::BTreeSet::new();
        if !new.series.iter().all(|s| indices.insert(s.index)) {
            return Err(invalid("Give each series an index of its own (dc-zjsg)"));
        }
        let existing = new
            .series
            .iter()
            .filter(|s| old.series.iter().any(|o| o.index == s.index))
            .map(|s| s.index)
            .collect::<Vec<_>>();
        let retained = old
            .series
            .iter()
            .filter(|s| new.series.iter().any(|n| n.index == s.index))
            .map(|s| s.index)
            .collect::<Vec<_>>();
        if existing != retained {
            return Err(invalid(
                "Reordering chart series is not modelled (dc-zjsg)",
            ));
        }
        for series in &new.series {
            if let Some(original) = old.series.iter().find(|s| s.index == series.index) {
                let mut keep = series.clone();
                keep.name = original.name.clone();
                keep.categories = original.categories.clone();
                keep.values = original.values.clone();
                if old.kind == "bubbleChart" {
                    keep.bubble_sizes = original.bubble_sizes.clone();
                }
                // A fill or an outline that is stated anew takes the place of how the file said it.
                if series.fill != original.fill && series.paint.fill.is_none() && !series.paint.no_fill {
                    keep.paint.fill.clone_from(&original.paint.fill);
                    keep.paint.no_fill = original.paint.no_fill;
                }
                if series.line != original.line && series.paint.line.is_none() && !series.paint.no_line {
                    keep.paint.line.clone_from(&original.paint.line);
                    keep.paint.no_line = original.paint.no_line;
                }
                if series.line != original.line {
                    // Its width and dashes are in the outline too, which is written.
                    keep.paint.width = original.paint.width;
                    keep.paint.dash.clone_from(&original.paint.dash);
                }
                keep.paint.shadow.clone_from(&original.paint.shadow);
                keep.fill = original.fill.clone();
                keep.line = original.line.clone();
                keep.labels = original.labels.clone();
                keep.label_cells.clone_from(&original.label_cells);
                keep.show_values = original.show_values;
                keep.value_labels_source_linked = original.value_labels_source_linked;
                keep.filtered = original.filtered;
                let holds = series_child(&new.kind, "trendline") || matches!(new.kind.as_str(), "scatterChart" | "bubbleChart");
                if holds || series.trendlines.is_empty() && series.error_bars.is_empty() {
                    analysis::check_series(original, series).map_err(invalid)?;
                    keep.trendlines.clone_from(&original.trendlines);
                    keep.error_bars.clone_from(&original.error_bars);
                }
                // A plot of another kind states its series' looks anew ([`series_looks`]).
                if old.kind != new.kind {
                    (keep.smooth, keep.invert) = (original.smooth, original.invert);
                    keep.invert_color.clone_from(&original.invert_color);
                    keep.marker.clone_from(&original.marker);
                } else {
                    looks::retain_series(&old.kind, original, &mut keep).map_err(invalid)?;
                }
                if keep != *original {
                    return Err(invalid(
                        "Changing series formatting is not modelled (dc-zjsg)",
                    ));
                }
            }
            if series.labels != old.series.iter().find(|s| s.index == series.index).and_then(|s| s.labels.clone()) {
                if let Some(labels) = &series.labels {
                    valid_labels(labels).map_err(invalid)?;
                }
            }
            if series.fill
                != old
                    .series
                    .iter()
                    .find(|s| s.index == series.index)
                    .and_then(|s| s.fill.clone())
                && series
                    .fill
                    .as_ref()
                    .is_some_and(|s| s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err(invalid("Use RGB series colours (dc-zjsg)"));
            }
        }
    }
    if before.axes.len() != after.axes.len() {
        return Err(invalid(
            "Creating or removing chart axes is not modelled (dc-zjsg)",
        ));
    }
    let swap = before
        .plots
        .first()
        .zip(after.plots.first())
        .is_some_and(|(a, b)| {
            category_kind(&a.kind)
                && category_kind(&b.kind)
                && (a.kind == "barChart" && a.bar_direction.as_deref() == Some("bar"))
                    != (b.kind == "barChart" && b.bar_direction.as_deref() == Some("bar"))
        });
    for (old, new) in before.axes.iter().zip(&after.axes) {
        let expected = old.position.as_deref().map(|p| {
            (if swap {
                match p {
                    "b" => "l",
                    "t" => "r",
                    "l" => "b",
                    "r" => "t",
                    other => other,
                }
            } else {
                p
            })
            .to_owned()
        });
        let secondary_cat_top = !swap
            && matches!(old.kind.as_str(), "catAx" | "dateAx")
            && old.position.as_deref() == Some("b")
            && new.position.as_deref() == Some("t")
            && before.axes.iter().any(|v| {
                v.kind == "valAx"
                    && v.position.as_deref() == Some("r")
                    && v.cross_axis == Some(old.id)
                    && old.cross_axis == Some(v.id)
            });
        if new.position != expected && !secondary_cat_top {
            return Err(invalid(
                "Only a type conversion can transpose chart axis positions (dc-zjsg)",
            ));
        }
        let settings = old.log_base != new.log_base
            || old.minimum != new.minimum
            || old.maximum != new.maximum
            || old.major_unit != new.major_unit
            || old.reversed != new.reversed;
        let mut retained = new.clone();
        retained.position = old.position.clone();
        retained.deleted = old.deleted;
        retained.minimum = old.minimum.clone();
        retained.maximum = old.maximum.clone();
        retained.major_unit = old.major_unit.clone();
        retained.reversed = old.reversed;
        retained.log_base = old.log_base.clone();
        retained.title = old.title.clone();
        retained.title_formula = old.title_formula.clone();
        retained.number_format = old.number_format.clone();
        if matches!(new.cross_between.as_deref(), Some("between" | "midCat")) {
            retained.cross_between.clone_from(&old.cross_between);
        }
        // Gridlines come and go; those that stay keep their look.
        if old.major_gridlines.is_some() != new.major_gridlines.is_some() {
            retained.major_gridlines.clone_from(&old.major_gridlines);
            retained.major_gridline_color.clone_from(&old.major_gridline_color);
        }
        if old.minor_gridlines.is_some() != new.minor_gridlines.is_some() {
            retained.minor_gridlines.clone_from(&old.minor_gridlines);
        }
        details::retain_axis(old, &mut retained).map_err(invalid)?;
        if retained != *old || (settings && old.kind != "valAx") {
            return Err(invalid(
                "Only retained value-axis scale, bounds, units and direction can be edited (dc-zjsg)",
            ));
        }
        if old == new {
            continue;
        }
        if new.title_formula.is_some() && new.title.is_none() {
            return Err(invalid("A linked axis title needs the text of its cell (dc-3zb90)"));
        }
        if new.title != old.title
            && new.title.as_ref().is_some_and(|t| {
                t.encode_utf16().count() > 255
                    || t.chars().any(|c| {
                        (c < ' ' && !matches!(c, '\t' | '\n' | '\r'))
                            || matches!(c, '\u{fffe}' | '\u{ffff}')
                    })
            })
        {
            return Err(invalid("The axis title contains unsupported text"));
        }
        if new.number_format != old.number_format
            && new.number_format.as_ref().is_some_and(|f| {
                f.is_empty() || f.chars().any(|c| c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}'))
            })
        {
            return Err(invalid("The axis number format is not supported"));
        }
        valid_log_axis(new).map_err(invalid)?;
        for text in [
            new.minimum.as_deref(),
            new.maximum.as_deref(),
            new.major_unit.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if text.parse::<f64>().ok().is_none_or(|n| !n.is_finite()) {
                return Err(invalid("Use finite numeric axis settings (dc-zjsg)"));
            }
        }
        if new
            .major_unit
            .as_deref()
            .and_then(|s| s.parse::<f64>().ok())
            .is_some_and(|n| n <= 0.)
        {
            return Err(invalid("The major unit must be positive (dc-zjsg)"));
        }
        if let (Some(min), Some(max)) = (&new.minimum, &new.maximum) {
            if min.parse::<f64>().unwrap() >= max.parse::<f64>().unwrap() {
                return Err(invalid(
                    "The axis maximum must exceed its minimum (dc-zjsg)",
                ));
            }
        }
    }
    if after.title_formula.is_some() && after.title_formula != before.title_formula && after.title.is_none() {
        return Err(invalid("A linked chart title needs the text of its cell (dc-3zb90)"));
    }
    if after
        .legend
        .as_deref()
        .is_some_and(|p| !matches!(p, "r" | "l" | "t" | "b" | "tr"))
    {
        return Err(invalid("Choose a supported legend position"));
    }
    if after.title.as_ref().is_some_and(|t| {
        t.encode_utf16().count() > 32767
            || t.chars().any(|c| {
                (c < ' ' && !matches!(c, '\t' | '\n' | '\r'))
                    || matches!(c, '\u{fffe}' | '\u{ffff}')
            })
    }) {
        return Err(invalid(
            "The chart title contains unsupported text or exceeds 32,767 UTF-16 units",
        ));
    }
    check_one_frame(package, before)?;
    validate_series_orders(&xml, before, after)?;
    let mut reader = Reader::new(&xml);
    let mut patches = Vec::new();
    let mut found = false;
    match reader.expect()? {
        (XmlEvent::Start(e), _) if e.name.is(C, "chartSpace") => {}
        _ => return Err(invalid("The part has no chartSpace root")),
    }
    // The chart area's fill is the chart space's own `c:spPr`, after the chart (dc-oxh8w.31).
    let area_changed = fill_changed((&before.area_fill, &before.area_paint), (&after.area_fill, &after.area_paint));
    let area_fill = colour::of_area(&after.area_fill, &after.area_paint);
    let (mut area_seen, mut area_at) = (false, None);
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) if e.name.is(C, "chart") => {
                if found {
                    return Err(invalid("The part holds more than one chart"));
                }
                found = true;
                chart(&xml, &mut reader, span, before, after, &mut patches)?;
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "spPr") => {
                if area_seen {
                    return Err(invalid("The chart area has duplicate shape records"));
                }
                area_seen = true;
                if area_changed || before.area_border != after.area_border || before.area_paint.shadow != after.area_paint.shadow {
                    let edit = colour::AreaEdit {
                        fill: area_changed.then_some(area_fill.as_deref()),
                        border: (before.area_border != after.area_border).then_some((&before.area_border, &after.area_border)),
                        shadow: colour::shadow_edit(&before.area_paint, &after.area_paint),
                    };
                    let (end, bytes) = colour::replace_area(&xml, &mut reader, span, edit)?;
                    patches.push(((span.0, end), bytes));
                } else {
                    reader.element_end()?;
                }
            }
            (XmlEvent::Start(e), span) => {
                if found
                    && e.name.namespace.as_deref() == Some(C)
                    && matches!(e.name.local.as_str(), "txPr" | "externalData" | "printSettings" | "userShapes" | "extLst")
                {
                    area_at.get_or_insert(span.0);
                }
                reader.element_end()?;
            }
            (XmlEvent::End(_), (close, _)) => {
                area_at.get_or_insert(close);
                break;
            }
            _ => {}
        }
    }
    reader.end()?;
    if (area_changed || before.area_border != after.area_border || before.area_paint.shadow != after.area_paint.shadow)
        && !area_seen
        && let Some(at) = area_at
    {
        patches.push(((at, at), colour::with_shadow(colour::fresh_fill(area_fill.as_deref(), &after.area_border), after.area_paint.shadow.as_ref())));
    }
    if !found {
        return Err(invalid("The part holds no chart"));
    }
    if before.text_style != after.text_style {
        font::apply(&xml, &before.text_style, &after.text_style, &mut patches)?;
    }
    patches.sort_by_key(|(span, _)| (span.0, span.1));
    let mut splice = Splice::new(xml.bytes());
    for (span, bytes) in patches {
        splice.replace(span, &bytes);
    }
    let bytes = font::apply_elements(
        &xml.with_bytes(splice.finish()),
        &before.element_text,
        &after.element_text,
    )?;
    details::apply(&xml, bytes, before, after)
}
fn plain_text(title: &str) -> String {
    title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\r', "&#13;")
}
fn tx(title: &str, lang: Option<&str>) -> Vec<u8> {
    let text = plain_text(title);
    match lang {
        // A chart this session made: the paragraph and run as Excel writes them (dc-piw0.10 Q15).
        Some(lang) => format!("<c:tx xmlns:c=\"{C}\" xmlns:a=\"{A}\"><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr><a:r><a:rPr lang=\"{lang}\"/><a:t>{text}</a:t></a:r></a:p></c:rich></c:tx>").into_bytes(),
        None => format!("<c:tx xmlns:c=\"{C}\" xmlns:a=\"{A}\"><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t xml:space=\"preserve\">{text}</a:t></a:r></a:p></c:rich></c:tx>").into_bytes(),
    }
}

/// `tx` in the look of `defRPr`, an element of the same part.
fn styled_tx(title: &str, look: &str) -> Vec<u8> {
    let run = look.replacen("defRPr", "rPr", 1);
    let run = run.strip_suffix("defRPr>").map_or(run.clone(), |body| format!("{body}rPr>"));
    let text = plain_text(title);
    format!("<c:tx xmlns:c=\"{C}\" xmlns:a=\"{A}\"><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{look}</a:pPr><a:r>{run}<a:t>{text}</a:t></a:r></a:p></c:rich></c:tx>").into_bytes()
}

/// The `a:defRPr` that the `c:txPr` of the first chart element ending in `name` states, as the part writes it; of the
/// element that begins at `at` where that is given.
fn held_look(xml: &XmlPart, name: &str, at: Option<usize>) -> Result<Option<String>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut path: Vec<String> = Vec::new();
    let mut within = at.is_none().then_some(0);
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) => {
                if at == Some(span.0) {
                    within = Some(path.len());
                }
                let stated = within.is_some() && e.name.is(A, "defRPr") && {
                    let above: Vec<&str> = path.iter().rev().take(4).map(String::as_str).collect();
                    matches!(above.as_slice(), ["pPr", "p", "txPr", element] if element.ends_with(name))
                };
                if stated {
                    let end = reader.element_end()?;
                    return Ok(Some(String::from_utf8_lossy(&xml.bytes()[span.0..end]).into_owned()));
                }
                path.push(e.name.local.to_string());
            }
            XmlEvent::End(_) => {
                path.pop();
                if at.is_some() && within == Some(path.len()) {
                    return Ok(None);
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

fn field(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    local: &str,
    fresh: &[u8],
    position: Option<&str>,
    title: Option<&str>,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
    let mut found = false;
    let end = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), child) if e.name.is(C, local) => {
                if found {
                    return Err(reader.invalid("A chart property has duplicate children (dc-zjsg)"));
                }
                found = true;
                if let Some(title) = title {
                    let mut retained = Vec::new();
                    let (end, literal) = literal_title(xml, reader, title, &mut retained)?;
                    if literal {
                        patches.extend(retained);
                    } else {
                        patches.push(((child.0, end), fresh.to_vec()));
                    }
                    continue;
                }
                let end = reader.element_end()?;
                if let Some(position) = position {
                    let child_tag = RawTag::parse(&xml.bytes()[child.0..child.1]);
                    patches.push((
                        child,
                        child_tag.rebuilt(&[("val", Some(position))], child_tag.is_empty()),
                    ));
                } else {
                    patches.push(((child.0, end), fresh.to_vec()));
                }
            }
            (XmlEvent::Start(_), _) => {
                reader.element_end()?;
            }
            (XmlEvent::End(_), (_, end)) => break end,
            _ => {}
        }
    };
    if !found {
        if tag.is_empty() {
            let mut expanded = tag.rebuilt(&[], false);
            expanded.extend_from_slice(fresh);
            expanded.extend_from_slice(b"</");
            expanded.extend_from_slice(tag.qualified_name());
            expanded.push(b'>');
            patches.push(((span.0, end), expanded));
        } else {
            patches.push(((span.1, span.1), fresh.to_vec()));
        }
    }
    Ok(())
}
fn chart(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    _: (usize, usize),
    before: &Chart,
    after: &Chart,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let title_changed = before.title != after.title
        || before.title_formula != after.title_formula
        || before.auto_title_deleted != after.auto_title_deleted;
    let legend_changed = before.legend != after.legend;
    let visibility_changed = before.plot_visible_only != after.plot_visible_only;
    let visibility = if after.plot_visible_only { "1" } else { "0" };
    let mut visibility_found = false;
    let mut following_visibility = None;
    let (mut title, mut auto, mut legend, mut plot) = (false, false, false, None);
    let mut auto_start = None;
    let mut following_title = None;
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) if e.name.is(C, "title") && title_changed => {
                if title {
                    return Err(reader.invalid("Duplicate chart titles (dc-zjsg)"));
                }
                title = true;
                if let Some(text) = &after.title {
                    // Excel takes the look of a title's own text from that text alone.
                    let look = held_look(xml, "title", None)?;
                    field(
                        xml,
                        reader,
                        span,
                        "tx",
                        &look.as_deref().map_or_else(|| tx(text, after.lang.as_deref()), |look| styled_tx(text, look)),
                        None,
                        Some(text),
                        patches,
                    )?;
                } else {
                    let end = reader.element_end()?;
                    patches.push(((span.0, end), Vec::new()));
                }
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "autoTitleDeleted") && title_changed => {
                if auto {
                    return Err(reader.invalid("Duplicate automatic title flags (dc-zjsg)"));
                }
                auto = true;
                auto_start = Some(span.0);
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                patches.push((
                    span,
                    tag.rebuilt(
                        &[(
                            "val",
                            Some(if after.auto_title_deleted { "1" } else { "0" }),
                        )],
                        tag.is_empty(),
                    ),
                ));
                reader.element_end()?;
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "legend") && legend_changed => {
                if legend {
                    return Err(reader.invalid("Duplicate chart legends (dc-zjsg)"));
                }
                legend = true;
                if let Some(position) = &after.legend {
                    let fresh = format!("<c:legendPos xmlns:c=\"{C}\" val=\"{position}\"/>");
                    field(
                        xml,
                        reader,
                        span,
                        "legendPos",
                        fresh.as_bytes(),
                        Some(position),
                        None,
                        patches,
                    )?;
                } else {
                    let end = reader.element_end()?;
                    patches.push(((span.0, end), Vec::new()));
                }
            }
            (XmlEvent::Start(e), span)
                if ["pivotFmts", "view3D", "floor", "sideWall", "backWall"]
                    .iter()
                    .any(|name| e.name.is(C, name)) =>
            {
                following_title.get_or_insert(span.0);
                reader.element_end()?;
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "plotVisOnly") && visibility_changed => {
                if visibility_found {
                    return Err(reader.invalid("Duplicate chart source visibility flags (dc-oxh8w.3)"));
                }
                visibility_found = true;
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                patches.push((span, tag.rebuilt(&[("val", Some(visibility))], tag.is_empty())));
                reader.element_end()?;
            }
            (XmlEvent::Start(e), span)
                if ["dispBlanksAs", "showDLblsOverMax", "extLst"].iter().any(|name| e.name.is(C, name)) =>
            {
                following_visibility.get_or_insert(span.0);
                reader.element_end()?;
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "plotArea") => {
                if plot.is_some() {
                    return Err(reader.invalid("Duplicate chart plot areas (dc-zjsg)"));
                }
                let end = plot_area(xml, reader, before, after, patches)?;
                plot = Some((span.0, end));
            }
            (XmlEvent::Start(_), _) => {
                reader.element_end()?;
            }
            (XmlEvent::End(_), (start, _)) => {
                following_visibility.get_or_insert(start);
                break;
            }
            _ => {}
        }
    }
    let plot = plot.ok_or_else(|| reader.invalid("A chart has no plot area (dc-zjsg)"))?;
    if title_changed {
        let mut fresh = Vec::new();
        if !title {
            if let Some(text) = &after.title {
                fresh.extend_from_slice(format!("<c:title xmlns:c=\"{C}\">").as_bytes());
                fresh.extend_from_slice(&tx(text, after.lang.as_deref()));
                fresh.extend_from_slice(b"</c:title>");
            }
        }
        if !fresh.is_empty() {
            let at = auto_start.or(following_title).unwrap_or(plot.0);
            patches.push(((at, at), fresh));
            fresh = Vec::new();
        }
        if !auto {
            fresh.extend_from_slice(
                format!(
                    "<c:autoTitleDeleted xmlns:c=\"{C}\" val=\"{}\"/>",
                    u8::from(after.auto_title_deleted)
                )
                .as_bytes(),
            );
        }
        if !fresh.is_empty() {
            let at = following_title.unwrap_or(plot.0);
            patches.push(((at, at), fresh));
        }
    }
    if legend_changed && !legend {
        if let Some(position) = &after.legend {
            patches.push(((plot.1,plot.1),format!("<c:legend xmlns:c=\"{C}\"><c:legendPos val=\"{position}\"/><c:overlay val=\"0\"/></c:legend>").into_bytes()));
        }
    }
    if visibility_changed && !visibility_found {
        let at = following_visibility.expect("chart end was read");
        let xml = format!("<c:plotVisOnly xmlns:c=\"{C}\" val=\"{visibility}\"/>");
        patches.push(((at, at), xml.into_bytes()));
    }
    Ok(())
}
fn has_filtered_series(plot: &ChartPlot) -> bool {
    plot.series.iter().any(|series| series.filtered)
}

pub(super) fn finish(
    package: &Package,
    before: &ModelRoot,
    after: &ModelRoot,
    out: &mut Changes,
    sheets: &[std::borrow::Cow<'_, crate::load::LoadedSheet>],
    structural: Option<&super::structural::StructuralEdits>,
    names: Option<&super::structural::SheetNames<'_>>,
    caches: Option<&cache::CacheSource<'_>>,
) -> Result<(), SaveRefusal> {
    let moves = moved_charts(before, after);
    for (sheet, charts) in before.definitions().all_charts() {
        // A deleted source sheet (a chart sheet whose chart moved onto a sheet) still has its moved charts' content edits
        // to write: those charts live on in the part the move keeps.
        let gone = after.sheet_by_id(sheet).is_none();
        if gone && !charts.iter().any(|c| moves.contains_key(&c.part)) {
            continue;
        }
        let next = after.definitions().charts(sheet);
        if charts == next {
            continue;
        }
        // The charts that stay on this sheet keep their order; one the session moved is compared with where it went.
        let kept: Vec<&Chart> = charts.iter()
            .filter(|c| !moves.contains_key(&c.part) && !deleted_chart(after, sheet, &c.part)).collect();
        let staying: Vec<&Chart> = next.iter().filter(|c| charts.iter().any(|o| o.part == c.part)).collect();
        if !gone && (kept.len() != staying.len() || kept.iter().zip(&staying).any(|(a, b)| a.part != b.part)) {
            return Err(SaveRefusal::ChartNotModelled {
                part: "charts".into(),
                detail: "Reordering charts is not modelled".into(),
                owner: "dc-zjsg",
            });
        }
        let pairs: Vec<(&Chart, &Chart)> = charts
            .iter()
            .filter(|old| !gone || moves.contains_key(&old.part))
            .filter_map(|old| {
                let now = after.definitions().all_charts().flat_map(|(_, held)| held).find(|c| c.part == old.part)?;
                Some((old, now))
            })
            .collect();
        for (old, new) in pairs {
            if content_changed(old, new) {
                // Author in the source coordinate basis, then use the existing structural
                // pass for every formula, including newly added series.
                // What Excel shows until it reads the cells again; without it a stock chart lost its lines (dc-zjsg.6).
                // The part and the chart with the sheets' names of now, so that what is left is what else changed.
                let held = read_part(package, &old.part)?;
                let (held, old) = match names {
                    Some(names) => (match names.part(&held)? {
                        Some(bytes) => held.with_bytes(bytes),
                        None => held,
                    }, &names.chart(old.clone())),
                    None => (held, old),
                };
                let filled = caches.map(|values| cache::refilled(old, new, values));
                let new = filled.as_ref().unwrap_or(new);
                let renumbered = points::follow(&held, old, new)?;
                let (held, old) = match &renumbered {
                    Some((bytes, known)) => (held.with_bytes(bytes.clone()), known),
                    None => (held, old),
                };
                let (mut bytes, mut known) = formulas::follow(&held, old, new)?;
                known.followed_edits = new.followed_edits;
                if content_changed(&known, new) {
                    bytes = source_with_xml(package, before, &known, new, Some(&bytes))?;
                }
                if let Some(structural) = structural {
                    let original = read_part(package, &old.part)?;
                    for &edit in structural.edits().iter().skip(new.followed_edits) {
                        let xml = original.with_bytes(bytes);
                        // The formulas name the sheets as they are called now.
                        let rewrite = super::structural::Rewrite {
                            root: after,
                            rewriter: structural.rewriter.as_ref(),
                            change: calc_doc_model::StructuralChange::Axis(edit),
                        };
                        bytes = super::structural::chart_pass(&xml, edit, &rewrite)?
                            .unwrap_or_else(|| xml.bytes().to_vec());
                    }
                }
                out.rewritten.insert(old.part.clone(), bytes);
                modern::restyled(package, old, new, out)?;
            }
        }
    }
    create::finish(package, sheets, before, after, out, structural, caches)?;
    inside::finish(package, before, after, out)?;
    Ok(())
}

/// Writes into the parts of the file's charts what their cells hold now, once everything else is written: a chart whose
/// own settings did not change gets the values that did.
pub(super) fn refresh(package: &Package, after: &ModelRoot, out: &mut Changes, caches: &cache::CacheSource<'_>, unknown: &dyn Fn(calc_doc_model::value::CellKey) -> bool) -> Result<(), SaveRefusal> {
    for chart in after.definitions().all_charts().flat_map(|(_, charts)| charts).filter(|chart| !chart.made && chart.copy_of.is_none()) {
        if out.removed.contains(&chart.part) {
            continue;
        }
        let Ok(held) = read_part(package, &chart.part) else { continue };
        let held = match out.rewritten.get(&chart.part) {
            Some(bytes) => held.with_bytes(bytes.clone()),
            None => held,
        };
        let Some(read) = crate::load::chart::read_again(&held, chart) else { continue };
        if let Some(now) = cache::current(&read, caches, unknown) {
            let (bytes, _) = formulas::follow(&held, &read, &now)?;
            if bytes != held.bytes() {
                out.rewritten.insert(chart.part.clone(), bytes);
            }
        }
    }
    Ok(())
}

/// Keep literal run and paragraph formatting; a changed title occupies the first run.
/// Later runs retain their properties with empty text, so their old characters cannot survive.
fn literal_title(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    title: &str,
    patches: &mut Vec<Patch>,
) -> Result<(usize, bool), SaveRefusal> {
    let mut parents = Vec::<crate::xml::XmlName>::new();
    let (mut rich, mut linked, mut texts, mut paragraphs) = (false, false, 0usize, 0usize);
    let end = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), _) if parents.is_empty() && e.name.is(C, "strRef") => {
                if linked {
                    return Err(reader.invalid("Duplicate linked title records (dc-zjsg)"));
                }
                linked = true;
                reader.element_end()?;
            }
            (XmlEvent::Start(e), _) if parents.is_empty() && !e.name.is(C, "rich") => {
                return Err(
                    reader.invalid("This chart title has unsupported text records (dc-zjsg)")
                );
            }
            (XmlEvent::Start(e), _) if e.name.is(A, "fld") || e.name.is(A, "br") => {
                return Err(reader.invalid(
                    "Editing a chart title with DrawingML fields or manual line breaks is not modelled (dc-zjsg)",
                ));
            }
            (XmlEvent::Start(e), span) if e.name.is(A, "t") => {
                if parents.len() != 3
                    || !parents[0].is(C, "rich")
                    || !parents[1].is(A, "p")
                    || !parents[2].is(A, "r")
                {
                    return Err(
                        reader.invalid("This chart title has unsupported text placement (dc-zjsg)")
                    );
                }
                let end = reader.element_end()?;
                let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                let mut bytes = tag.rebuilt(&[("xml:space", Some("preserve"))], false);
                if texts == 0 {
                    bytes.extend_from_slice(plain_text(title).as_bytes());
                }
                texts += 1;
                bytes.extend_from_slice(b"</");
                bytes.extend_from_slice(tag.qualified_name());
                bytes.push(b'>');
                patches.push(((span.0, end), bytes));
            }
            (XmlEvent::Start(e), _) => {
                if parents.is_empty() {
                    if rich {
                        return Err(reader.invalid("Duplicate rich title records (dc-zjsg)"));
                    }
                    rich = true;
                }
                if parents.len() == 1 && e.name.is(A, "p") {
                    paragraphs += 1;
                    if paragraphs > 1 {
                        return Err(reader.invalid(
                            "Editing a title with multiple paragraphs is not modelled (dc-zjsg)",
                        ));
                    }
                }
                parents.push(e.name);
            }
            (XmlEvent::End(_), (_, end)) => {
                if parents.pop().is_none() {
                    break end;
                }
            }
            _ => {}
        }
    };
    if rich && linked {
        return Err(reader.invalid("A chart title contains both literal and linked text (dc-zjsg)"));
    }
    Ok((end, rich && texts > 0))
}

fn plot_area(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    before: &Chart,
    after: &Chart,
    patches: &mut Vec<Patch>,
) -> Result<usize, SaveRefusal> {
    let mut i = 0;
    let mut a = 0;
    // Where a new data table stands: after the axes.
    let (mut table_seen, mut table_at) = (false, None);
    let plot_changed = fill_changed((&before.plot_fill, &before.plot_paint), (&after.plot_fill, &after.plot_paint));
    let plot_fill = colour::of_area(&after.plot_fill, &after.plot_paint);
    let (mut area_seen, mut area_at) = (false, None::<usize>);
    loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span)
                if e.name.namespace.as_deref() == Some(C) && e.name.local.ends_with("Chart") =>
            {
                let old = before
                    .plots
                    .get(i)
                    .ok_or_else(|| reader.invalid("Unexpected chart plot (dc-zjsg)"))?;
                let new = &after.plots[i];
                i += 1;
                if old == new {
                    reader.element_end()?;
                } else {
                    plot_series(xml, reader, span, old, new, patches)?;
                }
            }
            (XmlEvent::Start(e), span)
                if ["valAx", "catAx", "dateAx", "serAx"]
                    .iter()
                    .any(|n| e.name.is(C, n)) =>
            {
                let old = before
                    .axes
                    .get(a)
                    .ok_or_else(|| reader.invalid("Unexpected chart axis (dc-zjsg)"))?;
                let new = &after.axes[a];
                a += 1;
                if old == new {
                    reader.element_end()?;
                } else {
                    axis_settings(xml, reader, span, old, new, patches)?;
                }
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "dTable") => {
                table_seen = true;
                match (&before.data_table, &after.data_table) {
                    (Some(old), Some(new)) if old != new => table_changes(reader, old, new, patches)?,
                    (_, None) => {
                        let end = reader.element_end()?;
                        patches.push(((span.0, end), Vec::new()));
                    }
                    _ => { reader.element_end()?; }
                }
            }
            (XmlEvent::Start(e), span) if e.name.is(C, "spPr") => {
                table_at.get_or_insert(span.0);
                if area_seen {
                    return Err(reader.invalid("The plot area has duplicate shape records (dc-zjsg)"));
                }
                area_seen = true;
                if plot_changed || before.plot_border != after.plot_border || before.plot_paint.shadow != after.plot_paint.shadow {
                    let edit = colour::AreaEdit {
                        fill: plot_changed.then_some(plot_fill.as_deref()),
                        border: (before.plot_border != after.plot_border).then_some((&before.plot_border, &after.plot_border)),
                        shadow: colour::shadow_edit(&before.plot_paint, &after.plot_paint),
                    };
                    let (end, bytes) = colour::replace_area(xml, reader, span, edit)?;
                    patches.push(((span.0, end), bytes));
                } else {
                    reader.element_end()?;
                }
            }
            (XmlEvent::Start(e), span) => {
                if e.name.namespace.as_deref() == Some(C) && matches!(e.name.local.as_str(), "extLst") {
                    area_at.get_or_insert(span.0);
                    table_at.get_or_insert(span.0);
                }
                reader.element_end()?;
            }
            (XmlEvent::End(_), (close, end)) => {
                if i != before.plots.len() || a != before.axes.len() {
                    return Err(reader.invalid("Chart plot or axis count changed (dc-zjsg)"));
                }
                if let Some(table) = after.data_table.as_ref().filter(|_| !table_seen) {
                    let at = table_at.unwrap_or(close);
                    patches.push(((at, at), create::data_table(table, &format!(" xmlns:c=\"{C}\""))));
                }
                if (plot_changed || before.plot_border != after.plot_border || before.plot_paint.shadow != after.plot_paint.shadow) && !area_seen {
                    let at = area_at.unwrap_or(close);
                    patches.push(((at, at), colour::with_shadow(colour::fresh_fill(plot_fill.as_deref(), &after.plot_border), after.plot_paint.shadow.as_ref())));
                }
                return Ok(end);
            }
            _ => {}
        }
    }
}
/// Rewrites whether the rows of an open `c:dTable` begin with legend keys, and reads it to its end.
fn table_changes(
    reader: &mut Reader<'_>,
    before: &calc_doc_model::ChartDataTable,
    after: &calc_doc_model::ChartDataTable,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    // In the order the format has them.
    let mut changes: Vec<(&str, Vec<u8>)> = Vec::new();
    for (name, old, new) in [
        ("showHorzBorder", before.horizontal, after.horizontal),
        ("showVertBorder", before.vertical, after.vertical),
        ("showOutline", before.outline, after.outline),
        ("showKeys", before.keys, after.keys),
    ] {
        if old != new {
            changes.push((name, fresh_number(name, if new { "1" } else { "0" })));
        }
    }
    if before.paint != after.paint {
        changes.push(("spPr", if after.paint == Default::default() { Vec::new() } else { looks::paint_xml(&after.paint) }));
    }
    if before.text != after.text {
        changes.push(("txPr", if after.text == Default::default() { Vec::new() } else { font::fresh(&after.text) }));
    }
    let order = ["showHorzBorder", "showVertBorder", "showOutline", "showKeys", "spPr", "txPr", "extLst"];
    let place = |name: &str| order.iter().position(|one| *one == name).unwrap_or(order.len());
    let mut next = 0;
    let mut insert_before = |limit: usize, at: usize, patches: &mut Vec<Patch>| {
        while next < changes.len() && place(changes[next].0) < limit {
            patches.push(((at, at), changes[next].1.clone()));
            next += 1;
        }
        let same = next < changes.len() && place(changes[next].0) == limit;
        next += usize::from(same);
        same.then(|| changes[next - 1].1.clone())
    };
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(e) => {
                let limit = if e.name.namespace.as_deref() == Some(C) { place(&e.name.local) } else { order.len() };
                let fresh = insert_before(limit, span.0, patches);
                let end = reader.element_end()?;
                if let Some(fresh) = fresh {
                    patches.push(((span.0, end), fresh));
                }
            }
            XmlEvent::End(_) => {
                insert_before(order.len(), span.0, patches);
                return Ok(());
            }
            _ => {}
        }
    }
    Err(reader.invalid("The chart's data table does not end (dc-zjsg)"))
}
fn plot_series(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    root: (usize, usize),
    before: &ChartPlot,
    after: &ChartPlot,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let changed = plot_type_changed(before, after);
    if has_filtered_series(before) || has_filtered_series(after) {
        let filters_or_visible_sources_changed = before.series.len() == after.series.len()
            && before.series.iter().zip(&after.series).all(|(old, new)| {
                let mut retained = new.clone();
                retained.filtered = old.filtered;
                if !old.filtered && !new.filtered {
                    retained.categories = old.categories.clone();
                    retained.values = old.values.clone();
                }
                &retained == old
            });
        if filters_or_visible_sources_changed && !changed {
            return filter::rewrite(xml, reader, root, before, after, patches);
        }
        return Err(SaveRefusal::ChartNotModelled {
            part: xml.name().to_owned(),
            detail: "Editing a plot with filtered series is not modelled".into(),
            owner: "dc-oxh8w.3",
        });
    }
    let converted = before.kind != after.kind;
    if converted {
        patches.push((root, renamed_tag(xml, root, &after.kind)));
    }
    if changed {
        let mut header = Vec::new();
        if let Some(direction) = after.bar_direction.as_deref() {
            header.extend(fresh_number("barDir", direction));
        }
        if let Some(group) = after.grouping.as_deref() {
            header.extend(fresh_number("grouping", group));
        }
        if !header.is_empty() {
            patches.push(((root.1, root.1), header));
        }
    }
    let set_overlap = after.kind == "barChart"
        && (before.kind != after.kind || before.grouping != after.grouping);
    let mut i = 0;
    // Where a new series goes: behind the others, or in a plot without series behind what stands before them.
    let mut insert = None;
    let mut overlap = false;
    let mut late = None;
    let mut extension = None;
    let mut others = Vec::new();
    let close = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), span) if e.name.is(C, "ser") => {
                let old = before
                    .series
                    .get(i)
                    .ok_or_else(|| reader.invalid("Unexpected chart series (dc-zjsg)"))?;
                i += 1;
                let end = if let Some((order, new)) = after
                    .series
                    .iter()
                    .enumerate()
                    .find(|(_, s)| s.index == old.index)
                {
                    if old == new && order == i - 1 && !converted {
                        reader.element_end()?
                    } else {
                        series_source(
                            xml,
                            reader,
                            span,
                            old,
                            new,
                            &before.kind,
                            &after.kind,
                            (before
                                .series
                                .iter()
                                .map(|s| s.index)
                                .ne(after.series.iter().map(|s| s.index)))
                            .then_some(order),
                            patches,
                        )?
                    }
                } else {
                    let end = reader.element_end()?;
                    patches.push(((span.0, end), Vec::new()));
                    end
                };
                insert = Some(end);
            }
            (XmlEvent::Start(e), span) => {
                let lines = if converted { None } else { analysis::patch_lines(xml, reader, &e.name, span, before, after, patches)? };
                let end = match lines {
                    Some(end) => end,
                    None => reader.element_end()?,
                };
                if ["barDir", "grouping", "varyColors", "scatterStyle", "radarStyle", "ofPieType"].iter().any(|n| e.name.is(C, n)) {
                    insert = Some(end);
                }
                if ["serLines", "axId", "extLst"]
                    .iter()
                    .any(|n| e.name.is(C, n))
                {
                    late.get_or_insert(span.0);
                }
                if e.name.is(C, "extLst") {
                    extension.get_or_insert(span.0);
                }
                // What another kind does not have goes below.
                if e.name.namespace.as_deref() == Some(C) && (!converted || plot_child(&after.kind, &e.name.local)) {
                    others.push((e.name.local.clone(), (span.0, end)));
                }
                if changed && ["barDir", "grouping"].iter().any(|n| e.name.is(C, n)) {
                    patches.push(((span.0, end), Vec::new()));
                } else if e.name.is(C, "overlap") && set_overlap {
                    overlap = true;
                    numeric_field(
                        xml,
                        span,
                        end,
                        "overlap",
                        Some(&after.bar_overlap.to_string()),
                        patches,
                    );
                } else if converted && e.name.namespace.as_deref() == Some(C) {
                    if !plot_child(&before.kind, &e.name.local) {
                        return Err(reader.invalid(
                            "This plot has unsupported type-specific records (dc-zjsg)",
                        ));
                    }
                    if !plot_child(&after.kind, &e.name.local) {
                        patches.push(((span.0, end), Vec::new()));
                    }
                }
            }
            (XmlEvent::End(_), span) => {
                if converted {
                    patches.push((span, renamed_tag(xml, span, &after.kind)));
                }
                break span.0;
            }
            _ => {}
        }
    };
    if i != before.series.len() {
        return Err(reader.invalid("Chart series count changed (dc-zjsg)"));
    }
    let mut added = Vec::new();
    for (order, s) in after
        .series
        .iter()
        .enumerate()
        .filter(|(_, s)| !before.series.iter().any(|o| o.index == s.index))
    {
        added.extend_from_slice(
            format!(
                "<c:ser xmlns:c=\"{C}\"><c:idx val=\"{}\"/><c:order val=\"{order}\"/>",
                s.index
            )
            .as_bytes(),
        );
        added.extend(data_xml("tx", s.name.as_ref()));
        if s.fill.is_some() || s.line != ChartBorder::default() {
            added.extend(colour::with_shadow(colour::fresh_series(s.fill.as_deref(), &s.line), s.paint.shadow.as_ref()));
        } else {
            let looks = if after.kind == "bubbleChart" { colour::see_through(s) } else { Vec::new() };
            added.extend(colour::with_shadow(looks, s.paint.shadow.as_ref()));
        }
        let numbers = matches!(after.kind.as_str(), "scatterChart" | "bubbleChart");
        let [look, smooth] = series_looks(&after.kind, s);
        added.extend(look);
        if let Some(labels) = s.labels.as_ref() {
            added.extend(labels_xml(labels, &[]));
        }
        added.extend(analysis::fresh_series(s));
        for (slot, data) in [
            (
                if numbers {
                    "xVal"
                } else {
                    "cat"
                },
                s.categories.as_ref(),
            ),
            (
                if numbers {
                    "yVal"
                } else {
                    "val"
                },
                s.values.as_ref(),
            ),
        ] {
            added.extend_from_slice(&data_xml(slot, data));
        }
        if after.kind == "bubbleChart" {
            added.extend(data_xml("bubbleSize", s.bubble_sizes.as_ref()));
        }
        added.extend(smooth);
        added.extend_from_slice(b"</c:ser>");
    }
    if !added.is_empty() {
        let at = insert.ok_or_else(|| {
            reader.invalid("This plot has no series insertion point (dc-zjsg)")
        })?;
        patches.push(((at, at), added));
    }
    looks::patch_plot(&others, root.1, close, before, after, patches);
    if set_overlap && !overlap {
        let at = late.unwrap_or(close);
        patches.push(((at, at), fresh_number("overlap", &after.bar_overlap.to_string())));
    }
    analysis::patch_plot(&others, close, before, after, patches);
    if before.kind == "pieChart" && after.kind == "doughnutChart" {
        let at = extension.unwrap_or(close);
        patches.push(((at, at), fresh_number("holeSize", "50")));
    }
    Ok(())
}
/// Whether an area's fill, a plain color or as it was read, is to be written.
fn fill_changed(before: (&Option<String>, &calc_doc_model::ChartPaint), after: (&Option<String>, &calc_doc_model::ChartPaint)) -> bool {
    let read = |paint: &calc_doc_model::ChartPaint| (paint.fill.clone(), paint.gradient.clone(), paint.alpha, paint.no_fill);
    before.0 != after.0 || read(before.1) != read(after.1)
}
/// The positions `c:dLblPos` allows.
const LABEL_POSITIONS: [&str; 9] = ["bestFit", "ctr", "inEnd", "inBase", "outEnd", "t", "b", "l", "r"];
/// The children of `c:dLbls` and `c:dLbl` that deleted labels have none of: the schema gives `c:delete` or these.
const LABEL_GROUP: [&str; 13] = [
    "numFmt", "spPr", "txPr", "dLblPos", "showLegendKey", "showVal", "showCatName", "showSerName", "showPercent", "showBubbleSize",
    "separator", "showLeaderLines", "leaderLines",
];

fn valid_labels(labels: &calc_doc_model::ChartLabels) -> Result<(), &'static str> {
    if labels.position.as_deref().is_some_and(|p| !LABEL_POSITIONS.contains(&p)) {
        return Err("The data label position is not supported (dc-zjsg)");
    }
    if labels
        .separator
        .as_deref()
        .is_some_and(|t| t.chars().any(|c| (c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{fffe}' | '\u{ffff}')))
    {
        return Err("The data label separator contains unsupported text (dc-zjsg)");
    }
    Ok(())
}
/// The children of a `c:dLbls` that state what a label shows, each carrying the chart namespace; those that go are empty.
fn label_group(labels: &calc_doc_model::ChartLabels) -> Vec<(&'static str, Vec<u8>)> {
    if labels.deleted {
        let gone = LABEL_GROUP.iter().map(|name| (*name, Vec::new()));
        return std::iter::once(("delete", fresh_number("delete", "1"))).chain(gone).collect();
    }
    let shown = |name, on: bool| (name, fresh_number(name, if on { "1" } else { "0" }));
    let [value, category, series, percent, ..] = label_parts(labels);
    vec![
        ("delete", Vec::new()),
        ("dLblPos", labels.position.as_deref().map(|at| fresh_number("dLblPos", at)).unwrap_or_default()),
        shown("showLegendKey", labels.legend_key),
        shown(value.0, value.1),
        shown(category.0, category.1),
        shown(series.0, series.1),
        shown(percent.0, percent.1),
        shown("showBubbleSize", labels.bubble_size),
        ("separator", labels.separator.as_deref().map(separator_xml).unwrap_or_default()),
    ]
}
fn labels_group(labels: &calc_doc_model::ChartLabels) -> Vec<u8> {
    label_group(labels).into_iter().flat_map(|(_, bytes)| bytes).collect()
}
fn separator_xml(separator: &str) -> Vec<u8> {
    format!("<c:separator xmlns:c=\"{C}\">{}</c:separator>", plain_text(separator)).into_bytes()
}
/// A `c:numFmt` of data labels.
fn label_format_xml(format: &(String, bool)) -> Vec<u8> {
    let mut bytes = format!("<c:numFmt xmlns:c=\"{C}\" formatCode=").into_bytes();
    super::text::attribute_value(&format.0, &mut bytes);
    bytes.extend_from_slice(if format.1 { b" sourceLinked=\"1\"/>" } else { b" sourceLinked=\"0\"/>" });
    bytes
}
/// `c:spPr` of labels with something behind or around them.
fn label_paint_xml(labels: &calc_doc_model::ChartLabels) -> Vec<u8> {
    if labels.paint == Default::default() { Vec::new() } else { looks::paint_xml(&labels.paint) }
}
/// One `c:dLbl`: the label of the point `idx` as `labels` states it (dc-oxh8w.29).
fn point_xml(idx: u32, labels: &calc_doc_model::ChartLabels) -> Vec<u8> {
    let mut bytes = format!("<c:dLbl xmlns:c=\"{C}\"><c:idx val=\"{idx}\"/>").into_bytes();
    if !labels.deleted {
        bytes.extend(label_layout_xml(labels.moved.as_ref()));
        bytes.extend(label_source_xml(labels));
        if let Some(format) = labels.number_format.as_ref() {
            bytes.extend(label_format_xml(format));
        }
        bytes.extend(label_paint_xml(labels));
        if labels.text != Default::default() && !own_words(labels) {
            bytes.extend(font::fresh_labels(labels));
        }
    }
    bytes.extend(labels_group(labels));
    bytes.extend_from_slice(b"</c:dLbl>");
    bytes
}
/// A whole new `c:dLbls`.
fn labels_xml(labels: &calc_doc_model::ChartLabels, look: &[u8]) -> Vec<u8> {
    let mut bytes = format!("<c:dLbls xmlns:c=\"{C}\">").into_bytes();
    let mut points: Vec<_> = labels.points.iter().collect();
    points.sort_by_key(|(idx, _)| *idx);
    for (idx, point) in points {
        bytes.extend(point_xml(*idx, point));
    }
    if let Some(format) = labels.number_format.as_ref() {
        bytes.extend(label_format_xml(format));
    }
    if !labels.deleted {
        bytes.extend(label_paint_xml(labels));
        if labels.text != Default::default() {
            bytes.extend(font::fresh(&labels.text));
        } else {
            bytes.extend_from_slice(look);
        }
    }
    bytes.extend(labels_group(labels));
    if labels.leaders && !labels.deleted {
        bytes.extend(fresh_number("showLeaderLines", "1"));
        if labels.leader_paint != Default::default() {
            bytes.extend(format!("<c:leaderLines xmlns:c=\"{C}\">").into_bytes());
            bytes.extend(looks::paint_xml(&labels.leader_paint));
            bytes.extend_from_slice(b"</c:leaderLines>");
        }
    }
    bytes.extend_from_slice(b"</c:dLbls>");
    bytes
}
/// Rewrite an existing series `c:dLbls` to state `after`, keeping its point overrides, number format, shape and text
/// properties; `None` removes it. Returns the end of the element.
fn labels_patch(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    before: Option<&calc_doc_model::ChartLabels>,
    after: Option<&calc_doc_model::ChartLabels>,
    patches: &mut Vec<Patch>,
) -> Result<usize, SaveRefusal> {
    type Child = (String, (usize, usize));
    struct StoredPoint {
        index: Option<u32>,
        span: (usize, usize),
        children: Vec<Child>,
        close: usize,
    }
    let mut children = Vec::<Child>::new();
    let mut stored = Vec::<StoredPoint>::new();
    let (mut first_child, mut last_point) = (None, None);
    let (close, end) = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), s) if e.name.is(C, "dLbl") => {
                first_child.get_or_insert(s.0);
                let mut point = StoredPoint { index: None, span: s, children: Vec::new(), close: s.1 };
                loop {
                    match reader.expect()? {
                        (XmlEvent::Start(inner), at) => {
                            if inner.name.is(C, "idx") {
                                point.index = inner.attribute("val").and_then(|v| v.parse().ok());
                            }
                            let end = reader.element_end()?;
                            if inner.name.namespace.as_deref() == Some(C) {
                                point.children.push((inner.name.local.as_str().to_owned(), (at.0, end)));
                            }
                        }
                        (XmlEvent::End(_), (close, end)) => {
                            (point.close, point.span.1) = (close, end);
                            break;
                        }
                        _ => {}
                    }
                }
                last_point = Some(point.span.1);
                stored.push(point);
            }
            (XmlEvent::Start(e), s) => {
                first_child.get_or_insert(s.0);
                let end = reader.element_end()?;
                if e.name.namespace.as_deref() == Some(C) {
                    children.push((e.name.local.as_str().to_owned(), (s.0, end)));
                }
            }
            (XmlEvent::End(_), (close, end)) => break (close, end),
            _ => {}
        }
    };
    let Some(after) = after else {
        patches.push(((span.0, end), Vec::new()));
        return Ok(end);
    };
    // A self-closing `<c:dLbls/>` has no inside to splice into: it is replaced whole.
    if RawTag::parse(&xml.bytes()[span.0..span.1]).is_empty() {
        patches.push(((span.0, end), labels_xml(after, &[])));
        return Ok(end);
    }
    // Points the session changed or took away are rewritten or removed; ones it added are written after the last.
    let (was, now) = (before.map(|b| &b.points[..]).unwrap_or(&[]), &after.points[..]);
    for retained in &stored {
        let Some(index) = retained.index else { continue };
        let before_point = was.iter().find(|(i, _)| *i == index).map(|(_, l)| l);
        match (before_point, now.iter().find(|(i, _)| *i == index).map(|(_, l)| l)) {
            (Some(_), None) => patches.push((retained.span, Vec::new())),
            // Only what changed is written: the point's text, its place and its looks stay as they are.
            (Some(before), Some(point)) if !before.deleted && !point.deleted => {
                let mut changes = label_changes(before, point, &retained.children);
                if before.moved != point.moved {
                    changes.push(("layout", label_layout_xml(point.moved.as_ref())));
                }
                if before.source != point.source || own_words(point) && before.text != point.text {
                    changes.push(("tx", label_source_xml(point)));
                }
                if before.text != point.text && !own_words(point) {
                    changes.push(("txPr", font::fresh_labels(point)));
                }
                put_label_children(&retained.children, retained.close, changes, patches);
            }
            (before, Some(point)) if before != Some(point) => patches.push((retained.span, point_xml(index, point))),
            _ => {}
        }
    }
    let mut added: Vec<&(u32, calc_doc_model::ChartLabels)> =
        now.iter().filter(|(i, _)| !stored.iter().any(|s| s.index == Some(*i))).collect();
    added.sort_by_key(|(i, _)| *i);
    if !added.is_empty() {
        let at = last_point.or(first_child).unwrap_or(close);
        patches.push(((at, at), added.iter().flat_map(|(i, l)| point_xml(*i, l)).collect()));
    }
    let known = before.filter(|before| !before.deleted && !after.deleted);
    let changes = match known {
        Some(before) => label_changes(before, after, &children),
        None => {
            // Labels that come back or go state all they show.
            let mut changes = Vec::new();
            if !after.deleted && before.map(|b| &b.number_format) != Some(&after.number_format) {
                changes.push(("numFmt", after.number_format.as_ref().map(label_format_xml).unwrap_or_default()));
            }
            changes.extend(label_group(after));
            changes
        }
    };
    put_label_children(&children, close, changes, patches);
    Ok(end)
}
/// The children of `c:dLbls` and of `c:dLbl` in the order of their schema.
const LABEL_CHILDREN: [&str; 17] = [
    "delete", "layout", "tx", "numFmt", "spPr", "txPr", "dLblPos", "showLegendKey", "showVal", "showCatName", "showSerName",
    "showPercent", "showBubbleSize", "separator", "showLeaderLines", "leaderLines", "extLst",
];
/// Writes each of `changes` over the child of its name, or where the schema has it; nothing takes the child away.
fn put_label_children(
    children: &[(String, (usize, usize))],
    close: usize,
    mut changes: Vec<(&'static str, Vec<u8>)>,
    patches: &mut Vec<Patch>,
) {
    let rank = |name: &str| LABEL_CHILDREN.iter().position(|child| *child == name);
    changes.sort_by_key(|(name, _)| rank(name));
    for (name, bytes) in changes {
        let mut held = children.iter().filter(|(child, _)| child == name);
        if let Some((_, span)) = held.next() {
            patches.push((*span, bytes));
            patches.extend(held.map(|(_, span)| (*span, Vec::new())));
        } else if !bytes.is_empty() {
            let at = children.iter().find(|(child, _)| rank(child) > rank(name)).map_or(close, |(_, span)| span.0);
            patches.push(((at, at), bytes));
        }
    }
}
/// What differs between two labels that both show, by child. Where a part comes or goes, the parts that `children` leave
/// out are stated too.
fn label_changes(
    before: &calc_doc_model::ChartLabels,
    after: &calc_doc_model::ChartLabels,
    children: &[(String, (usize, usize))],
) -> Vec<(&'static str, Vec<u8>)> {
    let mut changes = Vec::new();
    if before.number_format != after.number_format {
        changes.push(("numFmt", after.number_format.as_ref().map(label_format_xml).unwrap_or_default()));
    }
    if before.paint != after.paint {
        changes.push(("spPr", label_paint_xml(after)));
    }
    if before.position != after.position {
        changes.push(("dLblPos", after.position.as_deref().map(|at| fresh_number("dLblPos", at)).unwrap_or_default()));
    }
    let (was, now) = (label_parts(before), label_parts(after));
    if was != now {
        let stated = |name: &str| children.iter().any(|(child, _)| child == name);
        for ((name, now), (_, was)) in now.into_iter().zip(was) {
            if now != was || !stated(name) {
                changes.push((name, fresh_number(name, if now { "1" } else { "0" })));
            }
        }
    }
    if before.leaders != after.leaders {
        changes.push(("showLeaderLines", fresh_number("showLeaderLines", if after.leaders { "1" } else { "0" })));
    }
    if before.separator != after.separator {
        changes.push(("separator", after.separator.as_deref().map(separator_xml).unwrap_or_default()));
    }
    changes
}
fn label_parts(labels: &calc_doc_model::ChartLabels) -> [(&'static str, bool); 6] {
    [
        ("showVal", labels.value), ("showCatName", labels.category), ("showSerName", labels.series), ("showPercent", labels.percent),
        ("showLegendKey", labels.legend_key), ("showBubbleSize", labels.bubble_size),
    ]
}
/// `c:layout` of a point's label that was moved.
fn label_layout_xml(moved: Option<&(String, String)>) -> Vec<u8> {
    let Some((x, y)) = moved else { return Vec::new() };
    format!("<c:layout xmlns:c=\"{C}\"><c:manualLayout><c:x val=\"{}\"/><c:y val=\"{}\"/></c:manualLayout></c:layout>", plain_text(x), plain_text(y)).into_bytes()
}
/// Whether a point's label has a text of its own, which carries its font.
fn own_words(labels: &calc_doc_model::ChartLabels) -> bool {
    labels.source.as_ref().is_some_and(|source| source.formula.is_none())
}
/// `c:tx` of a point's label that shows a cell or has a text of its own.
fn label_source_xml(labels: &calc_doc_model::ChartLabels) -> Vec<u8> {
    let Some(source) = &labels.source else { return Vec::new() };
    if source.formula.is_some() {
        return data_xml_with("tx", Some(source), true);
    }
    font::words("tx", source.cache.first().and_then(Option::as_deref).unwrap_or_default(), &labels.text, labels.fields)
}
fn data_xml(slot: &str, data: Option<&ChartData>) -> Vec<u8> {
    data_xml_with(slot, data, false)
}
/// `data_xml`; with `cached` a reference carries the cache Excel writes after its formula: `c:strCache`,
/// or `c:numCache` with `General` (dc-piw0.9), a point per non-empty cell by its index.
fn data_xml_with(slot: &str, data: Option<&ChartData>, cached: bool) -> Vec<u8> {
    let Some(data) = data else {
        return Vec::new();
    };
    let body = if let Some(formula) = &data.formula {
        let kind = if slot == "tx" || !data.numeric {
            "strRef"
        } else {
            "numRef"
        };
        let cache = if cached && !data.cache.is_empty() {
            let points = data
                .cache
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    p.as_ref()
                        .map(|p| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", plain_text(p)))
                })
                .collect::<String>();
            let count = data.cache.len();
            if kind == "strRef" {
                format!("<c:strCache><c:ptCount val=\"{count}\"/>{points}</c:strCache>")
            } else {
                format!("<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{count}\"/>{points}</c:numCache>")
            }
        } else {
            String::new()
        };
        format!("<c:{kind}><c:f>{}</c:f>{cache}</c:{kind}>", plain_text(formula))
    } else if slot == "tx" {
        format!(
            "<c:v xml:space=\"preserve\">{}</c:v>",
            plain_text(
                data.cache
                    .first()
                    .and_then(|s| s.as_deref())
                    .unwrap_or_default()
            )
        )
    } else {
        let kind = if data.numeric { "numLit" } else { "strLit" };
        let points = data
            .cache
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                p.as_ref()
                    .map(|p| format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", plain_text(p)))
            })
            .collect::<String>();
        format!(
            "<c:{kind}><c:ptCount val=\"{}\"/>{points}</c:{kind}>",
            data.cache.len()
        )
    };
    format!("<c:{slot} xmlns:c=\"{C}\">{body}</c:{slot}>").into_bytes()
}
/// Categories of several levels: `names` are the last one, `outer` those above it, the nearest first.
fn levels_xml(slot: &str, names: &ChartData, outer: &[Vec<Option<String>>]) -> Vec<u8> {
    let mut out = format!(
        "<c:{slot} xmlns:c=\"{C}\"><c:multiLvlStrRef><c:f>{}</c:f><c:multiLvlStrCache><c:ptCount val=\"{}\"/>",
        plain_text(names.formula.as_deref().unwrap_or_default()),
        names.cache.len()
    );
    for level in std::iter::once(&names.cache).chain(outer) {
        out += "<c:lvl>";
        for (at, point) in level.iter().enumerate() {
            if let Some(point) = point {
                out += &format!("<c:pt idx=\"{at}\"><c:v>{}</c:v></c:pt>", plain_text(point));
            }
        }
        out += "</c:lvl>";
    }
    out += &format!("</c:multiLvlStrCache></c:multiLvlStrRef></c:{slot}>");
    out.into_bytes()
}
fn series_source(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    before: &ChartSeries,
    after: &ChartSeries,
    kind: &str,
    next_kind: &str,
    order: Option<usize>,
    patches: &mut Vec<Patch>,
) -> Result<usize, SaveRefusal> {
    let mut children: Vec<(crate::xml::XmlName, (usize, usize))> = Vec::new();
    let (close, end) = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), s) => {
                let end = if (before.fill != after.fill || before.line != after.line || before.paint.shadow != after.paint.shadow) && e.name.is(C, "spPr") {
                    let (end, bytes) = if before.line != after.line || before.paint.shadow != after.paint.shadow {
                        let edit = colour::AreaEdit {
                            fill: (before.fill != after.fill).then_some(after.fill.as_deref()),
                            border: (before.line != after.line).then_some((&before.line, &after.line)),
                            shadow: colour::shadow_edit(&before.paint, &after.paint),
                        };
                        colour::replace_area(xml, reader, s, edit)?
                    } else {
                        colour::replace(xml, reader, s, after.fill.as_deref(), false)?
                    };
                    patches.push(((s.0, end), bytes));
                    end
                } else if before.labels != after.labels && e.name.is(C, "dLbls") {
                    labels_patch(xml, reader, s, before.labels.as_ref(), after.labels.as_ref(), patches)?
                } else if before.trendlines != after.trendlines && e.name.is(C, "trendline")
                    && (kind == next_kind || series_child(next_kind, "trendline"))
                {
                    let place = children.iter().filter(|(n, _)| n.is(C, "trendline")).count();
                    analysis::patch_trendline(xml, reader, s.0, place, before, after, patches)?
                } else if kind == next_kind && before.marker != after.marker && e.name.is(C, "marker") && before.marker.is_some() {
                    looks::patch_marker(xml, reader, s, before.marker.as_ref().expect("a marker"), after.marker.as_ref(), patches)?
                } else if kind == next_kind && (before.points != after.points || before.exploded != after.exploded || before.point_markers != after.point_markers) && e.name.is(C, "dPt") {
                    looks::patch_point(xml, reader, before, after, patches)?
                } else {
                    reader.element_end()?
                };
                children.push((e.name, (s.0, end)));
            }
            (XmlEvent::End(_), (close, end)) => break (close, end),
            _ => {}
        }
    };
    if let Some(order) = order {
        let order_span = children
            .iter()
            .find(|(n, _)| n.is(C, "order"))
            .ok_or_else(|| reader.invalid("The chart series has no order (dc-zjsg)"))?
            .1;
        patches.push((
            order_span,
            format!("<c:order xmlns:c=\"{C}\" val=\"{order}\"/>").into_bytes(),
        ));
    }
    if (before.fill != after.fill || before.line != after.line) && children.iter().filter(|(n, _)| n.is(C, "spPr")).count() > 1 {
        return Err(reader.invalid("Duplicate series shape records (dc-zjsg)"));
    }
    // A new `c:dLbls` is pushed after a new `c:spPr` that lands at the same offset (schema order: spPr, then dLbls).
    let mut fresh_labels: Option<((usize, usize), Vec<u8>)> = None;
    if before.labels != after.labels {
        if children.iter().filter(|(n, _)| n.is(C, "dLbls")).count() > 1 {
            return Err(reader.invalid("Duplicate series data labels (dc-zjsg)"));
        }
        if !children.iter().any(|(n, _)| n.is(C, "dLbls")) {
            if let Some(labels) = after.labels.as_ref() {
                let at = children
                    .iter()
                    .find(|(n, _)| {
                        n.namespace.as_deref() == Some(C)
                            && matches!(
                                n.local.as_str(),
                                "trendline" | "errBars" | "cat" | "val" | "xVal" | "yVal" | "bubbleSize" | "smooth" | "shape" | "extLst"
                            )
                    })
                    .map_or(close, |(_, s)| s.0);
                // They look like the names on the axes.
                let look = held_look(xml, "Ax", None)?.map_or_else(Vec::new, |look| {
                    format!("<c:txPr xmlns:a=\"{A}\"><a:bodyPr/><a:lstStyle/><a:p><a:pPr>{look}</a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>").into_bytes()
                });
                fresh_labels = Some(((at, at), labels_xml(labels, &look)));
            }
        }
    }
    let numbers = matches!(kind, "scatterChart" | "bubbleChart");
    // Where among the patches the look of another kind goes: after a new `c:spPr`, before the labels.
    let mut look_at = patches.len();
    let rank = |name: &str| match name {
        "idx" => 0,
        "order" => 1,
        "tx" => 2,
        "spPr" => 3,
        "cat" | "xVal" => 20,
        "val" | "yVal" => 21,
        "bubbleSize" => 22,
        "smooth" | "shape" | "bubble3D" | "extLst" => 30,
        _ => 10,
    };
    for (slot, old, new) in [
        ("tx", &before.name, &after.name),
        (
            if numbers {
                "xVal"
            } else {
                "cat"
            },
            &before.categories,
            &after.categories,
        ),
        (
            if numbers {
                "yVal"
            } else {
                "val"
            },
            &before.values,
            &after.values,
        ),
        ("bubbleSize", &before.bubble_sizes, &after.bubble_sizes),
    ] {
        if slot
            == if numbers {
                "xVal"
            } else {
                "cat"
            }
        {
            if (before.fill != after.fill || before.line != after.line || before.paint.shadow != after.paint.shadow) && !children.iter().any(|(n, _)| n.is(C, "spPr")) {
                let at = children
                    .iter()
                    .find(|(n, _)| {
                        n.namespace.as_deref() == Some(C)
                            && !matches!(n.local.as_str(), "idx" | "order" | "tx")
                    })
                    .map_or(close, |(_, s)| s.0);
                patches.push(((at, at), colour::with_shadow(colour::fresh_series(after.fill.as_deref(), &after.line), after.paint.shadow.as_ref())));
            }
            look_at = patches.len();
            if kind == next_kind {
                looks::patch_series(kind, &children, close, before, after, patches);
            }
            patches.extend(fresh_labels.take());
            // Another kind takes its own away with the rest that only the old one has.
            if kind == next_kind || series_child(next_kind, "trendline") {
                analysis::patch_series(&children, close, before, after, patches);
            }
        }
        if old == new {
            continue;
        }
        let found = children
            .iter()
            .filter(|(n, _)| n.is(C, slot))
            .collect::<Vec<_>>();
        if found.len() > 1 {
            return Err(reader.invalid("Duplicate chart series source fields (dc-zjsg)"));
        }
        let bytes = match new {
            Some(names) if names.formula.is_some() && matches!(slot, "cat" | "xVal") && !after.outer_levels.is_empty() => levels_xml(slot, names, &after.outer_levels),
            new => data_xml_with(slot, new.as_ref(), true),
        };
        if let Some((_, span)) = found.first() {
            patches.push((*span, bytes));
        } else if !bytes.is_empty() {
            if RawTag::parse(&xml.bytes()[span.0..span.1]).is_empty() {
                return Err(reader.invalid("Empty chart series cannot be edited (dc-zjsg)"));
            }
            let at = children
                .iter()
                .find(|(n, _)| n.namespace.as_deref() == Some(C) && rank(&n.local) > rank(slot))
                .map_or(close, |(_, s)| s.0);
            patches.push(((at, at), bytes));
        }
    }
    if kind == next_kind {
        looks::patch_smooth(&children, close, before, after, patches);
    } else {
        // What only the new kind has is stated, because Excel takes each of these as on where it is left out. Before the
        // series' data, and after it.
        let [look, smooth] = series_looks(next_kind, after);
        let shared = |name: &str| matches!(name, "idx" | "order" | "tx" | "spPr");
        let dropped = |name: &str| !series_child(next_kind, name);
        let chart = |n: &crate::xml::XmlName| n.namespace.as_deref() == Some(C);
        let mut replaced = None;
        if !look.is_empty() {
            match children.iter().find(|(n, _)| chart(n) && !shared(&n.local)) {
                Some((name, span)) if dropped(&name.local) => {
                    replaced = Some(*span);
                    patches.insert(look_at, (*span, look));
                }
                next => {
                    let at = next.map_or(close, |(_, span)| span.0);
                    patches.insert(look_at, ((at, at), look));
                }
            }
        }
        if !smooth.is_empty() {
            let at = children.iter().find(|(n, _)| n.is(C, "extLst")).map_or(close, |(_, span)| span.0);
            patches.push(((at, at), smooth));
        }
        for (name, span) in &children {
            if replaced == Some(*span) {
                continue;
            }
            if name.namespace.as_deref() == Some(C) {
                if !series_child(kind, &name.local) {
                    return Err(reader.invalid(
                        "This series has unsupported type-specific records (dc-zjsg)",
                    ));
                }
                if !series_child(next_kind, &name.local) {
                    patches.push((*span, Vec::new()));
                }
            }
        }
    }
    Ok(end)
}

/// Source edits preserve retained collection order. Membership edits currently require
/// positional ordering, so an imported reordered collection cannot acquire duplicate orders.
fn validate_series_orders(xml: &XmlPart, before: &Chart, after: &Chart) -> Result<(), SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut path = Vec::new();
    let mut orders = Vec::<Vec<Vec<u32>>>::new();
    while let Some((event, _)) = reader.next()? {
        match event {
            XmlEvent::Start(e) => {
                if e.name.namespace.as_deref() == Some(C) {
                    if path
                        .last()
                        .is_some_and(|n: &crate::xml::XmlName| n.is(C, "plotArea"))
                        && e.name.local.ends_with("Chart")
                    {
                        orders.push(Vec::new());
                    }
                    if e.name.is(C, "ser")
                        && path.last().is_some_and(|n| {
                            n.namespace.as_deref() == Some(C) && n.local.ends_with("Chart")
                        })
                    {
                        if let Some(plot) = orders.last_mut() {
                            plot.push(Vec::new());
                        }
                    }
                    if e.name.is(C, "order") && path.last().is_some_and(|n| n.is(C, "ser")) {
                        if let Some(series) = orders.last_mut().and_then(|p| p.last_mut()) {
                            series.push(
                                e.attribute("val")
                                    .and_then(|v| v.parse::<u32>().ok())
                                    .unwrap_or(u32::MAX),
                            );
                        }
                    }
                }
                path.push(e.name);
            }
            XmlEvent::End(_) => {
                path.pop();
            }
            _ => {}
        }
    }
    for (p, (old, new)) in before.plots.iter().zip(&after.plots).enumerate() {
        if old
            .series
            .iter()
            .map(|s| s.index)
            .eq(new.series.iter().map(|s| s.index))
        {
            continue;
        }
        if !orders.get(p).is_some_and(|o| {
            o.len() == old.series.len()
                && o.iter()
                    .enumerate()
                    .all(|(i, v)| v.as_slice() == [i as u32])
        }) {
            return Err(reader.invalid("Adding or removing series with a retained custom order is not modelled (dc-zjsg)"));
        }
    }
    Ok(())
}

fn axis_settings(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    _span: (usize, usize),
    before: &calc_doc_model::ChartAxis,
    after: &calc_doc_model::ChartAxis,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let mut scale = false;
    let mut unit = false;
    let mut delete_seen = false;
    let mut scale_at = None;
    let mut before_pos = None;
    let mut unit_at = None;
    // Where new gridlines stand: after the axis' place, the minor ones after the major ones.
    let mut lines_at = None;
    let mut lines_seen = [false; 2];
    let (mut title_seen, mut fmt_seen) = (false, false);
    let (mut after_title, mut after_fmt) = (None, None);
    let close = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), _) if e.name.is(C, "axId") => {
                scale_at = Some(reader.element_end()?);
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "scaling") => {
                if scale {
                    return Err(reader.invalid("Duplicate axis scaling records (dc-zjsg)"));
                }
                scale = true;
                if before.log_base != after.log_base
                    || before.minimum != after.minimum
                    || before.maximum != after.maximum
                    || before.reversed != after.reversed
                {
                    axis_scaling(xml, reader, child, before, after, patches)?;
                } else {
                    reader.element_end()?;
                }
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "delete") => {
                delete_seen = true;
                let end = reader.element_end()?;
                if before.deleted != after.deleted {
                    numeric_field(
                        xml,
                        child,
                        end,
                        "delete",
                        Some(if after.deleted { "1" } else { "0" }),
                        patches,
                    );
                }
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "axPos") => {
                before_pos.get_or_insert(child.0);
                let end = reader.element_end()?;
                if before.position != after.position {
                    numeric_field(xml, child, end, "axPos", after.position.as_deref(), patches);
                }
                lines_at = Some(end);
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "majorGridlines") || e.name.is(C, "minorGridlines") => {
                let minor = e.name.is(C, "minorGridlines");
                let end = reader.element_end()?;
                lines_seen[usize::from(minor)] = true;
                let shown = if minor { &after.minor_gridlines } else { &after.major_gridlines };
                if shown.is_none() {
                    patches.push(((child.0, end), Vec::new()));
                }
                if !minor {
                    lines_at = Some(end);
                }
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "crossBetween") && before.cross_between != after.cross_between => {
                let end = reader.element_end()?;
                numeric_field(xml, child, end, "crossBetween", after.cross_between.as_deref(), patches);
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "majorUnit") => {
                if unit {
                    return Err(reader.invalid("Duplicate major units (dc-zjsg)"));
                }
                unit = true;
                let end = reader.element_end()?;
                if before.major_unit != after.major_unit {
                    numeric_field(
                        xml,
                        child,
                        end,
                        "majorUnit",
                        after.major_unit.as_deref(),
                        patches,
                    );
                }
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "title") => {
                title_seen = true;
                let changed = before.title != after.title || before.title_formula.is_some() && after.title_formula.is_none();
                match after.title.as_deref() {
                    // The title keeps its look, its place and its fill.
                    Some(text) if changed => {
                        let look = held_look(xml, "title", Some(child.0))?;
                        let fresh = look.as_deref().map_or_else(|| tx(text, None), |look| styled_tx(text, look));
                        field(xml, reader, child, "tx", &fresh, None, Some(text), patches)?;
                    }
                    held => {
                        let end = reader.element_end()?;
                        if held.is_none() && changed {
                            patches.push(((child.0, end), Vec::new()));
                        }
                    }
                }
            }
            (XmlEvent::Start(e), child) if e.name.is(C, "numFmt") => {
                if fmt_seen {
                    return Err(reader.invalid("Duplicate axis number formats (dc-zjsg)"));
                }
                fmt_seen = true;
                after_title.get_or_insert(child.0);
                let end = reader.element_end()?;
                if before.number_format != after.number_format {
                    patches.push(((child.0, end), fresh_num_fmt(after.number_format.as_deref())));
                }
            }
            (XmlEvent::Start(e), child) => {
                if !["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines"]
                    .iter()
                    .any(|n| e.name.is(C, n))
                {
                    after_title.get_or_insert(child.0);
                    if !e.name.is(C, "title") {
                        after_fmt.get_or_insert(child.0);
                    }
                }
                if ["minorUnit", "dispUnits", "extLst"]
                    .iter()
                    .any(|n| e.name.is(C, n))
                {
                    unit_at.get_or_insert(child.0);
                }
                reader.element_end()?;
            }
            (XmlEvent::End(_), (close, _)) => break close,
            _ => {}
        }
    };
    if !scale
        && (before.log_base != after.log_base
            || before.minimum != after.minimum
            || before.maximum != after.maximum
            || before.reversed != after.reversed)
    {
        let at = scale_at.ok_or_else(|| {
            reader.invalid("The axis has no identity before scaling (dc-zjsg)")
        })?;
        patches.push(((at, at), fresh_scaling(after)));
    }
    if !delete_seen && before.deleted != after.deleted {
        let at = before_pos.unwrap_or(close);
        patches.push((
            (at, at),
            fresh_number("delete", if after.deleted { "1" } else { "0" }),
        ));
    }
    for (minor, old, new) in [
        (false, &before.major_gridlines, &after.major_gridlines),
        (true, &before.minor_gridlines, &after.minor_gridlines),
    ] {
        if let (None, Some(paint)) = (old, new) && !lines_seen[usize::from(minor)] {
            let at = lines_at.ok_or_else(|| reader.invalid("The axis states no place before its gridlines (dc-zjsg)"))?;
            patches.push(((at, at), create::gridlines(minor, None, paint, &format!(" xmlns:c=\"{C}\""))));
        }
    }
    if !title_seen && before.title != after.title {
        if let Some(text) = after.title.as_deref() {
            let at = after_title.unwrap_or(close);
            patches.push(((at, at), axis_title(text, None)));
        }
    }
    if !fmt_seen && before.number_format != after.number_format {
        let fresh = fresh_num_fmt(after.number_format.as_deref());
        if !fresh.is_empty() {
            let at = after_fmt.unwrap_or(close);
            patches.push(((at, at), fresh));
        }
    }
    if !unit && before.major_unit != after.major_unit {
        if let Some(value) = after.major_unit.as_deref() {
            let at = unit_at.unwrap_or(close);
            patches.push(((at, at), fresh_number("majorUnit", value)));
        }
    }
    Ok(())
}
fn axis_title(text: &str, lang: Option<&str>) -> Vec<u8> {
    let mut bytes = format!("<c:title xmlns:c=\"{C}\">").into_bytes();
    bytes.extend(tx(text, lang));
    bytes.extend_from_slice(b"<c:overlay val=\"0\"/></c:title>");
    bytes
}
fn fresh_num_fmt(code: Option<&str>) -> Vec<u8> {
    match code {
        Some(code) => format!(
            "<c:numFmt xmlns:c=\"{C}\" formatCode=\"{}\" sourceLinked=\"0\"/>",
            plain_text(code).replace('"', "&quot;")
        )
        .into_bytes(),
        None => Vec::new(),
    }
}
fn fresh_number(name: &str, value: &str) -> Vec<u8> {
    format!("<c:{name} xmlns:c=\"{C}\" val=\"{value}\"/>").into_bytes()
}
fn numeric_field(
    xml: &XmlPart,
    span: (usize, usize),
    end: usize,
    _name: &str,
    value: Option<&str>,
    patches: &mut Vec<Patch>,
) {
    if let Some(value) = value {
        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
        patches.push((span, tag.rebuilt(&[("val", Some(value))], tag.is_empty())));
    } else {
        patches.push(((span.0, end), Vec::new()));
    }
}
fn fresh_scaling(axis: &calc_doc_model::ChartAxis) -> Vec<u8> {
    let mut bytes = format!("<c:scaling xmlns:c=\"{C}\">").into_bytes();
    if let Some(base) = axis.log_base.as_deref() {
        bytes.extend(fresh_number("logBase", base));
    }
    bytes.extend(fresh_number(
        "orientation",
        if axis.reversed { "maxMin" } else { "minMax" },
    ));
    if let Some(value) = axis.maximum.as_deref() {
        bytes.extend(fresh_number("max", value));
    }
    if let Some(value) = axis.minimum.as_deref() {
        bytes.extend(fresh_number("min", value));
    }
    bytes.extend_from_slice(b"</c:scaling>");
    bytes
}
fn axis_scaling(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    span: (usize, usize),
    before: &calc_doc_model::ChartAxis,
    after: &calc_doc_model::ChartAxis,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let mut children = Vec::new();
    let mut opening = Vec::new();
    let (close, end) = loop {
        match reader.expect()? {
            (XmlEvent::Start(e), child) => {
                let end = reader.element_end()?;
                children.push((e.name, (child.0, end)));
                opening.push(child);
            }
            (XmlEvent::End(_), (close, end)) => break (close, end),
            _ => {}
        }
    };
    if RawTag::parse(&xml.bytes()[span.0..span.1]).is_empty() {
        let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
        let mut bytes = tag.rebuilt(&[], false);
        if let Some(base) = after.log_base.as_deref() {
            bytes.extend(fresh_number("logBase", base));
        }
        bytes.extend(fresh_number(
            "orientation",
            if after.reversed { "maxMin" } else { "minMax" },
        ));
        if let Some(value) = after.maximum.as_deref() {
            bytes.extend(fresh_number("max", value));
        }
        if let Some(value) = after.minimum.as_deref() {
            bytes.extend(fresh_number("min", value));
        }
        bytes.extend_from_slice(b"</");
        bytes.extend_from_slice(tag.qualified_name());
        bytes.push(b'>');
        patches.push(((span.0, end), bytes));
        return Ok(());
    }
    let rank = |name: &str| match name {
        "logBase" => 0,
        "orientation" => 1,
        "max" => 2,
        "min" => 3,
        _ => 4,
    };
    for (name, changed, value) in [
        (
            "logBase",
            before.log_base != after.log_base,
            after.log_base.as_deref(),
        ),
        (
            "orientation",
            before.reversed != after.reversed,
            Some(if after.reversed { "maxMin" } else { "minMax" }),
        ),
        (
            "max",
            before.maximum != after.maximum,
            after.maximum.as_deref(),
        ),
        (
            "min",
            before.minimum != after.minimum,
            after.minimum.as_deref(),
        ),
    ] {
        if !changed {
            continue;
        }
        let matches = children
            .iter()
            .enumerate()
            .filter(|(_, (n, _))| n.is(C, name))
            .collect::<Vec<_>>();
        if matches.len() > 1 {
            return Err(reader.invalid("Duplicate axis scaling fields (dc-zjsg)"));
        }
        if let Some((i, (_, s))) = matches.first() {
            numeric_field(xml, opening[*i], s.1, name, value, patches);
        } else if let Some(value) = value {
            let at = children
                .iter()
                .find(|(n, _)| n.namespace.as_deref() == Some(C) && rank(&n.local) > rank(name))
                .map_or(close, |(_, s)| s.0);
            patches.push(((at, at), fresh_number(name, value)));
        }
    }
    Ok(())
}

fn category_kind(kind: &str) -> bool {
    matches!(kind, "barChart" | "lineChart" | "areaChart")
}
fn pie_kind(kind: &str) -> bool {
    matches!(kind, "pieChart" | "doughnutChart")
}
fn plot_type_changed(old: &ChartPlot, new: &ChartPlot) -> bool {
    old.kind != new.kind || old.bar_direction != new.bar_direction || old.grouping != new.grouping
}
fn valid_plot_type(old: &ChartPlot, new: &ChartPlot) -> bool {
    if !plot_type_changed(old, new) {
        return true;
    }
    if category_kind(&old.kind) && category_kind(&new.kind) {
        let direction = if new.kind == "barChart" {
            matches!(new.bar_direction.as_deref(), Some("col" | "bar"))
        } else {
            new.bar_direction.is_none()
        };
        let grouping = new.grouping.as_deref() == Some("stacked")
            || new.grouping.as_deref()
                == Some(if new.kind == "barChart" {
                    "clustered"
                } else {
                    "standard"
                });
        direction && grouping
    } else {
        pie_kind(&old.kind)
            && pie_kind(&new.kind)
            && new.bar_direction.is_none()
            && new.grouping.is_none()
    }
}
/// What a series of `kind` states about its look before its labels and data, and after them. Excel takes each of these
/// as on where it is left out (docs/research/charts-2026-12-23).
fn series_looks(kind: &str, series: &ChartSeries) -> [Vec<u8>; 2] {
    let flag = |name: &str, on: bool| fresh_number(name, if on { "1" } else { "0" });
    let marker = || {
        let Some((marker, symbol)) = series.marker.as_ref().and_then(|marker| Some((marker, marker.symbol.as_deref()?))) else {
            return Vec::new();
        };
        let size = marker.size.map_or_else(String::new, |size| format!("<c:size val=\"{size}\"/>"));
        format!("<c:marker xmlns:c=\"{C}\"><c:symbol val=\"{symbol}\"/>{size}</c:marker>").into_bytes()
    };
    match kind {
        "barChart" => [flag("invertIfNegative", series.invert), Vec::new()],
        "lineChart" | "scatterChart" => [marker(), flag("smooth", series.smooth)],
        "radarChart" => [marker(), Vec::new()],
        "bubbleChart" => [flag("invertIfNegative", series.invert), flag("bubble3D", false)],
        _ => [Vec::new(), Vec::new()],
    }
}
/// Rename only the XML QName; retain source attributes and namespace declarations byte for byte.
fn renamed_tag(xml: &XmlPart, span: (usize, usize), local: &str) -> Vec<u8> {
    let bytes = &xml.bytes()[span.0..span.1];
    let start = if bytes.get(1) == Some(&b'/') { 2 } else { 1 };
    let end = (start..bytes.len())
        .find(|i| matches!(bytes[*i], b' ' | b'\t' | b'\r' | b'\n' | b'/' | b'>'))
        .unwrap_or(bytes.len());
    let prefix = bytes[start..end]
        .iter()
        .rposition(|b| *b == b':')
        .map_or(start, |i| start + i + 1);
    let mut out = bytes[..prefix].to_vec();
    out.extend_from_slice(local.as_bytes());
    out.extend_from_slice(&bytes[end..]);
    out
}
fn plot_child(kind: &str, local: &str) -> bool {
    matches!(local, "varyColors" | "ser" | "dLbls" | "axId" | "extLst")
        || match kind {
            "barChart" => matches!(
                local,
                "barDir" | "grouping" | "gapWidth" | "overlap" | "serLines"
            ),
            "lineChart" => matches!(
                local,
                "grouping" | "dropLines" | "hiLowLines" | "upDownBars" | "marker" | "smooth"
            ),
            "areaChart" => matches!(local, "grouping" | "dropLines"),
            "pieChart" => local == "firstSliceAng",
            "doughnutChart" => matches!(local, "firstSliceAng" | "holeSize"),
            "bar3DChart" => matches!(local, "barDir" | "grouping" | "gapWidth" | "gapDepth" | "shape"),
            "line3DChart" | "area3DChart" => matches!(local, "grouping" | "dropLines" | "gapDepth"),
            _ => false,
        }
}
fn series_child(kind: &str, local: &str) -> bool {
    matches!(
        local,
        "idx" | "order" | "tx" | "spPr" | "dPt" | "dLbls" | "cat" | "val" | "extLst"
    ) || match kind {
        "barChart" => matches!(
            local,
            "invertIfNegative" | "pictureOptions" | "trendline" | "errBars" | "shape"
        ),
        "lineChart" => matches!(local, "marker" | "trendline" | "errBars" | "smooth"),
        "areaChart" => matches!(local, "pictureOptions" | "trendline" | "errBars"),
        "pieChart" | "doughnutChart" | "pie3DChart" | "ofPieChart" => local == "explosion",
        "bar3DChart" => matches!(local, "invertIfNegative" | "pictureOptions" | "shape"),
        "line3DChart" => matches!(local, "marker" | "smooth"),
        "area3DChart" => local == "pictureOptions",
        _ => false,
    }
}

fn valid_log_axis(axis: &calc_doc_model::ChartAxis) -> Result<(), &'static str> {
    if let Some(base) = axis.log_base.as_deref() {
        if axis.kind != "valAx"
            || base
                .parse::<f64>()
                .ok()
                .is_none_or(|n| !n.is_finite() || !(2. ..=1000.).contains(&n))
        {
            return Err("Use a value axis and a logarithmic base from 2 to 1,000 (dc-zjsg)");
        }
        if [&axis.minimum, &axis.maximum]
            .into_iter()
            .flatten()
            .any(|v| {
                v.parse::<f64>()
                    .ok()
                    .is_none_or(|n| !n.is_finite() || n <= 0.)
            })
        {
            return Err("Logarithmic bounds must be positive finite numbers (dc-zjsg)");
        }
    }
    Ok(())
}

#[cfg(test)]
mod colour_order_tests {
    use super::*;
    fn rewrite_labels(body: &str, after: Option<calc_doc_model::ChartLabels>) -> String {
        let xml = XmlPart::new(
            "chart.xml".into(),
            format!(r#"<c:ser xmlns:c="{C}"><c:idx val="0"/><c:order val="0"/>{body}<c:val><c:numLit/></c:val></c:ser>"#)
                .into_bytes(),
            crate::xml::XmlLimits::default(),
        );
        let before = ChartSeries { labels: Some(calc_doc_model::ChartLabels { value: true, ..Default::default() }), ..Default::default() };
        let after = ChartSeries { labels: after, ..Default::default() };
        let mut reader = Reader::new(&xml);
        let (_, span) = reader.expect().unwrap();
        let mut patches = Vec::new();
        series_source(&xml, &mut reader, span, &before, &after, "barChart", "barChart", None, &mut patches).unwrap();
        patches.sort_by_key(|(span, _)| *span);
        let mut splice = Splice::new(xml.bytes());
        for ((start, end), bytes) in patches {
            splice.replace((start, end), &bytes);
        }
        String::from_utf8(splice.finish()).unwrap().replace(&format!(" xmlns:c=\"{C}\""), "")
    }
    /// dc-oxh8w.29: a retained `c:dLbls` takes the point overrides the session changed (rewritten), took away (removed) and
    /// added (after the last), leaves the others as stored, and states a changed number format in its place.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn retained_data_labels_follow_point_overrides_and_number_format() {
        use calc_doc_model::ChartLabels;
        let existing = "<c:dLbls><c:dLbl><c:idx val=\"0\"/><c:spPr/><c:showVal val=\"0\"/></c:dLbl><c:dLbl><c:idx val=\"1\"/><c:showVal val=\"0\"/></c:dLbl><c:dLbl><c:idx val=\"3\"/><c:showVal val=\"0\"/></c:dLbl><c:spPr/><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/></c:dLbls>";
        let hidden = ChartLabels::default();
        let named = ChartLabels { category: true, ..Default::default() };
        let run = |before: ChartLabels, after: ChartLabels| {
            let xml = XmlPart::new(
                "chart.xml".into(),
                format!(r#"<c:ser xmlns:c="{C}"><c:idx val="0"/><c:order val="0"/>{existing}<c:val><c:numLit/></c:val></c:ser>"#).into_bytes(),
                crate::xml::XmlLimits::default(),
            );
            let before = ChartSeries { labels: Some(before), ..Default::default() };
            let after = ChartSeries { labels: Some(after), ..Default::default() };
            let mut reader = Reader::new(&xml);
            let (_, span) = reader.expect().unwrap();
            let mut patches = Vec::new();
            series_source(&xml, &mut reader, span, &before, &after, "barChart", "barChart", None, &mut patches).unwrap();
            patches.sort_by_key(|(span, _)| *span);
            let mut splice = Splice::new(xml.bytes());
            for ((start, end), bytes) in patches {
                splice.replace((start, end), &bytes);
            }
            String::from_utf8(splice.finish()).unwrap().replace(&format!(" xmlns:c=\"{C}\""), "")
        };
        let base = ChartLabels { value: true, points: vec![(0, hidden.clone()), (1, hidden.clone()), (3, hidden.clone())], ..Default::default() };
        // Point 1 changes, point 3 goes, point 2 is new; point 0 stays as stored (its `c:spPr` kept).
        let after = ChartLabels {
            value: true,
            points: vec![(0, hidden.clone()), (1, named.clone()), (2, named.clone())],
            number_format: Some(("0.0".into(), false)),
            ..Default::default()
        };
        let text = run(base.clone(), after);
        assert!(text.contains("<c:dLbl><c:idx val=\"0\"/><c:spPr/><c:showVal val=\"0\"/></c:dLbl>"), "{text}");
        assert!(text.contains("<c:dLbl><c:idx val=\"1\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"1\"/>"), "{text}");
        assert!(!text.contains("<c:idx val=\"3\"/>"), "{text}");
        assert!(text.contains("</c:dLbl><c:dLbl><c:idx val=\"2\"/><c:showLegendKey"), "{text}");
        assert!(text.contains("</c:dLbl><c:numFmt formatCode=\"0.0\" sourceLinked=\"0\"/><c:spPr/><c:showLegendKey"), "{text}");
        let mut formatted_point = base.clone();
        formatted_point.points[0].1.number_format = Some(("0.00".into(), false));
        let text = run(base.clone(), formatted_point);
        assert!(text.contains("<c:dLbl><c:idx val=\"0\"/><c:numFmt formatCode=\"0.00\" sourceLinked=\"0\"/><c:spPr/><c:showVal val=\"0\"/></c:dLbl>"), "{text}");
        // Nothing changed: the element is as stored.
        assert_eq!(run(base.clone(), base).matches("<c:dLbl>").count(), 3);
    }
    /// dc-oxh8w.18: rewriting a retained `c:dLbls` replaces what the labels show and keeps the rest of the element.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn retained_data_labels_are_rewritten_in_place() {
        let existing = "<c:dLbls><c:dLbl><c:idx val=\"1\"/><c:showVal val=\"0\"/></c:dLbl><c:numFmt formatCode=\"0\" sourceLinked=\"0\"/><c:txPr/><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"0\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/><c:showLeaderLines val=\"1\"/></c:dLbls>";
        let labels = calc_doc_model::ChartLabels { series: true, position: Some("inEnd".into()), ..Default::default() };
        let text = rewrite_labels(existing, Some(labels));
        assert!(text.contains("<c:dLbl><c:idx val=\"1\"/>"), "{text}");
        assert!(text.contains("<c:numFmt formatCode=\"0\" sourceLinked=\"0\"/><c:txPr/><c:dLblPos val=\"inEnd\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"0\"/><c:showSerName val=\"1\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/><c:showLeaderLines val=\"1\"/></c:dLbls>"), "{text}");
        assert_eq!(text.matches("showVal").count(), 2, "{text}");
        // Removing the labels drops the element; deleting states `c:delete`.
        assert!(!rewrite_labels(existing, None).contains("dLbls"));
        let deleted = rewrite_labels(existing, Some(calc_doc_model::ChartLabels { deleted: true, ..Default::default() }));
        assert!(deleted.contains("</c:dLbl><c:delete val=\"1\"/></c:dLbls>"), "{deleted}");
        // A series with no `c:dLbls` gains one before its data.
        let fresh = rewrite_labels("", Some(calc_doc_model::ChartLabels { category: true, ..Default::default() }));
        assert!(fresh.contains("<c:order val=\"0\"/><c:dLbls><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"1\"/>"), "{fresh}");
        assert!(fresh.contains("</c:dLbls><c:val>"), "{fresh}");
    }
    /// dc-3qsm0: a self-closing `c:dLbls` gains its children inside the element, not after its `/>`.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn self_closing_data_labels_are_filled_in_place() {
        let text = rewrite_labels("<c:dLbls/>", Some(calc_doc_model::ChartLabels { category: true, ..Default::default() }));
        assert!(text.contains("<c:dLbls><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"1\"/>"), "{text}");
        assert!(text.contains("</c:dLbls><c:val>"), "{text}");
        assert_eq!(text.matches("<c:dLbls").count(), 1, "{text}");
    }
    /// dc-3qsm0: a series gaining labels and a fill writes `c:spPr` before `c:dLbls` (schema order).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn new_labels_follow_new_shape_properties() {
        let xml = XmlPart::new(
            "chart.xml".into(),
            format!(r#"<c:ser xmlns:c="{C}"><c:idx val="0"/><c:order val="0"/><c:val><c:numLit/></c:val></c:ser>"#).into_bytes(),
            crate::xml::XmlLimits::default(),
        );
        let before = ChartSeries::default();
        let after = ChartSeries {
            fill: Some("FF0000".into()),
            labels: Some(calc_doc_model::ChartLabels { value: true, ..Default::default() }),
            ..Default::default()
        };
        let mut reader = Reader::new(&xml);
        let (_, span) = reader.expect().unwrap();
        let mut patches = Vec::new();
        series_source(&xml, &mut reader, span, &before, &after, "barChart", "barChart", None, &mut patches).unwrap();
        patches.sort_by_key(|(span, _)| (span.0, span.1));
        let mut splice = Splice::new(xml.bytes());
        for ((start, end), bytes) in patches {
            splice.replace((start, end), &bytes);
        }
        let text = String::from_utf8(splice.finish()).unwrap();
        let (sp, lb) = (text.find("<c:spPr").expect("spPr"), text.find("<c:dLbls").expect("dLbls"));
        assert!(sp < lb, "{text}");
    }
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn missing_name_and_shape_follow_series_schema_order() {
        for body in ["<c:val><c:numLit/></c:val>", ""] {
            let xml = XmlPart::new(
                "chart.xml".into(),
                format!(r#"<c:ser xmlns:c="{C}"><c:idx val="0"/><c:order val="0"/>{body}</c:ser>"#)
                    .into_bytes(),
                crate::xml::XmlLimits::default(),
            );
            let before = ChartSeries::default();
            let mut after = before.clone();
            after.name = Some(ChartData {
                cache: vec![Some("Revenue".into())],
                ..Default::default()
            });
            after.fill = Some("123ABC".into());
            after.categories = Some(ChartData {
                cache: vec![Some("East".into())],
                ..Default::default()
            });
            let mut reader = Reader::new(&xml);
            let (_, span) = reader.expect().unwrap();
            let mut patches = Vec::new();
            series_source(
                &xml,
                &mut reader,
                span,
                &before,
                &after,
                "barChart",
                "barChart",
                None,
                &mut patches,
            )
            .unwrap();
            patches.sort_by_key(|(span, _)| *span);
            let mut splice = Splice::new(xml.bytes());
            for ((start, end), bytes) in patches {
                splice.replace((start, end), &bytes);
            }
            let text = String::from_utf8(splice.finish()).unwrap();
            assert!(
                text.find("<c:tx").unwrap() < text.find("<c:spPr").unwrap(),
                "{text}"
            );
            assert!(
                text.find("<c:spPr").unwrap() < text.find("<c:cat").unwrap(),
                "{text}"
            );
        }
    }
}

fn category_combination(plots: &[ChartPlot]) -> bool {
    (2..=3).contains(&plots.len())
        && plots
            .iter()
            .enumerate()
            .all(|(i, p)| plots[..i].iter().all(|old| old.kind != p.kind))
        && plots.iter().all(|p| {
            category_kind(&p.kind)
                && (p.kind != "barChart" || p.bar_direction.as_deref() == Some("col"))
        })
}
