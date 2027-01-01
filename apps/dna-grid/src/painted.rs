//! The worksheet's cells painted by the graphics chip, over the table (dc-bh2hz).
//!
//! The table stays what answers the pointer, the keyboard and a screen reader, and what shows whatever the painter does
//! not draw: a gap in the picture. The picture stands on the drawn window, so the browser scrolls it with the sheet, and
//! it is cut in blocks of rows: a scroll paints the new blocks only, and an entry one. On a real graphics chip a full
//! page takes 2.4 ms, where the table's own cells take 19.
//!
//! `cells` turns rows into a [`list`], which is plain data; `webgl` paints that; `characters` gets the characters from
//! the host. Another painter, a native window's for one, replaces the last two.

pub(crate) mod cells;
mod characters;
mod drawn;
pub(crate) mod list;
mod pictures;
mod report;
mod webgl;

use super::rows::Row;
use calc_skin::grid::{Area, Key, Sheet as SheetId};
use calc_skin::metrics::GridMetrics;
use calc_skin::{CellFace, SheetViewMode, WorkbookCell, WorksheetGeometry};
use cells::Theme;
use characters::Characters;
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, closure::Closure};
use leptos::web_sys::{self, HtmlCanvasElement, HtmlElement};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

/// The rows of one block of the picture.
const BLOCK: u32 = 16;

/// Which painter the person wants, in the browser's storage: "table" for none of this, "always" also without a graphics
/// chip, which the checks need.
const CHOICE: &str = "dnacalc.grid.painter";

fn choice() -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(CHOICE).ok()?
}

/// What stays while the grid draws one frame after another: the painter and its characters.
#[derive(Clone, Copy)]
pub(super) struct Desk {
    held: StoredValue<Rc<Held>, LocalStorage>,
    /// New characters came.
    arrived: characters::Arrived,
    /// The page's colours or its scale may have changed.
    look: RwSignal<u64>,
    /// Whether the picture covers the cells.
    covers: RwSignal<bool>,
    /// When the grid last scrolled (ms), and what wakes the rows that wait.
    scrolled: StoredValue<f64>,
    wake: RwSignal<u64>,
    waking: StoredValue<bool>,
    /// The row under the pointer.
    pointed: StoredValue<u32>,
    /// What the present frame drew, for [`report`].
    drawn: StoredValue<Option<DrawnReport>, LocalStorage>,
    /// Whether the next picture keeps nothing of the last one.
    anew: StoredValue<bool>,
    /// Whether the view still moves, for [`report`].
    moves: StoredValue<Box<dyn Fn() -> bool>, LocalStorage>,
}

type DrawnReport = Box<dyn Fn() -> serde_json::Value>;

/// How long a scroll rests before the table's rows are made (ms).
const REST: f64 = 120.;

#[derive(Default)]
struct Held {
    painter: RefCell<Option<webgl::Painter>>,
    characters: Rc<Characters>,
    pictures: Rc<pictures::Pictures>,
}

impl Desk {
    /// For the grid whose owner calls it, and as long as that lives.
    pub fn new(moves: impl Fn() -> bool + 'static) -> Self {
        let desk = Self { held: StoredValue::new_local(Rc::default()), arrived: RwSignal::new(0), look: RwSignal::new(0),
            covers: RwSignal::new(false), scrolled: StoredValue::new(f64::NEG_INFINITY), wake: RwSignal::new(0),
            waking: StoredValue::new(false), pointed: StoredValue::new(0),
            drawn: StoredValue::new_local(None), anew: StoredValue::new(false),
            moves: StoredValue::new_local(Box::new(moves)) };
        // Once, when the page is there.
        Effect::new(move |_| desk.begin());
        desk
    }

    /// Whether the picture covers the cells.
    pub fn covers(self) -> bool {
        self.covers.get()
    }

    pub fn scrolled(self) {
        self.scrolled.set_value(super::paging::now());
    }

    /// Whether the table's rows may wait ([`super::rows::Waiting::mark`]): only behind the picture, and no longer than the
    /// scroll goes on. A reader runs again at [`Self::later`].
    pub fn pace(self) -> Option<bool> {
        self.wake.track();
        self.covers.get_untracked().then(|| super::paging::now() - self.scrolled.get_value() >= REST)
    }

    /// Has the next rows made at the next frame, or when the scroll may rest.
    pub fn later(self) {
        if self.waking.get_value() {
            return;
        }
        self.waking.set_value(true);
        let wake = move || {
            if self.waking.try_set_value(false).is_none() {
                self.wake.try_update(|wake| *wake += 1);
            }
        };
        let left = REST - (super::paging::now() - self.scrolled.get_value());
        if left > 0. {
            set_timeout(wake, std::time::Duration::from_millis(left.ceil() as u64));
        } else {
            request_animation_frame(wake);
        }
    }

    pub fn point_at(self, row: u32) {
        self.pointed.set_value(row);
        self.wake.update(|wake| *wake += 1);
    }

    pub fn points_at(self, row: u32) -> bool {
        self.pointed.get_value() == row
    }

    /// Has the rows made as if the scroll rested.
    pub fn at_once(self) {
        self.scrolled.set_value(f64::NEG_INFINITY);
        self.wake.update(|wake| *wake += 1);
    }

    fn redraw(self) {
        self.anew.set_value(true);
        self.look.update(|look| *look += 1);
    }

    fn begin(self) {
        report::offer(self);
        let choice = choice();
        if choice.as_deref() == Some("table") {
            return;
        }
        let Some(painter) = webgl::Painter::new(choice.as_deref() == Some("always")) else { return };
        self.held.with_value(|held| *held.painter.borrow_mut() = Some(painter));
        let look = self.look;
        let changed = Closure::<dyn Fn()>::new(move || { look.try_update(|look| *look += 1); });
        // The page's scale, and its colors.
        const EVENTS: [&str; 2] = ["resize", dna_forms::LOOK_CHANGED];
        if let Some(window) = web_sys::window() {
            for event in EVENTS {
                let _ = window.add_event_listener_with_callback(event, changed.as_ref().unchecked_ref());
            }
        }
        // The fonts: another one was chosen, or a file came that the browser draws in.
        let faces = document().fonts();
        let other = Closure::<dyn Fn(web_sys::Event)>::new(move |event: web_sys::Event| {
            let drawn_anew = self.held.try_with_value(|held| {
                let all = event.type_() == dna_kit::fonts::CHANGED;
                (all || held.characters.alone()).then(|| held.characters.forget()).is_some()
            });
            if drawn_anew == Some(true) {
                self.redraw();
            }
        });
        if let Some(window) = web_sys::window() {
            let _ = window.add_event_listener_with_callback(dna_kit::fonts::CHANGED, other.as_ref().unchecked_ref());
        }
        let _ = faces.add_event_listener_with_callback("loadingdone", other.as_ref().unchecked_ref());
        let other = StoredValue::new_local((faces, other));
        on_cleanup(move || {
            let _ = other.try_with_value(|(faces, other)| {
                let _ = faces.remove_event_listener_with_callback("loadingdone", other.as_ref().unchecked_ref());
                if let Some(window) = web_sys::window() {
                    let _ = window.remove_event_listener_with_callback(dna_kit::fonts::CHANGED, other.as_ref().unchecked_ref());
                }
            });
        });
        let changed = StoredValue::new_local(changed);
        on_cleanup(move || {
            let _ = changed.try_with_value(|changed| {
                if let Some(window) = web_sys::window() {
                    for event in EVENTS {
                        let _ = window.remove_event_listener_with_callback(event, changed.as_ref().unchecked_ref());
                    }
                }
            });
        });
        look.update(|look| *look += 1);
    }
}

/// What the picture of one frame is drawn from.
pub(super) struct Frame {
    pub sheet: SheetId,
    pub geometry: Option<WorksheetGeometry>,
    pub layout: GridMetrics,
    /// The drawn columns, those with a width, and their segments.
    pub segments: Vec<(u32, usize)>,
    /// The first column of the last band.
    pub band: u32,
    pub frozen: (u32, u32),
    pub merges: Arc<[Area]>,
    pub normal: Option<CellFace>,
    pub digit: f64,
}

impl Frame {
    /// What the picture does not show yet, the table does alone.
    fn plain(&self) -> bool {
        self.geometry.as_ref().is_some_and(|geometry| !geometry.show_formulas && geometry.page_bodies.is_empty()
            && geometry.page_breaks.is_none() && matches!(geometry.view_mode, None | Some(SheetViewMode::Normal)))
    }

    fn arrow(&self, row: u32, column: u32) -> bool {
        self.geometry.as_ref().is_some_and(|geometry| {
            geometry.auto_filter_areas.iter().any(|Area(first, last)| row == first.2 && (first.3..=last.3).contains(&column))
                && !geometry.no_filter_arrows.iter().any(|at| (at.2, at.3) == (row, column))
                || geometry.pivot_arrows.iter().any(|at| (at.2, at.3) == (row, column))
        })
    }
}

/// One of the four parts of a sheet with frozen panes. A sheet without has the scrolling one only. The page's layout
/// (`data-pane`) keeps the frozen ones in their place while the sheet scrolls.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pane {
    frozen_rows: bool,
    frozen_columns: bool,
}

impl Pane {
    fn name(self) -> &'static str {
        PANES.iter().find(|(pane, _)| *pane == self).map_or("", |(_, name)| name)
    }
}

const PANES: [(Pane, &str); 4] = [
    (Pane { frozen_rows: false, frozen_columns: false }, "scrolling"),
    (Pane { frozen_rows: true, frozen_columns: false }, "top"),
    (Pane { frozen_rows: false, frozen_columns: true }, "left"),
    (Pane { frozen_rows: true, frozen_columns: true }, "corner"),
];

/// One block on the page, and what it shows.
struct Block {
    canvas: HtmlCanvasElement,
    shows: Option<Shows>,
    rows: report::Places,
    columns: report::Places,
}

#[derive(Clone, PartialEq)]
struct Shows {
    /// The rows of the block with their versions, and the earlier ones that reach into it.
    rows: Vec<(u32, u64)>,
    above: Vec<(u32, u64)>,
    beside: Vec<Option<WorkbookCell>>,
    theme: Theme,
    ratio: f64,
    /// The answers that had come when characters were missing.
    lacking: Option<u64>,
    /// The cell in edit, if it is in these rows.
    editing: Option<Key>,
}

/// A colour as the page computes it from the element's own style.
fn colour(element: &HtmlElement) -> Option<[u8; 3]> {
    let computed = web_sys::window()?.get_computed_style(element).ok()??.get_property_value("color").ok()?;
    let inside = computed.strip_prefix("rgb(").or_else(|| computed.strip_prefix("rgba("))?.strip_suffix(')')?;
    let parts: Vec<f64> = inside.split(',').map_while(|part| part.trim().parse().ok()).collect();
    match parts[..] {
        [r, g, b] | [r, g, b, 1.] => Some([r as u8, g as u8, b as u8]),
        _ => None,
    }
}

fn theme(host: &HtmlElement, grid: bool) -> Option<Theme> {
    let child = |name: &str| colour(host.query_selector(name).ok()??.dyn_ref::<HtmlElement>()?);
    Some(Theme { paper: child("[data-colour=paper]")?, ink: child("[data-colour=ink]")?, error: child("[data-colour=error]")?,
        frozen: child("[data-colour=frozen]")?, grid: if grid { Some(child("[data-colour=line]")?) } else { None },
        strikes_stale: false })
}

/// Where each of the sizes starts when they stand side by side.
fn places(sizes: impl Iterator<Item = (u32, f64)>) -> report::Places {
    sizes.scan(0., |end, (number, size)| {
        *end += size;
        Some((number, *end - size, size))
    }).collect()
}

/// The picture over the table's cells, one part for each pane. `rows` are the rows drawn; `beside` is the text that comes in from the
/// left of the drawn columns; `editing` is the cell in edit; `whole` says whether the view shows nothing that only the table does;
/// `stale` whether values that wait for a calculation are struck through.
pub(super) fn layer(
    desk: Desk,
    frame: Frame,
    rows: Memo<(Area, Vec<Row>)>,
    beside: impl Fn(u32) -> Option<WorkbookCell> + 'static,
    whole: impl Fn() -> bool + 'static,
    stale: impl Fn() -> bool + 'static,
    editing: impl Fn() -> Option<Key> + 'static,
) -> impl IntoView {
    let host = NodeRef::<leptos::html::Div>::new();
    let blocks = StoredValue::new_local(BTreeMap::<(Pane, u32), Block>::new());
    // The page keeps the element for the next picture, which puts its own blocks in it.
    on_cleanup(move || {
        blocks.try_update_value(|blocks| std::mem::take(blocks).into_values().for_each(|block| block.canvas.remove()));
    });
    let (plain, zoom) = (frame.plain(), frame.layout.scale);
    let paint = move || -> Option<()> {
        let host = host.get()?;
        desk.look.track();
        if !(plain && whole()) {
            return None;
        }
        let answers = desk.arrived.get();
        let editing = editing();
        let held = desk.held.try_with_value(Rc::clone)?;
        let mut painter = held.painter.borrow_mut();
        if painter.as_ref()?.lost() {
            // The table shows the cells until the chip is back.
            let Some(new) = webgl::Painter::new(choice().as_deref() == Some("always")) else {
                set_timeout(move || { desk.look.try_update(|look| *look += 1); }, std::time::Duration::from_secs(2));
                return None;
            };
            *painter = Some(new);
        }
        let painter = painter.as_mut()?;
        if desk.anew.get_value() {
            desk.anew.set_value(false);
            painter.forget();
            blocks.update_value(|blocks| blocks.values_mut().for_each(|block| block.shows = None));
        }
        let characters = &held.characters;
        if characters.refused() {
            return None;
        }
        let hidden = frame.geometry.as_ref().is_some_and(|geometry| geometry.show_grid_lines == Some(false));
        let theme = Theme { strikes_stale: stale(), ..theme(&host, !hidden)? };
        let ratio = web_sys::window().map_or(1., |window| window.device_pixel_ratio());
        let layout = &frame.layout;
        let done = rows.with(|(_, rows)| blocks.try_update_value(|blocks| {
            let mut kept = std::collections::BTreeSet::new();
            for (pane, name) in PANES {
                let split = rows.partition_point(|row| row.row <= frame.frozen.0);
                let part = if pane.frozen_rows { &rows[..split] } else { &rows[split..] };
                let own = |column: u32| (column <= frame.frozen.1) == pane.frozen_columns && (pane.frozen_columns || column >= frame.band);
                let columns: Vec<u32> = frame.segments.iter().map(|&(column, _)| column).filter(|&column| own(column)).collect();
                let Some(&first) = columns.first() else { continue };
                let sheet = cells::Sheet { id: frame.sheet, layout, ratio, segments: &frame.segments, columns: &columns, band: frame.band, merges: &frame.merges,
                    edges: (pane.frozen_rows.then_some(frame.frozen.0), pane.frozen_columns.then_some(frame.frozen.1)),
                    normal: frame.normal.as_ref(), digit: frame.digit, theme, widths: &**characters, editing, arrow: &|row, column| frame.arrow(row, column) };
                let left = layout.header_w + frame.segments.iter().filter(|&&(column, _)| column < first).map(|&(column, _)| layout.width(column)).sum::<f64>();
                let mut top = layout.header_h + if pane.frozen_rows { 0. } else { rows[..split].iter().map(|row| layout.height(row.row)).sum::<f64>() };
                let host: HtmlElement = host.query_selector(&format!("[data-pane={name}]")).ok()??.dyn_into().ok()?;
                for rows in part.chunk_by(|a, b| (a.row - 1) / BLOCK == (b.row - 1) / BLOCK) {
                    let key = (pane, (rows[0].row - 1) / BLOCK);
                    kept.insert(key);
                    let above: Vec<&Row> = part.iter().take_while(|row| row.row < rows[0].row)
                        .filter(|row| row.content.slots.range((row.row, 0)..=(row.row, u32::MAX)).any(|(_, slot)| {
                            matches!(slot, super::merged::Slot::Host(piece) if piece.last.0 >= rows[0].row)
                        })).collect();
                    let versions = |rows: &mut dyn Iterator<Item = &Row>| rows.map(|row| (row.row, row.version)).collect::<Vec<_>>();
                    let sources: Vec<Option<WorkbookCell>> = rows.iter().map(|row| if pane.frozen_columns { None } else { beside(row.row) }).collect();
                    let mut shows = Shows { rows: versions(&mut rows.iter()), above: versions(&mut above.iter().copied()),
                        beside: sources, theme, ratio, lacking: None,
                        editing: editing.filter(|at| rows.iter().any(|row| row.row == at.2)) };
                    let block = match blocks.entry(key) {
                        std::collections::btree_map::Entry::Occupied(held) => held.into_mut(),
                        std::collections::btree_map::Entry::Vacant(place) => {
                            let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
                            host.append_child(&canvas).ok()?;
                            place.insert(Block { canvas, shows: None, rows: Vec::new(), columns: Vec::new() })
                        }
                    };
                    let same = block.shows.as_ref().is_some_and(|held| {
                        shows.lacking = held.lacking.filter(|&then| then == answers);
                        *held == shows
                    });
                    if !same {
                        characters.begin();
                        held.pictures.begin();
                        let list = sheet.draw(
                            &rows.iter().zip(&shows.beside).map(|(row, beside)| cells::Row { row: row.row, content: &row.content, beside: beside.as_ref() })
                                .collect::<Vec<_>>(),
                            &above.iter().map(|row| cells::Row { row: row.row, content: &row.content, beside: None }).collect::<Vec<_>>());
                        painter.paint(&list, characters, &held.pictures, &block.canvas)?;
                        shows.lacking = (characters.lacking() || held.pictures.lacking()).then_some(answers);
                        let style = HtmlElement::style(&block.canvas);
                        let _ = style.set_property("width", &format!("{}px", f64::from(list.width) / ratio));
                        let _ = style.set_property("height", &format!("{}px", f64::from(list.height) / ratio));
                        block.shows = Some(shows);
                    }
                    block.rows = places(rows.iter().map(|row| (row.row, layout.height(row.row))));
                    block.columns = places(columns.iter().map(|&column| (column, layout.width(column))));
                    // The headings before it can become wider while it shows the same.
                    let _ = HtmlElement::style(&block.canvas).set_property("left", &format!("{left}px"));
                    let _ = HtmlElement::style(&block.canvas).set_property("top", &format!("{top}px"));
                    top += rows.iter().map(|row| layout.height(row.row)).sum::<f64>();
                }
            }
            blocks.retain(|key, block| {
                let stays = kept.contains(key);
                if !stays {
                    block.canvas.remove();
                }
                stays
            });
            Some(())
        }).flatten());
        let arrived = move || { desk.arrived.try_update(|arrived| *arrived += 1); };
        characters.fetch(arrived);
        held.pictures.fetch(arrived);
        // Until the first characters are here the table shows the text, if there is any.
        let written = || blocks.with_value(|blocks| blocks.values().any(|block| block.shows.as_ref().is_some_and(|shows| shows.lacking.is_some())));
        done.filter(|()| characters.contrast().is_some() || !written())
    };
    desk.drawn.set_value(Some(Box::new(move || blocks.try_with_value(|blocks| serde_json::json!({
        "zoom": zoom,
        "complete": blocks.values().all(|block| block.shows.as_ref().is_some_and(|shows| shows.lacking.is_none())),
        "editing": blocks.values().find_map(|block| block.shows.as_ref()?.editing).map(|at| [at.2, at.3]),
        "blocks": report::blocks(blocks.iter()),
    })).unwrap_or_default())));
    Effect::new(move |_| {
        let covers = paint().is_some();
        if desk.covers.get_untracked() != covers {
            desk.covers.set(covers);
        }
    });
    view! {
        <div class="dna-sheet-painted" aria-hidden="true" node_ref=host data-covers=move || desk.covers.get().to_string()>
            <i data-colour="paper"></i><i data-colour="ink"></i><i data-colour="line"></i><i data-colour="error"></i><i data-colour="frozen"></i>
            {PANES.map(|(_, name)| view! { <div data-pane=name></div> })}
        </div>
    }
}
