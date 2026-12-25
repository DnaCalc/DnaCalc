//! The order in which a plot draws its series (`Series.PlotOrder`): the `c:ser` elements change places, and `c:order` with
//! them. What a series is painted with goes along, because `c:idx` stays.
use super::{C, RawTag, Reader, SaveRefusal};
use crate::save::text::Splice;
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{Chart, ChartPlot, ChartSeries};

/// The series of `old` in the order of `new`, or `None` when they stand in it. A series that goes keeps its place.
fn arranged(old: &ChartPlot, new: &ChartPlot) -> Option<Vec<ChartSeries>> {
    let stays = |series: &&ChartSeries| new.series.iter().any(|other| other.index == series.index);
    let mut wanted = new.series.iter().filter_map(|series| {
        let held = old.series.iter().find(|held| held.index == series.index)?;
        Some(ChartSeries { order: series.order, ..held.clone() })
    });
    let arranged: Vec<ChartSeries> = old.series.iter()
        .map(|series| if stays(&series) { wanted.next().unwrap_or_else(|| series.clone()) } else { series.clone() })
        .collect();
    let same = arranged.iter().zip(&old.series).all(|(one, other)| one.index == other.index);
    (!same).then_some(arranged)
}

/// The part with its series in the order of `after`, and `before` with it; `None` where none moved.
pub(super) fn follow(xml: &XmlPart, before: &Chart, after: &Chart) -> Result<Option<(Vec<u8>, Chart)>, SaveRefusal> {
    let moves: Vec<_> = before.plots.iter().zip(&after.plots).map(|(old, new)| arranged(old, new)).collect();
    if before.plots.len() != after.plots.len() || moves.iter().all(Option::is_none) {
        return Ok(None);
    }
    // For each plot its series: the number, the element, and the element of the order.
    type Place = (Option<u32>, (usize, usize), Option<(usize, usize)>);
    let mut plots: Vec<Vec<Place>> = Vec::new();
    let mut path = Vec::<String>::new();
    let mut reader = Reader::new(xml);
    loop {
        let (event, span) = reader.expect()?;
        match event {
            XmlEvent::Start(element) => {
                let local = element.name.local.as_str();
                if element.name.namespace.as_deref() == Some(C) {
                    let above = path.iter().rev().take(3).map(String::as_str).collect::<Vec<_>>();
                    let in_plot = |plot: Option<&&str>, area: Option<&&str>| {
                        plot.is_some_and(|name| name.ends_with("Chart")) && area == Some(&"plotArea")
                    };
                    match local {
                        name if name.ends_with("Chart") && above.first() == Some(&"plotArea") => plots.push(Vec::new()),
                        "ser" if in_plot(above.first(), above.get(1)) => {
                            plots.last_mut().expect("its plot is open").push((None, (span.0, span.1), None));
                        }
                        "idx" | "order" if above.first() == Some(&"ser") && in_plot(above.get(1), above.get(2)) => {
                            let held = plots.last_mut().and_then(|plot| plot.last_mut()).expect("its series is open");
                            if local == "idx" {
                                held.0 = element.attribute("val").and_then(|text| text.trim().parse().ok());
                            } else {
                                held.2 = Some(span);
                            }
                        }
                        _ => {}
                    }
                }
                path.push(local.to_owned());
            }
            XmlEvent::Text(_) => {}
            XmlEvent::End(_) => {
                let closed = path.pop();
                let plot = path.last().is_some_and(|name| name.ends_with("Chart")) && path.iter().rev().nth(1).is_some_and(|name| name == "plotArea");
                if closed.as_deref() == Some("ser") && plot && let Some(held) = plots.last_mut().and_then(|plot| plot.last_mut()) {
                    held.1.1 = span.1;
                }
                if path.is_empty() {
                    break;
                }
            }
        }
    }
    let mut known = before.clone();
    let mut splice = Splice::new(xml.bytes());
    for (at, arranged) in moves.into_iter().enumerate() {
        let Some(arranged) = arranged else { continue };
        let places = plots.get(at).map(Vec::as_slice).unwrap_or_default();
        // A series that a filter hides stands elsewhere in the file.
        let whole = places.iter().map(|place| place.0).eq(before.plots[at].series.iter().map(|series| Some(series.index)))
            && places.iter().all(|place| place.2.is_some());
        if !whole {
            return Err(reader.invalid("The order of series in a plot with filtered series is not modelled (dc-zjsg)"));
        }
        for (place, series) in places.iter().zip(&arranged) {
            let (_, own, order) = places.iter().find(|place| place.0 == Some(series.index)).expect("it is one of them");
            let order = order.expect("each has an order");
            let tag = RawTag::parse(&xml.bytes()[order.0..order.1]);
            let number = series.order.unwrap_or(series.index).to_string();
            let mut moved = xml.bytes()[own.0..order.0].to_vec();
            moved.extend(tag.rebuilt(&[("val", Some(&number))], tag.is_empty()));
            moved.extend_from_slice(&xml.bytes()[order.1..own.1]);
            splice.replace(place.1, &moved);
        }
        known.plots[at].series = arranged;
    }
    Ok(Some((splice.finish(), known)))
}
