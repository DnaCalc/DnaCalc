//! The application's window, a GTK one. A window is known to the rest of the program by a number, as on Windows; the
//! number of a window that has closed finds nothing.
use crate::window::messages::escape_pressed;
use gtk::{glib::Propagation, prelude::*};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    rc::Rc,
};

pub(in crate::window) type Window = gtk::Window;

/// Asks whether the window may close: `false` keeps it open.
pub type CloseHandler = Rc<dyn Fn() -> bool>;

/// The name of the window's class, and of the file that gives the desktop its icon and its name
/// (`deploy/linux/com.dnakode.dnacalc.desktop`).
pub(super) const APPLICATION: &str = "com.dnakode.dnacalc";

thread_local! {
    static WINDOWS: RefCell<Vec<gtk::Window>> = const { RefCell::new(Vec::new()) };
}

fn number(window: &gtk::Window) -> usize {
    window.as_ptr() as usize
}

/// The open window with this number.
pub(in crate::window) fn window_of(number_of: usize) -> Option<gtk::Window> {
    WINDOWS.with_borrow(|windows| windows.iter().find(|window| number(window) == number_of).cloned())
}

/// The application's window, owned by the thread that made it.
pub struct Shell {
    window: gtk::Window,
    close: Rc<RefCell<Option<CloseHandler>>>,
    /// The page's bar is the window's only one, and has the buttons ([`Self::look_at_desktop`]).
    own_bar: Cell<bool>,
}

impl Shell {
    /// The window, hidden, titled `title`.
    pub fn new(title: &str) -> Result<Self, String> {
        gtk::glib::set_prgname(Some(APPLICATION));
        gtk::init().map_err(|_| {
            "DNA Calc cannot open its window: there is no desktop to show it on (neither DISPLAY nor WAYLAND_DISPLAY \
             names one)"
                .to_owned()
        })?;
        if gtk::glib::application_name().as_deref() != Some(title) {
            gtk::glib::set_application_name(title);
        }
        gtk::Window::set_default_icon_name(APPLICATION);
        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title(title);
        // A tiling desktop draws the edges of its windows, and has no use for a title bar.
        if super::desktop::tiles() {
            window.set_decorated(false);
        }
        let close = Rc::new(RefCell::<Option<CloseHandler>>::default());
        let asked = close.clone();
        // One question at a time: its own message loop lets the person press Close again.
        let asking = Cell::new(false);
        window.connect_delete_event(move |_, _| {
            if asking.replace(true) {
                return Propagation::Stop;
            }
            let handler = asked.borrow().clone();
            let closes = handler.is_none_or(|handler| handler());
            asking.set(false);
            if closes { Propagation::Proceed } else { Propagation::Stop }
        });
        window.connect_destroy(|gone| WINDOWS.with_borrow_mut(|windows| windows.retain(|window| window != gone)));
        window.connect_key_press_event(|_, key| {
            if key.keyval() == gtk::gdk::keys::constants::Escape {
                escape_pressed();
            }
            Propagation::Proceed
        });
        WINDOWS.with_borrow_mut(|windows| windows.push(window.clone()));
        Ok(Self { window, close, own_bar: Cell::default() })
    }

    /// Sets (or with `None` clears) what decides whether the window may close.
    pub fn set_close_handler(&self, handler: Option<CloseHandler>) {
        *self.close.borrow_mut() = handler;
    }

    /// Sets the window's title.
    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// The window the application puts its page in.
    pub fn workbook_hwnd(&self) -> *mut c_void {
        self.window.as_ptr().cast()
    }

    /// The window, as the number the program passes on.
    pub fn hwnd(&self) -> usize {
        number(&self.window)
    }

    /// Sizes the window and shows it.
    pub fn show(&self, width: i32, height: i32) {
        self.size(width, height);
        self.window.show_all();
    }

    /// Sizes the window and leaves it hidden.
    pub fn size(&self, width: i32, height: i32) {
        self.window.set_default_size(width, height);
        self.window.resize(width.max(1), height.max(1));
    }
}

/// The title bar that the page draws (`title-bar.js` of the desktop program), where the desktop leaves it to us.
impl Shell {
    /// Looks whether the window needs a bar with buttons: where it floats and the desktop puts no bar over it, which
    /// `leaves_bar` says ([`super::desktop::draw_own_title_bar`]). In a row of tiles a window has no buttons.
    pub fn look_at_desktop(&self, leaves_bar: bool) {
        let title = self.window.title().unwrap_or_default();
        let floats = || super::desktop::floats(&title).unwrap_or(self.own_bar.get());
        self.own_bar.set(leaves_bar && floats());
    }

    /// Whether the page's bar is the window's only one.
    pub fn own_title_bar(&self) -> bool {
        self.own_bar.get()
    }

    /// Whether the person works in this window.
    pub fn title_bar_active(&self) -> Option<bool> {
        Some(self.window.is_active())
    }

    /// What the page asks of the window. Whether it was understood.
    pub fn title_bar(&self, asked: &str) -> bool {
        let title = self.window.title().unwrap_or_default();
        match asked.split_once(' ').unwrap_or((asked, "")) {
            ("here" | "menu", _) => true,
            ("drag", _) => {
                let pointer = self.window.display().default_seat().and_then(|seat| seat.pointer());
                if let (Some(pointer), Some(window)) = (pointer, self.window.window()) {
                    let (_, x, y, _) = window.device_position(&pointer);
                    let (_, left, top) = window.origin();
                    self.window.begin_move_drag(1, left + x, top + y, gtk::current_event_time());
                }
                true
            }
            ("size", _) => super::desktop::press("maximize", &title),
            ("button", "close") => {
                self.window.close();
                true
            }
            ("button", button) => super::desktop::press(button, &title),
            _ => false,
        }
    }
}

impl Shell {
    /// Puts this window a little below and beside `other`. The desktop places the windows here.
    pub fn step_from(&self, _other: usize) {}
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.set_close_handler(None);
        if window_of(self.hwnd()).is_some() {
            // SAFETY: the window is alive (its destruction takes it off the list), and nothing holds a child of it past
            // the shell: the page's view goes with the application before.
            unsafe { self.window.destroy() };
        }
    }
}

/// Sets the title of the window with this number, from a closure that cannot hold the shell.
pub fn set_window_title(hwnd: usize, title: &str) {
    if let Some(window) = window_of(hwnd) {
        window.set_title(title);
    }
}

/// Whether the window with this number shows.
pub fn window_visible(hwnd: usize) -> bool {
    window_of(hwnd).is_some_and(|window| window.is_visible())
}

/// Whether the window takes the mouse and the keyboard. A dialog holds all of the program's windows here by itself.
pub fn enable_window(_hwnd: usize, _enabled: bool) -> bool {
    true
}

/// Whether the person works in the window with this number: it has the keyboard.
pub fn window_active(hwnd: usize) -> bool {
    window_of(hwnd).is_some_and(|window| window.is_active())
}

/// Shows (and brings forward) or hides the window with this number.
pub fn show_window(hwnd: usize, visible: bool) {
    let Some(window) = window_of(hwnd) else { return };
    if visible {
        window.show_all();
        window.present();
    } else {
        window.hide();
    }
}

/// The size of the window's inside, while it is open.
pub fn client_size(window: *mut c_void) -> Option<(i32, i32)> {
    window_of(window as usize).map(|window| window.size())
}
