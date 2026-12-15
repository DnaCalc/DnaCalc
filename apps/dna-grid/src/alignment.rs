//! Text placement in the worksheet. Keep the unabridged text in the workbook projection.
use super::merged;
use calc_skin::grid::Key;
use calc_skin::{HorizontalAlignment as H, RawValue, VerticalAlignment as V, WorkbookCell};
use leptos::prelude::*;
use std::collections::BTreeMap;

pub(super) fn horizontal(format: H, value: Option<&RawValue>) -> H {
    match (format, value) {
        (H::General, Some(RawValue::Number { .. })) => H::Right,
        (H::General, Some(RawValue::Logical(_) | RawValue::Error(_))) => H::Center,
        (H::General, _) => H::Left,
        _ => format,
    }
}

pub(super) fn horizontal_class(format: H) -> &'static str {
    match format {
        H::Left | H::General => "dna-align-left ",
        H::Center => "dna-align-center ",
        H::Right => "dna-align-right ",
        H::Fill => "dna-align-fill ",
        H::Justify => "dna-align-justify ",
        H::CenterAcrossSelection => "dna-align-across ",
        H::Distributed => "dna-align-distributed ",
    }
}

pub(super) fn vertical_class(format: V) -> &'static str {
    match format {
        V::Top => "dna-valign-top ",
        V::Center => "dna-valign-center ",
        V::Bottom => "dna-valign-bottom ",
        V::Justify => "dna-valign-justify ",
        V::Distributed => "dna-valign-distributed ",
    }
}

/// Extra width for Center Across Selection. Stay within one visible pane or
/// printed region. A merge, a formula returning empty text or a different
/// alignment ends the run even when the next cell looks blank.
pub(super) fn across_width(
    key: Key,
    columns: &[(u32, usize)],
    cells: &BTreeMap<Key, &WorkbookCell>,
    slots: &BTreeMap<(u32, u32), merged::Slot>,
    width: impl Fn(u32) -> f64,
) -> f64 {
    let Ok(start) = columns.binary_search_by_key(&key.3, |&(col, _)| col) else {
        return 0.;
    };
    let segment = columns[start].1;
    columns[start + 1..]
        .iter()
        .copied()
        .take_while(|&(col, part)| {
            part == segment
                && !slots.contains_key(&(key.2, col))
                && cells
                    .get(&Key(key.0, key.1, key.2, col))
                    .is_some_and(|next| {
                        next.alignment.horizontal == H::CenterAcrossSelection
                            && next.input.is_empty()
                            && matches!(next.shown.value, RawValue::Blank)
                    })
        })
        .map(|(col, _)| width(col))
        .sum()
}

/// Leave the individual cells available for selection. Fit the number
/// inside the extended span so the browser measures the entire run.
pub(super) fn across_text(
    text: String,
    number: Option<bool>,
    extra: f64,
    stale: bool,
    strike: Option<&'static str>,
) -> AnyView {
    let ink = if number.is_some() {
        fitted(text, number, false, false, false, None)
    } else {
        text.into_any()
    };
    view! {
        <span class="dna-across-text" class:dna-stale-text=stale
            style:width=format!("calc(100% + {extra}px)")
            style:text-decoration-line=strike>{ink}</span>
    }
    .into_any()
}

fn copies(width: f64, unit: f64) -> usize {
    if unit <= 0. {
        return 1;
    }
    (width / unit).floor().clamp(1., 4096.) as usize
}

fn fit_number(text: &str, general: bool, width: f64, measure: &dyn Fn(&str) -> f64) -> String {
    if general && let Some(narrower) = calc_skin::narrow_general(text, width, measure) {
        return narrower;
    }
    "#".repeat(copies(width, measure("#")))
}

/// A mounted span gives the actual content box after zoom, borders, indent and merged columns.
/// Measure alternative number strings only when the original overflows. Keep the source text
/// intact for the formula bar, clipboard and AutoFit.
pub(super) fn fitted(
    text: String,
    number: Option<bool>,
    fill: bool,
    shrink: bool,
    stale: bool,
    strike: Option<&'static str>,
) -> AnyView {
    let run = NodeRef::<leptos::html::Span>::new();
    let displayed = RwSignal::new(text.clone());
    run.on_load(move |span| {
        let Some(container) = span.parent_element() else {
            return;
        };
        let width = container.get_bounding_client_rect().width();
        let unit = span.get_bounding_client_rect().width();
        if width <= 0. || unit <= 0. {
            return;
        }
        // Match the render plan's display-only shrink. Font hinting can
        // change the advance at the new size, so measure the result again.
        // An unshowable date still needs a mask at the normal size.
        if shrink && unit > width && !(number.is_some() && text == "#####") {
            let mut percent = 100. * width / unit;
            for _ in 0..4 {
                let _ = web_sys::HtmlElement::style(&span)
                    .set_property("font-size", &format!("{percent}%"));
                let measured = span.get_bounding_client_rect().width();
                if measured <= width {
                    break;
                }
                percent *= width / measured * 0.995;
            }
            return;
        }
        if let Some(general) = number.filter(|_| unit > width || text == "#####") {
            let Some(probe) = span
                .owner_document()
                .and_then(|doc| doc.create_element("span").ok())
            else {
                return;
            };
            probe.set_class_name("dna-width-probe");
            if container.append_child(&probe).is_err() {
                return;
            }
            let shown = fit_number(&text, general, width, &|candidate| {
                probe.set_text_content(Some(candidate));
                probe.get_bounding_client_rect().width()
            });
            probe.remove();
            displayed.set(shown);
        } else if fill {
            let count = copies(width, unit).min((65536 / text.len().max(1)).max(1));
            if count > 1 {
                displayed.set(text.repeat(count));
            }
        }
    });
    view! {
        <span class="dna-fit-text" class:dna-stale-text=stale style:text-decoration-line=strike>
            <span node_ref=run>{displayed}</span>
        </span>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn across_uses_visible_blanks_in_the_same_region_and_stops_before_a_merge() {
        let key = |column| Key(1, 0, 1, column);
        let blank = WorkbookCell {
            at: key(2),
            input: String::new(),
            showable_formula: false,
            shown: calc_skin::Shown {
                value: RawValue::Blank,
                provenance: calc_skin::Provenance::Empty,
            },
            text: String::new(),
            spill: None,
            style: 0,
            borders: Default::default(),
            alignment: calc_skin::CellAlignment {
                horizontal: H::CenterAcrossSelection,
                ..Default::default()
            },
            general_number: false,
            wrap_text: false,
            font_effects: Default::default(),
            conditional_fill: None,
            pivot_reference: None,
            hyperlink: None,
            review: None,
        };
        let fourth = WorkbookCell {
            at: key(4),
            ..blank.clone()
        };
        let fifth = WorkbookCell {
            at: key(5),
            ..blank.clone()
        };
        let cells = BTreeMap::from([(key(2), &blank), (key(4), &fourth), (key(5), &fifth)]);
        let columns = [(1, 0), (2, 0), (4, 0), (5, 1)];
        let width = |col| f64::from(col * 10);
        let slots = BTreeMap::new();
        assert_eq!(across_width(key(1), &columns, &cells, &slots, width), 60.);
        assert_eq!(
            across_width(key(1), &columns[..2], &cells, &slots, width),
            20.
        );
        let merge = calc_skin::grid::Area(key(4), key(5));
        let slots = merged::slots(&[merge], &[(1, 0)], &columns);
        assert_eq!(across_width(key(1), &columns, &cells, &slots, width), 20.);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn general_uses_the_result_type_and_explicit_formats_take_precedence() {
        let number = RawValue::Number { bits: 0 };
        assert_eq!(horizontal(H::General, Some(&number)), H::Right);
        assert_eq!(
            horizontal(H::General, Some(&RawValue::Logical(false))),
            H::Center
        );
        assert_eq!(
            horizontal(H::General, Some(&RawValue::Error("#N/A".into()))),
            H::Center
        );
        assert_eq!(
            horizontal(H::General, Some(&RawValue::Text(vec![49]))),
            H::Left
        );
        assert_eq!(horizontal(H::General, None), H::Left);
        for format in [
            H::Left,
            H::Right,
            H::Center,
            H::Fill,
            H::Justify,
            H::Distributed,
            H::CenterAcrossSelection,
        ] {
            assert_eq!(horizontal(format, Some(&number)), format);
        }
        assert_eq!(
            vertical_class(calc_skin::CellAlignment::default().vertical),
            "dna-valign-bottom "
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn fill_uses_complete_copies_and_handles_zero_width_characters() {
        assert_eq!(copies(39.99, 10.), 3);
        assert_eq!(copies(40., 10.), 4);
        assert_eq!(copies(40., 0.), 1);
        assert_eq!(copies(2., 10.), 1);
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn only_general_can_shorten_a_number_before_using_hashes() {
        let measure = |text: &str| 7. * text.len() as f64;
        assert_eq!(fit_number("123456789012", true, 56., &measure), "1.23E+11");
        assert_eq!(fit_number("123456789012", true, 28., &measure), "####");
        assert_eq!(fit_number("1234.500", false, 36., &measure), "#####");
        assert_eq!(fit_number("12/14/2026", false, 30., &measure), "####");
        assert_eq!(fit_number("12/14/2026", false, 2., &measure), "#");
    }
}
