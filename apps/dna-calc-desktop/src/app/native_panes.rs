//! Custom task panes of COM add-ins, those of Excel-DNA among them: the page draws the frame, as it does for the panes of
//! other add-ins (calc-skin-host form_panes.rs), and says where the add-in's own window goes.
use super::App;
use calc_com_host::{IUnknown, PanePlace, Projection, TaskPanes};
use calc_platform_desktop::TaskPane;
use calc_skin_host::SkinHost;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// `MsoCTPDockPosition`, in its order.
const DOCKS: [&str; 5] = ["left", "top", "right", "bottom", "floating"];
/// Whose height is the window's to give.
const SIDES: [i32; 2] = [0, 2];

struct Shown {
    /// The outermost window that it is in: the one that was active when the add-in made it, as in Excel.
    root: usize,
    window: Rc<TaskPane>,
    title: String,
    place: PanePlace,
    /// The page has not heard of `place` yet.
    moved: bool,
}

pub(super) struct NativePanes {
    /// The program's first window.
    root: usize,
    open: RefCell<BTreeMap<u64, Shown>>,
    /// Deleted by their add-ins, for the page to forget.
    gone: RefCell<Vec<(usize, u64)>>,
    /// How high a pane beside the sheet is, and the window around it, in CSS pixels.
    tall: Cell<Option<(i32, i32)>>,
}

/// CSS pixels in a point. Excel's sizes of these panes are pixels at 100 % scaling, and the page's are points.
const PIXELS: f64 = 4. / 3.;

impl NativePanes {
    pub(super) fn new(root: usize) -> Self {
        Self { root, open: RefCell::default(), gone: RefCell::default(), tall: Cell::default() }
    }

    fn active(&self) -> usize {
        match crate::automation::ACTIVE_WINDOW.load(std::sync::atomic::Ordering::SeqCst) {
            0 => self.root,
            active => active,
        }
    }

    /// Bring the frames in the page of `host`, in the outermost window `root`, and the windows together. Whether the page
    /// has something to hear.
    fn follow(&self, host: &SkinHost, root: usize, projection: &Projection) -> bool {
        let mut told = false;
        self.gone.borrow_mut().retain(|(of, pane)| {
            if *of == root {
                host.hide_native_pane(&pane.to_string());
                told = true;
            }
            *of != root
        });
        let mut moved = Vec::new();
        // The windows move once nothing here is in use: an add-in's control can ask for a pane while its own moves.
        let mut shows: Vec<(Rc<TaskPane>, Option<[i32; 4]>)> = Vec::new();
        for (key, pane) in self.open.borrow_mut().iter_mut().filter(|(_, pane)| pane.root == root) {
            let name = key.to_string();
            while let Some(event) = host.native_pane_event(&name) {
                let event: Value = serde_json::from_str(&event).unwrap_or_default();
                if event["event"] == "native" {
                    let place: Vec<i32> = event["rect"].as_array().into_iter().flatten().filter_map(|side| Some(side.as_f64()? as i32)).collect();
                    shows.push((pane.window.clone(), place.try_into().ok()));
                    let tall = event["pane"].as_f64().map(|tall| tall.round() as i32);
                    if let (Some(tall), Some((_, window))) = (tall.filter(|_| SIDES.contains(&pane.place.dock)), inside(root)) {
                        self.tall.set(Some((tall, window)));
                    }
                } else if event["event"] == "placed" {
                    read(&event, &mut pane.place);
                    moved.push((*key, pane.place));
                }
            }
            // A page that starts again, or the page of another workbook, has no frame for it yet.
            let shown = host.shows_native_pane(&name);
            if !shown {
                shows.push((pane.window.clone(), None));
            }
            if !shown || std::mem::take(&mut pane.moved) {
                pane.moved = !host.show_native_pane(&name, &pane.title, &place(pane.place));
                told = true;
            }
        }
        for (window, place) in shows {
            window.show(place);
        }
        // The add-in's handlers can call back.
        for (key, place) in moved {
            if let Err(why) = projection.task_pane_moved(key, |now| *now = place) {
                eprintln!("dna-calc-desktop: a task pane: {why}");
            }
        }
        told
    }
}

/// The inside of the outermost window `root`, in CSS pixels.
fn inside(root: usize) -> Option<(i32, i32)> {
    let (width, height, scale) = calc_platform_desktop::window_inside(root)?;
    let css = |side: i32| (f64::from(side) / scale).round() as i32;
    Some((css(width), css(height)))
}

fn place(place: PanePlace) -> Value {
    let dock = DOCKS[place.dock.clamp(0, 4) as usize];
    let restrict = ["none", "noChange", "noHorizontal", "noVertical"][place.restrict.clamp(0, 3) as usize];
    json!({ "visible": place.visible, "dock": dock, "width": f64::from(place.width) / PIXELS, "height": f64::from(place.height) / PIXELS, "restrict": restrict })
}

fn read(event: &Value, place: &mut PanePlace) {
    let number = |name: &str, before: i32| event[name].as_f64().map_or(before, |now| (now * PIXELS).round() as i32);
    place.visible = event["visible"].as_bool().unwrap_or(place.visible);
    place.width = number("width", place.width);
    place.height = number("height", place.height);
    if let Some(dock) = DOCKS.iter().position(|dock| event["dock"] == *dock) {
        place.dock = dock as i32;
    }
}

impl TaskPanes for NativePanes {
    fn create(&self, pane: u64, control: &str, title: &str, place: PanePlace) -> Result<IUnknown, i32> {
        let root = self.active();
        let window = {
            // Making the control runs the add-in's code.
            let _screen = calc_xll_abi::AddinScreen::addin();
            Rc::new(TaskPane::new(root, control)?)
        };
        let control = window.control();
        self.open.borrow_mut().insert(pane, Shown { root, window, title: title.into(), place, moved: true });
        Ok(control)
    }

    fn change(&self, pane: u64, place: PanePlace) {
        // The add-in's control can ask for it while its window is being moved: the next tick tells the page.
        if let Ok(mut open) = self.open.try_borrow_mut()
            && let Some(pane) = open.get_mut(&pane)
        {
            pane.place = place;
            pane.moved = true;
        }
    }

    fn screen(&self) -> Option<i32> {
        let (width, scale) = calc_platform_desktop::screen_width(self.active())?;
        Some((f64::from(width) / scale).round() as i32)
    }

    fn room(&self) -> Option<(i32, i32)> {
        let (width, height) = inside(self.active())?;
        // Until the page has told, the height of the window's inside.
        let bars = self.tall.get().map_or(0, |(tall, window)| window - tall);
        Some((width, (height - bars).max(0)))
    }

    fn delete(&self, pane: u64) {
        let ended = self.open.borrow_mut().remove(&pane);
        if let Some(ended) = ended {
            self.gone.borrow_mut().push((ended.root, pane));
        }
    }
}

impl App {
    /// The page's sheet, and a pane beside it, is `tall` CSS pixels high.
    pub(super) fn heard_pane_room(&self, tall: &str) {
        if let (Ok(tall), Some((_, window))) = (tall.parse(), inside(self.window().shell.hwnd())) {
            self.com.panes.tall.set(Some((tall, window)));
        }
    }

    pub(super) fn follow_native_panes(&self) {
        let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) else { return };
        let panes = &self.com.panes;
        if panes.open.borrow().is_empty() && panes.gone.borrow().is_empty() {
            return;
        }
        let root = self.window().shell.hwnd();
        if self.with_shown_host(|host| !host.busy() && panes.follow(host, root, &projection)) == Some(true) {
            self.post_primary_packets();
        }
    }
}
