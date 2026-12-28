//! Where the formulas of a chart's part stand, and how they are changed in place: the reference around a
//! formula, its levels, its number format and its extensions stay as the file has them.

use super::{C, Reader, SaveRefusal, plain_text};
use crate::save::text::Splice;
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{Chart, ChartData, ChartSeries};

/// What a formula of the part is in the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Title,
    /// The title of the axis with this `c:axId`.
    AxisTitle(u32),
    /// A series by its plot and its `c:idx`.
    Series { plot: usize, index: Option<u32>, field: Field },
    /// The model only keeps its text ([`Chart::kept_formulas`]).
    Kept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Categories,
    Values,
    BubbleSizes,
    /// The amounts above and below of the series' error bars, by their order.
    Plus(usize),
    Minus(usize),
    /// The label of a point, by its `c:idx`.
    Label(Option<u32>),
    /// The cells whose texts the labels show.
    LabelCells,
}

struct Found {
    place: Place,
    text: String,
    span: (usize, usize),
    /// The points of the cache that follows, with their count, and the prefix of their names.
    cache: Option<((usize, usize), String)>,
    /// The reference has an extension list, which can say the same source in full.
    extended: bool,
}

/// Every formula of the part (`c:f`, and the `f` and `sqref` of its extensions), in its order.
fn places(xml: &XmlPart) -> Result<Vec<Found>, SaveRefusal> {
    let mut reader = Reader::new(xml);
    let mut path = Vec::<String>::new();
    let mut found = Vec::<Found>::new();
    let mut plots = 0usize;
    let (mut index, mut bars, mut point, mut axis) = (None, 0usize, None, None);
    // The formula that is read, and the depth and number of the reference that holds the last one.
    let mut reading: Option<(Place, usize, String)> = None;
    let mut reference: Option<(usize, usize)> = None;
    while let Some((event, span)) = reader.next()? {
        match event {
            XmlEvent::Start(element) => {
                let local = element.name.local.as_str();
                let chart = element.name.is(C, local);
                let names: Vec<&str> = path.iter().map(String::as_str).collect();
                let value = || element.attribute("val").and_then(|value| value.trim().parse().ok());
                if chart && local.ends_with("Chart") && matches!(names[..], ["chartSpace", "chart", "plotArea"]) {
                    plots += 1;
                } else if chart && local == "axId" && names.last().is_some_and(|name| name.ends_with("Ax")) {
                    axis = element.attribute("val").and_then(crate::load::chart::axis_number);
                } else if local == "ser" {
                    (index, bars) = (None, 0);
                } else if chart && local == "idx" && names.last() == Some(&"ser") {
                    index = value();
                } else if chart && local == "errBars" {
                    bars += 1;
                } else if chart && local == "dLbl" {
                    point = None;
                } else if chart && local == "idx" && names.last() == Some(&"dLbl") {
                    point = value();
                } else if let Some((depth, at)) = reference
                    && names.len() > depth
                {
                    let within = &names[depth..];
                    if chart && local == "extLst" && within.len() == 1 {
                        found[at].extended = true;
                    } else if chart && matches!(local, "ptCount" | "pt") && matches!(within, [_, "strCache" | "numCache"]) {
                        let prefix = {
                            let tag = &xml.bytes()[span.0 + 1..span.1];
                            let end = tag.iter().position(|byte| *byte == b':' || byte.is_ascii_whitespace()).unwrap_or(0);
                            if tag.get(end) == Some(&b':') { String::from_utf8_lossy(&tag[..=end]).into_owned() } else { String::new() }
                        };
                        let end = reader.element_end()?;
                        found[at].cache.get_or_insert(((span.0, end), prefix)).0.1 = end;
                        continue;
                    }
                }
                if chart && local == "f" || element.name.is(crate::load::chart::FILTER_CHART_NAMESPACE, "f")
                    || element.name.is(crate::load::chart::FILTER_CHART_NAMESPACE, "sqref")
                    || element.name.is(super::modern::CX, "f")
                {
                    let place = match &names[..] {
                        ["chartSpace", "chart", "title", "tx", "txData"] => Place::Title,
                        ["chartSpace", "chart", "plotArea", _, "title", "tx", "strRef"] if chart => axis.map_or(Place::Kept, Place::AxisTitle),
                        [.., "ser", "extLst", "ext", "datalabelsRange"] => plots.checked_sub(1)
                            .map_or(Place::Kept, |plot| Place::Series { plot, index, field: Field::LabelCells }),
                        _ if chart => place(&names, plots, index, bars, point),
                        _ => Place::Kept,
                    };
                    reading = Some((place, span.1, String::new()));
                }
                path.push(local.to_owned());
            }
            XmlEvent::Text(text) => {
                if let Some((.., held)) = &mut reading {
                    held.push_str(&text);
                }
            }
            XmlEvent::End(_) => {
                path.pop();
                if let Some((place, start, text)) = reading.take() {
                    if place != Place::Kept {
                        reference = path.len().checked_sub(1).map(|depth| (depth, found.len()));
                    }
                    found.push(Found { place, text, span: (start, span.0), cache: None, extended: false });
                } else if reference.is_some_and(|(depth, _)| path.len() <= depth) {
                    reference = None;
                }
            }
        }
    }
    Ok(found)
}

/// What the `c:f` under `path` is; `plots` counts the plots so far, and the rest is of the series that is read.
fn place(path: &[&str], plots: usize, index: Option<u32>, bars: usize, point: Option<u32>) -> Place {
    if matches!(path, ["chartSpace", "chart", "title", "tx", "strRef"]) {
        return Place::Title;
    }
    let (Some(at), Some(plot)) = (path.iter().rposition(|name| *name == "ser"), plots.checked_sub(1)) else {
        return Place::Kept;
    };
    let field = match &path[at + 1..] {
        ["tx", "strRef"] => Field::Name,
        ["cat" | "xVal", "strRef" | "numRef" | "multiLvlStrRef"] => Field::Categories,
        ["val" | "yVal", "strRef" | "numRef"] => Field::Values,
        ["bubbleSize", "strRef" | "numRef"] => Field::BubbleSizes,
        ["errBars", "plus", "strRef" | "numRef"] => Field::Plus(bars.saturating_sub(1)),
        ["errBars", "minus", "strRef" | "numRef"] => Field::Minus(bars.saturating_sub(1)),
        ["dLbls", "dLbl", "tx", "strRef"] => Field::Label(point),
        _ => return Place::Kept,
    };
    Place::Series { plot, index, field }
}

/// The only series of the plot `plot` with the index `index`.
fn series_mut(chart: &mut Chart, plot: usize, index: Option<u32>) -> Option<&mut ChartSeries> {
    let mut found = chart.plots.get_mut(plot)?.series.iter_mut().filter(|series| Some(series.index) == index);
    let series = found.next()?;
    found.next().is_none().then_some(series)
}

fn data_mut(chart: &mut Chart, plot: usize, index: Option<u32>, field: Field) -> Option<&mut ChartData> {
    let series = series_mut(chart, plot, index)?;
    let data = match field {
        Field::Name => &mut series.name,
        Field::Categories => &mut series.categories,
        Field::Values => &mut series.values,
        Field::BubbleSizes => &mut series.bubble_sizes,
        Field::Plus(at) => &mut series.error_bars.get_mut(at)?.plus,
        Field::Minus(at) => &mut series.error_bars.get_mut(at)?.minus,
        Field::LabelCells => &mut series.label_cells,
        Field::Label(point) => &mut series.labels.as_mut()?.points.iter_mut().find(|(at, _)| Some(*at) == point)?.1.source,
    };
    data.as_mut().filter(|data| data.formula.is_some())
}

/// Whether the model holds the formula at `place` in a field of its own.
fn modelled(chart: &mut Chart, place: Place) -> bool {
    match place {
        Place::Title => chart.title_formula.is_some(),
        Place::AxisTitle(id) => chart.axes.iter().any(|axis| axis.id == id && axis.title_formula.is_some()),
        Place::Series { plot, index, field } => data_mut(chart, plot, index, field).is_some(),
        Place::Kept => false,
    }
}

/// The formulas of the classic part that `chart`, read from it, holds nowhere else.
pub(crate) fn kept(xml: &XmlPart, chart: &mut Chart) -> Vec<String> {
    let read = chart.formulas().count();
    // Most charts have none: a formula ends its name twice with `f>`.
    if xml.bytes().windows(2).filter(|pair| pair == b"f>").count() <= 2 * read && !xml.bytes().windows(6).any(|name| name == b"sqref>") {
        return Vec::new();
    }
    let found = places(xml).unwrap_or_default();
    found.into_iter().filter(|found| !modelled(chart, found.place)).map(|found| found.text.trim().to_owned()).collect()
}

/// The part with the formulas of `after` where `before`, the chart as the part has it, has others, and `before` with
/// those. What remains between the two is for the writers of the single settings. A source that changes its kind, or
/// loses the extensions that say it in full, is among that.
pub(super) fn follow(xml: &XmlPart, before: &Chart, after: &Chart) -> Result<(Vec<u8>, Chart), SaveRefusal> {
    let mut known = before.clone();
    let (mut was, mut now) = (before.clone(), after.clone());
    if was.formulas_mut().eq(now.formulas_mut()) && before.plots == after.plots {
        return Ok((xml.bytes().to_vec(), known));
    }
    let kept_same = before.kept_formulas == after.kept_formulas;
    let mut patches = Vec::<((usize, usize), Vec<u8>)>::new();
    let mut kept = 0;
    for found in places(xml)? {
        if !modelled(&mut was, found.place) {
            let texts = (before.kept_formulas.get(kept), after.kept_formulas.get(kept));
            if let (Some(old), Some(new)) = texts
                && old != new
            {
                patches.push((found.span, plain_text(new).into_bytes()));
                known.kept_formulas[kept].clone_from(new);
            }
            kept += 1;
            continue;
        }
        match found.place {
            Place::Kept => {}
            Place::Title => {
                if let Some(new) = after.title_formula.as_ref()
                    && known.title_formula.as_ref() != Some(new)
                {
                    patches.push((found.span, plain_text(new).into_bytes()));
                    known.title_formula = Some(new.clone());
                }
            }
            Place::AxisTitle(id) => {
                let new = after.axes.iter().find(|axis| axis.id == id).and_then(|axis| axis.title_formula.as_ref());
                if let (Some(new), Some(axis)) = (new, known.axes.iter_mut().find(|axis| axis.id == id))
                    && axis.title_formula.as_ref() != Some(new)
                {
                    patches.push((found.span, plain_text(new).into_bytes()));
                    axis.title_formula = Some(new.clone());
                }
            }
            Place::Series { plot, index, field } => {
                let categories = field == Field::Categories;
                let outer = |chart: &mut Chart| series_mut(chart, plot, index).map(|series| series.outer_levels.clone()).unwrap_or_default();
                let (levels_before, levels_after) = if categories { (outer(&mut was), outer(&mut now)) } else { Default::default() };
                let (Some(old), Some(new)) = (data_mut(&mut was, plot, index, field), data_mut(&mut now, plot, index, field)) else {
                    continue;
                };
                let moved = old.formula != new.formula;
                if old == new || old.numeric != new.numeric || levels_before.is_empty() != levels_after.is_empty()
                    || moved && found.extended && kept_same
                {
                    continue;
                }
                if let Some(new) = new.formula.as_ref().filter(|_| moved) {
                    patches.push((found.span, plain_text(new).into_bytes()));
                }
                if old.cache != new.cache
                    && let Some((span, prefix)) = found.cache
                {
                    let mut points = format!("<{prefix}ptCount val=\"{}\"/>", new.cache.len());
                    for (at, point) in new.cache.iter().enumerate() {
                        if let Some(point) = point {
                            points += &format!("<{prefix}pt idx=\"{at}\"><{prefix}v>{}</{prefix}v></{prefix}pt>", plain_text(point));
                        }
                    }
                    patches.push((span, points.into_bytes()));
                }
                let new = new.clone();
                if let Some(data) = data_mut(&mut known, plot, index, field) {
                    *data = new;
                }
                if categories && let Some(series) = series_mut(&mut known, plot, index) {
                    series.outer_levels = levels_after;
                }
            }
        }
    }
    patches.sort_by_key(|(span, _)| *span);
    let mut splice = Splice::new(xml.bytes());
    for (span, bytes) in patches {
        splice.replace(span, &bytes);
    }
    Ok((splice.finish(), known))
}
