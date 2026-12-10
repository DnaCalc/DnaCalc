//! Keep the source series records when moving them into or out of the chart filter extension.
use std::collections::{BTreeMap, BTreeSet};

use super::{
    C, ChartPlot, ChartSeries, Patch, RawTag, Reader, SaveRefusal, Splice, XmlEvent, XmlPart,
    series_source,
};
use crate::load::{
    chart::{FILTER_CHART_NAMESPACE, FILTER_EXTENSION, filtered_series_element},
    manifest::{Node, tree},
};
use crate::save::reader::element_source_at;

pub(super) fn open_extension(out: &mut Vec<u8>, wrapper: &str) {
    out.extend_from_slice(
        format!("<c:ext xmlns:c=\"{C}\" uri=\"{FILTER_EXTENSION}\" xmlns:c15=\"{FILTER_CHART_NAMESPACE}\"><c15:{wrapper}>")
            .as_bytes(),
    );
}

pub(super) fn close_extension(out: &mut Vec<u8>, wrapper: &str) {
    out.extend_from_slice(format!("</c15:{wrapper}></c:ext>").as_bytes());
}

fn refusal(xml: &XmlPart, detail: &str) -> SaveRefusal {
    SaveRefusal::ChartNotModelled {
        part: xml.name().to_owned(),
        detail: detail.into(),
        owner: "dc-oxh8w.3",
    }
}

fn tag<'a>(xml: &'a XmlPart, node: &Node) -> RawTag<'a> {
    RawTag::parse(&xml.bytes()[node.start_tag.0..node.start_tag.1])
}

fn series_key(node: &Node) -> Option<(u32, u32)> {
    fn number(node: &Node, name: &str) -> Option<u32> {
        let mut fields = node
            .children
            .iter()
            .filter(|child| child.element.name.is(C, name));
        let value = fields
            .next()?
            .element
            .attribute("val")?
            .trim()
            .parse()
            .ok()?;
        fields.next().is_none().then_some(value)
    }
    Some((number(node, "idx")?, number(node, "order")?))
}

fn moved_series(xml: &XmlPart, node: &Node, parents: &[&Node], namespace: &str) -> Vec<u8> {
    let mut scope = tag(xml, parents[0]).rebuilt(&[], false);
    for parent in &parents[1..] {
        scope = tag(xml, parent).with_inherited_namespaces(&RawTag::parse(&scope));
    }
    let opening = tag(xml, node).with_inherited_namespaces(&RawTag::parse(&scope));
    let original = RawTag::parse(&opening);
    let bindings = original.attribute_names().collect::<Vec<_>>();
    let prefix = (0..)
        .map(|number| format!("dnaSeries{number}"))
        .find(|prefix| !bindings.contains(&format!("xmlns:{prefix}").as_bytes()))
        .expect("there are finitely many namespace declarations");
    let mut bytes = format!("<{prefix}:ser xmlns:{prefix}=\"{namespace}\"").into_bytes();
    if !bindings.contains(&b"xmlns".as_slice()) {
        bytes.extend_from_slice(b" xmlns=\"\"");
    }
    bytes.extend_from_slice(&opening[original.qualified_name().len() + 1..]);
    bytes.extend_from_slice(&xml.bytes()[node.start_tag.1..node.end_tag.0]);
    bytes.extend_from_slice(format!("</{prefix}:ser>").as_bytes());
    bytes
}

fn isolated_child(xml: &XmlPart, parent: &Node, child: &Node) -> bool {
    parent.children.len() == 1
        && xml.bytes()[parent.start_tag.1..child.start_tag.0]
            .iter()
            .all(u8::is_ascii_whitespace)
        && xml.bytes()[child.end_tag.1..parent.end_tag.0]
            .iter()
            .all(u8::is_ascii_whitespace)
}

fn rewrite_source(
    xml: &XmlPart,
    plot: &Node,
    node: &Node,
    old: &ChartSeries,
    new: &ChartSeries,
    kind: &str,
) -> Result<Vec<u8>, SaveRefusal> {
    let original = &xml.bytes()[node.start_tag.0..node.start_tag.1];
    let mut scoped = tag(xml, node).with_inherited_namespaces(&tag(xml, plot));
    scoped.extend_from_slice(&xml.bytes()[node.start_tag.1..node.end_tag.1]);
    let element = xml.with_bytes(scoped);
    let mut reader = Reader::new(&element);
    let (XmlEvent::Start(root), span) = reader.expect()? else {
        return Err(reader.invalid("The retained chart series has no root element"));
    };
    if !root.name.is(C, "ser") {
        return Err(reader.invalid("The retained chart source is not a series"));
    }
    let mut edits = vec![(span, original.to_vec())];
    series_source(&element, &mut reader, span, old, new, kind, kind, None, &mut edits)?;
    edits.sort_by_key(|edit| edit.0);
    let mut splice = Splice::new(element.bytes());
    for (span, bytes) in edits {
        splice.replace(span, &bytes);
    }
    Ok(splice.finish())
}

pub(super) fn rewrite(
    xml: &XmlPart,
    reader: &mut Reader<'_>,
    root: (usize, usize),
    before: &ChartPlot,
    plot: &ChartPlot,
    patches: &mut Vec<Patch>,
) -> Result<(), SaveRefusal> {
    let end = reader.element_end()?;
    let wrapper = filtered_series_element(&plot.kind)
        .ok_or_else(|| refusal(xml, "Saving filters for this chart family is not modelled"))?;
    let scope = xml.with_bytes(element_source_at(xml, root.0)?);
    let plot_xml = tree(&scope).map_err(|error| reader.invalid(error.to_string()))?;
    let invalid = || {
        refusal(
            xml,
            "The chart filter records do not match the retained plot series",
        )
    };
    let series: BTreeMap<_, _> = before
        .series
        .iter()
        .zip(&plot.series)
        .map(|(old, new)| (old.index, (old, new)))
        .collect();
    let mut found = BTreeSet::new();
    let mut orders = BTreeSet::new();
    let mut retained = |node: &Node, was_filtered| {
        let (index, order) = series_key(node).ok_or_else(invalid)?;
        if node.start_tag.1 == node.end_tag.0 || !found.insert(index) || !orders.insert(order) {
            return Err(invalid());
        }
        let &(old, new) = series.get(&index).ok_or_else(invalid)?;
        if old.filtered != was_filtered {
            return Err(invalid());
        }
        Ok((order, old, new))
    };
    let mut edits = vec![(plot_xml.start_tag, xml.bytes()[root.0..root.1].to_vec())];
    let mut existing = Vec::new();
    let mut hidden = Vec::new();
    for node in plot_xml
        .children
        .iter()
        .filter(|child| child.element.name.is(C, "ser"))
    {
        let (order, old, new) = retained(node, false)?;
        if existing
            .last()
            .is_some_and(|&(previous, _, _)| previous >= order)
        {
            return Err(invalid());
        }
        existing.push((order, node.start_tag.0, node.end_tag.1));
        if new.filtered {
            open_extension(&mut hidden, wrapper);
            hidden.extend(moved_series(
                &scope,
                node,
                &[&plot_xml],
                FILTER_CHART_NAMESPACE,
            ));
            close_extension(&mut hidden, wrapper);
            edits.push((node.whole(), Vec::new()));
        } else if old.categories != new.categories || old.values != new.values {
            let bytes = rewrite_source(&scope, &plot_xml, node, old, new, &plot.kind)?;
            edits.push((node.whole(), bytes));
        }
    }
    let mut lists = plot_xml
        .children
        .iter()
        .filter(|child| child.element.name.is(C, "extLst"));
    let list = lists.next();
    if lists.next().is_some() {
        return Err(invalid());
    }
    let mut restored = Vec::new();
    if let Some(list) = list {
        for extension in list.children.iter().filter(|child| {
            child.element.name.is(C, "ext")
                && child
                    .element
                    .attribute("uri")
                    .is_some_and(|uri| uri.eq_ignore_ascii_case(FILTER_EXTENSION))
        }) {
            for entry in extension
                .children
                .iter()
                .filter(|child| child.element.name.is(FILTER_CHART_NAMESPACE, wrapper))
            {
                let mut series = entry
                    .children
                    .iter()
                    .filter(|child| child.element.name.is(FILTER_CHART_NAMESPACE, "ser"));
                let series_node = series.next().ok_or_else(invalid)?;
                if series.next().is_some() {
                    return Err(invalid());
                }
                let (order, _, new) = retained(series_node, true)?;
                if !new.filtered {
                    if !isolated_child(&scope, entry, series_node)
                        || !entry.element.attributes.is_empty()
                    {
                        return Err(refusal(
                            xml,
                            "The filtered-series record holds additional chart data",
                        ));
                    }
                    let remove = if isolated_child(&scope, extension, entry)
                        && extension.element.attributes.len() == 1
                    {
                        extension
                    } else {
                        entry
                    };
                    restored.push((
                        order,
                        moved_series(&scope, series_node, &[&plot_xml, list, extension, entry], C),
                    ));
                    edits.push((remove.whole(), Vec::new()));
                }
            }
        }
    }
    if found.len() != series.len() {
        return Err(invalid());
    }

    let first_series = plot_xml
        .children
        .iter()
        .find(|child| {
            !matches!(
                child.element.name.local.as_str(),
                "barDir" | "grouping" | "scatterStyle" | "radarStyle" | "varyColors"
            )
        })
        .map_or(plot_xml.end_tag.0, |child| child.start_tag.0);
    restored.sort_by_key(|(order, _)| *order);
    for (order, bytes) in restored {
        let at = existing
            .iter()
            .find(|&&(following, _, _)| following > order)
            .map_or_else(
                || existing.last().map_or(first_series, |&(_, _, end)| end),
                |&(_, start, _)| start,
            );
        edits.push(((at, at), bytes));
    }
    if !hidden.is_empty() {
        if let Some(list) = list {
            if list.start_tag.1 == list.end_tag.1 {
                let tag = tag(&scope, list);
                let mut complete = tag.rebuilt(&[], false);
                complete.extend(hidden);
                complete.extend_from_slice(b"</");
                complete.extend_from_slice(tag.qualified_name());
                complete.push(b'>');
                edits.push((list.whole(), complete));
            } else {
                edits.push(((list.end_tag.0, list.end_tag.0), hidden));
            }
        } else {
            let mut complete = format!("<c:extLst xmlns:c=\"{C}\">").into_bytes();
            complete.extend(hidden);
            complete.extend_from_slice(b"</c:extLst>");
            edits.push(((plot_xml.end_tag.0, plot_xml.end_tag.0), complete));
        }
    }
    edits.sort_by_key(|edit| edit.0);
    let mut splice = Splice::new(scope.bytes());
    for (span, bytes) in edits {
        splice.replace(span, &bytes);
    }
    patches.push(((root.0, end), splice.finish()));
    Ok(())
}
