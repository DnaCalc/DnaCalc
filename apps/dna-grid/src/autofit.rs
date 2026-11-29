//! Measures the displayed text of occupied cells, including cells outside the viewport.

use calc_skin::{AutoFitColumnSample, Batch, Change, ModelChange, Refusal, SourceRef, query};
use dna_kit::{InputMode, Session};
use leptos::{
    html::Div,
    prelude::{GetUntracked, NodeRef},
};
use std::collections::BTreeMap;
use web_sys::HtmlElement;

#[derive(Clone, Copy, Default)]
pub(crate) struct GridElement(pub NodeRef<Div>);

const LABEL: &str = "AutoFit Column Width";

pub(crate) fn columns(session: Session) -> Result<(), String> {
    let (Some(selection), Some(stamp)) = (session.selection(), session.stamp()) else {
        return Err("Select one worksheet range to fit.".into());
    };
    let SourceRef::Cells { sheet, areas } = &selection.target else {
        return Err("Select one worksheet range to fit.".into());
    };
    let (sheet, [area]) = (*sheet, areas.as_slice()) else {
        return Err("Select one worksheet range to fit.".into());
    };
    let view = session.view();
    session.ask_once(query::AutoFitColumnContentsFor { area: *area }, move |result| {
        if session.stamp() != Some(stamp) || session.view() != view
            || session.mode() != InputMode::Ready || session.selection().as_ref() != Some(&selection)
        {
            return;
        }
        let answer = match result {
            Ok(answer) if answer.stamp == stamp => answer,
            Ok(_) => return,
            Err(reason) => return session.refuse(reason),
        };
        if answer.body.is_empty() {
            return;
        }
        let grid = session.local::<GridElement>().0.get_untracked().filter(|grid| grid.is_connected());
        let Some(sizes) = grid.as_ref().and_then(|grid| measure(grid, &answer.body)) else {
            return session.refuse(Refusal::NotModelled {
                owner: "dc-s2xup".into(),
                what: "AutoFit Column Width without a visible worksheet grid".into(),
            });
        };
        let change = ModelChange::FitAxisSizes { sheet, rows: false, sizes };
        session.submit(Batch {
            id: String::new(),
            workbook: Some(stamp.workbook),
            base: Some(stamp.model),
            expects: Vec::new(),
            selection_seq: None,
            label: Some(LABEL.into()),
            changes: vec![Change::Model(change)],
        });
    });
    Ok(())
}

fn measure(grid: &HtmlElement, samples: &[AutoFitColumnSample]) -> Option<Vec<(u32, f64)>> {
    let document = grid.owner_document()?;
    let probes = document.create_element("div").ok()?;
    probes.set_class_name("dna-autofit-probes");
    let mut elements = Vec::with_capacity(samples.len());
    for sample in samples {
        let probe = document.create_element("span").ok()?;
        probe.set_class_name(&format!(
            "dna-autofit-sample {} {}",
            if sample.font.bold { "dna-font-bold" } else { "" },
            if sample.font.italic { "dna-font-italic" } else { "" },
        ));
        if let Some(border) = sample.borders.left {
            probe.set_attribute("style", &format!("border-inline-start:{}", super::border_css(border))).ok()?;
        }
        if let Some(border) = sample.borders.right {
            let previous = probe.get_attribute("style").unwrap_or_default();
            probe.set_attribute("style", &format!("{previous};border-inline-end:{}", super::border_css(border))).ok()?;
        }
        probe.set_text_content(Some(&sample.text));
        probes.append_child(&probe).ok()?;
        elements.push(probe);
    }
    grid.append_child(&probes).ok()?;
    let mut widths = BTreeMap::<u32, f64>::new();
    for (sample, probe) in samples.iter().zip(elements) {
        let pixels = probe.get_bounding_client_rect().width();
        if !pixels.is_finite() || pixels <= 0.0 {
            probes.remove();
            return None;
        }
        widths.entry(sample.column).and_modify(|width| *width = width.max(pixels)).or_insert(pixels);
    }
    probes.remove();
    // Excel stores five pixels of padding together with seven pixels per default character.
    Some(widths.into_iter().map(|(column, pixels)| {
        (column, ((pixels.ceil() - 5.0) / 7.0).clamp(1.0, 255.0))
    }).collect())
}
