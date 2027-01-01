//! The texts and the looks of the parts of a chart (dc-3zb90): the font, the characters, the fill and the outline of the
//! chart's title, its legend, the titles, labels and gridlines of its axes, the data labels and the chart area; the
//! entries of a legend, and the selection of one of these parts. The members that only read a look read what is drawn
//! (`ChartView`), so a color of the theme answers as it shows.

use super::chart_axes::axis_of;
use super::chart_groups::OWNER;
use super::chart_parts::one;
use super::ownership::class_name;
use super::report::{report, text_arg};
use super::*;
use InvokeKind::{Get, Method, Put};
use calc_doc_model::{Chart, ChartBorder, ChartLabels, ChartPaint};
use calc_object_model::{ChartElement, ElementFace, GroupPart, Handler, Paint, ReportItem, Wall};

/// The classes of the elements that have a text of their own.
const TITLES: [&str; 2] = ["ChartTitle", "AxisTitle"];

fn out_of_range() -> AutoError {
    AutoError::excel(-2147024809, "The specified value is out of range.")
}

fn failed(call: &Call<'_>, class: &str) -> AutoError {
    let way = if matches!(call.member.invoke, Get) { "get" } else { "set" };
    AutoError::excel(1004, format!("Unable to {way} the {} property of the {class} class", call.member.name))
}

/// What Excel says where a chart has no such thing (16.0.20729).
pub(super) fn method_failed(call: &Call<'_>) -> AutoError {
    let label = call.label();
    AutoError::excel(-2147467259, format!("Method '{}' of object '{}' failed", call.member.name, label.split('.').next().unwrap_or_default()))
}

/// A color that nothing states, as a chart answers it (Excel 16.0.20729).
pub(super) const NO_COLOR: i32 = -2;
/// What the keys of legend entries in `Chart::element_text` begin with; the entry's number follows.
const LEGEND_ENTRY: &str = "legend-entry:";
/// The automatic color of a legend's entry, where the legend has another.
const AUTOMATIC_ENTRY: &str = "tx1";
const AUTOMATIC: i32 = -4105;

fn refused(call: &Call<'_>) -> AutoError {
    AutoError::not_modelled(format!("{} of a part of a chart", call.label()), OWNER)
}

fn tri(on: bool) -> AutoValue {
    AutoValue::I4(if on { -1 } else { 0 })
}

/// The key of an element in [`Chart::element_text`] and its like.
pub(super) fn text_key(chart: &Chart, element: ChartElement) -> Option<String> {
    match element {
        ChartElement::Title => Some("title".into()),
        ChartElement::Legend => Some("legend".into()),
        ChartElement::LegendEntry(number) => Some(format!("{LEGEND_ENTRY}{number}")),
        ChartElement::TickLabels(kind) | ChartElement::Axis(kind) => axis_of(chart, kind).map(|axis| format!("axis:{}", axis.id)),
        ChartElement::AxisTitle(kind) => axis_of(chart, kind).map(|axis| format!("axis-title:{}", axis.id)),
        ChartElement::Area | ChartElement::Gridlines(..) | ChartElement::Labels(_) | ChartElement::Label(..) | ChartElement::Trendline(..) | ChartElement::ErrorBars(_) | ChartElement::LeaderLines(_) | ChartElement::Group(..) | ChartElement::Table => None,
        // A question about both walls is answered by the one behind.
        ChartElement::Wall(wall) => walls(wall).last().map(|wall| (*wall).to_owned()),
    }
}

/// Whether the chart has a floor and walls. A pie in space has them too (Excel 16.0.20729).
fn stands(chart: &Chart) -> bool {
    chart.plots.iter().any(|plot| plot.kind.contains("3D") || plot.kind == "surfaceChart")
}

/// The surfaces of a chart in space by the names of the file.
pub(super) fn walls(wall: Wall) -> &'static [&'static str] {
    match wall {
        Wall::Floor => &["floor"],
        Wall::Side => &["sideWall"],
        Wall::Back => &["backWall"],
        Wall::Both => &["sideWall", "backWall"],
    }
}

/// What a text looks like: what it says itself, else the chart, else Excel's own.
struct Shown {
    size: u32,
    bold: bool,
    italic: bool,
    family: String,
    color: i32,
    /// The text or the chart says whether it is bold, which else follows from what it is.
    states_bold: bool,
    /// Something states the color.
    colored: bool,
    /// A legend's entry was told to have the automatic color.
    automatic: bool,
}

/// Whether a color is `RRGGBB` and not one of the theme.
fn rgb(color: &Option<String>) -> bool {
    color.as_ref().is_none_or(|color| color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(super) fn color_text(value: &AutoValue) -> Result<String, AutoError> {
    let bgr = u32::try_from(geometry::integer(value)?).ok().filter(|bgr| *bgr <= 0xFF_FF_FF).ok_or_else(out_of_range)?;
    Ok(format!("{:02X}{:02X}{:02X}", bgr & 0xFF, (bgr >> 8) & 0xFF, bgr >> 16))
}

/// A color of the default palette by its number, as `RRGGBB`.
pub(super) fn palette_color(index: i64) -> Option<String> {
    // After the last of the 56 colors Excel begins again.
    let color = calc_func::DEFAULT_PALETTE.get(usize::try_from(index - 1).ok()? % calc_func::DEFAULT_PALETTE.len())?;
    Some(color.trim_start_matches('#').to_ascii_uppercase())
}

/// The labels of a series, and of one of its points if it has some of its own.
fn labels_of(chart: &Chart, element: ChartElement) -> Option<(&ChartLabels, Option<&ChartLabels>)> {
    let (key, at) = match element {
        ChartElement::Labels(key) => (key, None),
        ChartElement::Label(key, at) => (key, Some(at)),
        _ => return None,
    };
    let place = WorkbookAutomation::series_place(chart, key).ok()?;
    let labels = chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?.labels.as_ref()?;
    Some((labels, labels.points.iter().find(|(own, _)| Some(*own) == at).map(|(_, own)| own)))
}

/// What is behind and around a title, a legend or labels, as far as they say so.
pub(super) fn frame_of(chart: &Chart, element: ChartElement) -> Option<&ChartPaint> {
    match element {
        ChartElement::Labels(_) | ChartElement::Label(..) => labels_of(chart, element).map(|(all, own)| &own.unwrap_or(all).paint),
        ChartElement::Table => chart.data_table.as_ref().map(|table| &table.paint),
        ChartElement::Group(part, plot) => {
            let plot = chart.plots.get(plot as usize)?;
            match part {
                GroupPart::DropLines => plot.drop_lines.then_some(&plot.drop_paint),
                GroupPart::SeriesLines => plot.settings.contains_key("serLines").then_some(&plot.series_lines_paint),
                GroupPart::HiLoLines => plot.high_low_lines.then_some(&plot.high_low_paint),
                GroupPart::UpBars => plot.up_down_bars.then_some(&plot.up_paint),
                GroupPart::DownBars => plot.up_down_bars.then_some(&plot.down_paint),
            }
        }
        _ => chart.element_paint.get(&text_key(chart, element)?),
    }
}

fn change_frame(chart: &mut Chart, element: ChartElement, put: impl Fn(&mut ChartPaint)) -> Result<(), AutoError> {
    if element == ChartElement::Table {
        put(&mut chart.data_table.as_mut().ok_or_else(|| AutoError::excel(424, "Object required"))?.paint);
        return Ok(());
    }
    if let ChartElement::Group(part, plot) = element {
        let plot = chart.plots.get_mut(plot as usize).ok_or_else(|| AutoError::excel(424, "Object required"))?;
        put(match part {
            GroupPart::DropLines => &mut plot.drop_paint,
            GroupPart::SeriesLines => &mut plot.series_lines_paint,
            GroupPart::HiLoLines => &mut plot.high_low_paint,
            GroupPart::UpBars => &mut plot.up_paint,
            GroupPart::DownBars => &mut plot.down_paint,
        });
        return Ok(());
    }
    if let ChartElement::Wall(wall) = element {
        walls(wall).iter().for_each(|wall| put(chart.element_paint.entry((*wall).to_owned()).or_default()));
        return Ok(());
    }
    let (ChartElement::Labels(key) | ChartElement::Label(key, _)) = element else {
        let key = text_key(chart, element).ok_or_else(geometry::type_mismatch)?;
        put(chart.element_paint.entry(key).or_default());
        return Ok(());
    };
    let labels = super::chart_groups::series_mut(chart, key)?.labels.as_mut().ok_or_else(|| AutoError::excel(424, "Object required"))?;
    if let ChartElement::Label(_, at) = element {
        if !labels.points.iter().any(|(own, _)| *own == at) {
            let own = ChartLabels { points: Vec::new(), leaders: false, ..labels.clone() };
            labels.points.push((at, own));
            labels.points.sort_by_key(|(own, _)| *own);
        }
        labels.points.iter_mut().filter(|(own, _)| *own == at).for_each(|(_, own)| put(&mut own.paint));
    } else {
        // Those of single points follow.
        put(&mut labels.paint);
        labels.points.iter_mut().for_each(|(_, own)| put(&mut own.paint));
    }
    Ok(())
}

/// The class of a part of a chart group.
pub(super) fn group_class(part: GroupPart) -> &'static str {
    match part {
        GroupPart::DropLines => "DropLines",
        GroupPart::HiLoLines => "HiLoLines",
        GroupPart::SeriesLines => "SeriesLines",
        GroupPart::UpBars => "UpBars",
        GroupPart::DownBars => "DownBars",
    }
}

fn group_name(part: GroupPart) -> &'static str {
    match part {
        GroupPart::DropLines => "Dropline",
        GroupPart::HiLoLines => "HiLoline",
        GroupPart::SeriesLines => "Seriesline",
        GroupPart::UpBars => "UpBar",
        GroupPart::DownBars => "DownBar",
    }
}

static PLAIN: std::sync::LazyLock<ChartPaint> = std::sync::LazyLock::new(ChartPaint::default);

/// What the trendline, the error bars or the leader lines of a series are drawn with.
fn series_line(chart: &calc_doc_model::Chart, element: ChartElement) -> Option<&ChartPaint> {
    let (ChartElement::Trendline(key, _) | ChartElement::ErrorBars(key) | ChartElement::LeaderLines(key)) = element else { return None };
    let place = WorkbookAutomation::series_place(chart, key).ok()?;
    let series = chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?;
    match element {
        ChartElement::Trendline(_, at) => series.trendlines.get(at as usize).map(|line| &line.paint),
        ChartElement::LeaderLines(_) => match series.labels.as_ref().filter(|labels| super::chart_labels::shows(labels)) {
            Some(labels) => labels.leaders.then_some(&labels.leader_paint),
            // Without labels Excel answers as if the lines were there.
            None => Some(&PLAIN),
        },
        _ => series.error_bars.first().map(|bars| &bars.paint),
    }
}

/// What an element is drawn with, as far as the chart says it.
pub(super) fn paint_of(chart: &Chart, element: ChartElement) -> Option<&ChartPaint> {
    match element {
        ChartElement::Axis(kind) => axis_of(chart, kind).map(|axis| &axis.paint),
        ChartElement::Gridlines(kind, minor) => axis_of(chart, kind).and_then(|axis| if minor { &axis.minor_gridlines } else { &axis.major_gridlines }.as_ref()),
        ChartElement::Trendline(..) | ChartElement::ErrorBars(_) | ChartElement::LeaderLines(_) => series_line(chart, element),
        ChartElement::Area => Some(&chart.area_paint),
        _ => frame_of(chart, element),
    }
}

/// Changes what an element is drawn with.
pub(super) fn change_paint(chart: &mut Chart, element: ChartElement, put: impl Fn(&mut ChartPaint)) -> Result<(), AutoError> {
    let gone = || AutoError::excel(424, "Object required");
    match element {
        ChartElement::Area => put(&mut chart.area_paint),
        ChartElement::Axis(kind) => put(&mut super::chart_axes::axis_mut(chart, kind).ok_or_else(geometry::type_mismatch)?.paint),
        ChartElement::Gridlines(kind, minor) => {
            let axis = super::chart_axes::axis_mut(chart, kind).ok_or_else(geometry::type_mismatch)?;
            put(if minor { &mut axis.minor_gridlines } else { &mut axis.major_gridlines }.get_or_insert_with(ChartPaint::default));
        }
        ChartElement::Trendline(series, at) => put(&mut super::chart_groups::series_mut(chart, series)?.trendlines.get_mut(at as usize).ok_or_else(gone)?.paint),
        ChartElement::ErrorBars(series) => super::chart_groups::series_mut(chart, series)?.error_bars.iter_mut().for_each(|bars| put(&mut bars.paint)),
        ChartElement::LeaderLines(series) => put(&mut super::chart_groups::series_mut(chart, series)?.labels.as_mut().ok_or_else(gone)?.leader_paint),
        _ => change_frame(chart, element, put)?,
    }
    Ok(())
}

impl WorkbookAutomation {
    pub(super) fn register_chart_elements(handlers: &mut Handlers<Self>) {
        let mut on = |interface: &str, member: &str, kind, handler: Handler<Self>| {
            handlers.on(interface, member, kind, handler);
        };
        for class in ["ChartTitle", "AxisTitle", "Legend", "TickLabels", "ChartArea", "DataLabels", "DataLabel", "DataTable"] {
            on(class, "Font", Get, |m, t, c| m.element_side(t, c, "Font"));
            // Excel since 2007 takes it and does nothing.
            on(class, "AutoScaleFont", Put, |m, t, c| {
                geometry::boolean(one(c)?)?;
                m.real_chart(t, |_| AutoValue::Empty)
            });
        }
        for class in ["ChartTitle", "AxisTitle", "Legend", "TickLabels", "Axis", "Gridlines", "DataLabels", "DataLabel", "Trendline", "ErrorBars", "DataTable"] {
            on(class, "Format", Get, |m, t, c| m.element_side(t, c, "ChartFormat"));
        }
        for class in ["ChartTitle", "AxisTitle", "Legend", "Axis", "Gridlines", "Trendline", "ErrorBars", "DataLabels", "DataLabel", "DataTable"] {
            on(class, "Border", Get, |m, t, c| m.element_side(t, c, "Border"));
        }
        for class in ["ChartTitle", "AxisTitle", "Legend", "DataLabels", "DataLabel"] {
            on(class, "Interior", Get, |m, t, c| m.element_side(t, c, "Interior"));
        }
        on("ChartFormat", "TextFrame2", Get, |m, t, c| match Self::element_of(t) {
            Some(_) => m.element_side(t, c, "TextFrame2"),
            None => Err(refused(c)),
        });

        for class in TITLES {
            // `report.rs` has the caption of an axis.
            if class != "AxisTitle" {
                on(class, "Caption", Get, |m, t, c| m.invoke_named(t, "Text", Get, &c.args));
                on(class, "Caption", Put, |m, t, c| m.invoke_named(t, "Text", Put, &c.args));
            }
            on(class, "Characters", Get, |m, t, c| m.element_characters(t, c));
            on(class, "Delete", Method, |m, t, c| {
                no_args(c)?;
                m.delete_title(t, c)?;
                Ok(AutoValue::Bool(true))
            });
            for member in ["HorizontalAlignment", "VerticalAlignment"] {
                on(class, member, Get, |m, t, c| {
                    no_args(c)?;
                    let align = if c.member.name.starts_with('H') { m.title_lines(t, "algn")? } else { m.element_shown(t).map(|()| None)? };
                    Ok(AutoValue::I4(match align.as_deref() { Some("l") => -4131, Some("r") => -4152, Some("just") => -4130, Some("dist") => -4117, _ => -4108 }))
                });
                on(class, member, Put, |m, t, c| {
                    let align = match (geometry::integer(one(c)?)?, c.member.name.starts_with('H')) {
                        (-4108, _) | (_, false) => None,
                        (-4131 | 1, true) => Some("l"),
                        (-4152, true) => Some("r"),
                        (-4130, true) => Some("just"),
                        (-4117, true) => Some("dist"),
                        _ => return Err(method_failed(c)),
                    };
                    if c.member.name.starts_with('H') { m.put_title_lines(t, c, "algn", align) } else { m.element_shown(t).map(|()| AutoValue::Empty) }
                });
            }
            on(class, "ReadingOrder", Get, |m, t, c| {
                no_args(c)?;
                Ok(AutoValue::I4(match m.title_lines(t, "rtl")?.as_deref() { None => -5002, Some("1") => -5004, Some(_) => -5003 }))
            });
            on(class, "ReadingOrder", Put, |m, t, c| {
                let said = match geometry::integer(one(c)?)? {
                    -5002 => None,
                    -5003 => Some("0"),
                    -5004 => Some("1"),
                    _ => return Err(method_failed(c)),
                };
                m.put_title_lines(t, c, "rtl", said)
            });
        }
        for class in ["ChartTitle", "AxisTitle", "TickLabels"] {
            on(class, "Orientation", Get, Self::element_orientation);
            on(class, "Orientation", Put, Self::element_put_orientation);
        }
        for class in ["ChartTitle", "Legend"] {
            on(class, "IncludeInLayout", Get, |m, t, c| {
                no_args(c)?;
                let title = class_name(t) == "ChartTitle";
                m.element_shown(t)?;
                m.real_chart(t, |chart| AutoValue::Bool(!if title { chart.looks.title_over } else { chart.looks.legend_over }))
            });
            on(class, "IncludeInLayout", Put, |m, t, c| {
                let (over, title) = (!geometry::boolean(one(c)?)?, class_name(t) == "ChartTitle");
                m.element_shown(t)?;
                m.change_chart(t, c, |chart| {
                    *(if title { &mut chart.looks.title_over } else { &mut chart.looks.legend_over }) = over;
                    Ok(())
                })
            });
        }
        for class in ["ChartTitle", "Legend", "ChartArea", "PlotArea"] {
            on(class, "Name", Get, |m, t, c| {
                no_args(c)?;
                let name = match class_name(t) { "ChartTitle" => "Title", "Legend" => "Legend", "ChartArea" => "Chart", _ => "Plot" };
                if matches!(name, "Title" | "Legend") {
                    m.element_shown(t)?;
                }
                m.real_chart(t, |_| AutoValue::text(name))
            });
        }
        // The cell a title shows; else its text.
        for member in ["Formula", "FormulaLocal", "FormulaR1C1", "FormulaR1C1Local"] {
            for class in TITLES {
                on(class, member, Get, |m, t, c| m.title_formula(t, c));
                on(class, member, Put, |m, t, c| m.put_title_formula(t, c));
            }
        }

        for class in ["ChartTitle", "AxisTitle", "Legend", "TickLabels", "Axis", "Gridlines", "ChartArea", "PlotArea"] {
            on(class, "Select", Method, Self::element_select);
        }

        for member in ["Floor", "SideWall", "BackWall", "Walls"] {
            on("Chart", member, Get, Self::chart_walls);
        }
        // `chart_element_member` answers these.
        for class in ["Floor", "Walls"] {
            for (member, kind) in [("Name", Get), ("Select", Method), ("ClearFormats", Method), ("Thickness", Get), ("Thickness", Put), ("PictureType", Get), ("Border", Get), ("Interior", Get), ("Format", Get)] {
                on(class, member, kind, |m, t, c| m.chart_element_member(t, c).unwrap_or_else(|| Err(geometry::type_mismatch())));
            }
        }

        on("Legend", "LegendEntries", Method, |m, t, c| {
            if c.args.len() > 1 {
                return Err(geometry::bad_count());
            }
            m.element_shown(t)?;
            let entries = object("LegendEntries", t.key.clone());
            if c.arg(0).is_missing() { Ok(AutoValue::Object(entries)) } else { m.legend_entry(&entries, c.arg(0)) }
        });
        on("LegendEntries", "Count", Get, |m, t, c| {
            no_args(c)?;
            Ok(AutoValue::I4(m.legend_numbers(t)?.len() as i32))
        });
        for member in ["Item", "_Default"] {
            on("LegendEntries", member, Method, |m, t, c| m.legend_entry(t, one(c)?));
        }
        for class in ["Trendline", "ErrorBars"] {
            on(class, "ClearFormats", Method, |m, t, c| {
                no_args(c)?;
                let element = Self::element_of(t).ok_or_else(geometry::type_mismatch)?;
                m.element_shown(t)?;
                m.change_chart(t, c, |chart| change_paint(chart, element, |paint| *paint = ChartPaint::default()))?;
                Ok(AutoValue::Empty)
            });
        }
        on("LegendEntry", "Index", Get, |m, t, c| {
            no_args(c)?;
            let number = Self::entry_number(t)?;
            let place = m.legend_numbers(t)?.iter().position(|at| *at == number).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            Ok(AutoValue::I4(place as i32 + 1))
        });
        on("LegendEntry", "Delete", Method, |m, t, c| {
            no_args(c)?;
            let number = Self::entry_number(t)?;
            if !m.legend_numbers(t)?.contains(&number) {
                return Err(AutoError::excel(424, "Object required"));
            }
            m.change_chart(t, c, |chart| {
                chart.legend_hidden.insert(number);
                chart.element_text.remove(&format!("{LEGEND_ENTRY}{number}"));
                Ok(())
            })
        });
        on("LegendEntry", "Font", Get, |m, t, c| m.element_side(t, c, "Font"));
        on("LegendEntry", "Format", Get, |m, t, c| m.element_side(t, c, "ChartFormat"));
    }

    /// The element an object is, or belongs to.
    pub(super) fn element_of(target: &ObjectRef) -> Option<ChartElement> {
        let ObjectKey::Report { item, .. } = &target.key else { return None };
        Some(match item {
            ReportItem::ChartElement(_, element, _) => *element,
            ReportItem::ChartTitle(_) => ChartElement::Title,
            ReportItem::LegendEntry(_, number) => ChartElement::LegendEntry(*number),
            ReportItem::AxisTitle(_, kind) => ChartElement::AxisTitle(*kind),
            ReportItem::TickLabels(_, kind) => ChartElement::TickLabels(*kind),
            ReportItem::Axis(_, kind) => ChartElement::Axis(*kind),
            ReportItem::DataLabels(_, series) => ChartElement::Labels(*series),
            ReportItem::DataLabel(_, series, point) => ChartElement::Label(*series, *point),
            ReportItem::Trendline(_, series, place) => ChartElement::Trendline(*series, *place),
            ReportItem::ErrorBars(_, series) => ChartElement::ErrorBars(*series),
            ReportItem::ChartArea(_) | ReportItem::ChartPaint(_, Paint::Area, _) => ChartElement::Area,
            ReportItem::Chart(_) if class_name(target) == "Legend" => ChartElement::Legend,
            ReportItem::Chart(_) if class_name(target) == "DataTable" => ChartElement::Table,
            _ => return None,
        })
    }

    /// The object that a side of an element belongs to.
    pub(super) fn element_owner(part: &str, element: ChartElement, class: &str) -> (&'static str, ReportItem) {
        let part = part.to_owned();
        match element {
            ChartElement::Area => ("ChartArea", ReportItem::ChartArea(part)),
            ChartElement::Title => ("ChartTitle", ReportItem::ChartTitle(part)),
            ChartElement::Legend => ("Legend", ReportItem::Chart(part)),
            ChartElement::LegendEntry(number) => ("LegendEntry", ReportItem::LegendEntry(part, number)),
            ChartElement::Axis(kind) => ("Axis", ReportItem::Axis(part, kind)),
            ChartElement::Gridlines(kind, _) if class == "Gridlines" => ("Axis", ReportItem::Axis(part, kind)),
            ChartElement::Gridlines(..) => ("Gridlines", ReportItem::ChartElement(part, element, ElementFace::Itself)),
            ChartElement::TickLabels(kind) => ("TickLabels", ReportItem::TickLabels(part, kind)),
            ChartElement::AxisTitle(kind) => ("AxisTitle", ReportItem::AxisTitle(part, kind)),
            ChartElement::Labels(series) => ("DataLabels", ReportItem::DataLabels(part, series)),
            ChartElement::Label(series, point) => ("DataLabel", ReportItem::DataLabel(part, series, point)),
            ChartElement::Trendline(series, place) => ("Trendline", ReportItem::Trendline(part, series, place)),
            ChartElement::ErrorBars(series) => ("ErrorBars", ReportItem::ErrorBars(part, series)),
            ChartElement::LeaderLines(series) if class == "LeaderLines" => ("Series", ReportItem::Series(part, series)),
            ChartElement::LeaderLines(_) => ("LeaderLines", ReportItem::ChartElement(part, element, ElementFace::Itself)),
            ChartElement::Group(own, plot) if class == group_class(own) => ("ChartGroup", ReportItem::ChartGroup(part, plot)),
            ChartElement::Group(own, _) => (group_class(own), ReportItem::ChartElement(part, element, ElementFace::Itself)),
            ChartElement::Table => ("DataTable", ReportItem::Chart(part)),
            ChartElement::Wall(_) if matches!(class, "Walls" | "Floor") => ("Chart", ReportItem::Chart(part)),
            ChartElement::Wall(wall) => {
                (if wall == Wall::Floor { "Floor" } else { "Walls" }, ReportItem::ChartElement(part, element, ElementFace::Itself))
            }
        }
    }

    /// Fails where the element is not there any more.
    pub(super) fn element_shown(&self, target: &ObjectRef) -> Result<(), AutoError> {
        let Some(element) = Self::element_of(target) else { return Err(geometry::type_mismatch()) };
        let there = self.real_chart(target, |chart| match element {
            ChartElement::Title => Self::shows_title(chart),
            ChartElement::Legend => chart.legend.is_some(),
            ChartElement::LegendEntry(number) => chart.legend.is_some() && !chart.legend_hidden.contains(&number),
            ChartElement::Axis(kind) | ChartElement::TickLabels(kind) => axis_of(chart, kind).is_some(),
            ChartElement::AxisTitle(kind) => axis_of(chart, kind).is_some_and(|axis| axis.title.is_some()),
            ChartElement::Gridlines(kind, minor) => axis_of(chart, kind)
                .is_some_and(|axis| if minor { axis.minor_gridlines.is_some() } else { axis.major_gridlines.is_some() }),
            ChartElement::Area => true,
            ChartElement::Table => chart.data_table.is_some(),
            ChartElement::Group(..) => frame_of(chart, element).is_some(),
            ChartElement::Wall(_) => stands(chart),
            ChartElement::Labels(key) | ChartElement::Label(key, _) => Self::series_place(chart, key).is_ok(),
            ChartElement::Trendline(..) | ChartElement::ErrorBars(_) | ChartElement::LeaderLines(_) => series_line(chart, element).is_some(),
        })?;
        match element {
            _ if there => Ok(()),
            ChartElement::Title | ChartElement::AxisTitle(_) => Err(AutoError::excel(-2147024809, "This object has no title.")),
            ChartElement::Wall(_) => Err(AutoError::excel(1004, "Application-defined or object-defined error")),
            _ => Err(AutoError::excel(424, "Object required")),
        }
    }

    pub(super) fn element_face(&self, target: &ObjectRef, class: &'static str, face: ElementFace) -> Reply {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.element_shown(target)?;
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        Ok(report(workbook, sheet, class, ReportItem::ChartElement(part, element, face)))
    }

    fn element_side(&self, target: &ObjectRef, call: &Call<'_>, class: &'static str) -> Reply {
        no_args(call)?;
        self.element_face(target, class, ElementFace::Itself)
    }

    /// The gridlines of an axis, which must be there.
    pub(super) fn axis_gridlines(&self, target: &ObjectRef, call: &Call<'_>, minor: bool) -> Reply {
        no_args(call)?;
        let Some(ChartElement::Axis(kind)) = Self::element_of(target) else { return Err(geometry::type_mismatch()) };
        let shown = self.axis_read(target, &call.member.name, |axis| if minor { axis.minor_gridlines.is_some() } else { axis.major_gridlines.is_some() })?;
        if !shown {
            return Err(method_failed(call));
        }
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        Ok(report(workbook, sheet, "Gridlines", ReportItem::ChartElement(part, ChartElement::Gridlines(kind, minor), ElementFace::Itself)))
    }

    /// The members of the objects that are a side of an element. Their classes serve cells and shapes as well, whose
    /// members these come before.
    pub(super) fn chart_element_member(&self, target: &ObjectRef, call: &Call<'_>) -> Option<Reply> {
        let ObjectKey::Report { item: ReportItem::ChartElement(_, element, face), .. } = &target.key else { return None };
        let (member, kind) = (call.member.name.as_str(), call.member.invoke);
        if matches!(member, "Application" | "Creator" | "Parent") {
            return None;
        }
        let side = |class, face| no_args(call).and_then(|()| self.element_face(target, class, face));
        Some(match (class_name(target), member, kind) {
            ("Font" | "Font2", "Fill", Get) => side("FillFormat", ElementFace::Text),
            ("Font" | "Font2", _, Get) => self.element_font_get(target, call),
            ("Font" | "Font2", _, Put) => self.element_font_put(target, call),
            ("Characters", "Text" | "Caption", _) | ("TextRange2", "Text", _) | ("Characters", "Count", Get)
            | ("Characters", "Insert" | "Delete", Method) | ("TextRange2", "Length" | "Count", Get) | ("TextFrame2", "HasText", Get) => {
                self.element_text_member(target, call)
            }
            ("Characters", "Font", Get) => side("Font", *face),
            ("TextRange2", "InsertChartField", Method) => self.label_field(target, call),
            ("TextRange2", "Characters", _) => self.element_characters(target, call),
            ("TextRange2", "Font", Get) => side("Font2", ElementFace::Itself),
            ("TextFrame2", "TextRange", Get) => side("TextRange2", ElementFace::Itself),
            ("ChartFormat", "TextFrame2", Get)
                if !matches!(element, ChartElement::Axis(_) | ChartElement::Gridlines(..) | ChartElement::Trendline(..) | ChartElement::ErrorBars(_) | ChartElement::LeaderLines(_) | ChartElement::Group(..)) =>
            {
                side("TextFrame2", ElementFace::Itself)
            }
            ("ChartFormat", "Fill" | "Line", Get) if matches!(element, ChartElement::LegendEntry(_)) => Err(refused(call)),
            ("ChartFormat", "Fill", Get) => side("FillFormat", ElementFace::Fill),
            ("ChartFormat", "Line", Get) => side("LineFormat", ElementFace::Line),
            ("FillFormat" | "LineFormat", "ForeColor", Get) => side("ColorFormat", *face),
            ("ColorFormat", "RGB", _) => match face {
                ElementFace::Text => self.font_named(target, call, "Color"),
                ElementFace::Line => if kind == Put { self.chart_line_put(target, call) } else { self.chart_line_get(target, call) },
                _ => self.element_fill(target, call, "Color"),
            },
            ("ColorFormat", "TintAndShade" | "Brightness", Get) => no_args(call).map(|()| AutoValue::R4(0.)),
            ("ColorFormat", "TintAndShade" | "Brightness", Put) => match one(call).and_then(super::report_draw::number) {
                Ok(0.) => Ok(AutoValue::Empty),
                Ok(_) => Err(refused(call)),
                Err(error) => Err(error),
            },
            ("FillFormat", "Visible" | "Solid" | "Transparency", _) => self.element_fill(target, call, member),
            ("LineFormat", "Visible" | "Weight" | "DashStyle", Get) => self.chart_line_get(target, call),
            ("LineFormat", "Visible" | "Weight" | "DashStyle", Put) => self.chart_line_put(target, call),
            ("Interior", "Color" | "ColorIndex" | "Pattern", _) => self.element_fill(target, call, member),
            ("Border", "LineStyle" | "Weight" | "Color" | "ColorIndex", Get) => self.chart_border_get(target, call),
            ("Border", "LineStyle" | "Weight" | "Color" | "ColorIndex", Put) => self.chart_border_put(target, call),
            ("Walls" | "Floor", "Format", Get) => side("ChartFormat", ElementFace::Itself),
            ("Walls" | "Floor", "Border", Get) => side("Border", ElementFace::Itself),
            ("Walls" | "Floor", "Interior", Get) => side("Interior", ElementFace::Itself),
            ("Walls" | "Floor", _, _) => self.wall_member(target, call),
            ("DropLines" | "HiLoLines" | "SeriesLines" | "UpBars" | "DownBars" | "Gridlines" | "LeaderLines", "Format", Get) => side("ChartFormat", ElementFace::Itself),
            ("DropLines" | "HiLoLines" | "SeriesLines" | "UpBars" | "DownBars" | "Gridlines" | "LeaderLines", "Border", Get) => side("Border", ElementFace::Itself),
            ("UpBars" | "DownBars", "Interior", Get) => side("Interior", ElementFace::Itself),
            ("DropLines" | "HiLoLines" | "SeriesLines" | "UpBars" | "DownBars", "Name", Get) => {
                let ChartElement::Group(own, plot) = *element else { return Some(Err(geometry::type_mismatch())) };
                no_args(call).and_then(|()| self.element_shown(target)).map(|()| AutoValue::text(&format!("{} {}", group_name(own), plot + 1)))
            }
            ("DropLines" | "HiLoLines", "Select", Method) => self.element_select(target, call).map(|_| AutoValue::Empty),
            ("UpBars" | "DownBars" | "SeriesLines", "Select", Method) => self.element_select(target, call),
            ("DropLines", "Delete", Method) => self.delete_group_lines(target, call, "HasDropLines"),
            ("SeriesLines", "Delete", Method) => self.delete_group_lines(target, call, "HasSeriesLines"),
            ("HiLoLines", "Delete", Method) => self.delete_group_lines(target, call, "HasHiLoLines"),
            ("UpBars" | "DownBars", "Delete", Method) => self.delete_group_lines(target, call, "HasUpDownBars"),
            // The value axis is the first one, and the minor gridlines come after the major ones of both (Excel 16.0.20729).
            ("Gridlines", "Name", Get) => {
                let ChartElement::Gridlines(axis, minor) = *element else { return Some(Err(geometry::type_mismatch())) };
                if axis > 2 {
                    return Some(Err(refused(call)));
                }
                let number = 3 - axis + if minor { 2 } else { 0 };
                no_args(call).and_then(|()| self.element_shown(target)).map(|()| AutoValue::text(&format!("Gridline {number}")))
            }
            ("Gridlines", "Select", Method) => self.element_select(target, call),
            ("LeaderLines", "Delete", Method) => {
                let ChartElement::LeaderLines(key) = *element else { return Some(Err(geometry::type_mismatch())) };
                self.delete_leader_lines(target, call, key)
            }
            ("Gridlines", "Delete", Method) => {
                let ChartElement::Gridlines(axis, minor) = *element else { return Some(Err(geometry::type_mismatch())) };
                no_args(call).and_then(|()| self.element_shown(target)).and_then(|()| {
                    self.change_chart(target, call, |chart| {
                        let axis = super::chart_axes::axis_mut(chart, axis).ok_or_else(geometry::type_mismatch)?;
                        if minor { axis.minor_gridlines = None } else { (axis.major_gridlines, axis.major_gridline_color) = (None, None) }
                        Ok(())
                    })
                }).map(|_| AutoValue::Bool(true))
            }
            _ => Err(refused(call)),
        })
    }

    // --- texts -------------------------------------------------------------------------------------

    /// The object with the text of a side of a title.
    fn titled(&self, target: &ObjectRef) -> Result<ObjectRef, AutoError> {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        if !matches!(element, ChartElement::Title | ChartElement::AxisTitle(_) | ChartElement::Label(..)) {
            return Err(AutoError::not_modelled("The characters of labels in a chart", OWNER));
        }
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let (class, item) = Self::element_owner(&part, element, "");
        Ok(object(class, ObjectKey::Report { workbook, sheet, item }))
    }

    fn title_text(&self, target: &ObjectRef) -> Result<String, AutoError> {
        text_arg(&self.invoke_named(&self.titled(target)?, "Text", Get, &[])?)
    }

    /// `Characters(Start, Length)` of a title: the whole text, or a part of it.
    pub(super) fn element_characters(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if call.args.len() > 2 {
            return Err(geometry::bad_count());
        }
        let length = self.title_text(target)?.encode_utf16().count() as i64;
        let start = if call.arg(0).is_missing() { 1 } else { geometry::integer(call.arg(0))? };
        let count = if call.arg(1).is_missing() { length } else { geometry::integer(call.arg(1))? };
        let class = if class_name(target) == "TextRange2" { "TextRange2" } else { "Characters" };
        if start <= 1 && count >= length {
            return self.element_face(target, class, if class == "Characters" { ElementFace::Part(0, u32::MAX) } else { ElementFace::Itself });
        }
        if class == "TextRange2" {
            return Err(AutoError::not_modelled(format!("{} of a part of the text", call.label()), OWNER));
        }
        let start = (start.max(1) - 1).min(length);
        self.element_face(target, class, ElementFace::Part(start as u32, count.clamp(0, length - start) as u32))
    }

    fn element_text_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if let ObjectKey::Report { item: ReportItem::ChartElement(_, _, ElementFace::Part(start, count)), .. } = &target.key {
            let text: Vec<u16> = self.title_text(target)?.encode_utf16().collect();
            let start = (*start as usize).min(text.len());
            let end = start.saturating_add(*count as usize).min(text.len());
            let new = match (call.member.name.as_str(), call.member.invoke) {
                ("Text" | "Caption", Get) => return Ok(AutoValue::text(&String::from_utf16_lossy(&text[start..end]))),
                ("Count", _) => return Ok(AutoValue::I4((end - start) as i32)),
                ("Delete", Method) => String::new(),
                _ => text_arg(one(call)?)?,
            };
            let whole = String::from_utf16_lossy(&text[..start]) + &new + &String::from_utf16_lossy(&text[end..]);
            return self.invoke_named(&self.titled(target)?, "Text", Put, &[AutoValue::text(&whole)]);
        }
        match (call.member.name.as_str(), call.member.invoke) {
            ("Text" | "Caption", Get) => Ok(AutoValue::text(&self.title_text(target)?)),
            ("Text" | "Caption", Put) | ("Insert", Method) => self.invoke_named(&self.titled(target)?, "Text", Put, std::slice::from_ref(one(call)?)),
            ("Delete", Method) => {
                no_args(call)?;
                self.delete_title(&self.titled(target)?, call)
            }
            ("HasText", Get) => Ok(tri(!self.title_text(target)?.is_empty())),
            ("Count", Get) if class_name(target) == "TextRange2" => self.title_text(target).map(|_| AutoValue::I4(1)),
            _ => Ok(AutoValue::I4(self.title_text(target)?.encode_utf16().count() as i32)),
        }
    }

    fn delete_title(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.element_shown(target)?;
        if class_name(target) == "DataLabel" {
            return self.invoke_named(target, "Text", Put, &[AutoValue::text("")]);
        }
        let Some(ChartElement::AxisTitle(kind)) = Self::element_of(target) else {
            let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
            let chart = object("Chart", ObjectKey::Report { workbook, sheet, item: ReportItem::Chart(part) });
            return self.invoke_named(&chart, "HasTitle", Put, &[AutoValue::Bool(false)]);
        };
        let _ = call;
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let axis = object("Axis", ObjectKey::Report { workbook, sheet, item: ReportItem::Axis(part, kind) });
        self.invoke_named(&axis, "HasTitle", Put, &[AutoValue::Bool(false)])
    }

    /// `ChartTitle.Formula`: the reference of a title that shows a cell, in the notation the member names, else the text.
    fn title_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let text = self.title_text(target)?;
        let formula = match Self::element_of(target) {
            Some(ChartElement::Title) => self.real_chart(target, |chart| chart.title_formula.clone())?,
            Some(ChartElement::AxisTitle(kind)) => self.real_chart(target, |chart| axis_of(chart, kind)?.title_formula.clone())?,
            _ => None,
        };
        // A formula that says nothing leaves an empty title (`link_title`).
        let Some(formula) = formula else { return Ok(AutoValue::text(if text.is_empty() { "=" } else { &text })) };
        if call.member.name.contains("R1C1") {
            return self.reference_in_r1c1(&format!("={formula}")).map(|text| AutoValue::text(&text));
        }
        Ok(AutoValue::text(&format!("={formula}")))
    }

    /// A reference in the other notation, by way of `ConvertFormula`.
    fn reference_in_r1c1(&self, formula: &str) -> Result<String, AutoError> {
        let args = [AutoValue::text(formula), AutoValue::I4(1), AutoValue::I4(-4150)];
        text_arg(&self.invoke_named(&self.application(), "ConvertFormula", Method, &args)?)
    }

    /// A reference to cells as a chart takes it: Excel's recorded macros write `='Data'!R2C1:R9C1`.
    pub(super) fn reference_in_a1(&self, formula: &str) -> Result<String, AutoError> {
        let numbered = |cells: &str| {
            let digits = |text: &str| text.chars().take_while(char::is_ascii_digit).count();
            let Some(row) = cells.strip_prefix(['R', 'r']) else { return false };
            let column = &row[digits(row)..];
            digits(row) > 0 && column.strip_prefix(['C', 'c']).is_some_and(|column| digits(column) > 0)
        };
        if !formula.rsplit_once('!').is_some_and(|(_, cells)| numbered(cells)) {
            return Ok(formula.to_owned());
        }
        let args = [AutoValue::text(formula), AutoValue::I4(-4150), AutoValue::I4(1), AutoValue::I4(1)];
        text_arg(&self.invoke_named(&self.application(), "ConvertFormula", Method, &args)?)
    }

    fn put_title_formula(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.element_shown(target)?;
        let text = text_arg(one(call)?)?;
        match text.strip_prefix('=') {
            Some(_) => self.link_title(target, call, &text)?,
            None => return self.invoke_named(&self.titled(target)?, "Text", Put, &[AutoValue::text(&text)]),
        }
        Ok(AutoValue::Empty)
    }

    /// The cells that an object's text names. Sheets and names are those of its own workbook, whichever workbook is
    /// active (Excel 16.0.20729); an address without a sheet is on `sheet`.
    pub(super) fn own_cells(&self, text: &str, sheet: Option<calc_value::SheetId>) -> Reply {
        if self.book_named_in(text).is_some() {
            return self.invoke_named(&self.application(), "Range", Get, &[AutoValue::text(text)]);
        }
        self.with_target(&self.application(), |access, meta| {
            let cells = self.range_argument(access, meta, &AutoValue::text(text), sheet)?;
            self.acquire(access, &cells, super::RangeAxis::Cells)
        })
    }

    /// The cell of `=Sheet!A1`, or of the same in R1C1 notation, which Excel's own macros write: as `Sheet!$A$1`, and the
    /// text it shows.
    pub(super) fn linked_cell(&self, formula: &str) -> Result<(String, String), AutoError> {
        let bad = || AutoError::excel(1004, "Application-defined or object-defined error");
        let read = |formula: &str| self.own_cells(formula.trim_start_matches('='), None);
        let cell = match read(formula) {
            Ok(cell) => cell,
            Err(_) => {
                let args = [AutoValue::text(formula), AutoValue::I4(-4150), AutoValue::I4(1), AutoValue::I4(1)];
                let converted = text_arg(&self.invoke_named(&self.application(), "ConvertFormula", Method, &args).map_err(|_| bad())?).map_err(|_| bad())?;
                read(&converted).map_err(|_| bad())?
            }
        };
        let AutoValue::Object(cell) = cell else { return Err(bad()) };
        let sheet = self.invoke_named(&cell, "Worksheet", Get, &[])?;
        let AutoValue::Object(sheet) = sheet else { return Err(bad()) };
        let name = text_arg(&self.invoke_named(&sheet, "Name", Get, &[])?)?;
        let address = text_arg(&self.invoke_named(&cell, "Address", Get, &[])?)?;
        if address.contains([':', ',']) {
            return Err(bad());
        }
        let shown = text_arg(&self.invoke_named(&cell, "Text", Get, &[])?)?;
        let plain = name.chars().enumerate().all(|(at, c)| c.is_alphanumeric() && !(at == 0 && c.is_ascii_digit()) || c == '_');
        let formula = if plain { format!("{name}!{address}") } else { format!("'{}'!{address}", name.replace('\'', "''")) };
        Ok((formula, shown))
    }

    /// Lets the title show the cell of `formula`.
    pub(super) fn link_title(&self, target: &ObjectRef, call: &Call<'_>, formula: &str) -> Result<(), AutoError> {
        let bad = || AutoError::excel(1004, "Application-defined or object-defined error");
        let (formula, shown) = self.linked_cell(formula)?;
        let element = Self::element_of(target);
        self.change_chart(target, call, |chart| {
            if let Some(ChartElement::AxisTitle(kind)) = element {
                let axis = super::chart_axes::axis_mut(chart, kind).ok_or_else(bad)?;
                (axis.title, axis.title_formula) = (Some(shown.clone()), Some(formula.clone()));
                return Ok(());
            }
            chart.title = Some(shown.clone());
            chart.title_formula = Some(formula.clone());
            chart.auto_title_deleted = false;
            Ok(())
        })?;
        Ok(())
    }

    /// How the text of an element shows now.
    fn shown_font(&self, target: &ObjectRef) -> Result<Shown, AutoError> {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.element_shown(target)?;
        let part = Self::chart_token(target)?;
        let (key, labels, bold_title, told_automatic) = self.real_chart(target, |chart| {
            let labels = match element {
                ChartElement::Labels(series) => Self::series_place(chart, series).ok()
                    .and_then(|place| chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?.labels.as_ref().map(|labels| labels.text.clone())),
                ChartElement::Label(series, point) => Self::series_place(chart, series).ok()
                    .and_then(|place| chart.plots.iter().flat_map(|plot| &plot.series).nth(place)?.labels.as_ref())
                    .map(|labels| labels.points.iter().find(|(at, _)| *at == point).map_or(&labels.text, |(_, own)| &own.text).clone()),
                ChartElement::Table => chart.data_table.as_ref().map(|table| table.text.clone()),
                _ => None,
            };
            let key = text_key(chart, element);
            let told_automatic = matches!(element, ChartElement::LegendEntry(_))
                && key.as_ref().and_then(|key| chart.element_text.get(key)?.color.as_deref()) == Some(AUTOMATIC_ENTRY);
            (key, labels, chart.looks.title_bold, told_automatic)
        })?;
        self.read_host(target, |session, sheet, _| {
            let view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            let mut own = labels.clone().or_else(|| view.element_text.get(key.as_ref()?).cloned()).unwrap_or_default();
            if let (ChartElement::LegendEntry(_), Some(all)) = (element, view.element_text.get("legend")) {
                // What an entry leaves out is as in the rest of the legend.
                own = calc_doc_model::ChartTextStyle {
                    family: own.family.or_else(|| all.family.clone()),
                    size: own.size.or(all.size),
                    bold: own.bold.or(all.bold),
                    italic: own.italic.or(all.italic),
                    color: own.color.or_else(|| all.color.clone()),
                };
            }
            let title = (element == ChartElement::Title).then_some(bold_title);
            let font = crate::chart_design::shown_font(session.host(), &view.text_style, &own, title, matches!(element, ChartElement::AxisTitle(_)));
            let theme = session.host().theme_colours();
            Ok(Shown {
                size: font.size,
                bold: font.bold,
                states_bold: font.states_bold,
                italic: font.italic,
                family: font.family,
                color: font.color.as_ref().and_then(|color| crate::shape_colour::resolve(&super::chart_fills::colour_of(color), theme))
                    .and_then(|color| super::chart_format::bgr(&format!("{:06X}", color.rgb))).unwrap_or(0),
                colored: font.color.is_some(),
                automatic: told_automatic,
            })
        })
    }

    fn element_font_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let two = class_name(target) == "Font2";
        let font = self.shown_font(target)?;
        let points = f64::from(font.size) / 100.;
        Ok(match call.member.name.as_str() {
            "Size" if two => AutoValue::R4(points as f32),
            "Size" => AutoValue::R8(points),
            // Office's font knows only what is said (Excel 16.0.20729).
            "Bold" if two => tri(font.bold && font.states_bold),
            "Bold" => AutoValue::Bool(font.bold),
            "Italic" if two => tri(font.italic),
            "Italic" => AutoValue::Bool(font.italic),
            "Name" => AutoValue::text(&font.family),
            "Color" => AutoValue::I4(font.color),
            "ColorIndex" if !font.colored || font.automatic => AutoValue::I4(AUTOMATIC),
            "ColorIndex" => {
                let bgr = font.color as u32;
                AutoValue::I4(super::chart_format::palette_index(&format!("{:02X}{:02X}{:02X}", bgr & 0xFF, (bgr >> 8) & 0xFF, bgr >> 16))?)
            }
            "Underline" => AutoValue::I4(-4142),
            "UnderlineStyle" => AutoValue::I4(0),
            "Strikethrough" | "Superscript" | "Subscript" | "Shadow" | "OutlineFont" if !two => AutoValue::Bool(false),
            "FontStyle" => AutoValue::text(match (font.bold, font.italic) {
                (true, true) => "Bold Italic",
                (true, false) => "Bold",
                (false, true) => "Italic",
                _ => "Regular",
            }),
            _ => return Err(refused(call)),
        })
    }

    fn element_font_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        self.font_named(target, call, &call.member.name)
    }

    /// Reads or puts the font's `member`.
    fn font_named(&self, target: &ObjectRef, call: &Call<'_>, member: &str) -> Reply {
        if call.member.invoke == Get {
            no_args(call)?;
            return Ok(AutoValue::I4(self.shown_font(target)?.color));
        }
        let value = one(call)?;
        // The looks of a part of the text can be those of the whole only.
        if matches!(target.key, ObjectKey::Report { item: ReportItem::ChartElement(_, _, ElementFace::Part(_, count)), .. } if count != u32::MAX) {
            let held = self.invoke_named(target, member, Get, &[])?;
            let same = match (&held, value) {
                (AutoValue::Bool(held), new) => matches!(new, AutoValue::Bool(new) if new == held),
                (AutoValue::Text(_), AutoValue::Text(_)) => text_arg(&held)? == text_arg(value)?,
                (held, new) => matches!((super::report_draw::number(held), super::report_draw::number(new)), (Ok(held), Ok(new)) if held == new),
            };
            // A title that is bold by itself is so no more in the rest of its text once a part says how it looks.
            let same = same && (!matches!(member, "Bold" | "FontStyle") || self.shown_font(target)?.states_bold);
            return if same { Ok(AutoValue::Empty) } else { Err(AutoError::not_modelled(format!("{} of a part of the text", call.label()), OWNER)) };
        }
        let on = || match value {
            AutoValue::Bool(on) => Ok(*on),
            other => geometry::integer(other).map(|on| on != 0),
        };
        let mut change = crate::FontChange::default();
        match member {
            "Size" => {
                let points = super::report_draw::number(value)?;
                if !(1.0..=409.0).contains(&points) {
                    return Err(failed(call, "Font"));
                }
                change.size = Some((points * 100.).round() as u32);
            }
            "Bold" => change.bold = Some(on()?),
            "Italic" => change.italic = Some(on()?),
            "Name" => change.family = Some(text_arg(value)?).filter(|name| !name.is_empty()),
            "FontStyle" => {
                let style = text_arg(value)?.to_ascii_lowercase();
                (change.bold, change.italic) = (Some(style.contains("bold")), Some(style.contains("italic")));
            }
            "Color" => change.color = Some(Some(color_text(value)?)),
            "ColorIndex" => match geometry::integer(value)? {
                -4105 if matches!(Self::element_of(target), Some(ChartElement::LegendEntry(_))) => change.color = Some(Some(AUTOMATIC_ENTRY.into())),
                -4105 => change.color = Some(Some("000000".into())),
                index => change.color = Some(Some(palette_color(index).ok_or_else(|| failed(call, "Font"))?)),
            },
            "Underline" | "UnderlineStyle" | "Strikethrough" | "Superscript" | "Subscript" | "Shadow" | "OutlineFont" => {
                let none = matches!(value, AutoValue::Bool(false)) || matches!(geometry::integer(value), Ok(0 | -4142));
                return if none { self.element_shown(target).map(|()| AutoValue::Empty) } else { Err(refused(call)) };
            }
            _ => return Err(refused(call)),
        }
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.element_shown(target)?;
        if let ChartElement::Label(..) = element {
            let (class, item) = Self::element_owner(&Self::chart_token(target)?, element, "");
            let (workbook, sheet, _) = Self::report_key(target)?;
            return self.labels_edit(&object(class, ObjectKey::Report { workbook, sheet, item }), call, |labels| change.put(&mut labels.text));
        }
        self.change_chart(target, call, |chart| {
            match element {
                ChartElement::Area => change.put_all(chart),
                ChartElement::Labels(series) => {
                    let labels = super::chart_groups::series_mut(chart, series)?.labels.as_mut().ok_or_else(|| AutoError::excel(424, "Object required"))?;
                    change.put_labels(labels);
                }
                ChartElement::Table => change.put(&mut chart.data_table.as_mut().ok_or_else(|| AutoError::excel(424, "Object required"))?.text),
                _ => {
                    let key = text_key(chart, element).ok_or_else(geometry::type_mismatch)?;
                    if chart.element_text_complex.contains(&key) {
                        return Err(AutoError::not_modelled(format!("{} of a text in several looks", call.label()), OWNER));
                    }
                    change.put(chart.element_text.entry(key).or_default());
                    // What the legend is told, its entries with a font of their own take too (Excel 16.0.20729).
                    if element == ChartElement::Legend {
                        chart.element_text.iter_mut().filter(|(key, _)| key.starts_with(LEGEND_ENTRY)).for_each(|(_, own)| change.put(own));
                    }
                }
            }
            Ok(())
        })
    }

    /// `Orientation`: an angle between -90 and 90 degrees, upwards, or one of `XlOrientation`.
    fn element_orientation(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        self.element_shown(target)?;
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.real_chart(target, |chart| {
            let turn = text_key(chart, element).and_then(|key| chart.element_turn.get(&key).copied());
            AutoValue::I4(match turn {
                Some(0) => -4128,
                Some(-5_400_000) => -4171,
                Some(5_400_000) => -4170,
                Some(turn) => -(f64::from(turn) / 60_000.).round() as i32,
                None => match element {
                    ChartElement::TickLabels(_) => -4105,
                    ChartElement::AxisTitle(kind) if axis_of(chart, kind).is_some_and(|axis| matches!(axis.position.as_deref(), Some("l" | "r"))) => -4171,
                    _ => -4128,
                },
            })
        })
    }

    /// How the lines of a title stand (`algn`), or which way they run (`rtl`), as the file says it.
    fn title_lines(&self, target: &ObjectRef, name: &str) -> Result<Option<String>, AutoError> {
        self.element_shown(target)?;
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.real_chart(target, |chart| chart.settings.get(&format!("{}/{name}", text_key(chart, element)?)).cloned())
    }

    fn put_title_lines(&self, target: &ObjectRef, call: &Call<'_>, name: &str, value: Option<&str>) -> Reply {
        self.element_shown(target)?;
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.change_chart(target, call, |chart| {
            let key = format!("{}/{name}", text_key(chart, element).ok_or_else(geometry::type_mismatch)?);
            match value {
                Some(value) => _ = chart.settings.insert(key, value.to_owned()),
                None => _ = chart.settings.remove(&key),
            }
            Ok(())
        })
    }

    fn element_put_orientation(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        let turn = match geometry::integer(one(call)?)? {
            -4128 => Some(0),
            -4171 => Some(-5_400_000),
            -4170 => Some(5_400_000),
            -4105 if matches!(element, ChartElement::TickLabels(_)) => None,
            -4166 => return Err(AutoError::not_modelled(format!("{} = xlVertical", call.label()), OWNER)),
            degrees @ -90..=90 => Some(degrees as i32 * -60_000),
            _ => return Err(method_failed(call)),
        };
        self.element_shown(target)?;
        self.change_chart(target, call, |chart| {
            let key = text_key(chart, element).ok_or_else(geometry::type_mismatch)?;
            match turn.filter(|turn| !(element == ChartElement::Title && *turn == 0)) {
                Some(turn) => chart.element_turn.insert(key, turn),
                None => chart.element_turn.remove(&key),
            };
            Ok(())
        })
    }

    /// `Chart.Floor`, `Walls`, `SideWall` and `BackWall`. A flat chart gives them too, and their members then fail.
    fn chart_walls(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let wall = match call.member.name.as_str() {
            "Floor" => Wall::Floor,
            "SideWall" => Wall::Side,
            "BackWall" => Wall::Back,
            _ => Wall::Both,
        };
        self.real_chart(target, |_| ())?;
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let class = if wall == Wall::Floor { "Floor" } else { "Walls" };
        Ok(report(workbook, sheet, class, ReportItem::ChartElement(part, ChartElement::Wall(wall), ElementFace::Itself)))
    }

    fn wall_member(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let ObjectKey::Report { item: ReportItem::ChartElement(_, ChartElement::Wall(wall), _), .. } = &target.key else {
            return Err(geometry::type_mismatch());
        };
        self.element_shown(target)?;
        let keys = walls(*wall);
        match (call.member.name.as_str(), call.member.invoke) {
            ("Name", Get) => no_args(call).map(|()| AutoValue::text(match wall {
                Wall::Floor => "Floor",
                Wall::Side => "Side Wall",
                Wall::Back => "Back Wall",
                Wall::Both => "Walls",
            })),
            ("Select", Method) => self.element_select(target, call),
            // A picture on it is stretched.
            ("PictureType", Get) => no_args(call).map(|()| if *wall == Wall::Floor { AutoValue::R8(1.) } else { AutoValue::I4(1) }),
            ("ClearFormats", Method) => {
                no_args(call)?;
                self.change_chart(target, call, |chart| {
                    keys.iter().for_each(|key| drop(chart.element_paint.remove(*key)));
                    Ok(())
                })?;
                Ok(AutoValue::Bool(true))
            }
            ("Thickness", Get) => {
                no_args(call)?;
                let held = self.real_chart(target, |chart| keys.last().and_then(|key| chart.settings.get(&format!("{key}/thickness")).cloned()))?;
                Ok(AutoValue::I4(held.and_then(|held| held.trim_end_matches('%').parse().ok()).unwrap_or(0)))
            }
            ("Thickness", Put) => {
                let thickness = geometry::integer(one(call)?)?;
                if !(0..=100).contains(&thickness) {
                    return Err(failed(call, class_name(target)));
                }
                self.change_chart(target, call, |chart| {
                    keys.iter().for_each(|key| drop(chart.settings.insert(format!("{key}/thickness"), thickness.to_string())));
                    Ok(())
                })
            }
            _ => Err(refused(call)),
        }
    }

    // --- fills and lines ---------------------------------------------------------------------------

    /// Whether something states the outline of an element, or the line of an axis or of gridlines.
    pub(super) fn line_stated(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.real_chart(target, |chart| {
            let says = |paint: &ChartPaint| paint.no_line || paint.line.is_some() || paint.dash.is_some() || paint.width.is_some();
            match element {
                ChartElement::Axis(kind) => axis_of(chart, kind).is_some_and(|axis| axis.line_hidden || axis.line_color.is_some() || says(&axis.paint)),
                ChartElement::Gridlines(kind, minor) => axis_of(chart, kind).is_some_and(|axis| {
                    !minor && axis.major_gridline_color.is_some() || if minor { &axis.minor_gridlines } else { &axis.major_gridlines }.as_ref().is_some_and(says)
                }),
                ChartElement::Trendline(..) | ChartElement::ErrorBars(_) | ChartElement::LeaderLines(_) => series_line(chart, element).is_some_and(says),
                _ => frame_of(chart, element).is_some_and(says),
            }
        })
    }

    /// What an outline answers that nothing states (Excel 16.0.20729): the line of an axis or of gridlines is there, in
    /// gray in a chart a macro made; that of a title or a legend has no width and no color.
    pub(super) fn unstated_line(&self, target: &ObjectRef, member: &str) -> Result<Option<AutoValue>, AutoError> {
        let Some(element) = Self::element_of(target) else { return Ok(None) };
        if Self::chart_paint_of(target).is_some() || self.line_stated(target)? {
            return Ok(None);
        }
        self.element_shown(target)?;
        let line = matches!(element, ChartElement::Axis(_) | ChartElement::Gridlines(..) | ChartElement::Trendline(..) | ChartElement::ErrorBars(_) | ChartElement::LeaderLines(_) | ChartElement::Group(..) | ChartElement::Table);
        Ok(match member {
            "LineStyle" | "ColorIndex" => Some(AutoValue::I4(AUTOMATIC)),
            "Color" | "RGB" if matches!(element, ChartElement::LeaderLines(_) | ChartElement::Group(..)) => Some(AutoValue::I4(0)),
            "Color" | "RGB" if matches!(element, ChartElement::Trendline(..) | ChartElement::ErrorBars(_)) => {
                self.real_chart(target, |chart| chart.made)?.then_some(AutoValue::I4(0))
            }
            "Color" | "RGB" if line => self.real_chart(target, |chart| chart.made)?.then_some(AutoValue::I4(0x89_89_89)),
            "Color" => Some(AutoValue::I4(NO_COLOR)),
            "Weight" if class_name(target) == "Border" => Some(AutoValue::I4(2)),
            "Weight" if !line => Some(AutoValue::R4(i32::MIN as f32)),
            "Visible" => Some(tri(true)),
            _ => None,
        })
    }

    /// The outline of an element, or the line of an axis, as it shows.
    pub(super) fn element_border(&self, target: &ObjectRef) -> Result<ChartBorder, AutoError> {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.element_shown(target)?;
        let part = Self::chart_token(target)?;
        if matches!(element, ChartElement::Labels(_) | ChartElement::Label(..) | ChartElement::Table | ChartElement::Wall(_) | ChartElement::Group(..)) {
            let paint = self.real_chart(target, |chart| frame_of(chart, element).cloned())?.unwrap_or_default();
            let color = paint.line.as_deref().filter(|_| !paint.no_line).map(|token| self.chart_shows(target, token)).transpose()?.flatten();
            if matches!(element, ChartElement::Wall(_) | ChartElement::Group(..) | ChartElement::Table) && color.is_none() {
                // An outline that states no color has the automatic one.
                return Ok(ChartBorder { none: paint.no_line, color: None, dash: paint.dash, width: paint.width });
            }
            return Ok(ChartBorder {
                none: color.is_none(),
                color: color.map(|bgr| format!("{:02X}{:02X}{:02X}", bgr & 0xFF, (bgr >> 8) & 0xFF, (bgr >> 16) & 0xFF)),
                dash: paint.dash.filter(|_| color.is_some()),
                width: paint.width.filter(|_| color.is_some()),
            });
        }
        if let ChartElement::Trendline(series, _) | ChartElement::ErrorBars(series) | ChartElement::LeaderLines(series) = element {
            let paint = self.real_chart(target, |chart| series_line(chart, element).cloned())?.unwrap_or_default();
            let place = self.real_chart(target, |chart| Self::series_place(chart, series))??;
            return self.read_host(target, |session, sheet, _| {
                let view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(|| AutoError::excel(424, "Object required"))?;
                let series = view.plots.iter().flat_map(|plot| &plot.series).nth(place);
                let color = match element {
                    ChartElement::Trendline(_, at) => series.and_then(|series| series.trendlines.get(at as usize)).map(|(_, color)| color.clone()),
                    _ => paint.line.clone().filter(|_| rgb(&paint.line)),
                };
                let color = Some(color.unwrap_or_else(|| "000000".into())).filter(|_| !paint.no_line);
                Ok(ChartBorder { none: paint.no_line, color, dash: paint.dash.clone(), width: paint.width })
            });
        }
        let (key, axis) = self.real_chart(target, |chart| {
            let axis = match element {
                ChartElement::Axis(kind) | ChartElement::Gridlines(kind, _) => axis_of(chart, kind).map(|axis| axis.id),
                _ => None,
            };
            (text_key(chart, element), axis)
        })?;
        self.read_host(target, |session, sheet, _| {
            let view = session.host().chart_view_by_part(sheet, &part, true).ok_or_else(|| AutoError::excel(424, "Object required"))?;
            let axis = view.axes.iter().find(|one| Some(one.id) == axis);
            let of = |paint: &ChartPaint, color: Option<&String>| ChartBorder {
                none: paint.no_line,
                color: color.cloned().or_else(|| paint.line.clone()).filter(|_| !paint.no_line),
                dash: paint.dash.clone(),
                width: paint.width,
            };
            Ok(match (element, axis) {
                (ChartElement::Axis(_), Some(axis)) => {
                    let mut line = of(&axis.paint, axis.line_color.as_ref());
                    line.none |= axis.line_hidden;
                    line.color.get_or_insert_with(|| view.defaults.axis.trim_start_matches('#').to_owned());
                    line
                }
                (ChartElement::Gridlines(_, minor), Some(axis)) => {
                    let lines = if minor { axis.minor_gridlines.clone() } else { axis.major_gridlines.clone() }.unwrap_or_default();
                    let mut line = of(&lines, axis.major_gridline_color.as_ref().filter(|_| !minor));
                    let default = if minor { &view.defaults.minor_grid } else { &view.defaults.grid };
                    line.color.get_or_insert_with(|| default.trim_start_matches('#').to_owned());
                    line
                }
                // A title and a legend have no outline of their own.
                _ => match key.as_ref().and_then(|key| view.element_paint.get(key)).filter(|paint| paint.line.is_some() && !paint.no_line) {
                    Some(paint) => ChartBorder {
                        none: false,
                        color: paint.line.clone(),
                        dash: paint.dash.clone(),
                        width: paint.width.map(|pixels| (pixels * 9525.).round() as u32),
                    },
                    None => ChartBorder { none: true, ..ChartBorder::default() },
                },
            })
        })
    }

    pub(super) fn put_element_border(&self, target: &ObjectRef, call: &Call<'_>, border: ChartBorder) -> Reply {
        let element = Self::element_of(target).ok_or_else(geometry::type_mismatch)?;
        self.element_shown(target)?;
        let put = |paint: &mut ChartPaint| {
            if matches!(element, ChartElement::Group(..)) {
                // What is not said is not stated, but a line that comes back is black. The width of a line outlives it.
                let color = border.color.clone().or_else(|| (paint.no_line && !border.none).then(|| "000000".into()));
                paint.line = color.filter(|_| !border.none);
                paint.no_line = border.none;
                let changed = (paint.width != border.width, paint.dash != border.dash);
                (paint.width, paint.dash) = (border.width, border.dash.clone().filter(|_| !border.none));
                if class_name(target) == "Border" {
                    if changed.0 && border.width == Some(19_050) {
                        paint.width = Some(25_400);
                    }
                    if changed.1 && paint.dash.as_deref() == Some("dash") {
                        paint.dash = Some("lgDash".into());
                    }
                }
                return;
            }
            paint.no_line = border.none;
            paint.line = if border.none { None } else { border.color.clone().or_else(|| (!matches!(element, ChartElement::Wall(_))).then(|| "000000".into())) };
            // A new line is three quarters of a point wide.
            paint.width = border.width.or((!border.none).then_some(9525));
            paint.dash.clone_from(&border.dash);
            if matches!(element, ChartElement::LeaderLines(_)) && class_name(target) == "Border" {
                // A medium line is two points wide here, dashes are long, and a color alone states no width.
                paint.width = border.width.map(|width| if width == 19_050 { 25_400 } else { width });
                if border.dash.as_deref() == Some("dash") {
                    paint.dash = Some("lgDash".into());
                }
            }
        };
        self.change_chart(target, call, |chart| {
            match element {
                ChartElement::Axis(kind) => {
                    let axis = super::chart_axes::axis_mut(chart, kind).ok_or_else(geometry::type_mismatch)?;
                    put(&mut axis.paint);
                    (axis.line_color, axis.line_hidden) = (axis.paint.line.clone(), border.none);
                }
                ChartElement::Gridlines(kind, minor) => {
                    let axis = super::chart_axes::axis_mut(chart, kind).ok_or_else(geometry::type_mismatch)?;
                    let lines = if minor { &mut axis.minor_gridlines } else { &mut axis.major_gridlines };
                    put(lines.get_or_insert_with(ChartPaint::default));
                    if !minor {
                        axis.major_gridline_color = axis.major_gridlines.as_ref().and_then(|lines| lines.line.clone());
                    }
                }
                _ => change_paint(chart, element, put)?,
            }
            Ok(())
        })
    }

    /// The members of the fill behind a title or a legend. `member` is one of `Interior` or `FillFormat`, or `Color`.
    fn element_fill(&self, target: &ObjectRef, call: &Call<'_>, member: &str) -> Reply {
        let ObjectKey::Report { item: ReportItem::ChartElement(_, element, face), .. } = &target.key else { return Err(geometry::type_mismatch()) };
        if *face == ElementFace::Text {
            // The fill of letters is their color.
            return match (member, call.member.invoke) {
                ("Visible", Get) => no_args(call).map(|()| tri(true)),
                ("Transparency", Get) => no_args(call).map(|()| AutoValue::R4(0.)),
                ("Visible", Put) if geometry::integer(one(call)?)? != 0 => Ok(AutoValue::Empty),
                ("Transparency", Put) if super::report_draw::number(one(call)?)? == 0. => Ok(AutoValue::Empty),
                ("Solid", Method) => no_args(call).map(|()| AutoValue::Empty),
                _ => Err(refused(call)),
            };
        }
        if !matches!(element, ChartElement::Title | ChartElement::Legend | ChartElement::AxisTitle(_) | ChartElement::Labels(_) | ChartElement::Label(..) | ChartElement::Table | ChartElement::Wall(_) | ChartElement::Group(GroupPart::UpBars | GroupPart::DownBars, _)) {
            return Err(refused(call));
        }
        self.element_shown(target)?;
        let held = self.real_chart(target, |chart| frame_of(chart, *element).cloned())?.unwrap_or_default();
        let stated = held.no_fill || held.fill.is_some() || held.gradient.is_some();
        let shown = held.fill.as_deref().filter(|_| !held.no_fill).map(|token| self.chart_shows(target, token)).transpose()?.flatten();
        let fill = shown.map(|bgr| format!("{:02X}{:02X}{:02X}", bgr & 0xFF, (bgr >> 8) & 0xFF, (bgr >> 16) & 0xFF));
        // What the bars between two lines are filled with that states nothing: nearly white, and dark gray. A color
        // outlives `Format.Fill.Visible = False` (Excel 16.0.20729).
        let bars = match element {
            ChartElement::Group(GroupPart::UpBars, _) => Some(0xF9_F9_F9),
            ChartElement::Group(_, _) => Some(0x3F_3F_3F),
            _ => None,
        };
        let kept = held.fill.as_deref().filter(|_| bars.is_some() && held.no_fill).map(|token| self.chart_shows(target, token)).transpose()?.flatten();
        let put = |color: Option<String>, none: bool| self.change_chart(target, call, |chart| change_frame(chart, *element, |paint| {
            (paint.fill, paint.gradient, paint.alpha, paint.no_fill) = (color.clone(), None, None, none);
        }));
        if call.member.invoke == Get {
            no_args(call)?;
            return Ok(match (member, fill) {
                ("Color", None) if !stated && bars.is_some() => AutoValue::I4(bars.unwrap_or(0)),
                ("Color", None) if kept.is_some() && class_name(target) != "Interior" => AutoValue::I4(kept.unwrap_or(0)),
                ("Pattern", None) if kept.is_some() => AutoValue::I4(1),
                ("Visible", None) if !stated => tri(true),
                ("Pattern" | "ColorIndex", None) if !stated => AutoValue::I4(AUTOMATIC),
                ("Color", None) if class_name(target) == "Interior" => AutoValue::I4(NO_COLOR),
                ("Visible", fill) => tri(fill.is_some()),
                ("Transparency", _) => AutoValue::R4(0.),
                ("Color", fill) => AutoValue::I4(fill.as_deref().and_then(super::chart_format::bgr).unwrap_or(0xFF_FF_FF)),
                ("ColorIndex", None) => AutoValue::I4(-4142),
                ("ColorIndex", Some(fill)) => AutoValue::I4(super::chart_format::palette_index(&fill)?),
                ("Pattern", fill) => AutoValue::I4(if fill.is_some() { 1 } else { -4142 }),
                _ => return Err(refused(call)),
            });
        }
        match member {
            "Solid" => no_args(call).map(|()| AutoValue::Empty),
            "Color" => put(Some(color_text(one(call)?)?), false),
            "ColorIndex" => match geometry::integer(one(call)?)? {
                -4142 => put(None, true),
                -4105 => put(None, false),
                index => put(Some(palette_color(index).ok_or_else(|| failed(call, "Interior"))?), false),
            },
            "Pattern" => match geometry::integer(one(call)?)? {
                -4142 => put(None, true),
                1 if fill.is_some() => Ok(AutoValue::Empty),
                _ => Err(refused(call)),
            },
            "Visible" => match (geometry::integer(one(call)?)? != 0, fill.is_some()) {
                (false, _) => put(held.fill.clone().filter(|_| bars.is_some()), true),
                (true, false) if kept.is_some() => put(held.fill.clone(), false),
                (true, true) => Ok(AutoValue::Empty),
                (true, false) => put(Some("FFFFFF".into()), false),
            },
            "Transparency" if super::report_draw::number(one(call)?)? == 0. => Ok(AutoValue::Empty),
            _ => Err(refused(call)),
        }
    }

    // --- selection ---------------------------------------------------------------------------------

    /// `Select` of a part of a chart, whose chart becomes the active one.
    fn element_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        if !matches!(class_name(target), "ChartArea" | "PlotArea") {
            self.element_shown(target)?;
        }
        self.part_select(target, call)
    }

    /// How the `Select` event of a chart names a part of it: its `XlChartItem`, and the two numbers that say which one it is.
    /// The ones of titles of axes, data tables, legend entries, trendlines and labels are from the documentation, the
    /// others from Excel 16.0.20729.
    fn chart_item(&self, target: &ObjectRef) -> Option<[i32; 3]> {
        let ObjectKey::Report { item, .. } = &target.key else { return None };
        let place = || Some(self.series_number(target, self.series_at(target).ok()?.0).ok()? as i32 + 1);
        let axis = |kind: u8| [1 + i32::from(kind > 2), i32::from((kind - 1) % 2) + 1];
        Some(match item {
            ReportItem::ChartArea(_) | ReportItem::ChartElement(_, ChartElement::Area, _) => [2, 0, 0],
            ReportItem::PlotArea(_) => [19, 0, 0],
            ReportItem::ChartTitle(_) | ReportItem::ChartElement(_, ChartElement::Title, _) => [4, 0, 0],
            ReportItem::Chart(_) if class_name(target) == "Legend" => [24, 0, 0],
            ReportItem::Chart(_) if class_name(target) == "DataTable" => [7, 0, 0],
            ReportItem::ChartElement(_, ChartElement::Legend, _) => [24, 0, 0],
            ReportItem::ChartElement(_, ChartElement::Table, _) => [7, 0, 0],
            ReportItem::ChartElement(_, ChartElement::Wall(Wall::Floor), _) => [23, 0, 0],
            ReportItem::ChartElement(_, ChartElement::Wall(_), _) => [5, 0, 0],
            ReportItem::Axis(_, kind) | ReportItem::TickLabels(_, kind) | ReportItem::ChartElement(_, ChartElement::Axis(kind) | ChartElement::TickLabels(kind), _) => {
                let [group, of] = axis(*kind);
                [21, group, of]
            }
            ReportItem::AxisTitle(_, kind) | ReportItem::ChartElement(_, ChartElement::AxisTitle(kind), _) => {
                let [group, of] = axis(*kind);
                [17, group, of]
            }
            ReportItem::ChartElement(_, ChartElement::Gridlines(kind, minor), _) => {
                let [group, of] = axis(*kind);
                [if *minor { 16 } else { 15 }, group, of]
            }
            ReportItem::LegendEntry(_, entry) => [12, *entry as i32 + 1, 0],
            ReportItem::Series(..) => [3, place()?, -1],
            ReportItem::Point(_, _, point) => [3, place()?, *point as i32 + 1],
            ReportItem::Trendline(_, _, line) => [8, place()?, *line as i32 + 1],
            ReportItem::ErrorBars(..) => [9, place()?, 0],
            ReportItem::DataLabels(..) => [0, place()?, -1],
            ReportItem::DataLabel(_, _, point) => [0, place()?, *point as i32 + 1],
            _ => return None,
        })
    }

    /// `Select` of what is known to be in the chart, or of a series, a point or an entry of the legend.
    pub(super) fn part_select(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        if Self::held_series(target).is_ok() {
            self.series_at(target)?;
        }
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        let own_sheet = matches!(self.with_target(target, |_, meta| Ok(AutoValue::Bool(meta.chart_sheets.contains(&sheet))))?, AutoValue::Bool(true));
        if !own_sheet {
            let chart = object("ChartObject", ObjectKey::Report { workbook, sheet, item: ReportItem::ChartObject(part) });
            self.select_embedded_chart(&chart, true, Some((target, self.chart_item(target))))?;
        }
        *self.runtime().app.selected_drawing.borrow_mut() = Some((workbook, sheet, target.clone()));
        Ok(if class_name(target) == "DataTable" { AutoValue::Empty } else { AutoValue::Bool(true) })
    }

    // --- legend ------------------------------------------------------------------------------------

    pub(super) fn entry_number(target: &ObjectRef) -> Result<u32, AutoError> {
        match &target.key {
            ObjectKey::Report { item: ReportItem::LegendEntry(_, number), .. } => Ok(*number),
            _ => Err(geometry::type_mismatch()),
        }
    }

    /// Whether the legend has an entry for each point, and not for each series.
    pub(super) fn legend_by_points(&self, target: &ObjectRef) -> Result<bool, AutoError> {
        self.real_chart(target, |chart| {
            matches!(chart.plots.as_slice(), [plot] if plot.vary_colors && (plot.series.len() == 1 || plot.kind.starts_with("pie") || plot.kind == "doughnutChart"))
        })
    }

    /// The numbers of the entries a legend shows: one for each series, or each point where they have their own colors,
    /// and one for each trendline.
    fn legend_numbers(&self, target: &ObjectRef) -> Result<Vec<u32>, AutoError> {
        let part = Self::chart_token(target)?;
        let points = self.legend_by_points(target)?;
        let (series, trends, hidden) = self.real_chart(target, |chart| {
            let all = || chart.plots.iter().flat_map(|plot| &plot.series).filter(|series| !series.filtered);
            (all().count(), all().map(|series| series.trendlines.len()).sum::<usize>(), chart.legend_hidden.clone())
        })?;
        let count = if points {
            self.read_host(target, |session, sheet, _| {
                let view = session.host().chart_view_by_part(sheet, &part, true);
                Ok(view.and_then(|view| view.plots.first()?.series.first().map(|series| series.values.len())).unwrap_or(0))
            })?
        } else {
            series + trends
        };
        Ok((0..count as u32).filter(|number| !hidden.contains(number)).collect())
    }

    fn legend_entry(&self, target: &ObjectRef, index: &AutoValue) -> Reply {
        let numbers = self.legend_numbers(target)?;
        let number = usize::try_from(geometry::integer(index)?).ok().and_then(|index| index.checked_sub(1))
            .and_then(|index| numbers.get(index).copied())
            .ok_or_else(|| AutoError::excel(-2147467259, "Method 'LegendEntries' of object 'Legend' failed"))?;
        let (part, (workbook, sheet, _)) = (Self::chart_token(target)?, Self::report_key(target)?);
        Ok(report(workbook, sheet, "LegendEntry", ReportItem::LegendEntry(part, number)))
    }
}
