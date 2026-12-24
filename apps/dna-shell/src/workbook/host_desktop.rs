//! The window as one of the tiles of a desktop: its small form, and the desktop's own colors.
//!
//! The small form is the cells and the formula bar. Excel's key for it is Ctrl+Shift+F1, which hides the ribbon and the
//! status bar. On a desktop that tiles its windows a narrow or low tile takes it by itself, because there the person does
//! not choose the size; the key still changes it, until the tile gets another size. Alt brings the ribbon back for as long
//! as the key tips are up.
//!
//! What the page knows of the desktop comes from the program (`window.__dnacalcHostDesktop`, web/desktop-bridge.js). In a
//! browser and on Windows there is none, and only the key works.

use dna_kit::{Session, ViewCommand};
use leptos::prelude::*;

pub(super) const SMALL: &str = "shell.small-form";
pub(super) const FOLLOW: &str = "shell.follow-desktop";
/// Below either, in CSS pixels, a tile has no room for the ribbon and still enough cells.
#[cfg(any(target_arch = "wasm32", test))]
const LEAST: (f64, f64) = (720., 420.);

#[derive(Clone, Copy)]
struct Tile {
    /// The desktop gave the window less room than the full form needs.
    tight: RwSignal<bool>,
    /// What the person chose for this size.
    chosen: RwSignal<Option<bool>>,
    follows: RwSignal<bool>,
}

impl Default for Tile {
    fn default() -> Self {
        Self { tight: RwSignal::new(false), chosen: RwSignal::new(None), follows: RwSignal::new(page::follows()) }
    }
}

impl Tile {
    fn small(self) -> bool {
        self.chosen.get().unwrap_or_else(|| self.tight.get())
    }

    fn sized(self, tight: bool) {
        if self.tight.get_untracked() != tight {
            self.chosen.set(None);
            self.tight.set(tight);
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
fn is_tight(tiles: bool, width: f64, height: f64) -> bool {
    tiles && (width < LEAST.0 || height < LEAST.1)
}

pub(super) fn commands(session: Session) -> Vec<ViewCommand> {
    vec![
        ViewCommand::global(SMALL, "Show or hide the ribbon and the bars", &["Ctrl+Shift+F1"], move |_| {
            let tile = session.local::<Tile>();
            tile.chosen.set(Some(!untrack(|| tile.small())));
            Ok(())
        }),
        ViewCommand::global(FOLLOW, "Use the desktop's colors", &[], move |_| {
            if !page::offers_look() {
                return Err("This desktop does not say its colors.".into());
            }
            let follows = session.local::<Tile>().follows;
            follows.update(|follows| *follows = !*follows);
            page::follow(follows.get_untracked());
            Ok(())
        }),
    ]
}

/// The page's `data-small-form`: which bars are left out.
pub(super) fn small_form(session: Session) -> Option<&'static str> {
    if !session.local::<Tile>().small() || session.key_tip_path().is_some() {
        return None;
    }
    let sheets = session.summary().map_or(0, |book| book.sheets.iter().filter(|sheet| super::visible_tab(session, sheet)).count());
    Some(if sheets > 1 { "sheets" } else { "one-sheet" })
}

/// Whether the desktop has colors to follow, and whether they are followed.
pub(super) fn offers_look() -> bool {
    page::offers_look()
}

pub(super) fn follows(session: Session) -> bool {
    session.local::<Tile>().follows.get()
}

/// Watches the window's size for as long as the workbook is mounted.
pub(super) fn watch_size(session: Session) {
    let tile = session.local::<Tile>();
    let sized = move || {
        #[cfg(target_arch = "wasm32")]
        tile.sized(is_tight(page::tiles(), page::length("innerWidth"), page::length("innerHeight")));
        #[cfg(not(target_arch = "wasm32"))]
        tile.sized(false);
    };
    sized();
    let listener = window_event_listener_untyped("resize", move |_| sized());
    on_cleanup(move || listener.remove());
}

#[cfg(target_arch = "wasm32")]
mod page {
    use leptos::prelude::window;
    use leptos::wasm_bindgen::{JsCast, JsValue};
    use leptos::web_sys::js_sys::{Function, Reflect};

    fn desktop(member: &str) -> Option<(JsValue, JsValue)> {
        let desktop = Reflect::get(&window(), &"__dnacalcHostDesktop".into()).ok().filter(JsValue::is_object)?;
        let member = Reflect::get(&desktop, &member.into()).ok()?;
        Some((desktop, member))
    }

    fn call(member: &str, argument: &JsValue) -> Option<JsValue> {
        let (desktop, member) = desktop(member)?;
        member.dyn_into::<Function>().ok()?.call1(&desktop, argument).ok()
    }

    pub(super) fn tiles() -> bool {
        desktop("tiles").is_some_and(|(_, tiles)| tiles.is_truthy())
    }

    pub(super) fn offers_look() -> bool {
        desktop("look").is_some_and(|(_, look)| look.is_object())
    }

    pub(super) fn follows() -> bool {
        call("follows", &JsValue::UNDEFINED).is_none_or(|follows| follows.is_truthy())
    }

    pub(super) fn follow(follows: bool) {
        call("follow", &follows.into());
    }

    pub(super) fn length(member: &str) -> f64 {
        Reflect::get(&window(), &member.into()).ok().and_then(|length| length.as_f64()).unwrap_or(f64::MAX)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod page {
    pub(super) fn offers_look() -> bool {
        false
    }

    pub(super) fn follows() -> bool {
        true
    }

    pub(super) fn follow(_: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_tight_tile_takes_the_small_form_and_a_new_size_forgets_the_choice() {
        assert!(is_tight(true, 640., 900.) && is_tight(true, 1280., 300.));
        assert!(!is_tight(true, 1280., 700.) && !is_tight(false, 640., 300.));
        let owner = Owner::new();
        owner.with(|| {
            let tile = Tile::default();
            assert!(!tile.small());
            tile.sized(true);
            assert!(tile.small());
            tile.chosen.set(Some(false));
            tile.sized(true);
            assert!(!tile.small(), "the same tile keeps what the person chose");
            tile.sized(false);
            tile.sized(true);
            assert!(tile.small());
        });
    }
}
