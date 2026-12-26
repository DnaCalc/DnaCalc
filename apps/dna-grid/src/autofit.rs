//! Measures the displayed text of occupied cells, including cells outside the viewport.

use calc_skin::grid::Key;
use calc_skin::{AutoFitContents, Batch, Change, ModelChange, Refusal, SourceRef, query};
use dna_kit::{InputMode, Session};
use leptos::{
    html::Div,
    prelude::{GetUntracked, NodeRef},
    wasm_bindgen::JsCast,
};
use std::collections::BTreeMap;
use web_sys::HtmlElement;

#[derive(Clone, Copy, Default)]
pub(crate) struct GridElement(pub NodeRef<Div>);

/// Use the same unzoomed probes as manual AutoFit. The service supplies sparse
/// offscreen inputs as well as visible text, without preparing a workbook edit.
pub(crate) fn automatic_rows(session: Session, grid: NodeRef<Div>) {
    use leptos::{prelude::*, wasm_bindgen::closure::Closure};
    let samples = session.following_with_budget::<query::AutomaticRowContents>(calc_skin::Budget {
        cells: dna_kit::LIST_BUDGET.cells,
        millis: 2_000,
        ..dna_kit::PAGE_BUDGET
    });
    let fonts = document().fonts();
    let revision = RwSignal::new(0u64);
    let loaded = Closure::<dyn FnMut()>::new(move || {
        revision.try_update(|value| *value += 1);
    });
    for name in ["loadingdone", "loadingerror"] {
        let _ = fonts.add_event_listener_with_callback(name, loaded.as_ref().unchecked_ref());
    }
    let listener = StoredValue::new_local((fonts, loaded));
    on_cleanup(move || listener.with_value(|(fonts, loaded)| {
        for name in ["loadingdone", "loadingerror"] {
            let _ = fonts.remove_event_listener_with_callback(name, loaded.as_ref().unchecked_ref());
        }
    }));
    let sheet = Memo::new(move |_| session.active().map(|Key(id, generation, _, _)| calc_skin::grid::Sheet(id, generation)));
    Effect::new(move |_| {
        revision.track();
        let (Some(grid), Some(sheet)) = (grid.get(), sheet.get()) else { return };
        match samples.at(Some(query::AutomaticRowContents { sheet })) {
            dna_kit::Live::Ready(answer) => {
                let sizes = if answer.body.samples.is_empty() { Vec::new() } else {
                    measure(&grid, None, &answer.body).unwrap_or_default()
                };
                session.set_automatic_rows(answer.stamp.workbook, sheet, sizes);
            }
            dna_kit::Live::Refused(_) => {
                if let Some(stamp) = session.stamp() {
                    session.set_automatic_rows(stamp.workbook, sheet, Vec::new());
                }
            }
            _ => {}
        }
    });
}

/// Give the columns of a PivotTable the width of their texts after each change that laid it out, in the undo step of
/// that change (PivotTable Options, Autofit column widths on update).
pub(crate) fn pivot_columns(session: Session, grid: NodeRef<Div>) {
    use leptos::prelude::*;
    let texts = session.following_with_budget::<query::PivotColumnsToFit>(calc_skin::Budget {
        cells: 65_536,
        millis: 500,
        ..dna_kit::PAGE_BUDGET
    });
    let fitted = StoredValue::new_local(None);
    Effect::new(move |_| {
        let Some(grid) = grid.get() else { return };
        let dna_kit::Live::Ready(answer) = texts.at(Some(query::PivotColumnsToFit)) else { return };
        if answer.body.is_empty() || session.stamp() != Some(answer.stamp) || fitted.get_value() == Some(answer.stamp.model) {
            return;
        }
        fitted.set_value(Some(answer.stamp.model));
        // The service offers the texts only where the Normal digit is seven pixels wide.
        let changes: Vec<Change> = answer.body.iter().filter_map(|columns| {
            let sizes = measure(&grid, Some(7.0), &columns.contents)?;
            Some(Change::Model(ModelChange::FitPivotColumns { sheet: columns.sheet, sizes }))
        }).collect();
        if !changes.is_empty() {
            session.submit(Batch {
                id: String::new(),
                workbook: Some(answer.stamp.workbook),
                base: Some(answer.stamp.model),
                expects: Vec::new(),
                selection_seq: None,
                label: Some("Autofit column widths".into()),
                changes,
            });
        }
    });
}

/// `Range.AutoFit` in a macro: measure the area it names and answer with the sizes. The host asks with the same
/// limits as the command below, and it changes the sheet itself.
pub(crate) fn serve_macros(session: Session, grid: NodeRef<Div>) {
    use calc_skin::{Service, ServiceOutcome, SurfaceAnswer};
    use dna_kit::services::{ServiceKind, answer, offer};
    offer(session, ServiceKind::Fit, move |id, service| {
        let Service::FitContents { area, rows, .. } = service else {
            let owner = "dc-rti9g".into();
            let refused = Refusal::NotModelled { owner, what: "Measuring separate texts".into() };
            return answer(session, id, SurfaceAnswer::Refused(refused));
        };
        let budget = dna_kit::LIST_BUDGET;
        session.ask_once_with_budget(query::AutoFitContentsFor { area, rows, bands: Vec::new() }, budget, move |result| {
            let sizes = result.and_then(|contents| {
                if contents.body.samples.is_empty() {
                    return Ok(Vec::new());
                }
                // Column text is only offered when the Normal digit is seven pixels wide.
                let digit = (!rows).then_some(7.0);
                grid.try_get_untracked().flatten().filter(|grid| grid.is_connected())
                    .and_then(|grid| measure(&grid, digit, &contents.body))
                    .ok_or(Refusal::StaleSelection)
            });
            answer(session, id, match sizes {
                Ok(sizes) => SurfaceAnswer::Service(ServiceOutcome::Fitted { sizes }),
                Err(reason) => SurfaceAnswer::Refused(reason),
            });
        });
    });
}

pub(crate) fn fit(
    session: Session,
    rows: bool,
    label: &'static str,
    args: &serde_json::Value,
) -> Result<(), String> {
    let (Some(selection), Some(stamp)) = (session.selection(), session.stamp()) else {
        return Err("Select one worksheet range to fit.".into());
    };
    let SourceRef::Cells { sheet, areas } = &selection.target else {
        return Err("Select one worksheet range to fit.".into());
    };
    let sheet = *sheet;
    let bands = if args.is_null() {
        super::axis_resize::selected_bands(areas, rows)
    } else {
        let last_band = if rows { super::LAST_ROW } else { super::LAST_COLUMN };
        let index = args.as_u64().and_then(|value| u32::try_from(value).ok())
            .filter(|index| (1..=last_band).contains(index))
            .ok_or("Choose a worksheet divider.")?;
        Some(super::axis_resize::divider_bands(areas, rows, index))
    };
    // A single bounded read keeps all measurements at the same revision and under
    // the same sample budget. Skip gaps before the host checks for merges and styles.
    let area = if let Some(bands) = &bands {
        let at = Key(sheet.0, sheet.1, 1, 1);
        super::heading_area(at, rows, bands[0].0, bands[bands.len() - 1].1)
    } else if let [area] = areas.as_slice() {
        *area
    } else {
        return Err("Select one range or entire rows or columns to fit.".into());
    };
    // Each worksheet of a group is fitted to its own contents, all in one change.
    let sheets = if selection.grouped.is_empty() {
        vec![sheet]
    } else {
        selection.grouped.clone()
    };
    let fit = Fit {
        view: session.view(),
        selection,
        stamp,
        rows,
        label,
        sheets,
        area,
        bands: bands.filter(|bands| bands.len() > 1).unwrap_or_default(),
    };
    fit_next(session, fit, Vec::new());
    Ok(())
}

/// What a fit command read when it was given.
struct Fit {
    view: calc_skin::ViewId,
    selection: calc_skin::Selection,
    stamp: calc_skin::Stamp,
    rows: bool,
    label: &'static str,
    sheets: Vec<calc_skin::grid::Sheet>,
    area: calc_skin::grid::Area,
    bands: Vec<(u32, u32)>,
}

/// Measures the next worksheet, or submits `changes` after the last one.
fn fit_next(session: Session, mut fit: Fit, mut changes: Vec<Change>) {
    use calc_skin::grid::Area;
    let Some(sheet) = fit.sheets.pop() else {
        if !changes.is_empty() {
            session.submit(Batch {
                id: String::new(),
                workbook: Some(fit.stamp.workbook),
                base: Some(fit.stamp.model),
                expects: Vec::new(),
                selection_seq: None,
                label: Some(fit.label.into()),
                changes,
            });
        }
        return;
    };
    let on = |at: Key| Key(sheet.0, sheet.1, at.2, at.3);
    let area = Area(on(fit.area.0), on(fit.area.1));
    session.ask_in_turn_with_budget(
        query::AutoFitContentsFor {
            area,
            rows: fit.rows,
            bands: fit.bands.clone(),
        },
        dna_kit::LIST_BUDGET,
        move |result| {
            if session.stamp() != Some(fit.stamp)
                || session.view() != fit.view
                || session.mode() != InputMode::Ready
                || session.selection().as_ref() != Some(&fit.selection)
            {
                return;
            }
            let answer = match result {
                Ok(answer) if answer.stamp == fit.stamp => answer,
                Ok(_) => return,
                Err(reason) => return session.refuse(reason),
            };
            if answer.body.samples.is_empty() {
                return fit_next(session, fit, changes);
            }
            let grid = session
                .mounted::<GridElement>()
                .0
                .get_untracked()
                .filter(|grid| grid.is_connected());
            let digit = if fit.rows {
                None
            } else if let dna_kit::Live::Ready(geometry) = session.worksheet_geometry() {
                Some(super::headings::digit(geometry.body.default_digit_px))
            } else {
                return session.refuse(Refusal::StaleSelection);
            };
            let Some(sizes) = grid
                .as_ref()
                .and_then(|grid| measure(grid, digit, &answer.body))
            else {
                return session.refuse(Refusal::NotModelled {
                    owner: "dc-s2xup".into(),
                    what: format!("{} without a visible worksheet grid", fit.label),
                });
            };
            changes.push(Change::Model(ModelChange::FitAxisSizes {
                sheet,
                rows: fit.rows,
                sizes,
            }));
            fit_next(session, fit, changes);
        },
    );
}

// Excel 20625 at 96 DPI, ww19 excel-20625-96dpi.csv. The runs of one to
// eleven Normal digits in Calibri and Aptos Narrow 11 advance by seven
// pixels per digit, with two more pixels than the five in a stored width.
// Longer runs diverge from that pitch. Keep measuring those in the browser.
fn digit_run(text: &str, digit: f64) -> Option<f64> {
    (digit == 7. && (1..=11).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.len() as f64 * digit + 7.)
}

// Estimate short, plain Normal labels in whole worksheet pixels. A fallback
// browser font keeps the digit pitch but changes the relative widths of letters.
// These are width classes fitted to the Aptos Narrow 11 runs in ww19 and wck1
// round 2 (bands.xlsx). Their longest plain label is 15 bytes. The first extra pixel
// occurs between eleven and twelve digits (77 and 84 px of ink). Leave longer
// labels, styled text and other scripts to the actual browser probe.
fn label_width(text: &str, digit: f64) -> Option<f64> {
    if digit != 7. || text.is_empty() || text.len() > 15 {
        return None;
    }
    let ink = text.bytes().map(calc_skin::normal_label_advance).sum::<Option<i32>>()?;
    Some(f64::from(ink + 7 + i32::from(ink >= 84)))
}

fn measure(grid: &HtmlElement, column_digit: Option<f64>, contents: &AutoFitContents) -> Option<Vec<(u32, f64)>> {
    Some(
        extents(grid, column_digit, contents)?
            .into_iter()
            .map(|(band, pixels)| {
                let pixels = pixels.ceil();
                let size = match column_digit {
                    None => (pixels * 0.75).max(contents.default_row_height).min(409.5),
                    Some(digit) => ((pixels - 5.0) / digit).clamp(1.0, 255.0),
                };
                (band, size)
            })
            .collect(),
    )
}

/// The pixels each band of `contents` needs. A column fit uses the Normal digit at 100%. Row fits measure line heights.
pub(crate) fn extents(grid: &HtmlElement, column_digit: Option<f64>, contents: &AutoFitContents) -> Option<BTreeMap<u32, f64>> {
    let document = grid.owner_document()?;
    let probes = document.create_element("div").ok()?.dyn_into::<HtmlElement>().ok()?;
    probes.set_class_name("dna-autofit-probes");
    let face = |face: Option<&calc_skin::CellFace>, digit| face.map(|face| face.css(1., digit));
    if let Some(css) = face(contents.normal_face.as_ref(), Some(super::headings::digit(column_digit.unwrap_or(7.)))) {
        probes.style().set_css_text(&css);
    }
    let mut elements = Vec::with_capacity(contents.samples.len());
    for sample in &contents.samples {
        let probe = document
            .create_element("span")
            .ok()?
            .dyn_into::<HtmlElement>()
            .ok()?;
        probe.set_class_name(&format!(
            "dna-autofit-sample {} {} {} {}",
            if sample.font.bold {
                "dna-font-bold"
            } else {
                ""
            },
            if sample.font.italic {
                "dna-font-italic"
            } else {
                ""
            },
            if sample.wrap_width.is_some() {
                "dna-wrapped-text"
            } else {
                ""
            },
            if sample.wrap_width.is_none() && super::alignment::figures(&sample.text) { "dna-number" } else { "" },
        ));
        // Superscript and subscript are drawn in letters of two thirds.
        let small = sample.script.and_then(|_| sample.face.as_deref().or(contents.normal_face.as_ref()))
            .map(|face| calc_skin::CellFace { name: face.name.clone(), size: face.size * 2. / 3. });
        if let Some(css) = face(small.as_ref().or(sample.face.as_deref()), None) {
            probe.style().set_css_text(&css);
        }
        let style = probe.style();
        if let Some(width) = sample.wrap_width {
            // A column gets no wider for a text that wraps in it.
            let property = if column_digit.is_some() { "max-inline-size" } else { "inline-size" };
            style.set_property(property, &format!("{width}px")).ok()?;
        }
        probe.set_text_content(Some(&sample.text));
        probes.append_child(&probe).ok()?;
        elements.push(probe);
    }
    grid.append_child(&probes).ok()?;
    let mut extents = BTreeMap::<u32, f64>::new();
    for (sample, probe) in contents.samples.iter().zip(elements) {
        let rect = probe.get_bounding_client_rect();
        let own = sample.face.as_deref().or(contents.normal_face.as_ref());
        let line = sample.line.or_else(|| own.map(calc_skin::CellFace::line)).unwrap_or(20.);
        if let Some(turn) = sample.turn {
            let size = turned(sample, own, line, rect.width()).size(turn.degrees, turn.number);
            let pixels = if column_digit.is_some() { size.0 } else { size.1 };
            extents.entry(sample.band).and_modify(|held| *held = held.max(pixels)).or_insert(pixels);
            continue;
        }
        let pixels = match column_digit {
            None if sample.script.is_some() || accounting(sample) => {
                let line = match sample.script {
                    Some(calc_skin::CellScript::Super) => (line * 1.12).round(),
                    Some(calc_skin::CellScript::Sub) => line + (line / 7.).round().max(4.),
                    None => line,
                };
                line + if accounting(sample) { 3. } else { 0. }
            }
            // Borders lie on the grid lines. Excel gives a row one more pixel for a medium or thick one above or
            // below, the row's `thickTop` and `thickBot`, and none for a thin one.
            // A double or thick line makes the row a pixel higher on either edge, a medium one only on the lower.
            None => rect.height() + [(sample.borders.top, 3), (sample.borders.bottom, 2)].into_iter()
                .filter(|&(border, least)| border.is_some_and(|border| super::borders::width(super::borders::line(border).0) >= least))
                .count() as f64,
            Some(digit) if sample.face.is_none() && sample.script.is_none() && !sample.font.italic && sample.wrap_width.is_none() => {
                let mut width = digit_run(&sample.text, digit);
                if width.is_none() && !sample.font.bold {
                    width = label_width(&sample.text, digit);
                }
                width.unwrap_or_else(|| rect.width())
            }
            Some(_) => rect.width(),
        };
        // Excel gives the icon of a conditional format its own width beside the number (16 pixels in 11 point).
        let points = sample.face.as_deref().or(contents.normal_face.as_ref()).map_or(11., |face| face.size);
        let pixels = pixels + if sample.icon { super::cell_icons::room(points, 1.) } else { 0. }
            + f64::from(sample.arrow.unwrap_or(0));
        if !pixels.is_finite() || pixels <= 0.0 {
            probes.remove();
            return None;
        }
        extents
            .entry(sample.band)
            .and_modify(|previous| *previous = previous.max(pixels))
            .or_insert(pixels);
    }
    probes.remove();
    Some(extents)
}

/// The accountant's underlines stand lower and make the row higher.
fn accounting(sample: &calc_skin::AutoFitSample) -> bool {
    use calc_skin::UnderlineStyle::{DoubleAccounting, SingleAccounting};
    matches!(sample.font.underline, Some(SingleAccounting | DoubleAccounting))
}

/// What the size of a turned text depends on. `width` is what the browser gives its longest line with the margin.
fn turned(sample: &calc_skin::AutoFitSample, face: Option<&calc_skin::CellFace>, line: f64, width: f64) -> calc_skin::TurnedText {
    use calc_skin::TurnedText;
    let lines: Vec<&str> = sample.text.split('\n').collect();
    let plain = sample.face.is_none() && sample.script.is_none() && !sample.font.bold && !sample.font.italic;
    let known = |text: &str| text.bytes().map(calc_skin::normal_label_advance).sum::<Option<i32>>().map(f64::from);
    let ink = lines.iter().map(|text| known(text).filter(|_| plain)).collect::<Option<Vec<_>>>()
        .map_or((width - 7.).max(1.), |inks| inks.into_iter().fold(0., f64::max));
    TurnedText {
        ink: ink.round() + f64::from(sample.arrow.unwrap_or(0)),
        letters: lines.iter().map(|text| text.chars().count()).max().unwrap_or(0),
        lines: lines.len(),
        line,
        digit: face.and_then(|face| face.digit(face.pixels(1.))).unwrap_or(7.),
        normal_digit: 7.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn autofit_uses_the_measured_normal_digit_advances() {
        let run = "123456789012";
        for (i, points) in [10.5, 15.75, 21., 26.25, 31.5, 36.75, 42., 47.25, 52.5, 57.75, 63.].into_iter().enumerate() {
            assert_eq!(digit_run(&run[..=i], 7.), Some(points / 0.75));
        }
        for other in ["", run, "-13", "1.5", "five"] {
            assert_eq!(digit_run(other, 7.), None);
        }
        assert_eq!(digit_run("1234", 8.), None);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn autofit_normal_labels_match_excel_at_96_dpi() {
        // Column points in wck1 bands.xlsx and ww19 excel-20625-96dpi.csv.
        for (text, points) in [
            ("BBB BBB BBB BBB", 84.75),
            ("E content", 47.25),
            ("W", 14.25),
            ("iiii", 17.25),
            ("Hello World", 59.25),
            ("TRUE", 28.5),
            // Numbers and errors, as their formats show them.
            ("12345.68", 45.0),
            ("12,346", 34.5),
            ("2024-01-01", 54.75),
            ("1.23E+04", 45.0),
            ("#DIV/0!", 39.0),
        ] {
            assert_eq!(label_width(text, 7.), Some(points / 0.75), "{text}");
        }
        for other in ["", "漢字", "a longer sentence", "a\nb"] {
            assert_eq!(label_width(other, 7.), None);
        }
        assert_eq!(label_width("Hello World", 8.), None);
    }
}
