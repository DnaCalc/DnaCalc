//! The ActiveX controls that add-ins put on sheets, such as the one in which PyXLL shows web pages. The page draws a white
//! picture in the place of each; `sheet-controls.js` says where that is, and the control's own window goes over it.
use super::App;
use calc_com_host::{IUnknown, SheetControlWindows};
use calc_platform_desktop::TaskPane;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_millis(50);

struct Shown {
    /// The outermost window that it is in: the one that was active when the add-in made it.
    root: usize,
    window: TaskPane,
}

pub(super) struct SheetControlPanes {
    /// The program's first window.
    root: usize,
    open: RefCell<BTreeMap<u64, Shown>>,
    /// What each page follows, by its outermost window.
    asked: RefCell<BTreeMap<usize, String>>,
    looked: Cell<Option<Instant>>,
}

impl SheetControlPanes {
    pub(super) fn new(root: usize) -> Self {
        Self { root, open: RefCell::default(), asked: RefCell::default(), looked: Cell::new(None) }
    }

    /// The page has nothing of what it was told.
    pub(super) fn page_connects(&self) {
        self.asked.borrow_mut().clear();
    }

    /// Where the page in `root` says its controls are.
    pub(super) fn placed(&self, root: usize, message: &str) {
        let places: BTreeMap<u64, Option<[i32; 8]>> = serde_json::from_str(message).unwrap_or_default();
        let Ok(open) = self.open.try_borrow() else { return };
        for (control, shown) in open.iter().filter(|(_, shown)| shown.root == root) {
            match places.get(control).copied().flatten() {
                Some([left, top, width, height, seen @ ..]) => {
                    shown.window.clip((seen != [0, 0, width, height]).then_some(seen));
                    shown.window.show(Some([left, top, width, height]));
                }
                None => shown.window.show(None),
            }
        }
    }
}

impl SheetControlWindows for SheetControlPanes {
    fn create(&self, control: u64, class: &str) -> Result<IUnknown, i32> {
        let root = match crate::automation::ACTIVE_WINDOW.load(std::sync::atomic::Ordering::SeqCst) {
            0 => self.root,
            active => active,
        };
        let window = TaskPane::new(root, class)?;
        let object = window.control();
        self.open.borrow_mut().insert(control, Shown { root, window });
        Ok(object)
    }

    fn delete(&self, control: u64) {
        let ended = self.open.borrow_mut().remove(&control);
        drop(ended);
    }
}

impl App {
    /// Tell the page which controls stand on its sheet, and end those whose object or workbook is gone.
    pub(super) fn follow_sheet_controls(&self) {
        let panes = &self.com.sheet_controls;
        if panes.open.borrow().is_empty() && panes.asked.borrow().is_empty() || panes.looked.get().is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        panes.looked.set(Some(Instant::now()));
        let runtime = calc_host::automation::HostRuntime::thread_default();
        let placed = runtime.placed_controls();
        let books = runtime.open_workbook_ids();
        let window = self.window();
        let own = window.workbook.get();
        let read = self.with_shown_host(|host| {
            host.read_session(|session| {
                let sheet = session.selected_sheet();
                let mine = placed.iter().filter(|one| Some(one.workbook) == own);
                mine.map(|one| {
                    let shape = session.host().shapes(one.sheet).iter().find(|shape| shape.id == one.shape && shape.control.is_some());
                    (one.control, shape.map(|shape| (shape.name.clone(), !shape.hidden && Some(one.sheet) == sheet)))
                }).collect::<Vec<_>>()
            })
        });
        let Some(Some(read)) = read else { return };
        let gone = read.iter().filter(|(_, shape)| shape.is_none()).map(|(control, _)| *control);
        let closed = placed.iter().filter(|one| !books.contains(&one.workbook)).map(|one| one.control);
        for control in gone.chain(closed) {
            runtime.end_control(control);
        }
        let there: Vec<Value> = read.iter().filter_map(|(control, shape)| {
            let (name, _) = shape.as_ref().filter(|(_, shown)| *shown)?;
            Some(json!({ "control": control.to_string(), "name": name }))
        }).collect();
        let ask = Value::Array(there).to_string();
        let root = window.shell.hwnd();
        let known = panes.asked.borrow_mut().insert(root, ask.clone());
        if known.as_ref() != Some(&ask) {
            self.post(&format!("desktop:sheet-controls:{ask}"), None);
        }
    }
}
