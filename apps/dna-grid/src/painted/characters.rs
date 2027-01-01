//! The characters the painter has by now, and where they come from.
//!
//! The host draws them (`characters` beside the page: Windows' own drawing in the Windows app and server, the computer's
//! font files elsewhere). It says so in the page (desktop-bridge.js). Without it the browser draws them ([`super::drawn`]).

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

fn host_draws() -> bool {
    leptos::web_sys::window().is_some_and(|window| js_sys::Reflect::has(&window, &"__dnacalcNative".into()).unwrap_or(false))
}

#[derive(Default)]
pub(super) struct Characters {
    known: RefCell<BTreeMap<Font, Known>>,
    wanted: RefCell<BTreeMap<Font, BTreeSet<char>>>,
    contrast: Cell<Option<u16>>,
    /// Whether this page has no host that draws characters.
    alone: Cell<bool>,
    refused: Cell<bool>,
    lacking: Cell<bool>,
    /// How often they were forgotten. An answer from before is none.
    age: Cell<u32>,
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

    /// Whether nobody can draw characters here.
    pub fn refused(&self) -> bool {
        self.refused.get()
    }

    /// The page draws in other fonts from now on.
    pub fn forget(&self) {
        self.age.set(self.age.get() + 1);
        self.known.borrow_mut().clear();
        self.wanted.borrow_mut().clear();
    }

    /// Whether the browser draws them.
    pub fn alone(&self) -> bool {
        self.alone.get()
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
        let wanted = Wanted { family: font.family.clone(), pixels: font.pixels, bold: font.bold, italic: font.italic, characters: characters.to_vec(),
            stand_in: dna_kit::fonts::own_for(&font.family).is_some() && untrack(dna_kit::fonts::prefers_own) };
        if self.alone.get() || !host_draws() {
            self.draw(font, &wanted);
            return queue_microtask(arrived);
        }
        let question = || {
            let request = XmlHttpRequest::new().ok()?;
            request.open("GET", &format!("characters?{}", wanted.query())).ok()?;
            request.set_response_type(XmlHttpRequestResponseType::Arraybuffer);
            Some(request)
        };
        let Some(request) = question() else {
            self.draw(font, &wanted);
            return queue_microtask(arrived);
        };
        let (here, font, answer, age) = (self.clone(), font.clone(), request.clone(), self.age.get());
        let done = Closure::once_into_js(move || {
            if here.age.get() != age {
                return;
            }
            let bytes = answer.response().ok().filter(|_| answer.status().is_ok_and(|status| status == 200))
                .and_then(|body| body.dyn_into::<js_sys::ArrayBuffer>().ok()).map(|body| js_sys::Uint8Array::new(&body).to_vec());
            match bytes.as_deref().and_then(Set::read) {
                Some(set) => here.take(&font, &wanted.characters, set),
                None => here.draw(&font, &wanted),
            }
            arrived();
        });
        request.set_onloadend(Some(done.unchecked_ref()));
        let _ = request.send();
    }

    /// Lets the browser draw them.
    fn draw(&self, font: &Font, wanted: &Wanted) {
        self.alone.set(true);
        match super::drawn::draw(wanted) {
            Some(set) => self.take(font, &wanted.characters, set),
            None => self.refused.set(true),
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
