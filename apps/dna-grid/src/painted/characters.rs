//! The characters the painter has by now, and where they come from.
//!
//! The host draws them (`characters` beside the page: Windows' own drawing in the Windows app and server, the computer's
//! font files elsewhere). A page without that host gets none, and today's table stays in view.

use super::{cells::Widths, list::Font};
use calc_glyphs::{Glyph, Line, Set, Wanted};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use leptos::web_sys::{XmlHttpRequest, XmlHttpRequestResponseType};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// One font's characters. `None` is one that the host has not got.
#[derive(Default)]
struct Known {
    lines: Option<(Line, Line)>,
    glyphs: BTreeMap<char, Option<Glyph>>,
    asked: BTreeSet<char>,
}

#[derive(Default)]
pub(super) struct Characters {
    known: RefCell<BTreeMap<Font, Known>>,
    wanted: RefCell<BTreeMap<Font, BTreeSet<char>>>,
    contrast: Cell<Option<u16>>,
    refused: Cell<bool>,
    lacking: Cell<bool>,
}

impl Widths for Characters {
    fn width(&self, font: &Font, character: char) -> Option<i32> {
        let known = self.known.borrow();
        let found = known.get(font);
        match found.and_then(|known| known.glyphs.get(&character)) {
            Some(glyph) => glyph.as_ref().map(|glyph| i32::from(glyph.advance)),
            None => {
                self.lacking.set(true);
                if !found.is_some_and(|known| known.asked.contains(&character)) {
                    self.wanted.borrow_mut().entry(font.clone()).or_default().insert(character);
                }
                None
            }
        }
    }

    fn lines(&self, font: &Font) -> Option<(Line, Line)> {
        self.known.borrow().get(font)?.lines
    }
}

impl Characters {
    pub fn glyph<T>(&self, font: &Font, character: char, read: impl FnOnce(&Glyph) -> T) -> Option<T> {
        self.known.borrow().get(font)?.glyphs.get(&character)?.as_ref().map(read)
    }

    /// Counts from here on whether a character is missing that is still to come.
    pub fn begin(&self) {
        self.lacking.set(false);
    }

    pub fn lacking(&self) -> bool {
        self.lacking.get()
    }

    /// The contrast of the machine that drew them, once one set is here.
    pub fn contrast(&self) -> Option<u16> {
        self.contrast.get()
    }

    /// Whether this page has no host that draws characters.
    pub fn refused(&self) -> bool {
        self.refused.get()
    }

    /// Asks for what is wanted by now, and calls `arrived` for each answer.
    pub fn fetch(self: &Rc<Self>, arrived: impl Fn() + Clone + 'static) {
        for (font, mut characters) in std::mem::take(&mut *self.wanted.borrow_mut()) {
            if self.refused.get() {
                return;
            }
            {
                let mut known = self.known.borrow_mut();
                let known = known.entry(font.clone()).or_default();
                if known.asked.is_empty() {
                    // Most sheets need most of these, and one question is as quick for all of them.
                    characters.extend(' '..='~');
                }
                known.asked.extend(&characters);
            }
            let characters: Vec<char> = characters.into_iter().collect();
            for some in characters.chunks(Wanted::MOST) {
                self.ask(&font, some, arrived.clone());
            }
        }
    }

    fn ask(self: &Rc<Self>, font: &Font, characters: &[char], arrived: impl Fn() + 'static) {
        let wanted = Wanted { family: font.family.clone(), pixels: font.pixels, bold: font.bold, italic: font.italic, characters: characters.to_vec() };
        let Ok(request) = XmlHttpRequest::new() else { return self.refused.set(true) };
        if request.open("GET", &format!("characters?{}", wanted.query())).is_err() {
            return self.refused.set(true);
        }
        request.set_response_type(XmlHttpRequestResponseType::Arraybuffer);
        let (here, font, answer) = (self.clone(), font.clone(), request.clone());
        let done = Closure::once_into_js(move || {
            let bytes = answer.response().ok().filter(|_| answer.status().is_ok_and(|status| status == 200))
                .and_then(|body| body.dyn_into::<js_sys::ArrayBuffer>().ok()).map(|body| js_sys::Uint8Array::new(&body).to_vec());
            match bytes.as_deref().and_then(Set::read) {
                Some(set) => here.take(&font, &wanted.characters, set),
                None => here.refused.set(true),
            }
            arrived();
        });
        request.set_onloadend(Some(done.unchecked_ref()));
        if request.send().is_err() {
            self.refused.set(true);
        }
    }

    fn take(&self, font: &Font, asked: &[char], mut set: Set) {
        self.contrast.set(Some(set.contrast));
        let mut known = self.known.borrow_mut();
        let known = known.entry(font.clone()).or_default();
        known.lines = Some((set.underline, set.strike));
        known.glyphs.extend(asked.iter().map(|&c| (c, set.glyphs.remove(&c))));
    }
}

/// Changes with every answer.
pub(super) type Arrived = RwSignal<u64>;
