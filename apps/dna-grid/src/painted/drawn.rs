//! Characters drawn by the browser itself, for a page that has no host to draw them.
//!
//! The browser draws each one black on white in a hidden canvas, in the font and at the size the table shows, and its
//! smoothing is read back in the painter's seven steps.

use calc_glyphs::{Blend, Glyph, Line, Set, Wanted};
use calc_skin::CellFace;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys::{OffscreenCanvas, OffscreenCanvasRenderingContext2d};

/// Windows' own contrast, which the painter mixes with.
const CONTRAST: u16 = 1200;
/// The widest canvas used, in pixels.
const WIDEST: usize = 4096;

/// How many of 6 samples a pixel of black text on white stands for.
fn steps() -> [u8; 256] {
    let blend = Blend::new(f64::from(CONTRAST) / 1000.);
    let shades: [u8; 7] = std::array::from_fn(|level| blend.mix(0, 255, level as u8));
    std::array::from_fn(|seen| (0..7).min_by_key(|&level| shades[level].abs_diff(seen as u8)).unwrap_or(0) as u8)
}

/// The lines under and through the text of a font `pixels` high.
fn lines(pixels: u16) -> (Line, Line) {
    let em = f64::from(pixels);
    let thick = (em / 15.).round().max(1.) as u16;
    (Line { top: (em * 0.1).round().max(1.) as i16, thick }, Line { top: -(em * 0.25).round() as i16, thick })
}

fn family(face: &CellFace) -> String {
    let own: String = face.name.chars().filter(|c| !c.is_control()).map(|c| format!("\\{:x} ", u32::from(c))).collect();
    if own.is_empty() { face.stand_in().into() } else { format!("'{own}',{}", face.stand_in()) }
}

fn canvas(width: u32, height: u32) -> Option<OffscreenCanvasRenderingContext2d> {
    let options = js_sys::Object::new();
    for (name, value) in [("alpha", false), ("willReadFrequently", true)] {
        js_sys::Reflect::set(&options, &name.into(), &value.into()).ok()?;
    }
    let canvas = OffscreenCanvas::new(width, height).ok()?;
    canvas.get_context_with_context_options("2d", &options).ok()??.dyn_into().ok()
}

pub(super) fn draw(wanted: &Wanted) -> Option<Set> {
    let face = CellFace { name: wanted.family.clone(), size: 11. };
    let em = f64::from(wanted.pixels);
    let (side, above) = (usize::from(wanted.pixels) / 2 + 2, usize::from(wanted.pixels) * 5 / 4 + 2);
    let (wide, high) = (side * 2 + usize::from(wanted.pixels) * 3 / 2, above + usize::from(wanted.pixels) * 3 / 4);
    let across = (WIDEST / wide).clamp(1, 64);
    let context = canvas((across * wide) as u32, high as u32)?;
    let font = |size: f64| format!("{} {} {size}px {}", if wanted.italic { "italic" } else { "normal" },
        if wanted.bold { "bold" } else { "normal" }, family(&face));
    context.set_font(&font(em));
    let width = |text: &str| Some(context.measure_text(text).ok()?.width());
    // A stand-in is sized until its digits are as wide as the font's own, as in the table.
    if let Some(digit) = face.digit_share() {
        let seen = width("0")?;
        if seen > 0. && !wanted.bold && (seen - digit * em).abs() > 0.01 * em {
            context.set_font(&font(em * digit * em / seen));
        }
    }
    let steps = steps();
    let (underline, strike) = lines(wanted.pixels);
    let mut set = Set { contrast: CONTRAST, underline, strike, glyphs: Default::default() };
    for some in wanted.characters.chunks(across) {
        context.set_fill_style_str("#fff");
        context.fill_rect(0., 0., (across * wide) as f64, high as f64);
        context.set_fill_style_str("#000");
        for (at, c) in some.iter().enumerate() {
            context.fill_text(c.encode_utf8(&mut [0; 4]), (at * wide + side) as f64, above as f64).ok()?;
        }
        let picture = context.get_image_data(0., 0., (across * wide) as f64, high as f64).ok()?.data();
        for (at, &c) in some.iter().enumerate() {
            let levels: Vec<[u8; 3]> = (0..high).flat_map(|y| (0..wide).map(move |x| 4 * (y * across * wide + at * wide + x)))
                .map(|place| std::array::from_fn(|part| steps[usize::from(picture[place + part])])).collect();
            let advance = match face.known_advance(c, em, !wanted.bold && !wanted.italic) {
                Some(known) => known,
                None => width(c.encode_utf8(&mut [0; 4]))?.round(),
            };
            set.glyphs.insert(c, Glyph::trimmed(-(side as i32), -(above as i32), wide, &levels, advance as i32));
        }
    }
    Some(set)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn dc_bh2hz_the_browsers_smoothing_becomes_the_painters_steps() {
        let steps = steps();
        assert_eq!((steps[255], steps[0]), (0, 6));
        assert!(steps.is_sorted_by(|a, b| a >= b));
        assert_eq!([219, 182, 144, 102, 58].map(|seen| steps[seen]), [1, 2, 3, 4, 5]);
        assert_eq!(lines(15), (Line { top: 2, thick: 1 }, Line { top: -4, thick: 1 }));
    }
}
