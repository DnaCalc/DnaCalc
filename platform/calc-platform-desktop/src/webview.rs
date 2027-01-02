//! The WebView2 host the desktop applications show their page in, and the string and bytes bridge
//! between that page and the native side.
//!
//! The host is skin deep. It creates the browser inside a window, loads a page (a mapped folder or
//! a URL), and carries text between the page's `chrome.webview.postMessage` and
//! [`WebView::on_message`] / [`WebView::post`]. A message may carry bytes after the
//! [`SEPARATOR`], base64 encoded: the page side is `apps/dna-calc-preview/web/desktop-bridge.js`. What the
//! messages mean is the application's.
use crate::assets::{Assets, content_type, requested_name};
use crate::bridge::{SEPARATOR, base64, proposed_name};
use crate::page_origin::{is_web_address, origin_of, same_origin};
use crate::{
    shell,
    start_time::note,
    start_look::StartLook,
    startup_paint::{self, Paint, Works},
};
use std::result::Result;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::Foundation::HWND as WinHwnd,
    core::{Interface, PCWSTR, PWSTR},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::ClientToScreen,
    UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*},
};

/// How a [`WebView`] is made.
pub struct WebViewOptions<'a> {
    /// The browser's user data folder.
    pub user_data: &'a Path,
    /// Extra Chromium switches (for example a remote debugging port).
    pub browser_args: String,
    /// What the window shows until its page does.
    pub look: StartLook,
    /// The name that the program's own pages are served under ([`WebView::serve_assets`], [`WebView::map_folder`]).
    pub host: &'a str,
}

/// How long the browser may stay out of sight behind the window's own picture.
const LONGEST_COVER: Duration = Duration::from_secs(10);

/// As [`LONGEST_COVER`], from when the page began to load: a browser that never says it has drawn shows all the same.
/// The first start of a new version can need more than a second, and the browser is empty until then.
const LONGEST_DRAWING: Duration = Duration::from_secs(4);

/// The same for the test page, which has nothing to wait for. The check of the screen needs time after it.
const LONGEST_TEST_DRAWING: Duration = Duration::from_secs(1);

/// What [`PAINTED_SCRIPT`] says once its page has drawn something for the first time. [`WebView::on_message`] keeps it
/// from the application.
const PAINTED: &str = "webview:painted";

/// Runs in the page. The browser tells of its first drawing, and a frame later that is on the screen.
const PAINTED_SCRIPT: &str = "if (window === top) new PerformanceObserver((list, all) => {
  if (!list.getEntriesByName('first-contentful-paint').length) return;
  all.disconnect();
  requestAnimationFrame(() => chrome.webview.postMessage('webview:painted'));
}).observe({ type: 'paint', buffered: true });";

/// A WebView2 browser inside a window.
pub struct WebView {
    parent: HWND,
    /// The browser's left edge and size in the window.
    bounds: Cell<Option<(i32, i32, i32)>>,
    origin: Cell<Option<(i32, i32)>>,
    /// The page was asked to take the keys that the frame has now.
    asked_focus: Cell<bool>,
    /// The browser is still out of sight, since then.
    covered: Rc<Cell<Option<Instant>>>,
    /// A page began to load then, while the browser was out of sight.
    loading: Rc<Cell<Option<Instant>>>,
    look: StartLook,
    view: ICoreWebView2,
    /// A handler holds it weakly: the browser keeps its handlers, and the two would keep each other after the window.
    controller: Rc<ICoreWebView2Controller>,
    environment: Rc<Environment>,
    /// The scripts of [`Self::add_script`] that the browser has not confirmed, and the first error it gave.
    scripts: Rc<RefCell<(usize, Option<String>)>>,
    /// The address of the page that [`Self::navigate`] loaded. The view stays on its origin, and only it is heard.
    page: Rc<RefCell<String>>,
    characters: Rc<Cell<Option<crate::Characters>>>,
}

/// A browser on its way: its processes start while the program does something else ([`WebView::begin`]).
pub struct StartingWebView {
    parent: HWND,
    user_data: PathBuf,
    args: String,
    /// The switch of [`own_name`], which is not in `args`.
    own_name: String,
    look: StartLook,
    works: Option<Works>,
    opening: Opening,
}

impl StartingWebView {
    /// Waits for the browser and gives its view, sized and in the window.
    pub fn finish(self) -> Result<WebView, String> {
        self.finish_with(|web| web.check_startup_paint())
    }

    fn finish_with(self, mut check: impl FnMut(&WebView) -> Result<Paint, String>) -> Result<WebView, String> {
        let Self { parent, user_data, mut args, own_name, look, works, opening } = self;
        let named = format!("{own_name} {args}");
        // WebView2 gives up when its messages wait too long, as while an add-in loads its libraries for a minute
        // (0x8007139F). Nothing holds the thread now.
        let opened = opening.wait(parent, look.clone()).or_else(|why| {
            if !why.contains("0x8007139F") {
                return Err(why);
            }
            eprintln!("{why}; starting the browser again");
            Opening::start(parent, &user_data, &named).wait(parent, look.clone())
        });
        let web = match opened {
            Ok(web) => {
                args = named;
                web
            }
            Err(why) if unsafe { IsWindow(parent) } == 0 => return Err(why),
            // An older DNA Calc that still runs has the profile without this switch, and a profile has one set of
            // switches at a time.
            Err(why) => {
                eprintln!("WebView2 with its own name for the page: {why}; trying without");
                Opening::start(parent, &user_data, &args).wait(parent, look.clone())?
            }
        };
        if works.is_some() {
            return Ok(web);
        }
        let paint = check(&web)?;
        note("test page seen on the screen");
        if paint == Paint::Presented {
            startup_paint::remember(&user_data, Works::AsItIs);
        }
        if paint != Paint::Missing {
            web.cover();
            return Ok(web);
        }

        let shutdown = match web.watch_browser_exit() {
            Ok(watch) => watch,
            Err(error) => {
                eprintln!("WebView2 software retry unavailable: {error}");
                return Ok(web);
            }
        };
        drop(web);
        // A WebView2 profile can have only one browser configuration at a time. Keep the
        // original profile and wait for the runtime to release it before changing the switches.
        if shutdown.wait() {
            eprintln!("WebView2 renderer responded without desktop paint; retrying with --disable-gpu");
            match Opening::start(parent, &user_data, &in_software(&args)).wait(parent, look.clone()) {
                Ok(web) => {
                    if check(&web)? == Paint::Presented {
                        startup_paint::remember(&user_data, Works::InSoftware);
                    }
                    web.cover();
                    return Ok(web);
                }
                Err(error) => eprintln!("WebView2 software retry failed: {error}"),
            }
        } else {
            eprintln!("WebView2 software retry unavailable: browser still using the profile");
        }
        Opening::start(parent, &user_data, &args).wait(parent, look)
    }
}

/// The switch that answers `host` inside the browser. No such computer has to exist, since the program gives the pages
/// itself, but WebView2 looks its name up all the same, and holds back the first file that a page asks for until that
/// has failed: 1.0 to 1.2 s at every start (measured with WebView2 159 on 26 December 2026, 0.05 to 0.1 s with this;
/// MicrosoftEdge/WebView2Feedback issue 2381). A `.localhost` name does as well, but would be another origin, without what
/// the page has stored.
fn own_name(host: &str) -> String {
    format!("--host-resolver-rules=\"MAP {host} 127.0.0.1\"")
}

fn bounds_at(left: i32, width: i32, height: i32) -> windows::Win32::Foundation::RECT {
    windows::Win32::Foundation::RECT { left, top: 0, right: left + width, bottom: height }
}

fn in_software(args: &str) -> String {
    format!("{args} --disable-gpu").trim().to_owned()
}

/// The two steps to a browser in a window, each of which WebView2 announces in a message to this thread.
struct Opening(Rc<RefCell<Option<Opened>>>);

type Opened = Result<(Rc<Environment>, ICoreWebView2Controller), String>;

/// A browser environment, which all views of the thread with the same profile and switches share. Each one that is made
/// keeps a handle of the browser's process for as long as the program runs, also after its view is gone (dc-9v55h).
struct Environment {
    user_data: PathBuf,
    args: String,
    made: ICoreWebView2Environment,
}

thread_local! {
    /// The views own it. It must not outlive them, because the thread leaves COM after its last window.
    static ENVIRONMENT: RefCell<std::rc::Weak<Environment>> = RefCell::default();
}

fn failed(what: &str, why: String) -> String {
    format!("WebView2 {what}: {why}")
}

impl Opening {
    fn start(parent: HWND, user_data: &Path, args: &str) -> Self {
        let opened = Rc::new(RefCell::new(None));
        if let Err(why) = Self::ask(parent as usize, user_data, args, opened.clone()) {
            *opened.borrow_mut() = Some(Err(why));
        }
        Self(opened)
    }

    fn ask(parent: usize, user_data: &Path, args: &str, opened: Rc<RefCell<Option<Opened>>>) -> Result<(), String> {
        let shared = ENVIRONMENT.with_borrow(|held| held.upgrade()).filter(|held| held.user_data == user_data && held.args == args);
        match shared {
            // An environment whose browser process has ended makes no more views: then a new one.
            Some(shared) => Self::view(parent, shared, opened.clone(), true).or_else(|_| Self::make(parent, user_data, args, opened)),
            None => Self::make(parent, user_data, args, opened),
        }
    }

    /// The first step: an environment of its own.
    fn make(parent: usize, user_data: &Path, args: &str, opened: Rc<RefCell<Option<Opened>>>) -> Result<(), String> {
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe { options.set_additional_browser_arguments(args.to_owned()) };
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let folder = CoTaskMemPWSTR::from(user_data.to_string_lossy().as_ref());
        let (user_data, args) = (user_data.to_owned(), args.to_owned());
        let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |code, environment| {
            note("browser environment");
            let asked = code.map_err(|e| e.to_string()).and_then(|()| environment.ok_or("none came".to_owned()))
                .map_err(|why| failed("environment", why))
                .and_then(|made| {
                    let shared = Rc::new(Environment { user_data: user_data.clone(), args: args.clone(), made });
                    ENVIRONMENT.set(Rc::downgrade(&shared));
                    Self::view(parent, shared, opened.clone(), false)
                });
            if let Err(why) = asked {
                *opened.borrow_mut() = Some(Err(why));
            }
            Ok(())
        }));
        unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), *folder.as_ref().as_pcwstr(), &options, &made) }
            .map_err(|e| failed("environment", e.to_string()))
    }

    /// The second step: a browser of `shared` in the window. `again`: when that fails, with a new environment.
    fn view(parent: usize, shared: Rc<Environment>, opened: Rc<RefCell<Option<Opened>>>, again: bool) -> Result<(), String> {
        // The person may have closed the window meanwhile.
        if unsafe { IsWindow(parent as HWND) } == 0 {
            return Err("WebView2 parent closed during startup".to_owned());
        }
        let held = shared.clone();
        let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |code, controller| {
            note("browser view");
            let controller = code.map_err(|e| e.to_string())
                .and_then(|()| controller.ok_or("none came".to_owned()))
                .map_err(|why| failed("controller", why));
            if again && let Err(why) = &controller {
                eprintln!("{why}; trying with a new environment");
                if let Err(why) = Self::make(parent, &held.user_data, &held.args, opened.clone()) {
                    *opened.borrow_mut() = Some(Err(why));
                }
                return Ok(());
            }
            // The window shows its own picture until the page has one (`WebView::reveal`).
            if let Ok(controller) = &controller {
                let _ = unsafe { controller.SetIsVisible(false) };
            }
            *opened.borrow_mut() = Some(controller.map(|controller| (held.clone(), controller)));
            Ok(())
        }));
        unsafe { shared.made.CreateCoreWebView2Controller(WinHwnd(parent as *mut _), &made) }
            .map_err(|e| failed("controller", e.to_string()))
    }

    fn wait(self, parent: HWND, look: StartLook) -> Result<WebView, String> {
        loop {
            shell::pump_pending();
            if unsafe { IsWindow(parent) } == 0 {
                return Err("WebView2 parent closed during startup".to_owned());
            }
            let opened = self.0.borrow_mut().take();
            match opened {
                Some(opened) => {
                    let (environment, controller) = opened?;
                    return WebView::over(parent, environment, controller, look);
                }
                // Until a message comes, and a little longer at most: the window may go without one.
                None => unsafe {
                    MsgWaitForMultipleObjectsEx(0, std::ptr::null(), 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                },
            }
        }
    }
}

impl WebView {
    /// Creates the browser in `parent`, sized and visible. The calling thread must have entered
    /// a single-threaded apartment ([`crate::Shell::new`] does).
    pub fn create(parent: HWND, options: &WebViewOptions<'_>) -> Result<Self, String> {
        Self::begin(parent, options).finish()
    }

    /// Starts the browser for `parent` without waiting for it, so that a program can do its own work meanwhile. It
    /// gets further whenever the thread reads its messages.
    pub fn begin(parent: HWND, options: &WebViewOptions<'_>) -> StartingWebView {
        let args = options.browser_args.trim().to_owned();
        let look = options.look.clone();
        let user_data = options.user_data.to_owned();
        let software = [&args, &std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default()]
            .into_iter()
            .flat_map(|args| args.split_ascii_whitespace())
            .any(|arg| arg.trim_matches('"') == "--disable-gpu");
        let works = if software { Some(Works::AsItIs) } else { startup_paint::remembered(&user_data) };
        let args = if works == Some(Works::InSoftware) { in_software(&args) } else { args };
        // First, so that the program's user can give rules of their own: the browser takes the last ones.
        let own_name = own_name(options.host);
        let opening = Opening::start(parent, &user_data, &format!("{own_name} {args}"));
        StartingWebView { parent, user_data, args, own_name, look, works, opening }
    }

    fn over(
        parent: HWND,
        environment: Rc<Environment>,
        controller: ICoreWebView2Controller,
        look: StartLook,
    ) -> Result<Self, String> {
        let view = match unsafe { controller.CoreWebView2() } {
            Ok(view) => view,
            Err(error) => {
                let _ = unsafe { controller.Close() };
                return Err(error.to_string());
            }
        };
        let this = Self {
            parent,
            bounds: Cell::new(None),
            origin: Cell::new(None),
            asked_focus: Cell::new(false),
            covered: Rc::new(Cell::new(Some(Instant::now()))),
            loading: Rc::default(),
            look,
            view,
            controller: Rc::new(controller),
            environment,
            scripts: Rc::default(),
            characters: Rc::default(),
            page: Rc::default(),
        };
        this.stay_on_page()?;
        // Between two pages the browser shows this instead of white.
        if let Ok(controller) = this.controller.cast::<ICoreWebView2Controller2>() {
            let [r, g, b] = this.look.ground;
            let _ = unsafe { controller.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: r, G: g, B: b }) };
        }
        this.update_parent()?;
        this.show_once_painted()?;
        let mut version = PWSTR::null();
        let version = unsafe { this.environment.made.BrowserVersionString(&mut version) }
            .map(|()| take_pwstr(version))
            .unwrap_or_else(|_| "unknown".to_owned());
        let dpi = unsafe { GetDpiForWindow(parent) };
        let visible = unsafe { IsWindowVisible(parent) } != 0;
        eprintln!(
            "WebView2 startup: runtime={version}, hosting=HWND, parent visible={visible}, bounds={:?}, dpi={dpi}",
            this.bounds.get()
        );
        Ok(this)
    }

    fn check_startup_paint(&self) -> Result<Paint, String> {
        self.wait_for_scripts()?;
        match startup_paint::check(&self.view, self.parent, &self.look, || {
            if self.loading.get().is_some_and(|since| since.elapsed() > LONGEST_TEST_DRAWING) {
                self.covered.set(None);
            }
            self.sync_parent();
            self.covered.get().is_none()
        }) {
            Ok(Paint::WindowClosed) => Err("WebView2 parent closed during startup".to_owned()),
            Ok(result) => Ok(result),
            Err(error) => {
                eprintln!("WebView2 startup paint check unavailable: {error}");
                Ok(Paint::Unobservable)
            }
        }
    }

    /// Lets the browser draw beside the window's visible part, and shows it over the window's own picture once its page
    /// has drawn something. A browser that is not visible to itself draws nothing, and would be empty at first.
    fn show_once_painted(&self) -> Result<(), String> {
        let (covered, controller, parent) = (self.covered.clone(), Rc::downgrade(&self.controller), self.parent as usize);
        let begun = self.loading.clone();
        let hears = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            // The test page can say it late, when the browser is out of sight again for the page that follows
            // (`cover`). That page has not begun to load then, and it says it itself.
            if begun.get().is_none() {
                return Ok(());
            }
            let mut message = PWSTR::null();
            // A message that is not text is the application's.
            if unsafe { args.TryGetWebMessageAsString(&mut message) }.is_ok()
                && take_pwstr(message) == PAINTED
                && covered.take().is_some()
            {
                note("the page is drawn");
                if let Some((width, height)) = shell::client_size(parent as HWND)
                    && let Some(controller) = controller.upgrade()
                {
                    unsafe { controller.SetBounds(bounds_at(0, width, height)) }?;
                }
            }
            Ok(())
        }));
        let loading = self.loading.clone();
        let loads = ContentLoadingEventHandler::create(Box::new(move |_, _| {
            loading.set(Some(Instant::now()));
            Ok(())
        }));
        let mut token = 0i64;
        unsafe {
            self.view.add_WebMessageReceived(&hears, &mut token).map_err(|e| e.to_string())?;
            self.view.add_ContentLoading(&loads, &mut token).map_err(|e| e.to_string())?;
            self.controller.SetIsVisible(true).map_err(|e| e.to_string())?;
        }
        self.add_script(PAINTED_SCRIPT)
    }

    /// The window's own picture again, until the page that comes after the test page is drawn: between two pages the
    /// browser is empty.
    fn cover(&self) {
        self.loading.set(None);
        self.covered.set(Some(Instant::now()));
        let _ = self.update_parent();
    }

    /// Synchronizes the browser with its HWND's client size and screen position after window
    /// messages have been dispatched.
    pub fn sync_parent(&self) {
        // Normally the page's first drawing shows the browser (`show_once_painted`). It never stays out of sight for long.
        if self.covered.get().is_some_and(|since| since.elapsed() > LONGEST_COVER)
            || self.loading.get().is_some_and(|since| since.elapsed() > LONGEST_DRAWING)
        {
            self.covered.set(None);
        }
        let _ = self.update_parent();
        self.take_focus_from_frame();
    }

    /// Windows gives the keys to the frame when a person comes back to it from another program or a file
    /// dialog. The frame has no use for them, and the page would hear no key until a click: it gets them.
    fn take_focus_from_frame(&self) {
        // A browser out of sight takes no keys. It gets them once it shows.
        if self.covered.get().is_some() {
            return;
        }
        let holder = unsafe { GetFocus() };
        let on_frame = !holder.is_null()
            && (holder == self.parent || unsafe { IsChild(holder, self.parent) } != 0);
        if on_frame && !self.asked_focus.replace(true) {
            let _ = unsafe { self.controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        } else if !on_frame {
            self.asked_focus.set(false);
        }
    }

    fn update_parent(&self) -> Result<(), String> {
        if let Some((width, height)) = shell::client_size(self.parent)
            && width > 0
            && height > 0
        {
            let left = if self.covered.get().is_some() { width } else { 0 };
            if self.bounds.get() != Some((left, width, height)) {
                unsafe { self.controller.SetBounds(bounds_at(left, width, height)) }.map_err(|e| e.to_string())?;
                self.bounds.set(Some((left, width, height)));
            }
        }
        let mut origin = POINT { x: 0, y: 0 };
        if unsafe { ClientToScreen(self.parent, &mut origin) } != 0
            && self.origin.get() != Some((origin.x, origin.y))
        {
            unsafe { self.controller.NotifyParentWindowPositionChanged() }
                .map_err(|e| e.to_string())?;
            self.origin.set(Some((origin.x, origin.y)));
        }
        Ok(())
    }

    fn watch_browser_exit(&self) -> Result<BrowserExit, String> {
        let environment = self
            .environment
            .made
            .cast::<ICoreWebView2Environment5>()
            .map_err(|e| e.to_string())?;
        let exited = Rc::new(Cell::new(false));
        let handler = BrowserProcessExitedEventHandler::create(Box::new({
            let exited = exited.clone();
            move |_, _| {
                exited.set(true);
                Ok(())
            }
        }));
        let mut token = 0;
        unsafe { environment.add_BrowserProcessExited(&handler, &mut token) }
            .map_err(|e| e.to_string())?;
        Ok(BrowserExit {
            environment,
            exited,
            token,
        })
    }

    /// Turns off the browser's own keys (F5 and Ctrl+R reload, Ctrl+P print, Ctrl+F find, F12 and
    /// Ctrl+Shift+I developer tools, Ctrl+Plus zoom) for a page that is an application: it takes
    /// them for its own commands, as Excel's F5, Ctrl+R, Ctrl+P, Ctrl+F and F12 are, and a reload
    /// would lose its unsaved work. The page still receives every key; editing keys stay.
    pub fn disable_browser_keys(&self) -> Result<(), String> {
        let settings = unsafe { self.view.Settings() }.map_err(|e| e.to_string())?;
        let settings = settings
            .cast::<ICoreWebView2Settings3>()
            .map_err(|e| format!("this WebView2 runtime cannot turn off browser keys: {e}"))?;
        unsafe { settings.SetAreBrowserAcceleratorKeysEnabled(false) }.map_err(|e| e.to_string())
    }

    /// Lets the page at `origin` read the clipboard without WebView2's prompt: the application's
    /// own Paste button and menu read it, as Excel's do (dc-drsgm). Ctrl+V needs no permission
    /// (its paste event carries the text). Other permissions, and other pages, keep the default.
    pub fn allow_clipboard_read(&self, origin: &str) -> Result<(), String> {
        let origin = origin.to_owned();
        let mut token = 0i64;
        unsafe {
            self.view
                .add_PermissionRequested(
                    &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut uri = PWSTR::null();
                            args.Uri(&mut uri)?;
                            let uri = take_pwstr(uri);
                            let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                            args.PermissionKind(&mut kind)?;
                            if kind == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ
                                && same_origin(&uri, &origin)
                            {
                                args.SetState(COREWEBVIEW2_PERMISSION_STATE_ALLOW)?;
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())
        }
    }

    /// Runs `source` in every document before its own scripts (the page side of the bridge). The next
    /// [`Self::navigate`] waits until the browser has it: with several scripts, one wait instead of one for each.
    pub fn add_script(&self, source: &str) -> Result<(), String> {
        let js = CoTaskMemPWSTR::from(source);
        let scripts = self.scripts.clone();
        let has_it = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |code, _| {
            let mut scripts = scripts.borrow_mut();
            scripts.0 -= 1;
            if let Err(why) = code {
                scripts.1.get_or_insert(format!("WebView2 script: {why}"));
            }
            Ok(())
        }));
        self.scripts.borrow_mut().0 += 1;
        unsafe { self.view.AddScriptToExecuteOnDocumentCreated(*js.as_ref().as_pcwstr(), &has_it) }.map_err(|e| {
            self.scripts.borrow_mut().0 -= 1;
            format!("WebView2 script: {e}")
        })
    }

    fn wait_for_scripts(&self) -> Result<(), String> {
        while self.scripts.borrow().0 > 0 {
            if unsafe { IsWindow(self.parent) } == 0 {
                return Err("WebView2 parent closed during startup".to_owned());
            }
            unsafe { MsgWaitForMultipleObjectsEx(0, std::ptr::null(), 50, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
            shell::pump_pending();
        }
        self.scripts.borrow_mut().1.take().map_or(Ok(()), Err)
    }

    /// Serves `folder` as `https://<host>/`, so a built page loads without a server.
    pub fn map_folder(&self, host: &str, folder: &Path) -> Result<(), String> {
        let view = self
            .view
            .cast::<ICoreWebView2_3>()
            .map_err(|e| e.to_string())?;
        let host = CoTaskMemPWSTR::from(host);
        let folder = CoTaskMemPWSTR::from(folder.to_string_lossy().as_ref());
        unsafe {
            view.SetVirtualHostNameToFolderMapping(
                *host.as_ref().as_pcwstr(),
                *folder.as_ref().as_pcwstr(),
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
            )
        }
        .map_err(|e| e.to_string())
    }

    /// Serves `assets` as `https://<host>/`, answering the page's requests from memory: a page
    /// that is embedded in the executable loads with no folder and no server. The worksheet's characters
    /// ([`Self::draw_characters`]) and the fonts of Office are there when the page asks for them. A request for a file the block does not hold gets a 404.
    pub fn serve_assets(&self, host: &str, assets: Arc<Assets>) -> Result<(), String> {
        let filter = format!("https://{host}/*");
        let wide = CoTaskMemPWSTR::from(filter.as_str());
        unsafe {
            self.view.AddWebResourceRequestedFilter(
                *wide.as_ref().as_pcwstr(),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            )
        }
        .map_err(|e| e.to_string())?;
        let environment = self.environment.made.clone();
        let prefix = format!("https://{host}");
        let characters = self.characters.clone();
        let mut token = 0i64;
        unsafe {
            self.view
                .add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let request = args.Request()?;
                        let mut uri = PWSTR::null();
                        request.Uri(&mut uri)?;
                        let uri = take_pwstr(uri);
                        let path = uri.strip_prefix(&prefix);
                        note(&format!("the page asks for {}", path.unwrap_or(&uri).chars().take(60).collect::<String>()));
                        let asked = |name: &str| path.and_then(|path| path.strip_prefix('/')?.strip_prefix(name)?.strip_prefix('?'))
                            .and_then(calc_glyphs::Wanted::parse);
                        let made = match asked("characters") {
                            Some(wanted) => characters.get().and_then(|draw| draw(&wanted)).map(|set| ("characters", set.write())),
                            None => asked(crate::fonts::OFFICE_FONT).and_then(|wanted| crate::fonts::office_font(&wanted))
                                .map(|font| (crate::fonts::OFFICE_FONT, font)),
                        };
                        let found = match &made {
                            Some((name, bytes)) => Some(((*name).to_owned(), bytes.as_slice())),
                            None => path
                                .and_then(requested_name)
                                .and_then(|name| assets.get(&name).map(|bytes| (name, bytes))),
                        };
                        let (status, reason, kind, bytes): (i32, &str, &str, &[u8]) = match &found {
                            Some((name, bytes)) => (200, "OK", content_type(name), bytes),
                            None => (404, "Not Found", "text/plain", b"not found"),
                        };
                        let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(bytes));
                        let headers = format!(
                            "Content-Type: {kind}
Cache-Control: no-store
"
                        );
                        let headers = CoTaskMemPWSTR::from(headers.as_str());
                        let reason = CoTaskMemPWSTR::from(reason);
                        let response = environment.CreateWebResourceResponse(
                            stream.as_ref(),
                            status,
                            *reason.as_ref().as_pcwstr(),
                            *headers.as_ref().as_pcwstr(),
                        )?;
                        args.SetResponse(&response)
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())
        }
    }

    /// Answers the page's requests for a worksheet's characters.
    pub fn draw_characters(&self, characters: crate::Characters) {
        self.characters.set(Some(characters));
    }

    /// Calls `handler` when the process that ran the page has ended, which leaves the window without a page.
    pub fn on_page_ended(&self, handler: impl Fn() + 'static) -> Result<(), String> {
        let ended = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
            unsafe { args.ProcessFailedKind(&mut kind) }?;
            if [COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED].contains(&kind) {
                handler();
            }
            Ok(())
        }));
        let mut token = 0i64;
        unsafe { self.view.add_ProcessFailed(&ended, &mut token) }.map_err(|e| e.to_string())
    }

    /// Calls `handler` with the page's title, each time it changes (`document.title`).
    pub fn on_title_changed(&self, handler: impl Fn(String) + 'static) -> Result<(), String> {
        let mut token = 0i64;
        unsafe {
            self.view
                .add_DocumentTitleChanged(
                    &DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(view) = sender {
                            let mut title = PWSTR::null();
                            if view.DocumentTitle(&mut title).is_ok() {
                                handler(take_pwstr(title));
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())
        }
    }

    /// Keeps the view on the page: a link elsewhere opens in the person's browser, and anything else is dropped.
    fn stay_on_page(&self) -> Result<(), String> {
        let page = self.page.clone();
        let navigates = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut target = PWSTR::null();
            unsafe { args.Uri(&mut target) }?;
            let target = take_pwstr(target);
            let page = page.borrow().clone();
            // Before there is a page, the view shows the test of its own drawing.
            if !page.is_empty() && !is_of_page(&target, &page) {
                unsafe { args.SetCancel(true) }?;
                open_outside(&target);
            }
            Ok(())
        }));
        let opens = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut target = PWSTR::null();
            unsafe { args.Uri(&mut target) }?;
            unsafe { args.SetHandled(true) }?;
            open_outside(&take_pwstr(target));
            Ok(())
        }));
        let (mut first, mut second) = (0i64, 0i64);
        unsafe { self.view.add_NavigationStarting(&navigates, &mut first) }
            .and_then(|()| unsafe { self.view.add_NewWindowRequested(&opens, &mut second) })
            .map_err(|e| e.to_string())
    }

    /// Calls `handler` with each string the page posts (`chrome.webview.postMessage`), in order and from the message loop.
    pub fn on_message(&self, handler: impl Fn(String) + 'static) -> Result<(), String> {
        let page = self.page.clone();
        let handler = std::rc::Rc::new(handler);
        let mut token = 0i64;
        unsafe {
            self.view
                .add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut source = PWSTR::null();
                            args.Source(&mut source)?;
                            let heard = is_of_page(&take_pwstr(source), &page.borrow());
                            let mut message = PWSTR::null();
                            if heard && args.TryGetWebMessageAsString(&mut message).is_ok() {
                                let (handler, message) = (handler.clone(), take_pwstr(message));
                                if message == PAINTED {
                                    return Ok(());
                                }
                                crate::later::later(move || handler(message));
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                )
                .map_err(|e| e.to_string())
        }
    }

    /// Posts `text` to the page, followed by `bytes` after the [`SEPARATOR`] when there are any.
    pub fn post(&self, text: &str, bytes: Option<&[u8]>) -> Result<(), String> {
        let message = match bytes {
            None => text.to_owned(),
            Some(bytes) => format!("{text}{SEPARATOR}{}", base64(bytes)),
        };
        let wide = CoTaskMemPWSTR::from(message.as_str());
        unsafe { self.view.PostWebMessageAsString(*wide.as_ref().as_pcwstr()) }
            .map_err(|e| format!("post to page failed: {e}"))
    }

    /// Saves every download the page starts into `folder`, under the name the browser proposed,
    /// without asking: the save path of a run that has no person to choose a file (the smoke
    /// suite's `--save-dir`). A file of the same name is replaced.
    pub fn save_downloads_to(&self, folder: &Path) -> Result<(), String> {
        let view = self
            .view
            .cast::<ICoreWebView2_4>()
            .map_err(|e| e.to_string())?;
        // WebView2 wants a full backslash path, not a canonical verbatim one.
        let folder = folder.canonicalize().map_err(|e| e.to_string())?;
        let text = folder.to_string_lossy();
        let folder = std::path::PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text));
        let mut token = 0i64;
        unsafe {
            view.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut proposed = PWSTR::null();
                        if args.ResultFilePath(&mut proposed).is_ok() {
                            let proposed = take_pwstr(proposed);
                            let name = proposed_name(Path::new(&proposed));
                            if let Some(name) = name {
                                let target = folder.join(name);
                                let _ = std::fs::remove_file(&target);
                                let wide = CoTaskMemPWSTR::from(target.to_string_lossy().as_ref());
                                if let Err(why) = args.SetResultFilePath(*wide.as_ref().as_pcwstr())
                                {
                                    eprintln!(
                                        "dna-calc-desktop: cannot save to {}: {why}",
                                        target.display()
                                    );
                                }
                                let _ = args.SetHandled(true);
                            } else {
                                // Without a usable name it is not saved elsewhere instead.
                                let _ = args.SetCancel(true);
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|e| e.to_string())
        }
    }

    /// Observe a download's actual saved path only when WebView2 reports completion.
    /// `started` can capture the application's current document identity; returning None
    /// ignores a download. No notification is sent for an interrupted or cancelled save.
    pub fn on_download_completed(
        &self,
        started: impl Fn(&Path) -> Option<Rc<dyn Fn(&Path)>> + 'static,
    ) -> Result<(), String> {
        let view = self
            .view
            .cast::<ICoreWebView2_4>()
            .map_err(|e| e.to_string())?;
        let mut token = 0;
        unsafe {
            view.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut proposed = PWSTR::null();
                    args.ResultFilePath(&mut proposed)?;
                    let proposed = take_pwstr(proposed);
                    let Some(completed) = started(Path::new(&proposed)) else {
                        return Ok(());
                    };
                    let operation = args.DownloadOperation()?;
                    let subscription = Rc::new(std::cell::Cell::new(0));
                    let remove = subscription.clone();
                    let handler =
                        StateChangedEventHandler::create(Box::new(move |operation, _| {
                            let Some(operation) = operation else {
                                return Ok(());
                            };
                            let mut state = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                            operation.State(&mut state)?;
                            if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                                let mut path = PWSTR::null();
                                operation.ResultFilePath(&mut path)?;
                                let path = take_pwstr(path);
                                completed(Path::new(&path));
                            }
                            if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                                operation.remove_StateChanged(remove.get())?;
                            }
                            Ok(())
                        }));
                    let mut token = 0;
                    operation.add_StateChanged(&handler, &mut token)?;
                    subscription.set(token);
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|e| e.to_string())
        }
    }

    /// Loads `url` (a web address or a mapped folder's).
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        self.wait_for_scripts()?;
        url.clone_into(&mut self.page.borrow_mut());
        let wide = CoTaskMemPWSTR::from(url);
        unsafe { self.view.Navigate(*wide.as_ref().as_pcwstr()) }.map_err(|e| e.to_string())
    }
}

/// Whether `url` is the page itself or one of its origin.
fn is_of_page(url: &str, page: &str) -> bool {
    match origin_of(page) {
        Some(origin) => same_origin(url, &origin),
        None => url == page,
    }
}

fn open_outside(url: &str) {
    if is_web_address(url) {
        crate::dialogs::open_url(url);
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        let _ = unsafe { self.controller.Close() };
    }
}

struct BrowserExit {
    environment: ICoreWebView2Environment5,
    exited: Rc<Cell<bool>>,
    token: i64,
}

impl BrowserExit {
    fn wait(self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !self.exited.get() && Instant::now() < deadline {
            shell::pump_pending();
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = unsafe { self.environment.remove_BrowserProcessExited(self.token) };
        self.exited.get()
    }
}

/// The version of the WebView2 Evergreen runtime installed on this machine, or `None` when there
/// is none (a runtime in the folder `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` names is the one asked
/// about).
pub fn runtime_version() -> Option<String> {
    let mut version = PWSTR::null();
    unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }.ok()?;
    let version = take_pwstr(version);
    (!version.is_empty()).then_some(version)
}

/// Where a person downloads the WebView2 Evergreen runtime.
pub const RUNTIME_DOWNLOAD: &str =
    "https://developer.microsoft.com/microsoft-edge/webview2/#download-section";

/// Makes the process render at each display's real scale. Call before the first window.
pub fn per_monitor_dpi_aware() {
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
}

/// A repeating timer on the calling thread. The message loop ([`run_message_loop`]) reports it as
/// [`ThreadMessage::Timer`] with the `id` it was started with.
///
/// It belongs to a window of its own, never seen. A timer without a window shares one set of ids with
/// every other such timer of the thread, so an add-in's `KillTimer` or `SetTimer` with a stale id would
/// stop it, and with it the calculation it drives.
pub struct ThreadTimer {
    window: HWND,
    id: usize,
    milliseconds: u32,
}

const TIMER_CLASS: windows_sys::core::PCWSTR = windows_sys::core::w!("DnaCalcTimer");

impl ThreadTimer {
    pub fn start(id: usize, milliseconds: u32) -> Result<Self, String> {
        let failed = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
        unsafe {
            let instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(DefWindowProcW);
            class.hInstance = instance;
            class.lpszClassName = TIMER_CLASS;
            // A second timer finds the class registered; any other failure shows at once below.
            RegisterClassW(&class);
            let window = CreateWindowExW(
                0,
                TIMER_CLASS,
                std::ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            );
            if window.is_null() {
                return Err(failed("the timer's window"));
            }
            let timer = Self { window, id, milliseconds };
            if SetTimer(window, id, milliseconds, None) == 0 {
                return Err(failed("SetTimer"));
            }
            Ok(timer)
        }
    }

    /// Starts the timer again, whether or not Windows still has it, which is the answer.
    pub(crate) fn restart(&self) -> bool {
        let existed = self.stop();
        unsafe { SetTimer(self.window, self.id, self.milliseconds, None) };
        existed
    }

    /// Stops the timer. Whether Windows still had it.
    pub(crate) fn stop(&self) -> bool {
        unsafe { KillTimer(self.window, self.id) != 0 }
    }

    /// Whether `window` is the window of a [`ThreadTimer`].
    fn owns(window: HWND) -> bool {
        let mut name = [0u16; 16];
        let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
        name[..length.max(0) as usize].iter().copied().eq("DnaCalcTimer".encode_utf16())
    }
}

impl Drop for ThreadTimer {
    fn drop(&mut self) {
        // The window's timer ends with it.
        unsafe { DestroyWindow(self.window) };
    }
}

/// A message posted to the thread itself, not to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadMessage {
    /// A [`ThreadTimer`] ticked; the number is the id it was started with.
    Timer(usize),
    /// A [`crate::Background`] job finished.
    Background,
    /// Any other message, by its code.
    Other(u32),
}

/// Runs the calling thread's message loop until `stop` says so (checked before each wait) or the
/// loop ends. Messages for a window are dispatched; a message posted to the thread itself goes to
/// `on_thread_message`.
pub fn run_message_loop(
    mut stop: impl FnMut() -> bool,
    mut on_thread_message: impl FnMut(ThreadMessage),
) {
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while !stop() && unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
        if message.message == WM_TIMER {
            if !message.hwnd.is_null() && ThreadTimer::owns(message.hwnd) {
                on_thread_message(ThreadMessage::Timer(message.wParam));
                continue;
            }
            // Any other timer is an add-in's: one without a window still has a procedure to call.
        } else if message.hwnd.is_null() {
            on_thread_message(match message.message {
                crate::WM_BACKGROUND => ThreadMessage::Background,
                other => ThreadMessage::Other(other),
            });
            continue;
        }
        if crate::task_pane::takes(&message) {
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: an add-in on this thread stops or replaces every timer that has no window.
    #[test]
    fn a_timer_survives_an_add_in_that_kills_timers_it_does_not_own() {
        const ID: usize = 0x444e41;
        thread_local!(static CALLED: Cell<bool> = const { Cell::new(false) });
        unsafe extern "system" fn called(_: HWND, _: u32, _: usize, _: u32) {
            CALLED.set(true);
        }
        let timer = ThreadTimer::start(ID, 1).unwrap();
        for id in (0..=0xffff).chain([ID]) {
            unsafe { KillTimer(std::ptr::null_mut(), id) };
        }
        let theirs = unsafe { SetTimer(std::ptr::null_mut(), ID, 1, Some(called)) };
        let (ticks, started) = (Cell::new(0), Instant::now());
        run_message_loop(
            || ticks.get() >= 3 && CALLED.get() || started.elapsed() > Duration::from_secs(5),
            |message| {
                if message == ThreadMessage::Timer(ID) {
                    ticks.set(ticks.get() + 1);
                }
            },
        );
        unsafe { KillTimer(std::ptr::null_mut(), theirs) };
        drop(timer);
        assert!(ticks.get() >= 3, "the timer ticked {} times", ticks.get());
        assert!(CALLED.get(), "the add-in's own timer is called");
    }

    /// Native-only: reconfiguring the profile requires the actual WebView2 browser process.
    #[test]
    #[ignore = "requires WebView2 Evergreen and an uncovered interactive Windows desktop"]
    fn missing_startup_paint_recreates_browser_in_software() {
        let shell = crate::Shell::new("WebView2 software retry test").unwrap();
        shell.show(800, 600);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let profile = std::env::temp_dir().join(format!("dnacalc-paint-{stamp}"));
        let options = WebViewOptions {
            user_data: &profile,
            browser_args: String::new(),
            look: StartLook::first("WebView2 test", false),
            host: "webview.test",
        };
        let mut browsers = Vec::new();
        let web = WebView::begin(shell.workbook_hwnd(), &options).finish_with(|web| {
            let mut pid = 0;
            unsafe { web.view.BrowserProcessId(&mut pid) }.unwrap();
            assert_ne!(pid, 0);
            browsers.push(pid);
            if browsers.len() == 1 {
                // Supply a failed observation so a healthy machine also exercises the retry.
                return Ok(Paint::Missing);
            }
            assert_eq!(web.check_startup_paint()?, Paint::Presented);
            Ok(Paint::Presented)
        })
        .unwrap();

        let shutdown = web.watch_browser_exit().unwrap();
        drop(web);
        if shutdown.wait() {
            let _ = std::fs::remove_dir_all(&profile);
        }
        assert_eq!(browsers.len(), 2);
        assert_ne!(browsers[0], browsers[1]);
    }

    /// Native-only: the frame gets the keys as it does when a person comes back to the program, and gives them to
    /// the page.
    #[test]
    #[ignore = "requires WebView2 Evergreen and an interactive Windows desktop"]
    fn the_page_gets_the_keys_that_come_back_to_the_frame() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
        let shell = crate::Shell::new("WebView2 focus test").unwrap();
        shell.show(800, 600);
        let profile = std::env::temp_dir().join(format!("dnacalc-focus-{}", std::process::id()));
        let options = WebViewOptions { user_data: &profile, browser_args: String::new(), look: StartLook::first("WebView2 test", false), host: "webview.test" };
        let web = WebView::create(shell.workbook_hwnd(), &options).unwrap();
        for _ in 0..2 {
            unsafe { SetFocus(shell.hwnd() as HWND) };
            assert_eq!(unsafe { GetFocus() } as usize, shell.hwnd());
            let started = Instant::now();
            let on_page = || {
                let holder = unsafe { GetFocus() };
                !holder.is_null() && unsafe { IsChild(shell.workbook_hwnd(), holder) } != 0
            };
            while !on_page() && started.elapsed() < Duration::from_secs(5) {
                shell.pump_for(Duration::from_millis(20));
                web.sync_parent();
            }
            assert!(on_page(), "the page has no keys");
            shell.pump_for(Duration::from_millis(50));
            web.sync_parent();
        }
        let shutdown = web.watch_browser_exit().unwrap();
        drop(web);
        if shutdown.wait() {
            let _ = std::fs::remove_dir_all(&profile);
        }
    }
}
