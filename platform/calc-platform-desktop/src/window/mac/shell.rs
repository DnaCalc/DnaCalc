//! The application's window on a Mac, its menu bar, and what Finder and the Dock ask of the program. A window is known
//! to the rest of the program by a number, as on Windows; the number of a window that has closed finds nothing.
use super::main_thread;
use block2::RcBlock;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply, NSBackingStoreType,
    NSMenu, NSMenuItem, NSWindow, NSWindowDelegate, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSNotification, NSNumber, NSPoint, NSRect, NSSize, NSString, NSURL};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    path::PathBuf,
    rc::Rc,
};

/// Asks whether the window may close: `false` keeps it open.
pub type CloseHandler = Rc<dyn Fn() -> bool>;

/// The window as the page's view gets it.
pub(in crate::window) type Window = Retained<NSWindow>;

/// What the person asked of the program outside its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// To open this file: a double-click in Finder, or a file dropped on the Dock's icon.
    Open(PathBuf),
    /// To run this command of the page: an item of the File menu.
    Command(&'static str),
    /// To end: Quit from the menu, the Dock or the system.
    Quit,
}

/// The File menu: each item's title, the page's command, and its key with Cmd (a capital has Shift too). The page has
/// the key first, and the menu when the page leaves it.
const FILE_MENU: [(&str, &str, &str); 5] = [
    ("New", "file.new", "n"),
    ("Open\u{2026}", "file.open", "o"),
    ("Save", "file.save", "s"),
    ("Save As\u{2026}", "file.save-as", "S"),
    ("Print\u{2026}", "file.print", "p"),
];

/// The Edit menu: each item's title, its key with Cmd, and what AppKit calls it. [`edit`] says who gets it.
fn edit_menu() -> [(&'static str, &'static str, Sel); 4] {
    [("Cut", "x", sel!(cut:)), ("Copy", "c", sel!(copy:)), ("Paste", "v", sel!(paste:)), ("Select All", "a", sel!(selectAll:))]
}

thread_local! {
    static WINDOWS: RefCell<Vec<Window>> = const { RefCell::new(Vec::new()) };
    static ASKED: RefCell<Vec<Asked>> = const { RefCell::new(Vec::new()) };
    /// Answers for the application and its menus. The system only borrows it, and it outlives every window.
    static PROGRAM: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

/// What the person asked for since the last call, oldest first. It can come before the page is ready.
pub fn take_asked() -> Vec<Asked> {
    ASKED.take()
}

fn number(window: &NSWindow) -> usize {
    std::ptr::from_ref(window) as usize
}

/// The open window with this number.
pub(in crate::window) fn window_of(number_of: usize) -> Option<Window> {
    WINDOWS.with_borrow(|windows| windows.iter().find(|window| number(window) == number_of).cloned())
}

#[derive(Default)]
struct Answers {
    close: RefCell<Option<CloseHandler>>,
    /// One question at a time: its own event loop lets the person press Close again.
    asking: Cell<bool>,
}

impl Answers {
    fn closes(&self) -> bool {
        if self.asking.replace(true) {
            return false;
        }
        let handler = self.close.borrow().clone();
        let closes = handler.is_none_or(|handler| handler());
        self.asking.set(false);
        closes
    }
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and this one has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DnaCalcShell"]
    #[ivars = Answers]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _: &NSWindow) -> bool {
            self.ivars().closes()
        }

        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, notification: &NSNotification) {
            let gone = notification.object().map(|object| Retained::as_ptr(&object) as usize);
            WINDOWS.with_borrow_mut(|windows| windows.retain(|window| Some(number(window)) != gone));
            super::wake();
        }
    }

    unsafe impl NSApplicationDelegate for Delegate {
        /// The program closes its windows one after the other, with the question about changes: AppKit's own way out ends
        /// the process on the spot.
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            ASKED.with_borrow_mut(|asked| asked.push(Asked::Quit));
            super::wake();
            NSApplicationTerminateReply::TerminateCancel
        }

        #[unsafe(method(application:openURLs:))]
        fn open_urls(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            let files = urls.iter().filter(|url| url.isFileURL()).filter_map(|url| super::path_of(&url));
            ASKED.with_borrow_mut(|asked| asked.extend(files.map(Asked::Open)));
        }
    }

    impl Delegate {
        #[unsafe(method(fileCommand:))]
        fn file_command(&self, item: &NSMenuItem) {
            if let Some((_, command, _)) = usize::try_from(item.tag()).ok().and_then(|at| FILE_MENU.get(at)) {
                ASKED.with_borrow_mut(|asked| asked.push(Asked::Command(command)));
            }
        }

        #[unsafe(method(editCommand:))]
        fn edit_command(&self, item: &NSMenuItem) {
            if let Some((_, key, action)) = usize::try_from(item.tag()).ok().and_then(|at| edit_menu().get(at).copied()) {
                edit(key, action);
            }
        }
    }
);

/// Does an item of the Edit menu. WebKit's own Cut, Copy and Paste know only text, so a page has the item's key first
/// (`page.js`), as when the person presses it. What the page leaves, and a field of the system's own windows, gets AppKit's
/// `action`.
fn edit(key: &str, action: Sel) {
    let act = move || {
        // SAFETY: an action of AppKit's own, for whatever has the keys.
        unsafe { NSApplication::sharedApplication(main_thread()).sendAction_to_from(action, None, None) };
    };
    let holder = NSApplication::sharedApplication(main_thread()).keyWindow().and_then(|window| window.firstResponder());
    let Some(page) = holder.filter(|holder| holder.respondsToSelector(sel!(evaluateJavaScript:completionHandler:))) else {
        return act();
    };
    let script = NSString::from_str(&format!("window.__dnacalcEdit ? __dnacalcEdit(\"{key}\") : false"));
    let answered = RcBlock::new(move |taken: *mut AnyObject, _: *mut AnyObject| {
        // SAFETY: WebKit gives the script's value, a number for true and false, or nothing when it failed.
        let taken = unsafe { taken.as_ref() }.and_then(|taken| taken.downcast_ref::<NSNumber>());
        if !taken.is_some_and(|taken| taken.as_bool()) {
            act();
        }
    });
    // SAFETY: WebKit's method, with a string and a block of two objects. It calls the block on this thread.
    let _: () = unsafe { msg_send![&*page, evaluateJavaScript: &*script, completionHandler: &*answered] };
}

impl Delegate {
    fn new(first: MainThreadMarker) -> Retained<Self> {
        let delegate = Self::alloc(first).set_ivars(Answers::default());
        // SAFETY: NSObject's own initializer.
        unsafe { msg_send![super(delegate), init] }
    }
}

/// The application's window, owned by the program's first thread.
pub struct Shell {
    window: Window,
    delegate: Retained<Delegate>,
    /// The upper left corner that [`Self::step_from`] gave it; else it shows in the middle.
    corner: Cell<Option<NSPoint>>,
}

impl Shell {
    /// The window, hidden, titled `title`.
    pub fn new(title: &str) -> Result<Self, String> {
        let first = MainThreadMarker::new().ok_or("the window belongs to the first thread of the program")?;
        let app = NSApplication::sharedApplication(first);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        if PROGRAM.with_borrow(Option::is_none) {
            let program = Delegate::new(first);
            app.setDelegate(Some(ProtocolObject::from_ref(&*program)));
            app.setMainMenu(Some(&menu_bar(title, &program)));
            PROGRAM.set(Some(program));
            app.finishLaunching();
        }
        let delegate = Delegate::new(first);
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let place = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1280.0, 900.0));
        // SAFETY: the window is not released when it closes, since `WINDOWS` and the shell hold it.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(first), place, style, NSBackingStoreType::Buffered, false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(&NSString::from_str(title));
        window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        window.center();
        WINDOWS.with_borrow_mut(|windows| windows.push(window.clone()));
        Ok(Self { window, delegate, corner: Cell::new(None) })
    }

    /// Sets (or with `None` clears) what decides whether the window may close.
    pub fn set_close_handler(&self, handler: Option<CloseHandler>) {
        *self.delegate.ivars().close.borrow_mut() = handler;
    }

    /// Sets the window's title.
    pub fn set_title(&self, title: &str) {
        self.window.setTitle(&NSString::from_str(title));
    }

    /// The window the application puts its page in.
    pub fn workbook_hwnd(&self) -> *mut c_void {
        self.hwnd() as *mut c_void
    }

    /// The window, as the number the program passes on.
    pub fn hwnd(&self) -> usize {
        number(&self.window)
    }

    /// Sizes the window and shows it.
    pub fn show(&self, width: i32, height: i32) {
        self.size(width, height);
        match self.corner.get() {
            Some(corner) => self.window.setFrameTopLeftPoint(corner),
            None => self.window.center(),
        }
        show_window(self.hwnd(), true);
    }

    /// Sizes the window and leaves it hidden.
    pub fn size(&self, width: i32, height: i32) {
        self.window.setContentSize(NSSize::new(width.into(), height.into()));
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.set_close_handler(None);
        self.window.close();
    }
}

/// The menus that a Mac program has to have for its keys to work: Cmd+C and the others of the Edit menu reach what
/// has the keys through it, and Cmd+Q the program.
fn menu_bar(title: &str, delegate: &Delegate) -> Retained<NSMenu> {
    let first = main_thread();
    let item = |menu: &NSMenu, title: &str, action, key: &str| {
        // SAFETY: each action is one that the first responder or the application has.
        unsafe { menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(title), action, &NSString::from_str(key)) };
    };
    let bar = NSMenu::new(first);
    let add = |name: &str, fill: &dyn Fn(&NSMenu)| {
        let menu = NSMenu::initWithTitle(NSMenu::alloc(first), &NSString::from_str(name));
        fill(&menu);
        let holder = NSMenuItem::new(first);
        holder.setTitle(&NSString::from_str(name));
        holder.setSubmenu(Some(&menu));
        bar.addItem(&holder);
    };
    add(title, &|menu| {
        item(menu, &format!("About {title}"), Some(sel!(orderFrontStandardAboutPanel:)), "");
        menu.addItem(&NSMenuItem::separatorItem(first));
        item(menu, &format!("Hide {title}"), Some(sel!(hide:)), "h");
        menu.addItem(&NSMenuItem::separatorItem(first));
        item(menu, &format!("Quit {title}"), Some(sel!(terminate:)), "q");
    });
    add("File", &|menu| {
        for (at, (title, _, key)) in FILE_MENU.iter().enumerate() {
            // SAFETY: the delegate has this action, and lives as long as the program.
            unsafe {
                let item = menu.addItemWithTitle_action_keyEquivalent(
                    &NSString::from_str(title), Some(sel!(fileCommand:)), &NSString::from_str(key),
                );
                item.setTarget(Some(delegate));
                item.setTag(at as isize);
            }
        }
    });
    add("Edit", &|menu| {
        for (at, (title, key, _)) in edit_menu().into_iter().enumerate() {
            // SAFETY: the delegate has this action, and lives as long as the program.
            unsafe {
                let item = menu.addItemWithTitle_action_keyEquivalent(
                    &NSString::from_str(title), Some(sel!(editCommand:)), &NSString::from_str(key),
                );
                item.setTarget(Some(delegate));
                item.setTag(at as isize);
            }
        }
    });
    add("Window", &|menu| {
        item(menu, "Minimize", Some(sel!(performMiniaturize:)), "m");
        item(menu, "Close", Some(sel!(performClose:)), "w");
    });
    bar
}

/// Sets the title of the window with this number, from a closure that cannot hold the shell.
pub fn set_window_title(hwnd: usize, title: &str) {
    if let Some(window) = window_of(hwnd) {
        window.setTitle(&NSString::from_str(title));
    }
}

/// Whether the window with this number shows.
pub fn window_visible(hwnd: usize) -> bool {
    window_of(hwnd).is_some_and(|window| window.isVisible())
}

impl Shell {
    /// Puts this window a little below and beside `other`.
    pub fn step_from(&self, other: usize) {
        if let Some(other) = window_of(other) {
            let frame = other.frame();
            let corner = NSPoint::new(frame.origin.x + 24.0, frame.origin.y + frame.size.height - 24.0);
            self.corner.set(Some(corner));
        }
    }
}

/// Whether the window takes the mouse and the keyboard. A dialog holds all of the program's windows here by itself.
pub fn enable_window(_hwnd: usize, _enabled: bool) -> bool {
    true
}

/// Whether the person works in the window with this number: it has the keyboard.
pub fn window_active(hwnd: usize) -> bool {
    window_of(hwnd).is_some_and(|window| window.isKeyWindow())
}

/// Shows (and brings forward) or hides the window with this number.
pub fn show_window(hwnd: usize, visible: bool) {
    let Some(window) = window_of(hwnd) else { return };
    if visible {
        window.makeKeyAndOrderFront(None);
        NSApplication::sharedApplication(main_thread()).activate();
    } else {
        window.orderOut(None);
    }
}

/// The size of the window's inside, while it is open.
pub fn client_size(window: *mut c_void) -> Option<(i32, i32)> {
    let size = window_of(window as usize)?.contentView()?.frame().size;
    Some((size.width as i32, size.height as i32))
}
