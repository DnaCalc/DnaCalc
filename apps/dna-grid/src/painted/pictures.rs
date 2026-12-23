//! Icons, sparklines and checkboxes, drawn by the browser from their SVG at the size they have on the screen.

use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use leptos::web_sys::{HtmlImageElement, OffscreenCanvas, OffscreenCanvasRenderingContext2d};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// A drawing at one size in screen pixels.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Drawing {
    /// The address that holds the whole SVG.
    pub source: String,
    pub width: i32,
    pub height: i32,
}

/// What is known of a drawing.
enum Known {
    /// It was asked for.
    Asked,
    /// Its pixels, red, green and blue already times their opacity. `None` where the browser cannot draw it.
    Drawn(Option<Rc<[u8]>>),
}

#[derive(Default)]
pub(super) struct Pictures {
    known: RefCell<BTreeMap<Drawing, Known>>,
    wanted: RefCell<Vec<Drawing>>,
    lacking: Cell<bool>,
}

impl Pictures {
    /// How many are kept. A sheet with more on the screen draws them again as it scrolls.
    const MOST: usize = 4096;

    /// The drawing's pixels. One that is not known is asked for, and [`Self::lacking`] then says that it is still to come.
    pub fn pixels(&self, drawing: &Drawing) -> Option<Rc<[u8]>> {
        match self.known.borrow().get(drawing) {
            Some(Known::Drawn(pixels)) => pixels.clone(),
            Some(Known::Asked) => {
                self.lacking.set(true);
                None
            }
            None => {
                self.lacking.set(true);
                self.wanted.borrow_mut().push(drawing.clone());
                None
            }
        }
    }

    pub fn begin(&self) {
        self.lacking.set(false);
    }

    pub fn lacking(&self) -> bool {
        self.lacking.get()
    }

    /// Has those wanted by now drawn, and calls `arrived` once, when the last of them is.
    pub fn fetch(self: &Rc<Self>, arrived: impl Fn() + 'static) {
        let mut wanted = std::mem::take(&mut *self.wanted.borrow_mut());
        wanted.sort();
        wanted.dedup();
        if wanted.is_empty() {
            return;
        }
        {
            let mut known = self.known.borrow_mut();
            if known.len() + wanted.len() > Self::MOST {
                known.retain(|_, known| matches!(known, Known::Asked));
            }
            known.extend(wanted.iter().map(|drawing| (drawing.clone(), Known::Asked)));
        }
        let left = Rc::new(Cell::new(wanted.len()));
        let arrived = Rc::new(arrived);
        for drawing in wanted {
            let done = {
                let (here, left, arrived, drawing) = (self.clone(), left.clone(), arrived.clone(), drawing.clone());
                move |pixels: Option<Rc<[u8]>>| {
                    here.known.borrow_mut().insert(drawing, Known::Drawn(pixels));
                    left.set(left.get() - 1);
                    if left.get() == 0 {
                        arrived();
                    }
                }
            };
            let Ok(image) = HtmlImageElement::new() else {
                queue_microtask(move || done(None));
                continue;
            };
            let (shown, size) = (image.clone(), (drawing.width, drawing.height));
            // One of the two happens, and either gives the function back.
            let ended = Closure::once_into_js(move |event: leptos::web_sys::Event| {
                done(if event.type_() == "load" { pixels(&shown, size) } else { None });
            });
            image.set_onload(Some(ended.unchecked_ref()));
            image.set_onerror(Some(ended.unchecked_ref()));
            image.set_src(&drawing.source);
        }
    }
}

fn pixels(image: &HtmlImageElement, (width, height): (i32, i32)) -> Option<Rc<[u8]>> {
    let canvas = OffscreenCanvas::new(width as u32, height as u32).ok()?;
    let context: OffscreenCanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    let (wide, high) = (f64::from(width), f64::from(height));
    context.draw_image_with_html_image_element_and_dw_and_dh(image, 0., 0., wide, high).ok()?;
    let mut pixels = context.get_image_data(0., 0., wide, high).ok()?.data().0;
    for pixel in pixels.chunks_exact_mut(4) {
        let opacity = u16::from(pixel[3]);
        pixel[..3].iter_mut().for_each(|part| *part = ((u16::from(*part) * opacity + 127) / 255) as u8);
    }
    Some(pixels.into())
}
