//! The slicers of a sheet as a skin draws them: their buttons, and the colors of the slicer styles.

use crate::query::QueryWork;
use calc_doc::look;
use calc_doc_model::Slicer;
use calc_host::HostState;
use calc_skin::grid::Key;
use calc_skin::{Refusal, SlicerItem, SlicerItemLook, SlicerLook, SlicerObject, SlicerPivot};

pub(crate) fn object(host: &HostState, slicer: &Slicer, meter: &mut QueryWork) -> Result<SlicerObject, Refusal> {
    let mut shown = SlicerObject {
        caption: slicer.show_caption.then(|| slicer.caption.clone().unwrap_or_else(|| slicer.name.clone())),
        columns: slicer.columns,
        row_height: slicer.row_height,
        locked: slicer.locked,
        look: look(slicer.style.as_deref().unwrap_or("SlicerStyleLight1"), host.theme_colours()),
        ..SlicerObject::default()
    };
    if let Some(pivot) = &slicer.pivot {
        match calc_host::pivot_slicer_items(host, slicer) {
            Ok((items, filtered)) => {
                meter.work(items.len() as u64, 0, 0)?;
                shown.filtered = filtered;
                shown.items = items.into_iter().map(|(at, item)| SlicerItem {
                    value: item.value, label: item.label, chosen: item.chosen, has_data: item.has_data, item: Some(at),
                }).collect();
            }
            Err(reason) => shown.reason = Some(reason),
        }
        shown.pivots = calc_host::pivots_for_slicer(host, pivot).map(|table| SlicerPivot {
            at: Key::of(table.area.first()),
            name: table.name.clone(),
            connected: table.slicers.iter().any(|(_, held)| *held == slicer.cache),
        }).collect();
        meter.charge_bytes(&shown)?;
        return Ok(shown);
    }
    match calc_host::slicer_items(host, slicer) {
        Ok(listed) => {
            meter.work(listed.items.len() as u64, 0, 0)?;
            shown.header = Some(Key::of(listed.header));
            shown.filtered = listed.filtered;
            shown.items = listed.items.into_iter()
                .map(|item| SlicerItem { value: item.value, label: item.label, chosen: item.chosen, has_data: item.has_data, item: None })
                .collect();
        }
        Err(reason) => shown.reason = Some(reason),
    }
    meter.charge_bytes(&shown)?;
    Ok(shown)
}

/// The accent `number` of the theme with a tint.
fn accent(theme: &[String], number: usize, tint: f64) -> String {
    let color = calc_doc_model::StyleColor {
        theme: Some((3 + number).to_string()),
        tint: (tint != 0.0).then(|| tint.to_string()),
        ..Default::default()
    };
    match look::resolve_color(&color, theme) {
        Some(look::LookColor::Rgb(rgb)) => rgb.trim_start_matches('#').to_uppercase(),
        _ => "4472C4".into(),
    }
}

/// The colors of a built-in slicer style, as Excel 16.0.20625 draws them (table-slicers.zip, 25 December 2026). Not
/// measured: a button that is neither chosen nor has rows, and the frame of Other 2. A style of the workbook's own is
/// drawn as Light 1.
fn look(style: &str, theme: &[String]) -> SlicerLook {
    let number = style.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().ok().filter(|n| (1..=6).contains(n)).unwrap_or(1);
    let item = |fill: &str, border: &str, text: &str| SlicerItemLook { fill: fill.into(), fill_to: None, border: border.into(), text: text.into() };
    let fading = |from: &str, to: &str, border: &str, text: &str| SlicerItemLook { fill_to: Some(to.into()), ..item(from, border, text) };
    let look = |border: &str, line: &str, items: [SlicerItemLook; 4]| {
        SlicerLook { border: border.into(), header_line: line.into(), header_text: "000000".into(), items }
    };
    let plain = accent(theme, number, 0.0);
    let lighter = accent(theme, number, 0.5999938962981048);
    let pale = item("FFFFFF", "E0E0E0", "959595");
    let other = item("FFFFFF", "CCCCCC", "000000");
    if style.starts_with("SlicerStyleDark") {
        let dark = accent(theme, number, -0.249977111117893);
        look(&plain, &plain, [
            item(&plain, &plain, "FFFFFF"),
            item(&lighter, &lighter, &dark),
            item("C0C0C0", "C0C0C0", "000000"),
            item("DFDFDF", "DFDFDF", "959595"),
        ])
    } else if style == "SlicerStyleOther1" {
        look("808080", "A6A6A6", [item("BFBFBF", "999999", "000000"), item("D9D9D9", "CCCCCC", "000000"), other, pale])
    } else if style == "SlicerStyleOther2" {
        look("4F81BD", "4F81BD", [
            fading("A6BDE0", "C7DCF5", "999999", "000000"),
            fading("D3E1F5", "E8F1FB", "CCCCCC", "828282"),
            fading("E9ECEF", "F7F7F9", "CCCCCC", "000000"),
            pale,
        ])
    } else {
        let lightest = accent(theme, number, 0.7999816888943144);
        look(&plain, &plain, [item(&lighter, "999999", "000000"), item(&lightest, "CCCCCC", "828282"), other, pale])
    }
}
