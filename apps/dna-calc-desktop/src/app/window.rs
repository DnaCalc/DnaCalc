//! The windows of the program (dc-o1yy3). Each has a page of its own with the workbook it shows, and what goes with
//! those two: the page's channels and its journal. The runtime, the add-ins, COM and the settings are the
//! program's ([`App`]), and reach the workbook of the window that [`App::window`] gives.
use super::{App, HOST, Options};
use crate::carrier::SkinCarrier;
use crate::journal::Number;
use calc_platform_desktop::{Shell, StartLook, StartingWebView, WebView, WebViewOptions};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};

pub(super) struct Window {
    /// The page's WebView: absent while the app runs headless for a COM client. Before `shell`, which has to outlive it.
    pub(super) web: Option<WebView>,
    pub(super) shell: Rc<Shell>,
    /// The innermost window, which holds the page and owns the program's dialogs.
    pub(super) frame: *mut std::ffi::c_void,
    pub(super) journal: Option<crate::journal::DesktopSession>,
    /// Level-1 `calc-skin` channels (Classic's primary worker and the further workers a page starts).
    pub(super) skin: RefCell<SkinCarrier>,
    pub(super) skin_tick: Cell<Instant>,
    /// The workbook on show in the program's runtime, once the page has connected.
    pub(super) workbook: Cell<Option<u64>>,
    /// What serves the workbook of a window beside the first, until its page connects.
    pub(super) given: RefCell<Option<calc_skin_host::WireSession>>,
    /// The name and content of the file, or the copy, that the workbook began as: the page's journal starts there.
    pub(super) opened: RefCell<Option<(String, Vec<u8>)>>,
    /// The change that the page's journal has not, and when it was first seen.
    pub(super) unjournaled: Cell<Option<(calc_skin::Revision, Instant)>>,
    /// No copy for recovery is made before this.
    pub(super) next_copy: Cell<Instant>,
    pub(super) title: RefCell<String>,
    /// The process that ran the page ended, and the window is blank.
    #[cfg(any(target_os = "macos", windows))]
    pub(super) page_ended: Cell<bool>,
    /// When a page last took the place of one that ended.
    #[cfg(target_os = "macos")]
    pub(super) page_again: Cell<Option<Instant>>,
    /// The page's journal begins with the workbook as it is: the page took the place of one that ended.
    pub(super) journal_anew: Cell<bool>,
    /// What the page was last told of updates.
    pub(super) update_told: RefCell<String>,
    /// Whether the page was last told that the person works in this window.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    pub(super) bar_active: Cell<Option<bool>>,
    /// Whether the page was last told that its bar is the window's only one.
    #[cfg(target_os = "linux")]
    pub(super) bar_own: Cell<Option<bool>>,
    /// The room for the window's buttons that the page's bar was last told.
    #[cfg(target_os = "macos")]
    pub(super) bar_room: Cell<Option<i32>>,
    pub(super) macros: super::macro_tools::WindowMacros,
}

impl Window {
    /// Starts the browser of a new window, which [`Self::new`] waits for: `None` where no page shows.
    pub(super) fn begin(shell: &Shell, options: &Options) -> Option<StartingWebView> {
        (!options.headless).then(|| {
            let user_data = calc_platform_desktop::folders::page_data();
            let mut browser_args = options.webview_args.clone();
            if let Some(port) = options.debug_port {
                browser_args.push_str(&format!(" --remote-debugging-port={port} --remote-allow-origins=http://127.0.0.1:{port},http://localhost:{port}"));
            }
            // A trial of the updates presses buttons in the page. With a debug port DNA Calc looks for no updates, and the
            // program that the update starts would not have it, so a trial's build takes what its surroundings say.
            if option_env!("DNACALC_TRIAL_UPDATE_KEY").is_some() && let Ok(more) = std::env::var("DNACALC_TRIAL_WEBVIEW_ARGS") {
                browser_args.push(' ');
                browser_args.push_str(&more);
            }
            let options = WebViewOptions { user_data: &user_data, browser_args, look: start_look(), host: HOST };
            WebView::begin(shell.workbook_hwnd(), &options)
        })
    }

    /// The window of `shell`, whose page [`Self::load`] brings in. Its journal is that of window `number`.
    pub(super) fn new(
        shell: Rc<Shell>,
        browser: Option<StartingWebView>,
        options: &Options,
        number: Number,
    ) -> Result<Self, String> {
        let frame = shell.workbook_hwnd();
        let (web, journal) = browser.map(|browser| page(browser, options, number)).transpose()?.unzip();
        Ok(Self {
            web,
            frame,
            shell,
            journal,
            skin: RefCell::new(SkinCarrier::new()),
            skin_tick: Cell::new(Instant::now()),
            workbook: Cell::new(None),
            given: RefCell::default(),
            opened: RefCell::default(),
            unjournaled: Cell::default(),
            next_copy: Cell::new(Instant::now()),
            title: RefCell::default(),
            #[cfg(any(target_os = "macos", windows))]
            page_ended: Cell::default(),
            #[cfg(target_os = "macos")]
            page_again: Cell::default(),
            journal_anew: Cell::default(),
            update_told: RefCell::default(),
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            bar_active: Cell::default(),
            #[cfg(target_os = "linux")]
            bar_own: Cell::default(),
            #[cfg(target_os = "macos")]
            bar_room: Cell::default(),
            macros: super::macro_tools::WindowMacros::new(options.edit_macros),
        })
    }

    /// Asks for the page: from the harness's server, a mapped folder, or the probe page.
    pub(super) fn load(&self, options: &Options) -> Result<(), String> {
        let Some(web) = &self.web else { return Ok(()) };
        let target = if options.probe.is_some() {
            let folder = std::env::temp_dir().join("dnacalc-probe");
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            std::fs::write(folder.join("webgpu.html"), include_str!("../../probe/webgpu.html"))
                .map_err(|e| e.to_string())?;
            web.map_folder(HOST, &folder)?;
            calc_platform_desktop::page_url(HOST, "webgpu.html")
        } else if let Some(url) = &options.url {
            url.clone()
        } else if let Some(assets) = &options.assets {
            web.map_folder(HOST, assets)?;
            calc_platform_desktop::page_url(HOST, "index.html")
        } else {
            // The page this executable carries, answered from memory at the same origin.
            let page = crate::embedded::page()?;
            web.serve_assets(HOST, std::sync::Arc::new(page))?;
            calc_platform_desktop::page_url(HOST, "index.html")
        };
        web.navigate(&target)
    }

    /// Asks for the page once more, after [`Self::load`]. `anew`: its workbook stayed open, so it recovers nothing.
    #[cfg(target_os = "macos")]
    pub(super) fn load_again(&self, options: &Options, anew: bool) -> Result<(), String> {
        let Some(web) = &self.web else { return Ok(()) };
        let mut target = options.url.clone().unwrap_or_else(|| calc_platform_desktop::page_url(HOST, "index.html"));
        if anew {
            target.push(if target.contains('?') { '&' } else { '?' });
            target.push_str(crate::journal::AGAIN);
        }
        web.navigate(&target)
    }
}

/// A window as it is before its page, with the title bar that the page is going to draw.
#[cfg(any(target_os = "macos", windows))]
pub(super) fn prepare(shell: &Shell) -> Result<(), String> {
    let look = start_look();
    shell.draw_title_bar(&look)?;
    #[cfg(windows)]
    shell.start_with(look);
    Ok(())
}

/// What a window shows until its page does.
pub(super) fn start_look() -> StartLook {
    // Elsewhere the page shows at once, on the color of the desktop's theme (`host_desktop`).
    #[cfg(windows)]
    let dark = calc_platform_desktop::dark_system();
    #[cfg(not(windows))]
    let dark = false;
    StartLook::of(calc_identity::THIS.name, &calc_platform_desktop::folders::page_data(), dark)
}

/// The view of `browser` with all that its page has to know before its first script runs.
fn page(
    browser: StartingWebView,
    options: &Options,
    number: Number,
) -> Result<(WebView, crate::journal::DesktopSession), String> {
    let user_data = calc_platform_desktop::folders::page_data();
    let deployment = calc_platform_desktop::deployment::read(options.deployment.as_deref())?;
    let journal = crate::journal::DesktopSession::new(&user_data, number);
    let web = browser.finish()?;
    // F5, Ctrl+R, Ctrl+P, Ctrl+F and F12 are the workbook's (Go To, Fill Right, Print, Find,
    // Save As), never the browser's: a reload would lose unsaved work (dc-7e5b6).
    if let Err(why) = web.disable_browser_keys() {
        eprintln!("dna-calc-desktop: {why}");
    }
    // Paste from the ribbon or a menu reads the clipboard without a prompt, as Excel's does.
    let own = calc_platform_desktop::page_url(HOST, "");
    let origin = options.url.as_deref().and_then(calc_platform_desktop::page_origin::origin_of);
    if let Err(why) = web.allow_clipboard_read(origin.as_deref().unwrap_or(own.trim_end_matches('/'))) {
        eprintln!("dna-calc-desktop: clipboard read: {why}");
    }
    if options.no_print_ui {
        web.add_script("window.__dnacalcNoPrintUi = true;")?;
    }
    web.add_script(&journal.startup_script())?;
    if let Some(source) = &deployment {
        // Fixed before the page's first script, so that nothing in the page can change it.
        let source = serde_json::to_string(source).map_err(|e| e.to_string())?;
        web.add_script(&format!("Object.defineProperty(window, '__dnacalcDeployment', {{ value: {source} }});"))?;
    }
    #[cfg(target_os = "linux")]
    super::host_desktop::before_the_page(&web)?;
    web.add_script(include_str!("../../../dna-calc-preview/web/desktop-bridge.js"))?;
    #[cfg(windows)]
    web.add_script(include_str!("../sheet-controls.js"))?;
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    web.add_script(include_str!("../title-bar.js"))?;
    web.draw_characters(super::characters::draw);
    if let Some(folder) = &options.save_dir {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        web.save_downloads_to(folder)?;
    }
    Ok((web, journal))
}

/// Whose window [`App::window`] gives until this drops, whichever one is active.
pub(super) struct Serving<'a>(&'a App);

impl Drop for Serving<'_> {
    fn drop(&mut self) {
        self.0.serving.borrow_mut().pop();
    }
}

impl App {
    /// The window the program works for now: the one whose page or close button it answers, else the active one.
    pub(super) fn window(&self) -> Rc<Window> {
        self.serving.borrow().last().cloned().unwrap_or_else(|| self.active.borrow().clone())
    }

    /// Works for `window` until the answer drops. A dialog in between may serve another window's page, and ends first.
    pub(super) fn serving(&self, window: &Rc<Window>) -> Serving<'_> {
        self.serving.borrow_mut().push(window.clone());
        Serving(self)
    }

    /// Every open window, in opening order.
    pub(super) fn open_windows(&self) -> Vec<Rc<Window>> {
        self.windows.borrow().clone()
    }

    /// Connects a new window with the program: what its page says, and its close button.
    pub(super) fn connect(self: &Rc<Self>, window: &Rc<Window>) -> Result<(), String> {
        // The page's messages must not keep the app alive: weak handles let it drop at exit.
        if let Some(web) = &window.web {
            let of = (Rc::downgrade(self), Rc::downgrade(window));
            web.on_message(move |message| {
                if let (Some(app), Some(window)) = (of.0.upgrade(), of.1.upgrade()) {
                    let _for = app.serving(&window);
                    app.request(&message);
                }
            })?;
        }
        #[cfg(windows)]
        if let Some(web) = &window.web {
            let of = Rc::downgrade(window);
            web.on_page_ended(move || {
                if let Some(window) = of.upgrade() {
                    window.page_ended.set(true);
                    window.shell.title_bar_stands_in();
                }
            })?;
        }
        #[cfg(target_os = "macos")]
        if let Some(web) = &window.web {
            let of = Rc::downgrade(window);
            web.on_page_ended(move || {
                if let Some(window) = of.upgrade() {
                    window.page_ended.set(true);
                }
            });
        }
        // Closing the window asks about a changed workbook first (dc-dac89).
        let of = (Rc::downgrade(self), Rc::downgrade(window));
        window.shell.set_close_handler(Some(Rc::new(move || {
            let (Some(app), Some(window)) = (of.0.upgrade(), of.1.upgrade()) else { return true };
            let _for = app.serving(&window);
            app.may_close() && app.leave(&window) == super::closing::CloseAnswer::Ends
        })));
        Ok(())
    }

    /// The program's part in what the workbooks' forms and the pages tell each other.
    pub(super) fn connect_forms(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        *self.forms.borrow_mut() = Some(calc_vba::calcforms::MessageLink::start(move |message| {
            let Some(app) = weak.upgrade() else { return };
            let window = app.window_of_form(&message);
            let _for = app.serving(&window);
            app.post(&format!("{}{message}", super::FORM_MARK), None);
        }));
        // The clipboard that the macros' DataObject has, at Unguarded.
        calc_vba::data_object::set_text_clipboard(Some(Rc::new(SystemClipboard)));
    }

    /// The window whose page shows the form that `message` is about: the one whose macro opened it.
    fn window_of_form(&self, message: &str) -> Rc<Window> {
        let shown = self.window();
        let mut homes = self.form_homes.borrow_mut();
        match FormMessage::read(message) {
            FormMessage::Opens { form, modal } => {
                homes.insert(form, Rc::downgrade(&shown));
                if modal {
                    self.modal_forms.borrow_mut().insert(form, self.asking());
                }
                shown
            }
            FormMessage::Closes(form) => {
                self.modal_forms.borrow_mut().remove(&form);
                homes.remove(&form).and_then(|home| home.upgrade()).unwrap_or(shown)
            }
            FormMessage::About(form) => homes.get(&form).and_then(|home| home.upgrade()).unwrap_or(shown),
            FormMessage::Other => shown,
        }
    }
}

impl App {
    /// The window with the modal form that keeps `window` waiting. In Excel no window takes a click while a modal form is open.
    pub(super) fn waits_for_form_of(&self, window: &Rc<Window>) -> Option<Rc<Window>> {
        let form = *self.modal_forms.borrow().last_key_value()?.0;
        self.form_homes.borrow().get(&form)?.upgrade().filter(|home| !Rc::ptr_eq(home, window))
    }
}

/// What a message of the forms' runtime to a page is about, by the form's number (calc-vba `forms/page.rs`).
#[derive(Debug, PartialEq, Eq)]
enum FormMessage {
    Opens { form: u64, modal: bool },
    About(u64),
    Closes(u64),
    Other,
}

impl FormMessage {
    fn read(message: &str) -> Self {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(message) else { return Self::Other };
        let form = |part: &str| message.get(part)?.get("form")?.as_u64();
        let modal = || message["open"]["modal"] == true;
        form("open").map(|form| Self::Opens { form, modal: modal() })
            .or_else(|| form("state").map(Self::About))
            .or_else(|| message.get("close")?.as_u64().map(Self::Closes))
            .unwrap_or(Self::Other)
    }
}

struct SystemClipboard;

impl calc_vba::data_object::TextClipboard for SystemClipboard {
    fn text(&self) -> Option<String> {
        calc_platform_desktop::clipboard::text()
    }

    fn set_text(&self, text: &str) -> Result<(), String> {
        calc_platform_desktop::clipboard::set_text(text)
    }
}

#[cfg(test)]
mod tests {
    use super::FormMessage;

    /// Native-only: the desktop program's windows. A form's messages go to the window that opened it.
    #[test]
    fn dc_o1yy3__a_forms_messages_name_the_form() {
        assert_eq!(FormMessage::read(r#"{"open":{"form":3,"caption":"Ask","modal":true}}"#), FormMessage::Opens { form: 3, modal: true });
        assert_eq!(FormMessage::read(r#"{"open":{"form":3,"caption":"Ask","modal":false}}"#), FormMessage::Opens { form: 3, modal: false });
        assert_eq!(FormMessage::read(r#"{"state":{"form":3,"caption":"Ask"}}"#), FormMessage::About(3));
        assert_eq!(FormMessage::read(r#"{"close":3}"#), FormMessage::Closes(3));
        assert_eq!(FormMessage::read(r#"{"copy":"3"}"#), FormMessage::Other);
    }
}
