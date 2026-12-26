//! Where an add-in's task pane is: what the add-in asks for ("place:" in xlcall.h) and what the person changes.
//!
//! The panes at the left, top and bottom stand over the room that the stage leaves free for them (workbook.css), and those
//! at the right in the dock there. So a pane that moves stays the same element: a web page in it would start again otherwise.

use crate::office_panes::POINTS;
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use serde_json::{Value, json};
use web_sys::{Element, HtmlElement, PointerEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dock {
    Left,
    Top,
    Right,
    Bottom,
    Floating,
}

impl Dock {
    const ALL: [(Self, &str); 5] =
        [(Self::Left, "left"), (Self::Top, "top"), (Self::Right, "right"), (Self::Bottom, "bottom"), (Self::Floating, "floating")];

    fn read(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known)| *known == name).map(|(dock, _)| *dock)
    }

    pub(crate) fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    /// Its depth is a height.
    pub(crate) fn flat(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

/// The panes at the left, top and bottom with their depths, the outermost first.
pub(crate) type Edges = RwSignal<Vec<(calc_skin::SurfaceId, Dock, f64)>>;

/// A pane that was asked to be larger than the window leaves a little of the sheet, and its own cross, in sight. Excel's
/// goes past the window's edge.
fn depth(dock: Dock, pixels: f64) -> String {
    format!("min({pixels}px, {})", if dock.flat() { "70vh" } else { "100vw - 4rem" })
}

fn sum(panes: &[(calc_skin::SurfaceId, Dock, f64)], at: Dock) -> String {
    let depths = panes.iter().filter(|(_, dock, _)| *dock == at).map(|(_, dock, pixels)| format!(" + {}", depth(*dock, *pixels)));
    format!("calc(0px{})", depths.collect::<String>())
}

/// The stage leaves the panes their room.
pub(crate) fn edges() -> Edges {
    let edges = Edges::new(Vec::new());
    Effect::new(move |_| {
        let Some(stage) = stage() else { return };
        for (dock, name) in [(Dock::Left, "--dna-panes-left"), (Dock::Top, "--dna-panes-top"), (Dock::Bottom, "--dna-panes-bottom")] {
            let _ = stage.style().set_property(name, &edges.with(|panes| sum(panes, dock)));
        }
    });
    edges
}

fn stage() -> Option<HtmlElement> {
    document().query_selector(".dna-book-stage").ok().flatten()?.dyn_into().ok()
}

/// Until the add-in has said a place, the pane is at the right and its cross closes it.
#[derive(Clone, Copy)]
pub(crate) struct PanePlace {
    id: calc_skin::SurfaceId,
    edges: Edges,
    said: RwSignal<Option<Said>>,
    /// The depth of a docked pane or the width of a floating one, in CSS pixels. The pane's edge changes it too.
    size: RwSignal<f64>,
    /// The height of the floating pane, in CSS pixels.
    tall: RwSignal<f64>,
    /// While the pointer holds the pane's edge or corner.
    sizing: RwSignal<Option<(f64, f64)>>,
    /// The upper left corner of the floating pane, once it has been moved.
    corner: RwSignal<Option<(f64, f64)>>,
    held: StoredValue<Option<Held>>,
    tell: Callback<Value>,
}

/// The pointer holds the title, or the lower right corner.
#[derive(Clone, Copy)]
struct Held {
    from: (f64, f64),
    /// What the pane's corner, or its size, was.
    was: (f64, f64),
    moved: bool,
}

/// Sizes in CSS pixels.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    visible: bool,
    dock: Dock,
    /// Where a double click takes it back to.
    home: Dock,
    restrict: String,
    depth: f64,
    floating: (f64, f64),
}

impl Said {
    fn size(&self) -> f64 {
        if self.dock == Dock::Floating { self.floating.0 } else { self.depth }
    }

    fn go(&mut self, dock: Dock) {
        self.dock = dock;
        if dock != Dock::Floating {
            self.home = dock;
        }
    }

    /// Whether the person may put it there.
    fn may(&self, dock: Dock) -> bool {
        match self.restrict.as_str() {
            "noChange" => false,
            "noHorizontal" => !dock.flat(),
            "noVertical" => !matches!(dock, Dock::Left | Dock::Right),
            _ => true,
        }
    }

    fn asked(&mut self, asked: &Value) {
        let size = |name: &str| asked[name].as_f64().filter(|size| *size > 0.).map(|size| size / POINTS);
        self.visible = asked["visible"].as_bool().unwrap_or(self.visible);
        if let Some(dock) = asked["dock"].as_str().and_then(Dock::read) {
            self.go(dock);
        }
        if let Some(restrict) = asked["restrict"].as_str() {
            self.restrict = restrict.into();
        }
        let (width, height) = (size("width"), size("height"));
        if self.dock.flat() {
            self.depth = height.unwrap_or(self.depth);
        } else {
            self.floating = (width.unwrap_or(self.floating.0), height.unwrap_or(self.floating.1));
            if self.dock != Dock::Floating {
                self.depth = width.unwrap_or(self.depth);
            }
        }
    }

    fn placed(&self) -> Value {
        let (width, height) = match self.dock {
            Dock::Floating => self.floating,
            Dock::Left | Dock::Right => (self.depth, self.floating.1),
            Dock::Top | Dock::Bottom => (self.depth, self.depth),
        };
        json!({ "event": "placed", "visible": self.visible, "dock": self.dock.name(), "width": width * POINTS, "height": height * POINTS })
    }
}

impl PanePlace {
    /// `sizing` is set while the pointer holds the pane's edge. `tell` gets each change by the person.
    pub(crate) fn new(
        id: calc_skin::SurfaceId, edges: Edges, size: RwSignal<f64>, sizing: RwSignal<Option<(f64, f64)>>, tell: Callback<Value>,
    ) -> Self {
        let place = Self {
            id, edges, said: RwSignal::new(None), size, tall: RwSignal::new(0.), sizing,
            corner: RwSignal::new(None), held: StoredValue::new(None), tell,
        };
        Effect::new(move |_| {
            let (now, held) = (size.get(), sizing.with(Option::is_some));
            if !held && place.said.with_untracked(|said| said.as_ref().is_some_and(|said| said.size() != now)) {
                place.change(|said| if said.dock == Dock::Floating { said.floating.0 = now } else { said.depth = now });
            }
        });
        // Its room at an edge.
        Effect::new(move |_| {
            let (dock, size) = (place.dock(), size.get());
            let here = matches!(dock, Dock::Left | Dock::Top | Dock::Bottom) && !place.hidden();
            edges.update(|panes| {
                let known = panes.iter_mut().find(|(pane, at, _)| *pane == id && *at == dock);
                match known.filter(|_| here) {
                    Some((.., known)) => *known = size,
                    None => {
                        panes.retain(|(pane, ..)| *pane != id);
                        if here {
                            panes.push((id, dock, size));
                        }
                    }
                }
            });
        });
        on_cleanup(move || {
            edges.try_update(|panes| panes.retain(|(pane, ..)| *pane != id));
        });
        place
    }

    pub(crate) fn asked(&self, asked: &Value) {
        let size = self.size.get_untracked();
        let mut said = self.said.get_untracked().unwrap_or(Said {
            visible: true, dock: Dock::Right, home: Dock::Right, restrict: String::new(), depth: size, floating: (size, 300. / POINTS),
        });
        said.asked(asked);
        self.set(said);
    }

    fn set(&self, said: Said) {
        // Before the size, whose change is the person's when it isn't known here.
        let (size, tall) = (said.size(), said.floating.1);
        self.said.set(Some(said));
        self.size.set(size);
        self.tall.set(tall);
    }

    /// The person changes the place, and the add-in hears all of it.
    fn change(&self, change: impl FnOnce(&mut Said)) {
        let Some(mut said) = self.said.get_untracked() else { return };
        change(&mut said);
        let told = said.placed();
        self.set(said);
        self.tell.run(told);
    }

    /// The person closes the pane. Whether that hides it, as one does whose add-in decides its place.
    pub(crate) fn hide(&self) -> bool {
        self.change(|said| said.visible = false);
        self.said.with_untracked(Option::is_some)
    }

    pub(crate) fn hidden(&self) -> bool {
        self.said.with(|said| said.as_ref().is_some_and(|said| !said.visible))
    }

    pub(crate) fn dock(&self) -> Dock {
        self.said.with(|said| said.as_ref().map_or(Dock::Right, |said| said.dock))
    }

    pub(crate) fn floating(&self) -> bool {
        self.dock() == Dock::Floating
    }

    pub(crate) fn width(&self) -> Option<String> {
        let dock = self.dock();
        (!dock.flat()).then(|| depth(dock, self.size.get()))
    }

    pub(crate) fn height(&self) -> Option<String> {
        match self.dock() {
            Dock::Floating => Some(format!("{}px", self.tall.get())),
            dock if dock.flat() => Some(depth(dock, self.size.get())),
            _ => None,
        }
    }

    /// Its distance from the edge `from` of the stage, or of the window when it floats.
    pub(crate) fn inset(&self, from: Dock) -> Option<String> {
        let dock = self.dock();
        if dock == Dock::Floating {
            let (x, y) = self.corner.get().unwrap_or_else(|| self.first_corner());
            return match from {
                Dock::Left => Some(format!("{x}px")),
                Dock::Top => Some(format!("{y}px")),
                _ => None,
            };
        }
        (dock == from && dock != Dock::Right).then(|| {
            self.edges.with(|panes| {
                let before = panes.iter().position(|(pane, ..)| *pane == self.id).unwrap_or(panes.len());
                sum(&panes[..before], dock)
            })
        })
    }

    fn first_corner(&self) -> (f64, f64) {
        let wide = window().inner_width().ok().and_then(|wide| wide.as_f64()).unwrap_or_default();
        ((wide - 48. - self.size.get_untracked()).max(0.), 144.)
    }

    fn hold(&self, event: &PointerEvent, was: (f64, f64)) {
        if let Some(on) = event.current_target().and_then(|on| on.dyn_into::<Element>().ok()) {
            let _ = on.set_pointer_capture(event.pointer_id());
        }
        self.held.set_value(Some(Held { from: at(event), was, moved: false }));
    }

    /// The pointer goes down on the pane's title.
    pub(crate) fn take(&self, event: &PointerEvent) {
        let on = event.target().and_then(|target| target.dyn_into::<Element>().ok());
        if event.button() != 0 || on.as_ref().is_none_or(|on| on.closest("button").ok().flatten().is_some()) {
            return;
        }
        let Some(pane) = on.and_then(|on| on.closest("aside").ok().flatten()) else { return };
        let bounds = pane.get_bounding_client_rect();
        self.hold(event, (bounds.left(), bounds.top()));
    }

    pub(crate) fn drag(&self, event: &PointerEvent) {
        /// A click moves the pointer a little too.
        const LEAST: f64 = 6.;
        let Some(mut held) = self.held.get_value() else { return };
        let (x, y) = at(event);
        let (right, down) = (x - held.from.0, y - held.from.1);
        if !held.moved && right.hypot(down) < LEAST {
            return;
        }
        if !self.said.with_untracked(|said| said.as_ref().is_some_and(|said| said.dock == Dock::Floating || said.may(Dock::Floating))) {
            return;
        }
        if !self.floating_untracked() {
            self.change(|said| said.go(Dock::Floating));
            // A wide pane at the top becomes a narrow one, and stays beneath the pointer.
            held.was.0 = held.was.0.max(held.from.0 - self.size.get_untracked() / 2.);
        }
        held.moved = true;
        self.held.set_value(Some(held));
        self.corner.set(Some((held.was.0 + right, (held.was.1 + down).max(0.))));
    }

    fn floating_untracked(&self) -> bool {
        self.said.with_untracked(|said| said.as_ref().is_some_and(|said| said.dock == Dock::Floating))
    }

    /// The pointer lets go of the title: at an edge of the stage the pane docks there.
    pub(crate) fn drop(&self, event: &PointerEvent) {
        let held = self.held.get_value();
        self.leave();
        let (Some(Held { moved: true, .. }), Some(stage)) = (held, stage()) else { return };
        let bounds = stage.get_bounding_client_rect();
        let to = edge_at(at(event), (bounds.left(), bounds.top(), bounds.right(), bounds.bottom()));
        if let Some(to) = to && self.said.with_untracked(|said| said.as_ref().is_some_and(|said| said.may(to))) {
            self.change(|said| said.go(to));
        }
    }

    /// A double click on the title: from its edge to floating, and back.
    pub(crate) fn turn(&self) {
        let Some((dock, home)) = self.said.with_untracked(|said| said.as_ref().map(|said| (said.dock, said.home))) else { return };
        let to = if dock == Dock::Floating { home } else { Dock::Floating };
        if self.said.with_untracked(|said| said.as_ref().is_some_and(|said| said.may(to))) {
            self.change(|said| said.go(to));
        }
    }

    pub(crate) fn leave(&self) {
        self.held.set_value(None);
    }

    /// The pointer goes down on the lower right corner of the floating pane.
    pub(crate) fn take_corner(&self, event: &PointerEvent) {
        self.hold(event, (self.size.get_untracked(), self.tall.get_untracked()));
        self.sizing.set(Some(at(event)));
    }

    pub(crate) fn drag_corner(&self, event: &PointerEvent) {
        let Some(held) = self.held.get_value() else { return };
        let (x, y) = at(event);
        self.size.set((held.was.0 + x - held.from.0).max(80.));
        self.tall.set((held.was.1 + y - held.from.1).max(80.));
    }

    pub(crate) fn drop_corner(&self) {
        if self.held.get_value().is_some() {
            let now = (self.size.get_untracked(), self.tall.get_untracked());
            self.change(|said| said.floating = now);
            self.leave();
            self.sizing.set(None);
        }
    }
}

fn at(event: &PointerEvent) -> (f64, f64) {
    (f64::from(event.client_x()), f64::from(event.client_y()))
}

/// The edge of `(left, top, right, bottom)` that `(x, y)` is at, the nearest one.
fn edge_at((x, y): (f64, f64), (left, top, right, bottom): (f64, f64, f64, f64)) -> Option<Dock> {
    const NEAR: f64 = 24.;
    let far = [(Dock::Left, x - left), (Dock::Top, y - top), (Dock::Right, right - x), (Dock::Bottom, bottom - y)];
    far.into_iter().filter(|(_, far)| far.abs() < NEAR).min_by(|(_, a), (_, b)| a.abs().total_cmp(&b.abs())).map(|(dock, _)| dock)
}

/// Tell where the program's own window goes that fills `room`, in device pixels from the page's corner, each time that changes, and
/// when it can't be seen: a window stands over the page, so it goes while a menu or a dialog covers a part of its room.
pub(crate) fn follow_native(room: NodeRef<leptos::html::Div>, native: RwSignal<bool>, tell: impl Fn(Value) + Copy + 'static) {
    const EVERY: i32 = 100;
    let known = StoredValue::new(None::<Option<[f64; 4]>>);
    let look = Closure::<dyn FnMut()>::new(move || {
        let Some(Some(element)) = room.try_get_untracked() else { return };
        let (Some(window), at) = (web_sys::window(), element.get_bounding_client_rect()) else { return };
        let Some(document) = window.document() else { return };
        let (left, top, width, height) = (at.left(), at.top(), at.width(), at.height());
        // The pane's own edge, which a person drags, reaches into the room.
        let pane = element.parent_element();
        let free = |x: f64, y: f64| {
            let there = document.element_from_point((left + 1. + x * (width - 2.)) as f32, (top + 1. + y * (height - 2.)) as f32);
            there.is_some_and(|there| pane.as_ref().is_some_and(|pane| pane.contains(Some(&there))))
        };
        let steps = [0., 0.25, 0.5, 0.75, 1.];
        let seen = width > 2. && height > 2. && steps.iter().all(|x| steps.iter().all(|y| free(*x, *y)));
        let scale = window.device_pixel_ratio();
        let now = seen.then(|| [left, top, width, height].map(|side| (side * scale).round()));
        if known.get_value() != Some(now) {
            known.set_value(Some(now));
            // The whole pane, which the add-in can ask the height of.
            let whole = element.closest("aside").ok().flatten().map(|pane| pane.get_bounding_client_rect().height());
            tell(json!({ "event": "native", "rect": now, "pane": whole.filter(|_| now.is_some()) }));
        }
    });
    let look = StoredValue::new_local(look);
    let timer = StoredValue::new(None::<i32>);
    let stop = move || {
        if let (Some(window), Some(Some(timer))) = (web_sys::window(), timer.try_get_value()) {
            window.clear_interval_with_handle(timer);
        }
    };
    Effect::new(move |_| {
        if native.get() && timer.get_value().is_none() {
            let asked = look.with_value(|look| {
                web_sys::window()?.set_interval_with_callback_and_timeout_and_arguments_0(look.as_ref().unchecked_ref(), EVERY).ok()
            });
            timer.set_value(asked);
        }
    });
    on_cleanup(stop);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said() -> Said {
        Said { visible: true, dock: Dock::Right, home: Dock::Right, restrict: String::new(), depth: 200., floating: (200., 400.) }
    }

    #[test]
    fn a_pane_keeps_its_depth_at_another_edge_and_its_own_size_while_it_floats() {
        let mut pane = said();
        pane.asked(&json!({ "dock": "left", "width": 225 }));
        assert_eq!((pane.dock, pane.size()), (Dock::Left, 300.));
        pane.go(Dock::Bottom);
        assert_eq!(pane.placed(), json!({ "event": "placed", "visible": true, "dock": "bottom", "width": 225., "height": 225. }));
        pane.asked(&json!({ "dock": "top", "width": 999, "height": 90 }));
        assert_eq!(pane.size(), 120.);
        pane.go(Dock::Floating);
        assert_eq!(pane.placed(), json!({ "event": "placed", "visible": true, "dock": "floating", "width": 225., "height": 300. }));
        assert_eq!(pane.home, Dock::Top);
        pane.asked(&json!({ "dock": "elsewhere", "visible": false }));
        assert_eq!((pane.dock, pane.visible), (Dock::Floating, false));
    }

    #[test]
    fn an_add_in_can_keep_its_pane_from_an_edge() {
        let mut pane = said();
        let all = |pane: &Said| Dock::ALL.map(|(dock, _)| pane.may(dock));
        assert_eq!(all(&pane), [true; 5]);
        for (restrict, may) in [
            ("noChange", [false; 5]), ("noHorizontal", [true, false, true, false, true]), ("noVertical", [false, true, false, true, true]),
        ] {
            pane.asked(&json!({ "restrict": restrict }));
            assert_eq!(all(&pane), may, "{restrict}");
        }
    }

    #[test]
    fn a_pane_dropped_at_an_edge_docks_at_the_nearest() {
        let stage = (0., 200., 1000., 800.);
        for (at, dock) in [
            ((5., 500.), Some(Dock::Left)), ((500., 190.), Some(Dock::Top)), ((990., 500.), Some(Dock::Right)), ((500., 790.), Some(Dock::Bottom)),
            ((500., 500.), None), ((500., 100.), None), ((3., 210.), Some(Dock::Left)),
        ] {
            assert_eq!(edge_at(at, stage), dock, "{at:?}");
        }
    }

    #[test]
    fn panes_at_one_edge_stand_one_after_the_other() {
        let id = calc_skin::SurfaceId;
        let panes = [(id(1), Dock::Left, 200.), (id(2), Dock::Top, 90.), (id(3), Dock::Left, 100.)];
        assert_eq!(sum(&panes, Dock::Left), "calc(0px + min(200px, 100vw - 4rem) + min(100px, 100vw - 4rem))");
        assert_eq!(sum(&panes, Dock::Top), "calc(0px + min(90px, 70vh))");
        assert_eq!(sum(&panes, Dock::Bottom), "calc(0px)");
    }
}
