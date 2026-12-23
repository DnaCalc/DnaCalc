//! App mode (`dna-calc-desktop --app`): Classic, the page the browser runs, hosted in WebView2, with
//! its workbook native behind the page's level-1 skin protocol (`calc_skin_host::WireSession`).
//!
//! The shell is skin deep. The page and the workbook service are the ones the browser runs; the
//! shell only carries the page's JSON texts and tile bytes between the page and Classic's workbook
//! in the program's runtime, on this STA thread (`apps/dna-calc-preview/web/desktop-bridge.js` is the
//! page side), and gives that workbook what a browser worker cannot have: real XLL user functions,
//! COM and RTD, and a fetch route without a cross-origin restriction. No behaviour lives here that a
//! native UI would have to redo. The window chain, the WebView2 host and its bridge are
//! `calc-platform-desktop`'s; the add-in set is `calc-addin-host`'s.
mod closing;
mod files;
mod manage_addins;
mod classic_com;

use crate::carrier::{CHANNEL_MARK, SkinCarrier, channel_of, is_skin_handshake};
use crate::fetch::ThreadedFetch;
use crate::file_import::LocalFiles;
use calc_addin_host::{AddinHost, Document};
use calc_platform_desktop::{
    Shell, ThreadMessage, ThreadTimer, WebView, WebViewOptions, per_monitor_dpi_aware,
    run_message_loop, split_message,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

struct UserFormPresenter(isize);
struct UserFormView(calc_platform_desktop::form_window::FormWindow);

impl calc_vba::forms::FormPresenter for UserFormPresenter {
    fn present(&self, form: &calc_vba::forms::FormWindow) -> Result<Rc<dyn calc_vba::forms::FormView>, String> {
        let view = calc_platform_desktop::form_window::FormWindow::open(self.0, &form.caption, form.geometry, form.start_up_position)?;
        Ok(Rc::new(UserFormView(view)))
    }
}

impl calc_vba::forms::FormView for UserFormView {
    fn visible(&self) -> bool { self.0.visible() }
    fn close(&self) { self.0.close(); }
    fn corner(&self) -> Option<[f32; 2]> { self.0.corner() }
    fn set_caption(&self, caption: &str) -> Result<(), String> { self.0.set_caption(caption) }
    fn wait_until_closed(&self) -> Result<(), String> { self.0.wait_until_closed() }
}

/// What the command line asks of app mode.
struct Options {
    /// Navigate here (the harness's bundle server), instead of mapping `assets`.
    url: Option<String>,
    /// The built page (`cargo xtask app bundle classic-preview`), mapped as `https://dnacalc.app/`.
    assets: Option<PathBuf>,
    /// The views the window offers and whether that is locked (`dna.deployment/1`), where no
    /// `dnacalc-deployment.json` stands beside the program.
    deployment: Option<PathBuf>,
    xlls: Vec<PathBuf>,
    debug_port: Option<u16>,
    size: (i32, i32),
    /// Write the WebView2 and WebGPU measurement here and exit.
    probe: Option<PathBuf>,
    /// Extra Chromium switches, for measuring a flag.
    webview_args: String,
    hidden: bool,
    /// Save downloads here, without the save dialog (the smoke suite's way to run the save cases).
    save_dir: Option<PathBuf>,
    /// Answer the page's print requests without the native print dialog, which blocks the page
    /// until a person closes it (a headless browser's `print()` also returns at once).
    no_print_ui: bool,
    /// A workbook file to open as the page starts (`--open FILE`, or a path as the first argument).
    open: Option<PathBuf>,
    automation: bool,
    /// Started by COM (`-Embedding`): the window stays hidden until a client sets
    /// `Application.Visible`, and the program ends when its last client lets go (dc-4ov5z).
    /// `--automation` publishes the same server with the window shown.
    embedding: bool,
    /// `-Embedding` with no page to show: the runtime is built and published to COM, and no WebView
    /// exists (dc-fxdaz, HOST_LAYERS 4.9).
    headless: bool,
    /// `--trust-macros`: pins the macro security level to Unguarded (dc-15dk).
    trust_macros: bool,
    /// `--macros off|guarded|unguarded`: pins the macro security level for this run (`safe` is
    /// accepted as an alias for `guarded`).
    macros: Option<calc_macro_security::MacroSecurity>,
    /// UserForms run on the CalcForms library and the page draws them; `--forms dnacalc` brings the
    /// older windows back until those have gone.
    calcforms: bool,
    /// `--debug-vba`: once the person enables a workbook's macros, its project runs under the VBA
    /// debugger and an IDE attaches to this process by its id (dc-21icn).
    debug_vba: bool,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        url: None,
        assets: None,
        deployment: None,
        xlls: Vec::new(),
        debug_port: None,
        size: (1280, 900),
        probe: None,
        webview_args: String::new(),
        hidden: false,
        save_dir: None,
        no_print_ui: false,
        open: None,
        automation: false,
        embedding: false,
        headless: false,
        trust_macros: false,
        macros: None,
        calcforms: true,
        debug_vba: false,
    };
    let mut args = args.iter().enumerate();
    while let Some((position, arg)) = args.next() {
        let mut value = || {
            args.next()
                .map(|(_, v)| v.clone())
                .ok_or(format!("{arg} needs a value"))
        };
        match arg.as_str() {
            "--app" => {}
            "--automation" => o.automation = true,
            arg if arg.eq_ignore_ascii_case("-Embedding") || arg.eq_ignore_ascii_case("/Embedding") => {
                o.automation = true;
                o.embedding = true;
            }
            "--url" => o.url = Some(value()?),
            "--assets" => o.assets = Some(PathBuf::from(value()?)),
            "--deployment" => o.deployment = Some(PathBuf::from(value()?)),
            "--xll" => o.xlls.push(PathBuf::from(value()?)),
            "--debug-port" => {
                o.debug_port = Some(value()?.parse().map_err(|_| "--debug-port needs a port")?)
            }
            "--probe" => o.probe = Some(PathBuf::from(value()?)),
            "--webview-args" => o.webview_args = value()?,
            "--hidden" => o.hidden = true,
            "--no-print-ui" => o.no_print_ui = true,
            "--save-dir" => o.save_dir = Some(PathBuf::from(value()?)),
            "--open" => o.open = Some(PathBuf::from(value()?)),
            "--trust-macros" => o.trust_macros = true,
            "--debug-vba" => o.debug_vba = true,
            "--forms" => {
                o.calcforms = match value()?.as_str() {
                    "dnacalc" => false,
                    "calcforms" => true,
                    text => return Err(format!("--forms is dnacalc or calcforms, not {text}")),
                }
            }
            "--macros" => {
                let text = value()?;
                o.macros = Some(
                    calc_macro_security::MacroSecurity::parse(&text)
                        .ok_or(format!("--macros is off, guarded or unguarded, not {text}"))?,
                )
            }
            "--size" => {
                let text = value()?;
                let (w, h) = text.split_once('x').ok_or("--size needs WIDTHxHEIGHT")?;
                o.size = (
                    w.parse().map_err(|_| "--size width")?,
                    h.parse().map_err(|_| "--size height")?,
                );
            }
            // A file path as the first argument, as a double-click or a shell association passes it.
            other if position == 0 && !other.starts_with("--") => {
                o.open = Some(PathBuf::from(other))
            }
            other => return Err(format!("unknown app argument: {other}")),
        }
    }
    if o.assets.is_none() && o.url.is_none() && o.probe.is_none() && !crate::embedded::has_page() {
        // A build without its page looks for one in `page` beside the executable.
        o.assets = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|folder| folder.join("page")))
            .filter(|folder| folder.join("index.html").is_file());
    }
    let no_page =
        o.probe.is_none() && o.url.is_none() && o.assets.is_none() && !crate::embedded::has_page();
    if no_page && o.automation {
        o.headless = true;
    } else if no_page {
        return Err("app mode needs --assets DIR (the built page; or a `page` folder beside the executable) or --url URL: this build carries no page".into());
    }
    Ok(o)
}

/// The timer that drives calculation, native returns, RTD and window size (milliseconds).
const TICK_MS: u32 = 8;
const TICK_ID: usize = 0x444e41;

/// The workbook name the add-ins see.
const WORKBOOK: &str = "Book1";

struct App {
    automation_server: RefCell<Option<calc_com_host::LocalAutomation>>,
    publish_automation: Cell<bool>,
    start_com_addins: Cell<bool>,
    ribbon_busy: Cell<bool>,
    ribbon_revision: Cell<Option<u64>>,
    ribbon_view: RefCell<Vec<calc_com_host::RibbonButton>>,
    ribbon_error: RefCell<Option<String>>,
    startup_error: RefCell<Option<String>>,
    /// The workbook the program holds until Classic's page connects: the one a COM client of a
    /// headless start (`-Embedding` with no page) works on. It leaves the runtime when Classic's
    /// workbook opens.
    provisional: RefCell<Option<calc_skin_host::SkinHost>>,
    /// The object model COM clients and add-ins reach: bound to the provisional workbook at start,
    /// and to Classic's workbook once Classic's page connects (dc-7e5b6).
    automation: RefCell<Rc<calc_host::automation::WorkbookAutomation>>,
    automation_observer: RefCell<Rc<dyn calc_host::WorkbookEventObserver>>,
    /// Classic's workbook in the program's runtime, and what the object model last saw of it (the
    /// workbook on show and its sheets), to follow an open or a renamed sheet.
    classic_workbook: Cell<Option<u64>>,
    classic_seen: RefCell<Option<(calc_skin::WorkbookId, Vec<String>)>>,
    /// The page's WebView: absent while the app runs headless for a COM client.
    web: Option<WebView>,
    journal: Option<crate::journal::DesktopSession>,
    /// The native add-in set: what `--xll` loaded at start and what the person loads in the Add-ins window. It
    /// always exists. It is borrowed while an add-in loads or ends, which can come back here through its messages.
    addins: RefCell<AddinHost>,
    /// The list the Add-ins window shows, and the VBA add-ins: hidden workbooks of the program's runtime.
    addin_list: crate::addins::Addins,
    /// The macro level and the object model's revision that the listed COM add-ins were read at.
    com_listed: Cell<Option<(calc_macro_security::MacroSecurity, u64)>>,
    fetch: Rc<ThreadedFetch>,
    frame: *mut std::ffi::c_void,
    probe: Option<PathBuf>,
    quit: Cell<bool>,
    /// The outermost window (what `Application.Hwnd` gives).
    window: usize,
    /// How many connections COM clients had made when the program last found none left
    /// (dc-4ov5z): it acts again only after a new one.
    clients_answered: Cell<usize>,
    /// A hidden COM start whose page has not connected by then shows its window rather than keep
    /// the client waiting for a server that is never published.
    show_by: Cell<Option<Instant>>,
    /// The add-ins' functions, bound to each workbook Classic's page opens (a page's load opens a new one).
    functions: RefCell<Option<calc_host::CallableTable>>,
    /// Level-1 `calc-skin` channels (Classic's primary worker and the further workers a page starts).
    skin: RefCell<SkinCarrier>,
    skin_tick: Cell<Instant>,
    rtd: Rc<dyn calc_host::RtdConnector>,
    /// The file named on the command line, given to the first worker the page starts.
    opening: RefCell<Option<calc_platform_desktop::origin::OpenedFile>>,
    /// The macro security level in force (dc-15dk), given to every workbook the page opens, and the
    /// per-user folder the person's choice is stored in (never a level the flag or the variable pins).
    macro_policy: Cell<calc_macro_security::MacroPolicy>,
    settings: PathBuf,
    /// `--debug-vba`: debug the project of each workbook whose macros the person enabled.
    debug_vba: bool,
    /// Classic's workbook under the VBA debugger (dc-21icn), and the workbook last tried, so a
    /// refusal is reported once.
    vba_debugging: RefCell<Option<crate::vba_debug::VbaDebugging>>,
    vba_debug_tried: Cell<Option<calc_skin::WorkbookId>>,
    /// The page's messages that arrived while VBA was stopped and wait for the stopped call to return,
    /// in order, and whether they are being delivered now.
    break_held: RefCell<VecDeque<String>>,
    replaying: Cell<bool>,
    /// What the page and the workbooks' forms tell each other.
    forms: RefCell<Option<Rc<calc_vba::calcforms::MessageLink>>>,
}

/// The mark on the page's messages about UserForms, both ways (desktop-bridge.js).
const FORM_MARK: &str = "@form\u{2}";

/// Stores a changed macro security level in the per-user `settings` folder; a level the flag or the
/// variable pins is shown and never stored. Whether it wrote.
fn persist_macro_policy(
    settings: &std::path::Path,
    previous: calc_macro_security::MacroPolicy,
    now: calc_macro_security::MacroPolicy,
) -> std::io::Result<bool> {
    if now == previous || now.pinned().is_some() {
        return Ok(false);
    }
    calc_platform_desktop::macro_security::save(settings, now.level()).map(|()| true)
}

/// The file `--open` names: its file name and bytes, read before any window shows.
fn read_open_file(
    path: &std::path::Path,
) -> Result<calc_platform_desktop::origin::OpenedFile, String> {
    calc_platform_desktop::origin::open_file(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// What runs while VBA is stopped in the debugger: the window's messages. Stopped inside a
/// calculation, external COM calls are turned down meanwhile (RPC_E_CALL_REJECTED), as Excel
/// rejects them there (dba1's VBE answers D1 a; dc-kimh9); stopped in a macro or event run they
/// are served, as in Excel.
fn vba_pump() -> Box<dyn FnMut(crate::vba_debug::Stopped)> {
    let mut told = false;
    Box::new(move |stopped| {
        let refusing = match stopped {
            crate::vba_debug::Stopped::InCalculation => {
                match calc_com_host::RefusingCalls::register() {
                    Ok(refusing) => Some(refusing),
                    Err(why) => {
                        if !std::mem::replace(&mut told, true) {
                            eprintln!(
                                "dna-calc-desktop: external COM calls are served while VBA is \
                                 stopped in a calculation: {why}"
                            );
                        }
                        None
                    }
                }
            }
            crate::vba_debug::Stopped::InRun => None,
        };
        calc_platform_desktop::pump_window_messages();
        drop(refusing);
    })
}

thread_local! {
    /// Whether a macro's `Application.Wait` holds this thread and the pump below dispatches its messages.
    static HOLDING: Cell<bool> = const { Cell::new(false) };
}

/// The window's messages while `Application.Wait` holds the thread, as in an add-in's `Auto_Open` (dc-hgdyh). A macro
/// of the page's own workbook is parked instead, and the page goes on meanwhile. Escape stops the wait, as it
/// interrupts a macro in Excel, and so does closing the window.
fn wait_pump(frame: *mut std::ffi::c_void) -> bool {
    HOLDING.set(true);
    let escaped = calc_platform_desktop::pump_window_messages();
    HOLDING.set(false);
    escaped || calc_platform_desktop::client_size(frame).is_none()
}

impl App {
    fn post(&self, text: &str, bytes: Option<&[u8]>) {
        self.post_to(0, text, bytes);
    }

    fn post_to(&self, channel: u32, text: &str, bytes: Option<&[u8]>) {
        self.post_in_order(channel, text, bytes, false);
    }

    /// Posts one message. `ordered` sends its bytes inside the string (`text U+0001 base64`), in order
    /// with every other string; otherwise they go in a shared buffer, which may arrive later.
    fn post_in_order(&self, channel: u32, text: &str, bytes: Option<&[u8]>, ordered: bool) {
        let channel_text;
        let text = if channel == 0 {
            text
        } else {
            channel_text = format!("@{channel}{CHANNEL_MARK}{text}");
            &channel_text
        };
        let Some(web) = &self.web else {
            return;
        };
        let result = match bytes {
            Some(bytes) if !ordered => web.post_shared(text, bytes),
            _ => web.post(text, bytes),
        };
        if let Err(why) = result {
            eprintln!("dna-calc-desktop: {why}");
        }
    }

    fn open_skin_primary(&self) -> Result<calc_skin_host::WireSession, String> {
        let opened = self.opening.borrow_mut().take();
        let origin = opened.as_ref().map(|file| file.origin).unwrap_or_default();
        let short_date = calc_xll_host::windows_short_date().ok();
        let time_leading_zero = calc_xll_host::windows_time_leading_zero().unwrap_or_default();
        let options = crate::carrier::regional_options();
        let mut session = match opened {
            Some(opened) => {
                let mut session = calc_host::HostSession::open_named(
                    std::sync::Arc::new(calc_host::MemorySource::new(opened.bytes)),
                    &calc_host::OpenPolicy::default(),
                    options,
                    &opened.name,
                )
                .map_err(|error| format!("open startup workbook: {error:?}"))?;
                session.set_file_location(opened.path.to_string_lossy().into_owned());
                session
            }
            None => calc_host::HostSession::open(
                std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
                &calc_host::OpenPolicy::default(),
                options,
            )
            .map_err(|error| format!("open blank workbook: {error:?}"))?,
        };
        session.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
        session.set_fetch_route(self.fetch.clone());
        session.set_import_route(Rc::new(LocalFiles));
        session.set_rtd_connector(self.rtd.clone());
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(self.macro_policy.get().level()));
        // The workbook joins the program's runtime, which COM clients and add-ins reach (dc-7e5b6).
        let runtime = calc_host::automation::HostRuntime::thread_default();
        let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
        let host = calc_skin_host::SkinHost::attach(
            runtime,
            workbook,
            false,
            calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local()),
        )
        .ok_or("the runtime did not hold Classic's workbook")?;
        self.classic_workbook.set(Some(workbook));
        // Read the machine clock at open and at each requested calculation.
        let wire = calc_skin_host::WireSession::from_host(host);
        wire.host().set_wall_clock(calc_platform_desktop::local_serial_clock);
        wire.host().set_number_shortcuts(crate::carrier::number_shortcuts(
            short_date.as_deref(), time_leading_zero,
            calc_xll_host::windows_24_hour_clock().ok(), calc_xll_host::windows_currency().ok(),
        ));
        if let Some(functions) = self.functions.borrow().clone() {
            wire.host().set_external_functions(functions)?;
        }
        wire.host().offer_addins(self.addin_list.desk.clone());
        wire.host().start_file_macros(calc_skin_host::MacroCarrier::Desktop, self.macro_policy.get(), origin)
            .map_err(|why| format!("Classic macro policy: {why:?}"))?;
        Ok(wire)
    }

    /// A level-1 frame's tile fragments must reach the page before the frame that names them: the
    /// page refuses a frame whose tiles have not all arrived ("Worksheet window is incomplete"), and
    /// WebView2 may deliver a string before a shared buffer posted earlier. Every level-1 packet
    /// therefore travels as one ordered string, as on the loopback carrier.
    fn post_skin_packets(&self, channel: u32, packets: Vec<(String, Option<Vec<u8>>)>) {
        for (control, bytes) in packets {
            self.post_in_order(channel, &control, bytes.as_deref(), true);
        }
    }

    /// What Classic's workbook has published since: its frames and tiles, for the page.
    fn post_primary_packets(&self) {
        let packets = match self.skin.try_borrow() {
            Ok(carrier) => carrier.primary().map(|skin| skin.drain_packets()).unwrap_or_default(),
            Err(_) => return,
        };
        self.post_skin_packets(0, packets);
    }

    /// Runs `call` on the workbook on show: Classic's when its page is connected, else the
    /// provisional workbook. `None` while it is busy.
    pub(super) fn with_shown_host<R>(&self, call: impl FnOnce(&calc_skin_host::SkinHost) -> R) -> Option<R> {
        let carrier = self.skin.try_borrow().ok()?;
        if let Some(primary) = carrier.primary() {
            return Some(call(primary.host()));
        }
        drop(carrier);
        let provisional = self.provisional.try_borrow().ok()?;
        provisional.as_ref().map(call)
    }

    /// One message from the page.
    fn request(&self, message: &str) {
        if HOLDING.get() {
            // The waiting macro may hold the workbook: the page is answered when it has gone on.
            return self.break_held.borrow_mut().push_back(message.to_owned());
        }
        if self.in_vba_break() {
            return self.request_in_vba_break(message);
        }
        match message.strip_prefix(FORM_MARK) {
            Some(message) => self.form_message(message),
            None => self.request_to_server(message),
        }
        self.sync_vba_debugging();
        self.deliver_held();
    }

    /// What the page says about a UserForm. The page tells its letter widths also where the program
    /// shows the forms itself.
    fn form_message(&self, message: &str) {
        let Some(link) = self.forms.borrow().clone() else { return };
        let served = link.take(message.to_owned()).and_then(|input| {
            if input { self.with_shown_host(|host| host.form_input_came()).transpose() } else { Ok(None) }
        });
        match served {
            Ok(Some(_)) => self.post_primary_packets(),
            Ok(None) => {}
            Err(why) => eprintln!("dna-calc-desktop: UserForm: {why}"),
        }
    }

    /// The page's messages held while VBA was stopped or held the thread, once the stopped call returned, in order.
    fn deliver_held(&self) {
        if self.in_vba_break() || self.replaying.replace(true) {
            return;
        }
        loop {
            let next = self.break_held.borrow_mut().pop_front();
            let Some(message) = next else { break };
            self.request(&message);
            if self.in_vba_break() {
                break;
            }
        }
        self.replaying.set(false);
    }

    /// Whether VBA is stopped in the debugger and its pump is dispatching this message: the
    /// stopped call holds the workbook.
    fn in_vba_break(&self) -> bool {
        self.vba_debugging
            .try_borrow()
            .ok()
            .is_some_and(|debugging| debugging.as_ref().is_some_and(|d| d.in_break()))
    }

    /// A page message while VBA is stopped in the debugger, answered without the workbook, as
    /// Excel's break mode answers it: a macro does not run and VBA says so in its message box; a
    /// command is turned down, and so is an entry while stopped inside a calculation. Anything else
    /// (a read, an entry at a macro's Stop, a new page's start, the program's own commands) waits
    /// until the stopped call returned.
    fn request_in_vba_break(&self, message: &str) {
        if message.starts_with(FORM_MARK) {
            return self.break_held.borrow_mut().push_back(message.to_owned());
        }
        let (channel, text) = channel_of(message);
        let (text, _) = split_message(text);
        let stopped = self
            .vba_debugging
            .try_borrow()
            .ok()
            .and_then(|debugging| debugging.as_ref().and_then(|d| d.stopped()))
            .unwrap_or(crate::vba_debug::Stopped::InCalculation);
        match crate::vba_debug::refusal_in_break(text, stopped) {
            Some(refusal) => {
                if refusal.break_mode_box {
                    calc_platform_desktop::dialogs::message(
                        self.frame,
                        crate::vba_debug::BREAK_MODE_TITLE,
                        crate::vba_debug::BREAK_MODE,
                        calc_platform_desktop::dialogs::Buttons::Ok,
                        false,
                    );
                }
                self.post_to(channel, &refusal.reply, None);
            }
            None => self.break_held.borrow_mut().push_back(message.to_owned()),
        }
    }

    /// After a call into Classic's workbook returned: the edits the IDE made go into the workbook's
    /// VBA project; another file opened in the page ends debugging (its agent goes); with
    /// `--debug-vba`, a workbook whose macros run starts it.
    fn sync_vba_debugging(&self) {
        let (Ok(mut debugging), Ok(carrier)) = (self.vba_debugging.try_borrow_mut(), self.skin.try_borrow()) else {
            return;
        };
        let Some(window) = carrier.primary().map(|wire| wire.host()) else {
            // The page went: its workbook's debugging goes with it.
            *debugging = None;
            return;
        };
        if let Some(current) = debugging.as_ref() {
            if let Err(why) = current.settle(window) {
                eprintln!("dna-calc-desktop: the IDE's edit is not in the workbook: {why}");
            }
            if !current.debugs(window) {
                *debugging = None;
            }
        }
        let Some(workbook) = window.workbook_id() else {
            return;
        };
        if debugging.is_some()
            || !self.debug_vba
            || !window.file_macros_enabled()
            || self.vba_debug_tried.replace(Some(workbook)) == Some(workbook)
        {
            return;
        }
        // Requests reach the agent on the 8 ms tick (`tick` calls `idle`), so the waker has
        // nothing to post.
        match crate::vba_debug::VbaDebugging::start(window, std::sync::Arc::new(|| {}), vba_pump()) {
            Ok(started) => {
                eprintln!(
                    "dna-calc-desktop: Debug VBA: attach an IDE to process {} ({})",
                    std::process::id(),
                    started.rendezvous().display()
                );
                *debugging = Some(started);
            }
            Err(why) => eprintln!("dna-calc-desktop: Debug VBA: {why}"),
        }
    }

    fn request_to_server(&self, message: &str) {
        let (channel, message) = channel_of(message);
        if channel != 0 {
            if is_skin_handshake(message) {
                if let Err(why) = self.skin.borrow_mut().open_extra(channel) {
                    eprintln!("dna-calc-desktop: {why}");
                }
                return;
            }
            if message == "bye" {
                self.skin.borrow_mut().close_extra(channel);
                return;
            }
            let (text, bytes) = split_message(message);
            match self.skin.borrow_mut().handle_message(channel, text, bytes) {
                Some(packets) => self.post_skin_packets(channel, packets),
                None => eprintln!("dna-calc-desktop: worker {channel} has no workbook; its message is dropped"),
            }
            return;
        }
        // A close acknowledgement can arrive during an add-in's nested message loop.
        if let Some(ticket) = message.strip_prefix("desktop:close-ready:") {
            if let Ok(ticket) = ticket.parse() && let Ok(mut carrier) = self.skin.try_borrow_mut() {
                carrier.close_ready(ticket);
            }
            return;
        }
        // Classic's page asks the program to open or save its file (dc-7e5b6).
        if let Some(command) = message.strip_prefix("desktop:") {
            return self.desktop_command(command);
        }
        if let Some(token) = message.strip_prefix("ribbon:") {
            if let Ok(token) = token.parse() {
                self.update_ribbon(Some(token));
            }
            return;
        }
        if is_skin_handshake(message) {
            self.ribbon_revision.set(None);
            match self.open_skin_primary() {
                Ok(wire) => {
                    self.skin.borrow_mut().set_primary(wire);
                    self.skin_tick.set(Instant::now());
                    self.bind_classic_automation();
                }
                Err(why) => {
                    eprintln!("dna-calc-desktop: {why}");
                    let envelope = calc_skin::Envelope::new(
                        0,
                        calc_skin::Message::Failure(calc_skin::Refusal::Transport(why)),
                    );
                    if let Ok(text) = serde_json::to_string(&envelope) {
                        self.post(&text, None);
                    }
                }
            }
            return;
        }
        if let Some(json) = message.strip_prefix("probe:") {
            if let Some(path) = &self.probe {
                if let Err(why) = std::fs::write(path, json) {
                    eprintln!("dna-calc-desktop: cannot write the probe: {why}");
                }
            }
            self.quit.set(true);
            return;
        }
        let (text, bytes) = split_message(message);
        if !self.skin.borrow().has_primary() && calc_skin_host::is_skin_control(text) {
            if let Ok(wire) = self.open_skin_primary() {
                self.skin.borrow_mut().set_primary(wire);
                self.bind_classic_automation();
                self.skin_tick.set(Instant::now());
            }
        }
        if self.skin.borrow().has_primary() {
            if let Some(packets) = self.skin.borrow_mut().handle_message(0, text, bytes) {
                self.post_skin_packets(0, packets);
            }
            let policy = self.skin.borrow().primary().map(|wire| wire.host().macro_policy());
            if let Some(policy) = policy.filter(|policy| *policy != self.macro_policy.get()) {
                self.store_macro_policy(policy);
            }
            self.sync_classic_automation();
            return;
        }
        eprintln!("dna-calc-desktop: a message that is not Classic's is dropped: {:?}", text.chars().take(40).collect::<String>());
    }

    fn publish_workbook(&self) {
        let Ok(mut registration) = self.automation_server.try_borrow_mut() else {
            return;
        };
        let Some(registration) = registration.as_mut() else {
            return;
        };
        // Classic's workbook when Classic's page is connected (dc-7e5b6), else the provisional one.
        let Some((id, path)) = self.shown_registration() else {
            return;
        };
        if let Err(why) = registration.set_workbook(id, &path) {
            eprintln!("dna-calc-desktop: workbook COM registration: {why}");
        }
    }

    /// Stores the macro security level the person chose in the page, per user (dc-15dk).
    fn store_macro_policy(&self, now: calc_macro_security::MacroPolicy) {
        let previous = self.macro_policy.replace(now);
        if previous.level() != now.level() {
            let allowed = now.level() == calc_macro_security::MacroSecurity::Unguarded;
            // While an add-in loads the set is busy; `list_com_addins` admits them at a later tick.
            let projection = self.addins.try_borrow().map(|addins| addins.projection_handle());
            if let Ok(projection) = projection
                && let Err(why) = projection.set_registered_com_addins(allowed)
            {
                eprintln!("dna-calc-desktop: cannot change COM add-in admission: {why}");
            }
        }
        if let Err(why) = persist_macro_policy(&self.settings, previous, now) {
            eprintln!("dna-calc-desktop: the macro security level is not stored: {why}");
        }
    }

    /// The object model's view of the workbook on show: its sheets and its events switch.
    fn bind_sheets(&self) {
        let Ok(workbook) = self.automation.borrow().workbook_identity() else {
            return;
        };
        let Some(session) = calc_host::automation::HostRuntime::thread_default().session_of(workbook) else {
            return;
        };
        if let Ok(session) = session.try_borrow() {
            self.automation.borrow().context_changed(&session);
        }
    }

    /// The fetches that finished: each resumes its waiting cell.
    fn fetched(&self) {
        let completed = self.fetch.take();
        self.with_shown_host(|host| {
            host.with_session(calc_skin::SelectionCause::Open, |session| {
                for (request, kind, reply) in completed {
                    let token = session.host().pending_async().into_iter().find(|token| token.request == request);
                    if let Some(token) = token {
                        session.complete_async(&token, reply.into_value(kind));
                    }
                }
            })
        });
        self.post_primary_packets();
    }

    /// Native returns, RTD, calculation and the window's size, once per tick.
    fn start_com_addins_when_workbook_ready(&self) {
        if self.opening.borrow().is_some() || !self.start_com_addins.get() {
            return;
        }
        // An add-in that is loading asks again at a later tick.
        let Ok(projection) = self.addins.try_borrow().map(|addins| addins.projection_handle()) else { return };
        self.start_com_addins.set(false);
        self.ribbon_busy.set(true);
        match projection.start_registered_com_addins() {
            Ok(failures) => {
                for (progid, why) in failures {
                    eprintln!("dna-calc-desktop: COM add-in {progid}: {why}");
                }
            }
            Err(why) => eprintln!("dna-calc-desktop: COM add-in discovery: {why}"),
        }
        self.ribbon_busy.set(false);
    }

    fn update_ribbon(&self, action: Option<u64>) {
        if self.start_com_addins.get() || self.ribbon_busy.replace(true) {
            return;
        }
        let Ok(addins) = self.addins.try_borrow() else {
            self.ribbon_busy.set(false);
            return;
        };
        let projection = addins.projection_handle();
        drop(addins);
        let previous_revision = self.ribbon_revision.get();
        if action.is_none() && previous_revision == Some(projection.ribbon_revision()) {
            self.ribbon_busy.set(false);
            return;
        }
        if let Some(token) = action
            && let Err(why) = projection.click_ribbon(token)
        {
            eprintln!("dna-calc-desktop: COM ribbon action: {why}");
        }
        self.ribbon_revision.set(Some(projection.ribbon_revision()));
        match projection.ribbon_buttons() {
            Ok(buttons) => {
                self.ribbon_error.take();
                let buttons: Vec<_> = buttons
                    .into_iter()
                    .filter(|button| button.visible)
                    .collect();
                if previous_revision.is_none()
                    || self.ribbon_view.borrow().as_slice() != buttons.as_slice()
                {
                    let wire: Vec<_> = buttons
                        .iter()
                        .map(|button| {
                            serde_json::json!({
                                "token": button.token.to_string(),
                                "tab": button.tab,
                                "group": button.group,
                                "label": button.label,
                                "enabled": button.enabled,
                            })
                        })
                        .collect();
                    self.ribbon_view.replace(buttons);
                    self.post(&format!("ribbon:{}", serde_json::Value::Array(wire)), None);
                }
            }
            Err(why) if self.ribbon_error.borrow().as_ref() != Some(&why) => {
                eprintln!("dna-calc-desktop: COM ribbon: {why}");
                self.ribbon_error.replace(Some(why));
            }
            Err(_) => {}
        }
        self.ribbon_busy.set(false);
    }

    fn tick(&self) {
        if self.show_by.get().is_some_and(|by| Instant::now() >= by) {
            self.show_by.set(None);
            if self.publish_automation.get() {
                eprintln!(
                    "dna-calc-desktop: the page has not connected in a hidden COM start; showing the window"
                );
                calc_platform_desktop::show_window(self.window, true);
            }
        }
        if let Ok(debugging) = self.vba_debugging.try_borrow()
            && let Some(debugging) = debugging.as_ref()
        {
            debugging.idle();
        }
        self.tick_server();
        self.sync_vba_debugging();
        self.deliver_held();
        self.serve_addins();
    }

    fn tick_server(&self) {
        self.update_ribbon(None);
        if let Some(web) = &self.web {
            web.sync_parent();
        }
        if let Ok(addins) = self.addins.try_borrow() {
            let async_returns = addins.take_async_returns();
            let evaluating = self.with_shown_host(|host| host.has_pending_calculation()).unwrap_or(false);
            let rtd_inputs = addins.poll_rtd(evaluating).unwrap_or_default();
            if !async_returns.is_empty() || !rtd_inputs.is_empty() {
                self.with_shown_host(|host| {
                    host.with_session(calc_skin::SelectionCause::Open, |session| {
                        for returned in async_returns {
                            let token = session
                                .host()
                                .pending_async()
                                .into_iter()
                                .find(|token| token.request == returned.request);
                            if let Some(token) = token {
                                let value = returned.value.unwrap_or_else(|_| {
                                    calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Value)
                                });
                                session.complete_async(&token, value);
                            }
                        }
                        for input in rtd_inputs {
                            session.update_rtd(input.topic, input.lease, input.sequence, input.value);
                        }
                    })
                });
                self.post_primary_packets();
            }
        }
        // Classic's workbook calculates in the carrier's tick; the provisional one here.
        if let Ok(provisional) = self.provisional.try_borrow()
            && let Some(host) = provisional.as_ref()
        {
            let started = Instant::now();
            while host.has_pending_calculation() && started.elapsed() < Duration::from_millis(6) {
                host.advance();
            }
        }
        let elapsed = self.skin_tick.replace(Instant::now()).elapsed();
        for (channel, control, bytes) in self.skin.borrow().tick(elapsed, Duration::from_millis(6))
        {
            self.post_to(channel, &control, bytes.as_deref());
        }
    }
}

/// The browser profile when `DNACALC_WEBVIEW2_DATA` names none: `%LOCALAPPDATA%\DNA Calc\webview2`,
/// else a folder under the temporary directory.
fn default_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|base| PathBuf::from(base).join("DNA Calc").join("webview2"))
        .unwrap_or_else(|| std::env::temp_dir().join("dnacalc-webview2"))
}

pub fn run(args: &[String]) -> Result<(), String> {
    let o = options(args)?;
    let opening = o.open.as_deref().map(read_open_file).transpose()?;
    // WebView2 is the app's window: say clearly what is missing and where to get it.
    if !o.headless && o.probe.is_none() && calc_platform_desktop::runtime_version().is_none() {
        let text = crate::embedded::missing_runtime_message();
        eprintln!("dna-calc-desktop: {text}");
        if crate::embedded::has_page()
            && calc_platform_desktop::dialogs::message(
                std::ptr::null_mut(),
                "DNA Calc",
                &format!(
                    "{text}

Open the download page now?"
                ),
                calc_platform_desktop::dialogs::Buttons::YesNo,
                false,
            ) == calc_platform_desktop::dialogs::Pressed::Yes
        {
            calc_platform_desktop::dialogs::open_url(calc_platform_desktop::RUNTIME_DOWNLOAD);
        }
        return Err(text);
    }
    // Per-monitor awareness: the page renders at the display's real scale.
    per_monitor_dpi_aware();
    let shell = Shell::new("DNA Calc")?;
    let frame = shell.workbook_hwnd();
    // A COM start (dc-4ov5z) is not the person's until a client shows it: hidden, and it ends when
    // its last client lets go. With no page there is nothing to show (dc-j5c2s).
    crate::automation::USER_CONTROL.store(!o.embedding, std::sync::atomic::Ordering::SeqCst);
    crate::automation::PAGE_IN_WINDOW.store(!o.headless, std::sync::atomic::Ordering::SeqCst);
    if !o.headless {
        if o.embedding {
            shell.size(o.size.0, o.size.1);
        } else {
            shell.show(o.size.0, o.size.1);
        }
        calc_vba::forms::set_form_presenter(Some(Rc::new(UserFormPresenter(frame as isize))));
    }
    let user_data = std::env::var_os("DNACALC_WEBVIEW2_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(default_data_dir);
    let mut browser_args = o.webview_args.clone();
    if let Some(port) = o.debug_port {
        browser_args.push_str(&format!(
            " --remote-debugging-port={port} --remote-allow-origins=*"
        ));
    }
    let deployment = calc_platform_desktop::deployment::read(o.deployment.as_deref())?;
    // Headless (-Embedding, no page): no WebView is created at all.
    let journal = (!o.headless).then(|| crate::journal::DesktopSession::new(&user_data));
    let web = if o.headless {
        None
    } else {
        let web = WebView::create(
            frame,
            &WebViewOptions {
                user_data: &user_data,
                browser_args,
            },
        )?;
        // F5, Ctrl+R, Ctrl+P, Ctrl+F and F12 are the workbook's (Go To, Fill Right, Print, Find,
        // Save As), never the browser's: a reload would lose unsaved work (dc-7e5b6).
        if let Err(why) = web.disable_browser_keys() {
            eprintln!("dna-calc-desktop: {why}");
        }
        // Paste from the ribbon or a menu reads the clipboard without a prompt, as Excel's does.
        if let Err(why) = web.allow_clipboard_read("https://dnacalc.app") {
            eprintln!("dna-calc-desktop: clipboard read: {why}");
        }
        if o.no_print_ui {
            web.add_script("window.__dnacalcNoPrintUi = true;")?;
        }
        if let Some(session) = &journal {
            web.add_script(&session.startup_script())?;
        }
        if let Some(source) = &deployment {
            // Fixed before the page's first script, so that nothing in the page can change it.
            let source = serde_json::to_string(source).map_err(|e| e.to_string())?;
            web.add_script(&format!(
                "Object.defineProperty(window, '__dnacalcDeployment', {{ value: {source} }});"
            ))?;
        }
        web.add_script(include_str!("../../dna-calc-preview/web/desktop-bridge.js"))?;
        web.add_script(include_str!("ribbon.js"))?;
        if let Some(folder) = &o.save_dir {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            web.save_downloads_to(folder)?;
        }
        Some(web)
    };

    // The provisional workbook, which COM clients and the add-ins see until Classic's page connects:
    // with the desktop's fetch route, add-ins and RTD, as each workbook Classic opens has them.
    let settings = calc_platform_desktop::macro_security::default_folder();
    let macro_policy =
        calc_platform_desktop::macro_security::policy(&settings, o.trust_macros, o.macros);
    let fetch = Rc::new(ThreadedFetch::new());
    let runtime = calc_host::automation::HostRuntime::thread_default();
    let mut session = calc_host::HostSession::open(
        std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
        &calc_host::OpenPolicy::default(),
        crate::carrier::regional_options(),
    )
    .map_err(|error| format!("open the blank workbook: {error:?}"))?;
    session.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
    session.set_fetch_route(fetch.clone());
    session.set_import_route(Rc::new(LocalFiles));
    session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(macro_policy.level()));
    let session = Rc::new(RefCell::new(session));
    let provisional_book = runtime.adopt(session.clone());
    // The add-in set always exists: the page loads add-ins into it whenever the person asks.
    let mut functions = None;
    let mut vba_addins = calc_host_vba::VbaAddins::default();
    let automation;
    let automation_observer;
    let (addins, rtd) = {
        let sheets: Vec<(calc_value::SheetId, String)> = session
            .borrow()
            .host()
            .sheets()
            .iter()
            .map(|sheet| (sheet.id(), sheet.name().text().to_string_lossy().to_string()))
            .collect();
        let sheet_refs: Vec<_> = sheets.iter().map(|(id, name)| (*id, name.as_str())).collect();
        let mut set = AddinHost::new(
            &shell,
            &Document {
                workbook: WORKBOOK,
                active_sheet: None,
                sheets: &sheet_refs,
            },
        )?;
        // The COM scope binds to the id the runtime issued for the workbook (dc-7gz86): the page and
        // the COM client then share one window table, ScreenUpdating and feed.
        (automation, automation_observer) = crate::automation::bind_automation(
            &set,
            crate::automation::SessionAccess::Session(Rc::downgrade(&session)),
            &runtime,
            provisional_book,
        )?;
        session.borrow_mut().set_workbook_event_observer(Some(automation_observer.clone()));
        // The add-ins below load before Classic's workbook opens.
        runtime.set_regional_options(&crate::carrier::regional_options());
        runtime.set_wait_pump(move || wait_pump(frame));
        set.projection_handle().set_registered_com_addins(
            macro_policy.level() == calc_macro_security::MacroSecurity::Unguarded,
        )?;
        for xll in &o.xlls {
            let level = macro_policy.level();
            for note in crate::addins::load_named(&mut set, &mut vba_addins, &runtime, level, xll)? {
                eprintln!("dna-calc-desktop: {}: {note}", xll.display());
            }
        }
        set.enable_async_continuations()?;
        let rtd: Rc<dyn calc_host::RtdConnector> = set.enable_rtd()?;
        session.borrow_mut().set_rtd_connector(rtd.clone());
        if !o.xlls.is_empty() {
            let table = vba_addins.functions(&set.callables()?)?;
            session.borrow_mut().set_user_functions(table.clone());
            functions = Some(table);
        }
        (set, rtd)
    };
    drop(session);
    let provisional = calc_skin_host::SkinHost::attach(
        runtime.clone(),
        provisional_book,
        false,
        calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local()),
    )
    .ok_or("the runtime did not hold the blank workbook")?;
    provisional.set_wall_clock(calc_platform_desktop::local_serial_clock);
    // As in Excel, a start for a COM client brings no add-ins: the client loads what it needs.
    let addin_list =
        crate::addins::Addins::new(runtime.clone(), &addins, vba_addins, &settings, !o.embedding, macro_policy);
    // Declared after the shell so that it drops first: the add-ins close while their windows exist.
    let app = Rc::new(App {
        automation_server: RefCell::default(),
        publish_automation: Cell::new(o.automation),
        start_com_addins: Cell::new(true),
        ribbon_busy: Cell::new(false),
        ribbon_revision: Cell::new(None),
        ribbon_view: RefCell::default(),
        ribbon_error: RefCell::default(),
        startup_error: RefCell::default(),
        provisional: RefCell::new(Some(provisional)),
        automation: RefCell::new(automation),
        automation_observer: RefCell::new(automation_observer),
        classic_workbook: Cell::new(None),
        classic_seen: RefCell::new(None),
        web,
        journal,
        addins: RefCell::new(addins),
        addin_list,
        com_listed: Cell::new(None),
        fetch,
        frame,
        probe: o.probe.clone(),
        quit: Cell::new(false),
        window: shell.hwnd(),
        clients_answered: Cell::new(0),
        show_by: Cell::new(
            (o.embedding && !o.headless).then(|| Instant::now() + Duration::from_secs(15)),
        ),
        functions: RefCell::new(functions),
        skin: RefCell::new(SkinCarrier::new()),
        skin_tick: Cell::new(Instant::now()),
        rtd,
        opening: RefCell::new(opening),
        macro_policy: Cell::new(macro_policy),
        settings,
        debug_vba: o.debug_vba,
        vba_debugging: RefCell::new(None),
        vba_debug_tried: Cell::new(None),
        break_held: RefCell::default(),
        replaying: Cell::new(false),
        forms: RefCell::default(),
    });
    if o.calcforms && app.web.is_some() {
        let weak = Rc::downgrade(&app);
        *app.forms.borrow_mut() = Some(calc_vba::calcforms::MessageLink::start(move |message| {
            if let Some(app) = weak.upgrade() {
                app.post(&format!("{FORM_MARK}{message}"), None);
            }
        }));
    }
    if let Some(web) = &app.web {
        // The page's messages must not keep the app alive: a weak handle lets it drop at exit.
        let weak = Rc::downgrade(&app);
        web.on_message(move |message| {
            if let Some(app) = weak.upgrade() {
                app.request(&message);
            }
        })?;
    }
    // Where the page comes from: the harness's server, a mapped folder, or the probe page.
    if let Some(web) = &app.web {
        let target = if o.probe.is_some() {
            let folder = std::env::temp_dir().join("dnacalc-probe");
            std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            std::fs::write(
                folder.join("webgpu.html"),
                include_str!("../probe/webgpu.html"),
            )
            .map_err(|e| e.to_string())?;
            web.map_folder("dnacalc.app", &folder)?;
            "https://dnacalc.app/webgpu.html".to_owned()
        } else if let Some(url) = &o.url {
            url.clone()
        } else if let Some(assets) = &o.assets {
            web.map_folder("dnacalc.app", assets)?;
            "https://dnacalc.app/index.html".to_owned()
        } else {
            // The page this executable carries, answered from memory at the same origin.
            let page = crate::embedded::page()?;
            web.serve_assets("dnacalc.app", Rc::new(page))?;
            "https://dnacalc.app/index.html".to_owned()
        };
        app.bind_sheets();
        web.navigate(&target)?;
    } else {
        // Headless: the runtime is the app. The COM server is published now, over the workbook
        // the runtime already holds, and no page connects (dc-fxdaz).
        app.bind_sheets();
        let projection = app.addins.borrow().projection_handle();
        *app.automation_server.borrow_mut() =
            Some(calc_com_host::LocalAutomation::publish(projection)?);
        app.publish_automation.set(false);
        app.publish_workbook();
        app.start_com_addins_when_workbook_ready();
    }
    let _ = o.hidden;
    // Closing the window asks about a changed workbook first (dc-dac89). The handler holds the app
    // weakly: the shell outlives it.
    {
        let weak = Rc::downgrade(&app);
        shell.set_close_handler(Some(Rc::new(move || {
            weak.upgrade().is_none_or(|app| app.may_close())
        })));
    }
    let timer = ThreadTimer::start(TICK_ID, TICK_MS);
    // The loop ends when the page asks (the probe), when the person closes the window, or when a
    // COM client's Application.Quit is not cancelled (dc-4ov5z).
    run_message_loop(
        || {
            if app.finish_pending_close()
                || (crate::automation::QUIT_REQUESTED.swap(false, std::sync::atomic::Ordering::SeqCst)
                    && app.may_quit())
            {
                app.quit.set(true);
            }
            if app.nobody_left() {
                app.quit.set(true);
            }
            app.quit.get() || calc_platform_desktop::client_size(frame).is_none()
        },
        |message| match message {
            ThreadMessage::Timer(TICK_ID) => app.tick(),
            ThreadMessage::Background => app.fetched(),
            _ => {}
        },
    );
    drop(timer);
    let startup_error = app.startup_error.take();
    let projection = app.addins.borrow().projection_handle();
    let shutdown = projection.close_addins();
    drop(projection);
    drop(app);
    drop(shell);
    startup_error.map_or(shutdown, Err)
}

#[cfg(test)]
mod tests {
    /// Native-only: creates the native projection over a workbook in the program's runtime, as the
    /// program binds its object model.
    #[test]
    fn object_model_follows_the_session_selection_identity_and_references() {
        use calc_object_model::{AutoValue, Call, Descriptor, InvokeKind, ObjectModel};
        let shell = calc_platform_desktop::Shell::new("DNA Calc object model test").unwrap();
        let addins = calc_addin_host::AddinHost::new(
            &shell,
            &calc_addin_host::Document {
                workbook: "Book1",
                active_sheet: None,
                sheets: &[],
            },
        )
        .unwrap();
        let session = Rc::new(RefCell::new(
            calc_host::HostSession::open(
                std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
                &calc_host::OpenPolicy::default(),
                crate::carrier::regional_options(),
            )
            .unwrap(),
        ));
        let runtime = calc_host::automation::HostRuntime::thread_default();
        let issued = runtime.adopt(session.clone());
        let (model, observer) = crate::automation::bind_automation(
            &addins,
            crate::automation::SessionAccess::Session(Rc::downgrade(&session)),
            &runtime,
            issued,
        )
        .unwrap();
        session.borrow_mut().set_workbook_event_observer(Some(observer));
        assert_eq!(model.workbook_identity().unwrap(), issued, "the COM scope's workbook id is the one the runtime issued");
        let get = |object: &calc_object_model::ObjectRef, name: &str, args| {
            model
                .invoke(
                    object,
                    &Call {
                        interface: object.interface,
                        member: Descriptor::get().member(object.interface, name, InvokeKind::Get).unwrap(),
                        args,
                        lcid: 0,
                    },
                )
                .unwrap()
        };
        let object = |value| {
            if let AutoValue::Object(object) = value { object } else { panic!("object") }
        };
        let app = model.application();
        let sheet = session.borrow().host().sheets()[0].id();
        session.borrow_mut().set_file_identity("Named.xlsx", false);
        session.borrow_mut().set_file_location(r"C:\Models\Named.xlsx".into());
        let book = object(get(&app, "ActiveWorkbook", vec![]));
        assert_eq!(get(&book, "FullName", vec![]).as_text().as_deref(), Some(r"C:\Models\Named.xlsx"));
        let at = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        assert!(session.borrow_mut().dispatch(calc_host::SkinIntent::EnterCell { at, text: "7".into() }).accepted());
        let range = object(get(&app, "Range", vec![AutoValue::text("A1")]));
        assert!(matches!(get(&range, "Value2", vec![]), AutoValue::R8(7.)));
        assert!(
            session
                .borrow_mut()
                .dispatch(calc_host::SkinIntent::EditAxis(
                    calc_host::AxisEdit::new(sheet, calc_host::Axis::Rows, calc_host::AxisChange::Insert, 1, 1).unwrap()
                ))
                .accepted()
        );
        assert_eq!(get(&range, "Address", vec![]).as_text().as_deref(), Some("$A$2"));
        assert!(
            session
                .borrow_mut()
                .dispatch(calc_host::SkinIntent::Command(calc_host::WorkbookCommand::Sheet {
                    sheet: None,
                    change: calc_host::SheetChange::Add { name: "Other".into() }
                }))
                .accepted()
        );
        let other = session
            .borrow()
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == "Other")
            .unwrap()
            .id();
        let active = calc_value::CellKey::new(other, 3, 2).unwrap();
        assert!(
            session
                .borrow_mut()
                .dispatch(calc_host::SkinIntent::Select(calc_host::Selection {
                    active: Some(active),
                    areas: vec![calc_value::GridArea::cell(active)]
                }))
                .accepted()
        );
        let active_sheet = object(get(&app, "ActiveSheet", vec![]));
        assert_eq!(get(&active_sheet, "Name", vec![]).as_text().as_deref(), Some("Other"));
        // The workbook leaves the runtime (Classic's page opened its own): the range goes with it.
        runtime.release_session(issued);
        drop(session);
        let member = Descriptor::get().member(range.interface, "Address", InvokeKind::Get).unwrap();
        assert!(
            model
                .invoke(&range, &Call { interface: range.interface, member, args: vec![], lcid: 0 })
                .is_err()
        );
        model.released(&range);
    }
    use super::*;

    /// Native-only: argument parsing for app mode.
    #[test]
    fn app_options_need_a_page() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(options(&args(&["--app"])).is_err());
        let o = options(&args(&[
            "--app", "--assets", "dist", "--size", "800x600", "--xll", "a.xll",
        ]))
        .unwrap();
        assert_eq!((o.size, o.xlls.len()), ((800, 600), 1));
        assert!(options(&args(&["--app", "--probe", "p.json"])).is_ok());
        assert!(options(&args(&["--app", "--bogus"])).is_err());
        // `--macros guarded` is the canonical name; `--macros safe` remains an alias (dc-8ovd).
        assert_eq!(
            options(&args(&["--app", "--assets", "dist", "--macros", "guarded"]))
                .unwrap()
                .macros,
            Some(calc_macro_security::MacroSecurity::Guarded)
        );
        assert_eq!(
            options(&args(&["--app", "--assets", "dist", "--macros", "safe"]))
                .unwrap()
                .macros,
            Some(calc_macro_security::MacroSecurity::Guarded)
        );
    }

    /// Native-only: a COM start (`-Embedding`, as COM writes it or with a slash) publishes the
    /// server and starts hidden (dc-4ov5z); `--automation` publishes the same server with the window
    /// shown; neither is a file to open.
    #[test]
    fn embedding_starts_hidden_and_automation_shows_the_window() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for flag in ["-Embedding", "/Embedding", "-embedding"] {
            let o = options(&args(&[flag, "--assets", "dist"])).unwrap();
            assert!(o.automation && o.embedding && !o.headless, "{flag}");
            assert!(o.open.is_none(), "{flag}");
        }
        let o = options(&args(&["--app", "--assets", "dist", "--automation"])).unwrap();
        assert!(o.automation && !o.embedding);
    }

    /// Native-only: `--open FILE` and a file path as the first argument both name the workbook
    /// to open; a path anywhere else is still an unknown argument, and `--open` needs a value.
    #[test]
    fn open_is_a_flag_or_the_first_argument() {
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let flag = options(&args(&["--open", "a.xlsx", "--assets", "dist"])).unwrap();
        assert_eq!(flag.open.as_deref(), Some(std::path::Path::new("a.xlsx")));
        let first = options(&args(&["b.xlsx", "--assets", "dist"])).unwrap();
        assert_eq!(first.open.as_deref(), Some(std::path::Path::new("b.xlsx")));
        let after_app = options(&args(&["--app", "--assets", "dist", "c.xlsx"]));
        assert!(
            after_app.is_err(),
            "a later bare argument is not a file to open"
        );
        assert!(options(&args(&["--open"])).is_err());
        assert!(
            options(&args(&["--assets", "dist"]))
                .unwrap()
                .open
                .is_none()
        );
    }

    /// Native-only: reads a workbook named on the command line, which Classic's workbook opens
    /// (`open_skin_primary`), and stores the macro security level.
    #[test]
    fn the_named_file_is_read_and_the_macro_level_stored() {
        let bytes = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_gf0/cut-base.xlsx");
        let folder = std::env::temp_dir().join(format!("dnacalc-open-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("named.xlsx");
        std::fs::write(&file, bytes).unwrap();
        let opening = read_open_file(&file).unwrap();
        assert_eq!((opening.name.as_str(), opening.bytes.len()), ("named.xlsx", bytes.len()));
        assert!(read_open_file(&folder.join("missing.xlsx")).is_err());
        std::fs::remove_dir_all(&folder).unwrap();

        // The person's macro security choice is stored per user; a pinned level is not (dc-15dk).
        {
            use calc_macro_security::{MacroPolicy, MacroSecurity};
            let settings =
                std::env::temp_dir().join(format!("dna-calc-macro-level-{}", std::process::id()));
            let ask = MacroPolicy::stored(MacroSecurity::Off);
            let guarded = MacroPolicy::stored(MacroSecurity::Guarded);
            assert!(!persist_macro_policy(&settings, ask, ask).unwrap());
            assert!(persist_macro_policy(&settings, ask, guarded).unwrap());
            assert_eq!(
                calc_platform_desktop::macro_security::load(&settings),
                MacroSecurity::Guarded
            );
            let pinned = MacroPolicy::resolve(MacroSecurity::Off, true, None, None);
            assert!(!persist_macro_policy(&settings, guarded, pinned).unwrap());
            assert_eq!(
                calc_platform_desktop::macro_security::load(&settings),
                MacroSecurity::Guarded
            );
            std::fs::remove_dir_all(&settings).unwrap();
        }
    }
}
