//! Text placement in the worksheet. Keep the unabridged text in the workbook projection.
use super::merged;
use calc_skin::grid::Key;
use calc_skin::{HorizontalAlignment as H, RawValue, VerticalAlignment as V, WorkbookCell};
use dna_formula_ui::formula_field::caret_at_pointer;
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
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
    number: Option<NumberFit>,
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

/// The space that text wider than its cell takes beside it: over the empty cells on each side, up to the first
/// one with content, a merge or the edge of the pane.
#[derive(Debug, PartialEq)]
pub(super) struct Overflow {
    /// How far the text may reach past the cell's left and right edges.
    pub left: f64,
    pub right: f64,
    /// The gridlines the text runs over, as distances outward from the cell's left and right edges.
    left_lines: Vec<f64>,
    right_lines: Vec<f64>,
}

/// At least the width of `text`, so that text which fits is left alone. The em is twice the Normal digit
/// (`workbook.css`), and the shares are above those of the worksheet faces.
fn widest(text: &str, em: f64) -> f64 {
    text.chars().map(|ch| match ch {
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 1.1,
        'A'..='Z' => 0.9,
        ' '..='~' => 0.7,
        _ => 1.2,
    }).sum::<f64>() * em
}

/// Where unwrapped text wider than its cell is drawn. `None` when the cell's own clip draws it right: the text
/// fits, or it is aligned left with no empty cell to its right. Numbers, logical values and errors never leave
/// their cell.
#[allow(clippy::too_many_arguments)]
pub(super) fn overflow(
    key: Key,
    text: &str,
    align: H,
    merged: bool,
    em: f64,
    columns: &[(u32, usize)],
    cells: &BTreeMap<Key, &WorkbookCell>,
    slots: &BTreeMap<(u32, u32), merged::Slot>,
    width: impl Fn(u32) -> f64,
) -> Option<Overflow> {
    if !matches!(align, H::Left | H::Center | H::Right) {
        return None;
    }
    let need = widest(text, em);
    if !merged && need <= width(key.3) - 9. {
        return None;
    }
    let mut room = Overflow { left: 0., right: 0., left_lines: Vec::new(), right_lines: Vec::new() };
    let start = columns.binary_search_by_key(&key.3, |&(col, _)| col).ok().filter(|_| !merged);
    if let Some(start) = start {
        let segment = columns[start].1;
        let at = |col| cells.get(&Key(key.0, key.1, key.2, col)).copied();
        let empty = |col| !slots.contains_key(&(key.2, col))
            && at(col).is_none_or(|cell| cell.input.is_empty() && matches!(cell.shown.value, RawValue::Blank));
        // A fill or a border of either cell beside a gridline is drawn over the text's own paper.
        let plain = |col| at(col).is_none_or(|cell| cell.display_fill().is_none()
            && cell.borders.left.is_none() && cell.borders.right.is_none());
        let reach = |beside: &mut dyn Iterator<Item = (u32, usize)>| {
            let (mut extra, mut lines, mut last) = (0., Vec::new(), key.3);
            for (col, _) in beside.take_while(|&(col, part)| part == segment && empty(col)) {
                if extra >= need {
                    break;
                }
                if plain(last) && plain(col) {
                    lines.push(extra);
                }
                extra += width(col);
                last = col;
            }
            (extra, lines)
        };
        if align != H::Right {
            (room.right, room.right_lines) = reach(&mut columns[start + 1..].iter().copied());
        }
        if align != H::Left {
            (room.left, room.left_lines) = reach(&mut columns[..start].iter().rev().copied());
        }
    }
    (align != H::Left || room.right > 0.).then_some(room)
}

impl Overflow {
    /// Paper over the gridlines the text runs across, no wider than the text: Excel leaves them out under it.
    /// Positions are taken from the end of the text that the alignment holds in place.
    fn paper(&self, align: H, cell: f64) -> Option<String> {
        let inset = "var(--dna-gap-1) - var(--dna-cell-indent, 0px)";
        let position = |line: &f64, right: bool| match align {
            H::Left => format!("left calc({}px - {inset}) top", cell - 1. + line),
            H::Right => format!("right calc({}px - {inset}) top", cell - 1. + line),
            _ => format!("calc(50% {} {}px) top", if right { '+' } else { '-' }, line + cell / 2.),
        };
        let lines: Vec<_> = self.right_lines.iter().map(|line| position(line, true))
            .chain(self.left_lines.iter().map(|line| position(line, false)))
            .map(|at| format!("linear-gradient(var(--dna-paper), var(--dna-paper)) {at} / 1px 100% no-repeat"))
            .collect();
        (!lines.is_empty()).then(|| lines.join(", "))
    }
}

/// Text drawn past its cell. The outer box is the space it may take and clips it there; the cells under it keep
/// the pointer.
pub(super) fn overflow_text(
    text: String,
    room: &Overflow,
    align: H,
    cell: f64,
    stale: bool,
    strike: Option<&'static str>,
) -> AnyView {
    let Overflow { left, right, .. } = *room;
    view! {
        <span class="dna-overflow-text"
            style:justify-content=match align { H::Left => "flex-start", H::Right => "flex-end", _ => "center" }
            style:margin-left=format!("calc(-1 * var(--dna-gap-1) - {left}px)")
            style:width=format!("calc(100% + 2 * var(--dna-gap-1) + {}px)", left + right)
            style:padding-left=format!("calc(var(--dna-gap-1) + {left}px)")
            style:padding-right=format!("calc(var(--dna-gap-1) + {right}px)")>
            <span class:dna-stale-text=stale style:text-decoration-line=strike
                style:background=room.paper(align, cell)>{text}</span>
        </span>
    }
    .into_any()
}

/// The caret under a double-click in a cell, also in text drawn past the cell, which leaves the pointer alone.
pub(super) fn caret(event: &leptos::ev::MouseEvent) -> Option<(String, u32)> {
    let text = event.target()
        .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
        .and_then(|cell| cell.query_selector(".dna-overflow-text").ok().flatten())
        .and_then(|text| text.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(text) = &text {
        let _ = text.style().set_property("pointer-events", "auto");
    }
    let caret = caret_at_pointer(event);
    if let Some(text) = &text {
        let _ = text.style().remove_property("pointer-events");
    }
    caret
}

fn copies(width: f64, unit: f64) -> usize {
    if unit <= 0. {
        return 1;
    }
    (width / unit).floor().clamp(1., 4096.) as usize
}

/// Layout uses the Normal digit pitch. Use sheet pixels here, before
/// the print preview's transform, and after the worksheet view's zoom.
#[derive(Clone, Copy)]
pub(super) struct NumberFit {
    pub general: bool,
    pub digit: f64,
    pub zoom: f64,
}

impl NumberFit {
    fn available(self, content: f64) -> f64 {
        // CSS keeps the two insets and grid line fixed as the sheet zooms.
        // Allow for the scaled five-pixel column margin when fitting text.
        (content + 5. * (1. - self.zoom)).max(0.)
    }

    fn mask_pitch(self) -> f64 {
        (self.digit * self.zoom).round().max(1.)
    }

    // Excel 16.0.20625, dc-edciq. Fractional zoom can lose a digit
    // even when a continuously scaled browser font still fits. Budget
    // whole pixel positions for digits and scientific notation. Leave
    // other glyphs and integer pitches to the mounted span.
    fn minimum(self, text: &str) -> f64 {
        // The grid sets the font size to twice the Normal digit.
        let pitch = (2. * self.digit * self.zoom).round() / 2.;
        if pitch.fract() == 0. {
            return 0.;
        }
        let scientific = self.general && text.contains(['E', 'e']);
        text.chars().map(|ch| match ch {
            '0'..='9' => pitch.ceil(),
            'E' | 'e' | '-' | '+' | '.' if scientific => pitch.ceil(),
            '.' | ',' | ':' | '/' | '-' | ' ' => (pitch / 2.).ceil(),
            _ => 0.,
        }).sum()
    }
}

fn fit_number(text: &str, fit: NumberFit, content: f64, measure: &dyn Fn(&str) -> f64) -> String {
    let width = fit.available(content);
    if fit.general && let Some(narrower) = calc_skin::narrow_general(text, width.min(content), &|candidate| {
        measure(candidate).max(fit.minimum(candidate))
    }) {
        return narrower;
    }
    "#".repeat(copies(width, fit.mask_pitch()))
}

/// A mounted span gives the actual content box after zoom, borders, indent and merged columns.
/// Measure alternative number strings only when the original overflows. Keep the source text
/// intact for the formula bar, clipboard and AutoFit.
pub(super) fn fitted(
    text: String,
    number: Option<NumberFit>,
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
        let content = f64::from(container.client_width());
        if let Some(fit) = number.filter(|fit| {
            unit > width || (!shrink && fit.minimum(&text) > fit.available(content)) || text == "#####"
        }) {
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
            let shown = fit_number(&text, fit, content, &|candidate| {
                probe.set_text_content(Some(candidate));
                probe.get_bounding_client_rect().width() * content / width
            });
            probe.remove();
            if shown.starts_with('#') {
                // In a proportional fallback font a hash can be much wider
                // than a digit. Use one fixed-width glyph per mask position.
                let style = web_sys::HtmlElement::style(&span);
                let pitch = fit.mask_pitch().min(content / shown.len() as f64);
                let _ = style.set_property("font-family", "monospace");
                let _ = style.set_property("font-size", &format!("{}px", 2. * pitch));
            }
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

    fn blank(at: Key) -> WorkbookCell {
        WorkbookCell {
            at,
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
            alignment: Default::default(),
            general_number: false,
            wrap_text: false,
            font_effects: Default::default(),
            font_color: None,
            solid_fill: None,
            conditional_fill: None,
            pivot_reference: None,
            hyperlink: None,
            review: None,
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn across_uses_visible_blanks_in_the_same_region_and_stops_before_a_merge() {
        let key = |column| Key(1, 0, 1, column);
        let mut blank = blank(key(2));
        blank.alignment.horizontal = H::CenterAcrossSelection;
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
    fn long_text_reaches_over_empty_cells_to_the_first_content_merge_or_pane_edge() {
        let key = |column| Key(1, 0, 1, column);
        let mut full = blank(key(6));
        full.input = "=\"\"".into();
        full.shown.value = RawValue::Text(Vec::new());
        let mut filled = blank(key(4));
        filled.solid_fill = Some([255, 255, 0]);
        let cells = BTreeMap::from([(key(6), &full), (key(4), &filled)]);
        let columns: Vec<_> = (1..=7).map(|column| (column, 0)).collect();
        let slots = BTreeMap::new();
        let long = "x".repeat(100);
        let at = |column, text: &str, align, columns: &[(u32, usize)], slots: &BTreeMap<_, _>| {
            overflow(key(column), text, align, false, 14., columns, &cells, slots, |_| 50.)
        };
        // A formula that returns empty text still holds its cell. The line beside a filled cell stays.
        let right = at(3, &long, H::Left, &columns, &slots).unwrap();
        assert_eq!((right.left, right.right), (0., 100.));
        assert!(right.left_lines.is_empty() && right.right_lines.is_empty());
        let left = at(3, &long, H::Right, &columns, &slots).unwrap();
        assert_eq!((left.left, left.right, left.left_lines), (100., 0., vec![0., 50.]));
        let both = at(5, &long, H::Center, &columns, &slots).unwrap();
        assert_eq!((both.left, both.right), (200., 0.));
        // It reads no further than the text can reach.
        assert_eq!(at(1, "xxxxxxx", H::Left, &columns, &slots).unwrap().right, 100.);
        // Text that fits, numbers' own alignments and a neighbour with content leave the cell as it is.
        assert_eq!(at(3, "x", H::Left, &columns, &slots), None);
        assert_eq!(at(3, &long, H::Fill, &columns, &slots), None);
        assert_eq!(at(5, &long, H::Left, &columns, &slots), None);
        assert_eq!(at(7, &long, H::Right, &columns, &slots).unwrap().left, 0.);
        // The frozen pane's edge and a merge end the run.
        let panes = [(1, 0), (2, 0), (3, 1), (4, 1)];
        assert_eq!(at(1, &long, H::Left, &panes, &slots).unwrap().right, 50.);
        let merge = calc_skin::grid::Area(key(3), key(4));
        let slots = merged::slots(&[merge], &[(1, 0)], &columns);
        assert_eq!(at(1, &long, H::Left, &columns, &slots).unwrap().right, 50.);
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
        let normal = NumberFit { general: true, digit: 7., zoom: 1. };
        let fixed = NumberFit { general: false, ..normal };
        assert_eq!(fit_number("123456789012", normal, 56., &measure), "1.23E+11");
        assert_eq!(fit_number("123456789012", normal, 28., &measure), "####");
        assert_eq!(fit_number("1234.500", fixed, 36., &measure), "#####");
        assert_eq!(fit_number("12/14/2026", fixed, 30., &measure), "####");
        assert_eq!(fit_number("12/14/2026", fixed, 2., &measure), "#");
    }

    // dc-edciq, Excel 16.0.20625. A fallback font has a wider hash
    // and continuously scalable digits. The worksheet uses pixel steps.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn zoom_changes_the_visible_precision_and_the_number_of_hashes() {
        for (zoom, scientific, mask) in [
            (1., "1.23457E+11", "###"),
            (1.5, "1.2346E+11", "##"),
            (0.75, "1.235E+11", "###"),
        ] {
            let measure = |s: &str| if s == "#" { 9. * zoom } else { 6.9 * s.len() as f64 * zoom };
            let fit = |text, general, pixels: f64| {
                fit_number(text, NumberFit { general, digit: 7., zoom }, pixels * zoom - 5., &measure)
            };
            assert_eq!(fit("1.23457E+11", true, 84.), scientific);
            assert_eq!(fit("123456789012", false, 26.), mask);
            assert_eq!(fit("2024-01-31", false, 26.), mask);
            let morning = "2026/12/15 07:05";
            let date = NumberFit { general: false, digit: 7., zoom };
            let content = (109. * zoom).round() - 5.;
            assert_eq!(date.minimum(morning) > date.available(content), zoom == 0.75);
            if zoom == 0.75 {
                assert_eq!(fit("2025/12/15 12:00", false, 109.), "#".repeat(15));
                assert_eq!(fit(morning, false, 109.), "#".repeat(15));
            }
        }
    }

}
