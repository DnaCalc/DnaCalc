//! Text that has to fit its cell: numbers that are shortened or masked, shrunk text and repeated text.
//!
//! Only the page knows how wide its text is, and it lays the whole sheet out again to answer after any change. So all
//! cells drawn together are measured together: a page of numbers needs two layouts, not two for each number.

use super::alignment::{NumberFit, copies, fit_number};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{self, HtmlElement, HtmlSpanElement};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// One drawn text that waits to be measured.
struct Text {
    span: HtmlSpanElement,
    text: String,
    number: Option<NumberFit>,
    fill: bool,
    shrink: bool,
    displayed: RwSignal<String>,
}

/// Its measures, in the page's pixels.
struct Measured {
    container: HtmlElement,
    /// The cell's content box on the screen and in its own pixels, and what an icon leaves of it on the screen.
    whole: f64,
    inside: f64,
    icon: f64,
    width: f64,
    unit: f64,
}

thread_local! {
    static WAITING: RefCell<Vec<Text>> = const { RefCell::new(Vec::new()) };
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
        let first = WAITING.with_borrow_mut(|waiting| {
            waiting.push(Text { span, text, number, fill, shrink, displayed });
            waiting.len() == 1
        });
        if first {
            // Before the browser paints, and after the other cells of this frame are drawn.
            queue_microtask(|| fit(WAITING.take()));
        }
    });
    view! {
        <span class="dna-fit-text" class:dna-stale-text=stale style:text-decoration-line=strike>
            <span node_ref=run>{displayed}</span>
        </span>
    }
    .into_any()
}

fn fit(texts: Vec<Text>) {
    for text in &texts {
        // The page keeps a cell's element when its text or font changes. What an earlier mask or shrink set on it
        // must not reach the new text (dc-12hni).
        for property in ["font-family", "letter-spacing", "font-size-adjust", "line-height", "font-size"] {
            let _ = HtmlElement::style(&text.span).remove_property(property);
        }
    }
    let measured: Vec<Option<Measured>> = texts.iter().map(measure).collect();
    let mut numbers = Vec::new();
    for (text, at) in texts.iter().zip(&measured) {
        let Some(at) = at else { continue };
        if text.shrink && at.width > 0. && at.unit > at.width && !(text.number.is_some() && text.text == "#####") {
            shrink(&text.span, at.width, at.unit);
            continue;
        }
        // The box of a number is wider than its cell's content by the slack (`.dna-number > .dna-fit-text`): a number
        // that needs it is still shown, but a shortened one and the mask leave it free.
        let content = (at.inside - at.icon - text.number.map_or(0., |fit| fit.slack)).max(1.);
        if let Some(fit) = text.number.filter(|fit| {
            at.unit > at.width || (!text.shrink && fit.minimum(&text.text) > fit.available(content)) || text.text == "#####"
        }) {
            numbers.push((text, at, fit, content));
        } else if text.fill {
            let count = copies(at.width, at.unit).min((65536 / text.text.len().max(1)).max(1));
            if count > 1 {
                text.displayed.try_set(text.text.repeat(count));
            }
        }
    }
    let widths = Widths::of(&numbers.iter().map(|(text, at, ..)| (&at.container, text.text.as_str())).collect::<Vec<_>>());
    for (index, (text, at, fit, content)) in numbers.into_iter().enumerate() {
        let shown = fit_number(&text.text, fit, content, &|candidate| widths.of_text(index, candidate) * at.inside / at.whole);
        if shown.starts_with('#') {
            // In a proportional fallback font a hash can be much wider
            // than a digit. Use one fixed-width glyph per mask position.
            let style = HtmlElement::style(&text.span);
            let pitch = fit.mask_pitch().min(content / shown.len() as f64);
            let _ = style.set_property("font-family", "monospace");
            let _ = style.set_property("letter-spacing", "0");
            let _ = style.set_property("font-size-adjust", "ch-width 0.5");
            // The other font's baseline must not make the row taller.
            let _ = style.set_property("line-height", "0");
            let _ = style.set_property("font-size", &format!("{}px", 2. * pitch));
        }
        // The cell may have gone since it was drawn.
        text.displayed.try_set(shown);
    }
}

fn measure(text: &Text) -> Option<Measured> {
    let container = text.span.parent_element()?.dyn_into::<HtmlElement>().ok()?;
    let whole = container.get_bounding_client_rect().width();
    let inside = f64::from(container.client_width());
    // An icon in the cell leaves the number less room: Excel shows # there.
    let icon = text.number.map_or(0., |fit| fit.icon).min(inside);
    let width = if inside > 0. { whole * (inside - icon) / inside } else { whole };
    let unit = text.span.get_bounding_client_rect().width();
    (whole > 0. && unit > 0.).then_some(Measured { container, whole, inside, icon, width, unit })
}

/// Match the render plan's display-only shrink. Font hinting can
/// change the advance at the new size, so measure the result again.
/// An unshowable date still needs a mask at the normal size.
fn shrink(span: &HtmlSpanElement, width: f64, unit: f64) {
    let mut percent = 100. * width / unit;
    for _ in 0..4 {
        let _ = HtmlElement::style(span).set_property("font-size", &format!("{percent}%"));
        let measured = span.get_bounding_client_rect().width();
        if measured <= width {
            break;
        }
        percent *= width / measured * 0.995;
    }
}

/// The widths on the screen of single characters in the fonts of some cells. Cells have neither ligatures nor
/// kerning, so a text is as wide as its characters together.
struct Widths {
    /// For each cell, its font.
    fonts: Vec<usize>,
    widths: BTreeMap<(usize, char), f64>,
}

/// How often a character stands in its probe, because the browser rounds a box to parts of a pixel.
const REPEATED: usize = 16;

impl Widths {
    fn of(cells: &[(&HtmlElement, &str)]) -> Self {
        let mut known = BTreeMap::new();
        let mut wanted: Vec<(&HtmlElement, BTreeSet<char>)> = Vec::new();
        let fonts: Vec<usize> = cells.iter().map(|&(container, text)| {
            let font = *known.entry(font(container)).or_insert_with(|| {
                // A shorter form of a number uses these.
                wanted.push((container, "0123456789E+-.#".chars().collect()));
                wanted.len() - 1
            });
            wanted[font].1.extend(text.chars());
            font
        }).collect();
        let probes: Vec<_> = wanted.iter().enumerate().flat_map(|(font, (container, characters))| {
            characters.iter().filter_map(move |&character| {
                let probe = container.owner_document()?.create_element("span").ok()?;
                probe.set_class_name("dna-width-probe");
                probe.set_text_content(Some(&String::from(character).repeat(REPEATED)));
                container.append_child(&probe).ok()?;
                Some(((font, character), probe))
            })
        }).collect();
        let widths = probes.iter().map(|(key, probe)| (*key, probe.get_bounding_client_rect().width() / REPEATED as f64)).collect();
        for (_, probe) in probes {
            probe.remove();
        }
        Self { fonts, widths }
    }

    fn of_text(&self, cell: usize, text: &str) -> f64 {
        text.chars().map(|character| self.widths.get(&(self.fonts[cell], character)).copied().unwrap_or(f64::INFINITY)).sum()
    }
}

/// What decides how wide a character is.
fn font(element: &HtmlElement) -> String {
    let style = web_sys::window().and_then(|window| window.get_computed_style(element).ok().flatten());
    let value = |property: &str| style.as_ref().and_then(|style| style.get_property_value(property).ok()).unwrap_or_default();
    ["font-family", "font-size", "font-weight", "font-style", "font-size-adjust", "letter-spacing", "word-spacing"].map(value).join(";")
}
