//! The numbers of the points with a look of their own (`c:dPt`, `c:dLbl`), which count only the points that show: they
//! change in place when rows or columns were hidden or shown. The elements of a hidden point leave the part.
use super::{C, RawTag, Reader, SaveRefusal};
use crate::save::text::Splice;
use crate::xml::{XmlEvent, XmlPart};
use calc_doc_model::{Chart, ChartSeries, MovedPoint};

/// The part with the numbers that the moved points of `after` have, and `before` with them; `None` where none moved.
pub(super) fn follow(xml: &XmlPart, before: &Chart, after: &Chart) -> Result<Option<(Vec<u8>, Chart)>, SaveRefusal> {
    let moved = |chart: &Chart| chart.plots.iter().flat_map(|plot| &plot.series).map(|series| series.moved_points.clone()).collect::<Vec<_>>();
    if after.plots.iter().flat_map(|plot| &plot.series).all(|series| series.moved_points.is_empty()) || moved(before) == moved(after) {
        return Ok(None);
    }
    let mut known = before.clone();
    let mut splice = Splice::new(xml.bytes());
    let mut reader = Reader::new(xml);
    // The open elements, the plots so far, the series that is read, and the start of its open point.
    let (mut path, mut plots, mut index, mut start) = (Vec::<String>::new(), 0usize, None, 0);
    loop {
        let (event, span) = reader.expect()?;
        match event {
            XmlEvent::Start(element) => {
                let local = element.name.local.as_str();
                let parent = path.last().map(String::as_str);
                if element.name.namespace.as_deref() == Some(C) {
                    match (parent, local) {
                        (Some("plotArea"), name) if name.ends_with("Chart") => plots += 1,
                        (_, "ser") => index = None,
                        (Some("ser"), "idx") => index = element.attribute("val").and_then(|text| text.trim().parse::<u32>().ok()),
                        (Some("ser"), "dPt") | (Some("dLbls"), "dLbl") => start = span.0,
                        (Some("dPt" | "dLbl"), "idx") => {
                            let number = element.attribute("val").and_then(|text| text.trim().parse::<u32>().ok());
                            let moved = plots.checked_sub(1).and_then(|plot| series(after, plot, index)).and_then(|series| {
                                series.moved_points.iter().find(|moved| moved.stored.is_some() && moved.stored == number)
                            });
                            match moved {
                                Some(MovedPoint { shown: Some(now), .. }) if Some(*now) != number => {
                                    let tag = RawTag::parse(&xml.bytes()[span.0..span.1]);
                                    splice.replace(span, &tag.rebuilt(&[("val", Some(&now.to_string()))], tag.is_empty()));
                                }
                                Some(MovedPoint { shown: None, .. }) => {
                                    // The rest of the number, then the rest of the point.
                                    reader.element_end()?;
                                    let end = reader.element_end()?;
                                    splice.replace((start, end), b"");
                                    path.pop();
                                    continue;
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
                path.push(local.to_owned());
            }
            XmlEvent::Text(_) => {}
            XmlEvent::End(_) => {
                path.pop();
                if path.is_empty() {
                    break;
                }
            }
        }
    }
    for (at, plot) in known.plots.iter_mut().enumerate() {
        for held in &mut plot.series {
            let Some(now) = series(after, at, Some(held.index)) else { continue };
            if now.moved_points.is_empty() {
                continue;
            }
            held.points.clone_from(&now.points);
            held.exploded.clone_from(&now.exploded);
            held.point_markers.clone_from(&now.point_markers);
            held.moved_points.clone_from(&now.moved_points);
            if let Some(labels) = &mut held.labels {
                labels.points.retain_mut(|(number, _)| {
                    let moved = now.moved_points.iter().find(|moved| moved.stored == Some(*number));
                    moved.is_none_or(|moved| moved.shown.map(|shown| *number = shown).is_some())
                });
            }
        }
    }
    Ok(Some((splice.finish(), known)))
}

fn series(chart: &Chart, plot: usize, index: Option<u32>) -> Option<&ChartSeries> {
    chart.plots.get(plot)?.series.iter().find(|series| Some(series.index) == index)
}
