//! App mode (`dna-calc-desktop --app`): the same page the browser runs, hosted in WebView2, with
//! the workbook worker native behind the page's existing protocol (M2 of the grid design).
//!
//! The shell is skin deep. The page, the protocol and `dna_calc_worker::server::Server` are the
//! ones the browser runs; the shell only carries the page's JSON texts and tile bytes between the
//! page and a `Server` on this STA thread (`apps/dna-calc-preview/web/desktop-bridge.js` is the page side),
//! and gives that server what a browser worker cannot have: real XLL user functions, COM and RTD,
//! and a fetch route without a cross-origin restriction. No behaviour lives here that a native UI
//! would have to redo. The window chain, the WebView2 host and its bridge are
//! `calc-platform-desktop`'s; the add-in set is `calc-addin-host`'s.
mod closing;
mod files;
mod classic_com;

use crate::carrier::{CHANNEL_MARK, SkinCarrier, channel_of, is_skin_handshake};
use crate::fetch::ThreadedFetch;
use crate::file_import::LocalFiles;
use calc_addin_host::{AddinHost, Document};
use calc_platform_desktop::{
    Shell, ThreadMessage, ThreadTimer, WebView, WebViewOptions, per_monitor_dpi_aware,
    run_message_loop, split_message,
};
use dna_calc_worker::{
    message::{self, AddinCommand, DesktopCommand, PageMessage},
    server::{self, Server},
    wire::{self, Event},
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

struct UserFormPresenter(isize);
struct UserFormView(calc_platform_desktop::form_window::FormWindow);

impl calc_vba::forms::FormPresenter for UserFormPresenter {
    fn present(&self, form: &calc_vba::forms::FormWindow) -> Result<Rc<dyn calc_vba::forms::FormView>, String> {
        let view = calc_platform_desktop::form_window::FormWindow::open(self.0, &form.caption, form.geometry)?;
        Ok(Rc::new(UserFormView(view)))
    }
}

impl calc_vba::forms::FormView for UserFormView {
    fn visible(&self) -> bool { self.0.visible() }
    fn close(&self) { self.0.close(); }
    fn set_caption(&self, caption: &str) -> Result<(), String> { self.0.set_caption(caption) }
    fn wait_until_closed(&self) -> Result<(), String> { self.0.wait_until_closed() }
}

/// Adopts the server's session into `runtime` and binds the COM scope to the id it issues (dc-7gz86): the page and
/// the COM client then share one window table, ScreenUpdating and feed.
fn bind_automation(
    addins: &AddinHost,
    server: &Rc<RefCell<Server>>,
    runtime: &Rc<calc_host::automation::HostRuntime>,
) -> Result<
    (
        Rc<calc_host::automation::WorkbookAutomation>,
        Rc<dyn calc_host::WorkbookEventObserver>,
    ),
    String,
> {
    let workbook = runtime.adopt(server.borrow().book().shared_session());
    let (model, observer) = crate::automation::bind_automation(
        addins,
        crate::automation::SessionAccess::Server(Rc::downgrade(server)),
        runtime,
        workbook,
    )?;
    server
        .borrow_mut()
        .set_workbook_event_observer(Some(observer.clone()));
    Ok((model, observer))
}

/// What the command line asks of app mode.
struct Options {
    /// Navigate here (the harness's bundle server), instead of mapping `assets`.
    url: Option<String>,
    /// The built page (`cargo xtask app bundle classic-preview`), mapped as `https://dnacalc.app/`.
    assets: Option<PathBuf>,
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
    /// `--debug-vba`: once the person enables a workbook's macros, its project runs under the VBA
    /// debugger and an IDE attaches to this process by its id (dc-21icn).
    debug_vba: bool,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        url: None,
        assets: None,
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
    server: Rc<RefCell<Server>>,
    /// The object model COM clients and add-ins reach: bound to the old page's workbook service at
    /// start, and to Classic's workbook once Classic's page connects (dc-7e5b6).
    automation: RefCell<Rc<calc_host::automation::WorkbookAutomation>>,
    automation_observer: RefCell<Rc<dyn calc_host::WorkbookEventObserver>>,
    /// Classic's workbook in the program's runtime, and what the object model last saw of it (the
    /// workbook on show and its sheets), to follow an open or a renamed sheet.
    classic_workbook: Cell<Option<u64>>,
    classic_seen: RefCell<Option<(calc_skin::WorkbookId, Vec<String>)>>,
    /// The page's WebView: absent while the app runs headless for a COM client.
    web: Option<WebView>,
    journal: Option<crate::journal::DesktopSession>,
    /// The add-in set: what `--xll` loaded at start and what the person loads and unloads in the
    /// page's add-in panel (dc-0f1k.23). It always exists, as OneCalc's does.
    addins: RefCell<AddinHost>,
    /// What each VBA add-in's load reported (its workbook events), shown beside it in the panel.
    addin_notes: RefCell<Vec<(PathBuf, Vec<String>)>>,
    /// The sheets the add-ins were last told about, by identity and name.
    sheets_bound: RefCell<Vec<(calc_value::SheetId, String)>>,
    /// An add-in load or unload is running: the add-in's open routine or the settling loop may
    /// pump messages, and a request that arrives meanwhile must not reach the set again.
    loading: Cell<bool>,
    fetch: Rc<ThreadedFetch>,
    frame: *mut std::ffi::c_void,
    book: Cell<u64>,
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
    /// The add-ins' functions, bound to each new server (a page's load starts a new worker).
    functions: RefCell<Option<calc_host::CallableTable>>,
    /// Further workers the page starts beside its own (the recalculation-contract smoke case
    /// starts one, as a browser page may): each its own server, as each browser worker is its own
    /// module instance. They carry no add-ins, fetch route or RTD. Keyed by the bridge's channel.
    extras: RefCell<std::collections::BTreeMap<u32, Server>>,
    /// Level-1 `calc-skin` channels (the new page's primary and auxiliary workers).
    skin: RefCell<SkinCarrier>,
    skin_tick: Cell<Instant>,
    rtd: Rc<dyn calc_host::RtdConnector>,
    /// The file named on the command line, given to the first worker the page starts.
    opening: RefCell<Option<calc_platform_desktop::origin::OpenedFile>>,
    /// The macro security level in force (dc-15dk), given to every worker the page starts, and the
    /// per-user folder the person's choice is stored in (never a level the flag or the variable pins).
    macro_policy: Cell<calc_macro_security::MacroPolicy>,
    settings: PathBuf,
    /// `--debug-vba`: debug the project of each workbook whose macros the person enabled.
    debug_vba: bool,
    /// The server's workbook under the VBA debugger (dc-21icn), and the workbook last tried, so
    /// a refusal is reported once.
    vba_debugging: RefCell<Option<crate::vba_debug::VbaDebugging>>,
    vba_debug_tried: Cell<Option<u64>>,
    /// This app, for the VBA debugger's notices to the page, which it posts from inside a stop.
    this: std::rc::Weak<App>,
}

/// The native dialog's choices for Load add-in.
const ADDIN_FILES: [calc_platform_desktop::dialogs::FileFilter<'static>; 2] = [
    calc_platform_desktop::dialogs::FileFilter {
        name: "Excel add-ins (*.xll; *.xlam)",
        patterns: "*.xll;*.xlam",
    },
    calc_platform_desktop::dialogs::FileFilter {
        name: "All files",
        patterns: "*.*",
    },
];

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

impl App {
    fn post(&self, text: &str, bytes: Option<&[u8]>) {
        self.post_to(0, text, bytes);
    }

    fn post_to(&self, channel: u32, text: &str, bytes: Option<&[u8]>) {
        // Legacy tile admission, fragments and completion need one ordered message stream.
        // A WebView2 string can arrive before an earlier shared-buffer event.
        self.post_in_order(channel, text, bytes, text == wire::TILE_TAG);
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

    fn post_event(&self, event: Event) {
        self.post_event_to(0, event);
    }

    fn post_event_to(&self, channel: u32, event: Event) {
        match message::event(event) {
            Ok((text, bytes)) => self.post_to(channel, &text, bytes.as_deref()),
            Err(reason) => self.post_to(channel, &message::failure(None, reason), None),
        }
    }

    /// One request from the page's further worker `channel`.
    fn extra_request(&self, channel: u32, message: &str) {
        if message == "hello" {
            let mut server = Server::new();
            server.set_macro_policy(self.macro_policy.get());
            server.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
            self.extras.borrow_mut().insert(channel, server);
            self.post_to(channel, &message::started(), None);
            return;
        }
        let (text, bytes) = split_message(message);
        let answered = self.extras.borrow_mut().get_mut(&channel).map(|server| {
            let (reply, out) = server::answer_text(server, text, bytes);
            (reply, out, server.take_events())
        });
        if let Some((reply, out, events)) = answered {
            for event in events {
                self.post_event_to(channel, event);
            }
            self.post_to(channel, &reply, out.as_deref());
        }
    }

    /// The further workers' calculation slices and events, once per tick.
    fn tick_extras(&self) {
        let channels: Vec<u32> = self.extras.borrow().keys().copied().collect();
        for channel in channels {
            let events = {
                let mut extras = self.extras.borrow_mut();
                let Some(server) = extras.get_mut(&channel) else {
                    continue;
                };
                let started = Instant::now();
                while server.has_pending_calculation()
                    && started.elapsed() < Duration::from_millis(6)
                {
                    server.advance_calculation();
                }
                server.take_events()
            };
            for event in events {
                self.post_event_to(channel, event);
            }
        }
    }

    fn flush_events(&self) {
        let events = self.server.borrow_mut().take_events();
        for event in events {
            self.post_event(event);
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
        wire.host().start_desktop_macros(self.macro_policy.get(), origin)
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

    /// One request from the page, answered as the browser worker answers it: events first, then
    /// the reply.
    fn request(&self, message: &str) {
        if self.in_vba_break() {
            return self.request_in_vba_break(message);
        }
        self.request_to_server(message);
        self.sync_vba_debugging();
    }

    /// Whether VBA is stopped in the debugger and its pump is dispatching this message: the
    /// stopped call holds the server.
    fn in_vba_break(&self) -> bool {
        self.vba_debugging
            .try_borrow()
            .ok()
            .is_some_and(|debugging| debugging.as_ref().is_some_and(|d| d.in_break()))
    }

    /// A page message while VBA is stopped in the debugger, answered without the server, as
    /// Excel's break mode: a macro does not run and VBA says so in its message box; an entry the
    /// page made while stopped goes to the session the stopped macro lent (dc-dkxbo); anything
    /// else (a command) is refused. A new page's start waits for the stop.
    fn request_in_vba_break(&self, message: &str) {
        let (channel, message) = channel_of(message);
        let (text, bytes) = split_message(message);
        let answer = {
            let debugging = self.vba_debugging.borrow();
            let entries = debugging.as_ref().and_then(|d| d.entries());
            crate::vba_debug::answer_in_break(text, bytes, entries)
        };
        if answer.break_mode_box {
            calc_platform_desktop::dialogs::message(
                self.frame,
                message::BREAK_MODE_TITLE,
                message::BREAK_MODE,
                calc_platform_desktop::dialogs::Buttons::Ok,
                false,
            );
        }
        match answer.reply {
            Some(reply) => self.post_to(channel, &reply, None),
            None => eprintln!("dna-calc-desktop: VBA is stopped; {message:?} is dropped"),
        }
    }

    /// What the VBA debugger posts to the page (that VBA stopped, or went on).
    fn vba_notice(&self) -> Rc<dyn Fn(String)> {
        let this = self.this.clone();
        Rc::new(move |text: String| {
            if let Some(app) = this.upgrade() {
                app.post(&text, None);
            }
        })
    }

    /// After a call into the server returned: the edits the IDE made go into the workbook's VBA
    /// project; a replaced workbook ends debugging (its agent goes); with `--debug-vba`, a
    /// workbook whose macros the person enabled starts it.
    fn sync_vba_debugging(&self) {
        let (Ok(mut debugging), Ok(mut server)) = (
            self.vba_debugging.try_borrow_mut(),
            self.server.try_borrow_mut(),
        ) else {
            return;
        };
        if let Some(current) = debugging.as_ref() {
            // Also for a replaced workbook: a page told VBA stopped is told it went on.
            if let Err(why) = current.settle(&mut server) {
                eprintln!("dna-calc-desktop: the IDE's edit is not in the workbook: {why}");
            }
            if !current.debugs(&server) {
                *debugging = None;
            }
        }
        let workbook = server.workbook_id();
        if debugging.is_some()
            || !self.debug_vba
            || server.book().macros() != &dna_calc_worker::workbook::Macros::Enabled
            || self.vba_debug_tried.replace(Some(workbook)) == Some(workbook)
        {
            return;
        }
        // Requests reach the agent on the 8 ms tick (`tick` calls `idle`), so the waker has
        // nothing to post.
        match crate::vba_debug::VbaDebugging::start(
            &mut server,
            std::sync::Arc::new(|| {}),
            vba_pump(),
            self.vba_notice(),
        ) {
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
                self.extras.borrow_mut().remove(&channel);
                if let Err(why) = self.skin.borrow_mut().open_extra(channel) {
                    eprintln!("dna-calc-desktop: {why}");
                }
                return;
            }
            if message == "hello" {
                self.skin.borrow_mut().close_extra(channel);
                return self.extra_request(channel, message);
            }
            if message == "bye" {
                self.skin.borrow_mut().close_extra(channel);
                self.extras.borrow_mut().remove(&channel);
                return;
            }
            let (text, bytes) = split_message(message);
            if let Some(packets) = self.skin.borrow_mut().handle_message(channel, text, bytes) {
                self.post_skin_packets(channel, packets);
                return;
            }
            return self.extra_request(channel, message);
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
            self.extras.borrow_mut().clear();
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
        if message == "hello" {
            self.skin.borrow_mut().clear_primary();
            self.ribbon_revision.set(None);
            // A page that loads starts its own worker, as in a browser: a new server. Workers the
            // previous page started are gone with it.
            self.extras.borrow_mut().clear();
            let mut server = Server::new();
            server.set_workbook_event_observer(Some(self.automation_observer.borrow().clone()));
            server.set_macro_policy(self.macro_policy.get());
            server.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
            server.set_fetch_route(self.fetch.clone());
            server.set_import_route(Rc::new(LocalFiles));
            if let Some(functions) = self.functions.borrow().clone() {
                server.set_user_functions(functions);
            }
            self.book.set(server.workbook_id());
            *self.server.borrow_mut() = server;
            self.bind_sheets();
            // The initial hello replaces the provisional session. Publish only when COM callers
            // can use the same workbook the page will use.
            if self.publish_automation.replace(false) {
                let projection = self.addins.borrow().projection_handle();
                match calc_com_host::LocalAutomation::publish(projection) {
                    Ok(registration) => *self.automation_server.borrow_mut() = Some(registration),
                    Err(why) => {
                        self.startup_error.replace(Some(why));
                        self.quit.set(true);
                        return;
                    }
                }
            }
            self.publish_workbook();
            self.start_com_addins_when_workbook_ready();
            self.post(&message::started(), None);
            self.update_ribbon(None);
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
        let mut request = PageMessage::decode(text, bytes);
        let has_startup_file = self.opening.borrow().is_some();
        let mut open_origin = None;
        let mut open_location = None;
        if let Ok(page) = &mut request {
            let opened = match page.desktop_command(has_startup_file) {
                Some(DesktopCommand::Addin(command)) => {
                    let result = self.run_addin_command(command);
                    self.flush_events();
                    self.post(&page.addins(result), None);
                    return;
                }
                Some(DesktopCommand::VbaDebugging(on)) => {
                    let result = crate::vba_debug::switch(
                        &mut self.vba_debugging.borrow_mut(),
                        &mut self.server.borrow_mut(),
                        on,
                        // Requests reach the agent on the 8 ms tick (`tick` calls `idle`).
                        std::sync::Arc::new(|| {}),
                        vba_pump(),
                        self.vba_notice(),
                    );
                    // A workbook the person switched off stays off under --debug-vba.
                    self.vba_debug_tried
                        .set(Some(self.server.borrow().workbook_id()));
                    self.post(&page.vba_debugging(result), None);
                    return;
                }
                Some(DesktopCommand::OpenStartupFile) => self.opening.borrow_mut().take(),
                Some(DesktopCommand::ChooseWorkbook) => {
                    match calc_platform_desktop::dialogs::open_file(
                        self.frame,
                        "Open a workbook",
                        &[calc_platform_desktop::dialogs::FileFilter {
                            name: "Excel workbooks",
                            patterns: "*.xlsx;*.xlsm;*.xlsb;*.xltx;*.xltm;*.xls;*.xla;*.xlt",
                        }],
                    )
                    .and_then(|path| path.map(|path| read_open_file(&path)).transpose())
                    {
                        Ok(Some(opened)) => Some(opened),
                        Ok(None) => {
                            self.post(&page.cancelled_open(), None);
                            return;
                        }
                        Err(reason) => {
                            self.post(&page.failed_open(reason), None);
                            return;
                        }
                    }
                }
                None => None,
            };
            if let Some(opened) = opened {
                open_origin = Some(opened.origin);
                open_location = Some(opened.path.to_string_lossy().into_owned());
                page.open_selected(opened.name, opened.bytes);
            }
        }
        let (reply, out, events, macro_policy) = {
            let mut server = self.server.borrow_mut();
            server.set_open_file_location(open_location);
            let (reply, out) = match open_origin {
                Some(origin) => {
                    server.with_open_origin(origin, |server| message::answer(server, request))
                }
                None => message::answer(&mut server, request),
            };
            (reply, out, server.take_events(), server.macro_policy())
        };
        self.store_macro_policy(macro_policy);
        for event in events {
            self.post_event(event);
        }
        self.post(&reply, out.as_deref());
        self.rebind_after_open();
        self.publish_workbook();
        self.start_com_addins_when_workbook_ready();
    }

    fn publish_workbook(&self) {
        let Ok(mut registration) = self.automation_server.try_borrow_mut() else {
            return;
        };
        let Some(registration) = registration.as_mut() else {
            return;
        };
        // Classic's workbook when Classic's page is connected (dc-7e5b6), else the old page's.
        let shown = if self.skin.try_borrow().is_ok_and(|skin| skin.has_primary()) {
            self.classic_registration()
        } else {
            None
        };
        let (id, path) = match shown {
            Some(shown) => shown,
            None => {
                let server = self.server.borrow();
                (
                    server.workbook_id(),
                    PathBuf::from(server.book().session().file_full_name()),
                )
            }
        };
        if let Err(why) = registration.set_workbook(id, &path) {
            eprintln!("dna-calc-desktop: workbook COM registration: {why}");
        }
    }

    /// Runs the platform action on the shared native add-in set.
    fn run_addin_command(&self, command: AddinCommand<'_>) -> Result<wire::AddinList, String> {
        match command {
            AddinCommand::List => Ok(self.addin_list(false)),
            _ if self.loading.get() => {
                Err("An add-in is loading; try again when it has".to_owned())
            }
            AddinCommand::Choose => {
                match calc_platform_desktop::dialogs::open_file(
                    self.frame.cast(),
                    "Load an add-in",
                    &ADDIN_FILES,
                ) {
                    Ok(Some(path)) => self.load_addin(&path),
                    Ok(None) => Ok(self.addin_list(true)),
                    Err(why) => Err(why),
                }
            }
            AddinCommand::Load(path) => self.load_addin(std::path::Path::new(path)),
            AddinCommand::LoadVba(..) => Err("Use the desktop add-in picker to load the file".into()),
            AddinCommand::RibbonAction(..) | AddinCommand::LegacyMenuAction(..)
            | AddinCommand::DismissCommandBarPopup(..) => Err("This add-in has no workbook ribbon controls".into()),
            AddinCommand::Unload(path) => self.unload_addin(std::path::Path::new(path)),
        }
    }

    /// What the add-in set holds, as the panel lists it.
    fn addin_list(&self, cancelled: bool) -> wire::AddinList {
        let set = self.addins.borrow();
        let notes = self.addin_notes.borrow();
        let xlls = set
            .xll_functions()
            .into_iter()
            .map(|(path, functions)| (path, "xll", functions));
        let xlams = set
            .vba_addins()
            .into_iter()
            .map(|(path, functions)| (path, "xlam", functions));
        wire::AddinList {
            native: true,
            cancelled,
            loaded: xlls
                .chain(xlams)
                .map(|(path, kind, functions)| wire::LoadedAddin {
                    kind: kind.to_owned(),
                    notes: notes
                        .iter()
                        .find(|(held, _)| *held == path)
                        .map(|(_, notes)| notes.clone())
                        .unwrap_or_default(),
                    path: path.display().to_string(),
                    functions,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn loaded_paths(&self) -> Vec<PathBuf> {
        let set = self.addins.borrow();
        set.xlls()
            .iter()
            .cloned()
            .chain(set.vba_addins().into_iter().map(|(path, _)| path))
            .collect()
    }

    /// Loads an .xll or a VBA .xlam (installed, as Excel's Add-ins dialog installs one), lets a
    /// slow add-in finish registering, and publishes every loaded function to the workbook.
    fn load_addin(&self, path: &std::path::Path) -> Result<wire::AddinList, String> {
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        if !matches!(extension.as_deref(), Some("xll" | "xlam")) {
            return Err(format!(
                "{} is not an .xll or .xlam add-in; only those load here",
                path.display()
            ));
        }
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        if !path.is_file() {
            return Err(format!("{}: no such file", path.display()));
        }
        if self.loaded_paths().contains(&path) {
            return Err(format!("{} is already loaded", path.display()));
        }
        self.loading.set(true);
        let loaded = (|| {
            let notes = crate::load_addin(&mut self.addins.borrow_mut(), &path)?;
            if extension.as_deref() == Some("xll") {
                self.addins
                    .borrow()
                    .settle(Duration::from_millis(800), Duration::from_secs(60));
            } else {
                self.addin_notes.borrow_mut().push((path.clone(), notes));
            }
            Ok::<(), String>(())
        })();
        self.loading.set(false);
        loaded?;
        self.publish_addins()?;
        Ok(self.addin_list(false))
    }

    fn unload_addin(&self, path: &std::path::Path) -> Result<wire::AddinList, String> {
        let path = path.to_owned();
        let is_xlam = self
            .addins
            .borrow()
            .vba_addins()
            .iter()
            .any(|(held, _)| *held == path);
        if is_xlam {
            self.addins.borrow_mut().unload_vba_addin(&path);
            self.addin_notes
                .borrow_mut()
                .retain(|(held, _)| *held != path);
        } else if self.addins.borrow().xlls().contains(&path) {
            self.loading.set(true);
            let unloaded = self.addins.borrow_mut().unload(&path);
            self.loading.set(false);
            unloaded?;
        } else {
            return Err(format!("{} is not loaded", path.display()));
        }
        self.publish_addins()?;
        Ok(self.addin_list(false))
    }

    /// Publishes the new add-in table to this and every later worker. The open workbook
    /// recalculates affected formulas under its current calculation mode.
    fn publish_addins(&self) -> Result<(), String> {
        let table = self.addins.borrow().callables()?;
        *self.functions.borrow_mut() = Some(table.clone());
        self.server.borrow_mut().set_user_functions(table.clone());
        if let Some(skin) = self.skin.borrow().primary() {
            skin.host().set_external_functions(table)?;
        }
        self.bind_sheets();
        Ok(())
    }

    /// Stores the macro security level the person chose in the page, per user (dc-15dk).
    fn store_macro_policy(&self, now: calc_macro_security::MacroPolicy) {
        let previous = self.macro_policy.replace(now);
        if previous.level() != now.level() {
            let projection = self.addins.borrow().projection_handle();
            let allowed = now.level() == calc_macro_security::MacroSecurity::Unguarded;
            if let Err(why) = projection.set_registered_com_addins(allowed) {
                eprintln!("dna-calc-desktop: cannot change COM add-in admission: {why}");
            }
        }
        if let Err(why) = persist_macro_policy(&self.settings, previous, now) {
            eprintln!("dna-calc-desktop: the macro security level is not stored: {why}");
        }
    }

    /// A newly opened workbook has new sheet identities, and a renamed or added sheet a new name:
    /// the native host names them.
    fn rebind_after_open(&self) {
        let id = self.server.borrow().workbook_id();
        let names: Vec<(calc_value::SheetId, String)> = self
            .server
            .borrow()
            .book()
            .host()
            .sheets()
            .iter()
            .map(|sheet| {
                (
                    sheet.id(),
                    sheet.name().text().to_string_lossy().to_string(),
                )
            })
            .collect();
        let renamed = *self.sheets_bound.borrow() != names;
        let replaced = self.book.replace(id) != id;
        if replaced {
            // A new workbook session joins the runtime before the COM scope re-binds, so both hold the one id
            // the runtime issues for it (dc-7gz86).
            calc_host::automation::HostRuntime::thread_default().adopt(self.server.borrow().book().shared_session());
        }
        if replaced || renamed {
            *self.sheets_bound.borrow_mut() = names;
            self.bind_sheets();
        }
    }

    fn bind_sheets(&self) {
        self.automation
            .borrow()
            .context_changed(&self.server.borrow().book().session());
    }

    /// The fetches that finished: each resumes its waiting cell.
    fn fetched(&self) {
        let completed = self.fetch.take();
        if self.skin.borrow().has_primary() {
            let packets = {
                let carrier = self.skin.borrow();
                if let Some(skin) = carrier.primary() {
                    skin.host()
                        .with_session(calc_skin::SelectionCause::Open, |session| {
                            for (request, kind, reply) in completed {
                                let token = session
                                    .host()
                                    .pending_async()
                                    .into_iter()
                                    .find(|token| token.request == request);
                                if let Some(token) = token {
                                    session.complete_async(&token, reply.into_value(kind));
                                }
                            }
                        });
                    skin.drain_packets()
                } else {
                    Vec::new()
                }
            };
            self.post_skin_packets(0, packets);
            return;
        }
        for (request, kind, reply) in completed {
            self.server
                .borrow_mut()
                .complete_fetch(request, reply.into_value(kind));
        }
        self.flush_events();
    }

    /// Native returns, RTD, calculation and the window's size, once per tick.
    fn start_com_addins_when_workbook_ready(&self) {
        if self.opening.borrow().is_some() || !self.start_com_addins.replace(false) {
            return;
        }
        self.ribbon_busy.set(true);
        let projection = self.addins.borrow().projection_handle();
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
    }

    fn tick_server(&self) {
        self.update_ribbon(None);
        if let Some(web) = &self.web {
            web.sync_parent();
        }
        if let Ok(addins) = self.addins.try_borrow() {
            if let Some(skin) = self.skin.borrow().primary() {
                let async_returns = addins.take_async_returns();
                let evaluating = skin.host().has_pending_calculation();
                let rtd_inputs = addins.poll_rtd(evaluating).unwrap_or_default();
                if !async_returns.is_empty() || !rtd_inputs.is_empty() {
                    skin.host()
                        .with_session(calc_skin::SelectionCause::Open, |session| {
                            for returned in async_returns {
                                let token = session
                                    .host()
                                    .pending_async()
                                    .into_iter()
                                    .find(|token| token.request == returned.request);
                                if let Some(token) = token {
                                    let value = returned.value.unwrap_or_else(|_| {
                                        calc_value::CalcValue::error(
                                            calc_value::WorksheetErrorCode::Value,
                                        )
                                    });
                                    session.complete_async(&token, value);
                                }
                            }
                            for input in rtd_inputs {
                                session.update_rtd(
                                    input.topic,
                                    input.lease,
                                    input.sequence,
                                    input.value,
                                );
                            }
                        });
                    self.post_skin_packets(0, skin.drain_packets());
                }
            } else {
                for returned in addins.take_async_returns() {
                    let mut server = self.server.borrow_mut();
                    let token = server
                        .pending_async()
                        .into_iter()
                        .find(|token| token.request == returned.request);
                    if let Some(token) = token {
                        let value = returned.value.unwrap_or_else(|_| {
                            calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Value)
                        });
                        server.complete_async(&token, value);
                    }
                }
                let evaluating = self.server.borrow().has_pending_calculation();
                for input in addins.poll_rtd(evaluating).unwrap_or_default() {
                    self.server.borrow_mut().update_rtd(
                        input.topic,
                        input.lease,
                        input.sequence,
                        input.value,
                    );
                }
            }
        }
        let started = Instant::now();
        while self.server.borrow().has_pending_calculation()
            && started.elapsed() < Duration::from_millis(6)
        {
            self.server.borrow_mut().advance_calculation();
        }
        self.flush_events();
        self.tick_extras();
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
        web.add_script(include_str!("../../dna-calc-preview/web/desktop-bridge.js"))?;
        web.add_script(include_str!("ribbon.js"))?;
        if let Some(folder) = &o.save_dir {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            web.save_downloads_to(folder)?;
        }
        Some(web)
    };

    // The native worker: the portable server, with the desktop's fetch route and add-ins. It reads
    // the day from the machine's clock, as the browser worker reads it from the browser's.
    dna_calc_worker::workbook::set_native_clock(calc_platform_desktop::local_serial_clock);
    let settings = calc_platform_desktop::macro_security::default_folder();
    let macro_policy =
        calc_platform_desktop::macro_security::policy(&settings, o.trust_macros, o.macros);
    let mut server = Server::new();
    server.set_macro_policy(macro_policy);
    server.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
    let fetch = Rc::new(ThreadedFetch::new());
    server.set_fetch_route(fetch.clone());
    server.set_import_route(Rc::new(LocalFiles));
    // The add-in set always exists: the page loads add-ins into it whenever the person asks.
    let mut functions = None;
    let automation;
    let automation_observer;
    let server = Rc::new(RefCell::new(server));
    let (addins, rtd) = {
        let sheets: Vec<(calc_value::SheetId, String)> = server
            .borrow()
            .book()
            .host()
            .sheets()
            .iter()
            .map(|sheet| {
                (
                    sheet.id(),
                    sheet.name().text().to_string_lossy().to_string(),
                )
            })
            .collect();
        let sheet_refs: Vec<_> = sheets
            .iter()
            .map(|(id, name)| (*id, name.as_str()))
            .collect();
        let mut set = AddinHost::new(
            &shell,
            &Document {
                workbook: WORKBOOK,
                active_sheet: None,
                sheets: &sheet_refs,
            },
        )?;
        (automation, automation_observer) = bind_automation(
            &set,
            &server,
            &calc_host::automation::HostRuntime::thread_default(),
        )?;
        // The add-ins below load before Classic's workbook opens.
        calc_host::automation::HostRuntime::thread_default()
            .set_regional_options(&crate::carrier::regional_options());
        set.projection_handle().set_registered_com_addins(
            macro_policy.level() == calc_macro_security::MacroSecurity::Unguarded,
        )?;
        for xll in &o.xlls {
            for note in crate::load_addin(&mut set, xll)? {
                eprintln!("dna-calc-desktop: {}: {note}", xll.display());
            }
        }
        set.enable_async_continuations()?;
        let rtd: Rc<dyn calc_host::RtdConnector> = set.enable_rtd()?;
        server.borrow_mut().set_rtd_connector(rtd.clone());
        if !o.xlls.is_empty() {
            let table = set.callables()?;
            server.borrow_mut().set_user_functions(table.clone());
            functions = Some(table);
        }
        (set, rtd)
    };
    // Declared after the shell so that it drops first: the add-ins close while their windows exist.
    let app = Rc::new_cyclic(|this| App {
        this: this.clone(),
        automation_server: RefCell::default(),
        publish_automation: Cell::new(o.automation),
        start_com_addins: Cell::new(true),
        ribbon_busy: Cell::new(false),
        ribbon_revision: Cell::new(None),
        ribbon_view: RefCell::default(),
        ribbon_error: RefCell::default(),
        startup_error: RefCell::default(),
        book: Cell::new(server.borrow().workbook_id()),
        server: server.clone(),
        automation: RefCell::new(automation),
        automation_observer: RefCell::new(automation_observer),
        classic_workbook: Cell::new(None),
        classic_seen: RefCell::new(None),
        web,
        journal,
        addins: RefCell::new(addins),
        addin_notes: RefCell::new(Vec::new()),
        loading: Cell::new(false),
        sheets_bound: RefCell::new(Vec::new()),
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
        extras: RefCell::new(Default::default()),
        skin: RefCell::new(SkinCarrier::new()),
        skin_tick: Cell::new(Instant::now()),
        rtd,
        opening: RefCell::new(opening),
        macro_policy: Cell::new(macro_policy),
        settings,
        debug_vba: o.debug_vba,
        vba_debugging: RefCell::new(None),
        vba_debug_tried: Cell::new(None),
    });
    if let Some(web) = &app.web {
        let weak = Rc::downgrade(&app);
        web.on_download_completed(move |proposed| {
            let app = weak.upgrade()?;
            let server = app.server.try_borrow().ok()?;
            let expected = server.book().save_name();
            if calc_platform_desktop::proposed_name(proposed)?.to_string_lossy() != expected {
                return None;
            }
            let workbook = server.workbook_id();
            let weak = Rc::downgrade(&app);
            Some(Rc::new(move |path: &std::path::Path| {
                if let Some(app) = weak.upgrade() {
                    let saved = if let Ok(mut server) = app.server.try_borrow_mut() {
                        if server.workbook_id() == workbook && server.book().save_name() == expected
                        {
                            server.set_file_location(path.to_string_lossy().into_owned());
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if saved {
                        app.publish_workbook();
                    }
                }
            }) as Rc<dyn Fn(&std::path::Path)>)
        })?;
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
        app.server
            .borrow_mut()
            .set_workbook_event_observer(Some(app.automation_observer.borrow().clone()));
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
    /// Native-only: creates the native projection and server used by the page.
    #[test]
    fn object_model_follows_the_page_session_selection_identity_and_references() {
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
        let server = Rc::new(RefCell::new(dna_calc_worker::server::Server::new()));
        let runtime = calc_host::automation::HostRuntime::thread_default();
        let (model, _observer) = super::bind_automation(&addins, &server, &runtime).unwrap();
        let issued = model.workbook_identity().unwrap();
        assert!(
            std::rc::Rc::ptr_eq(
                &runtime.session_of(issued).expect("the runtime holds the page's session"),
                &server.borrow().book().shared_session()
            ),
            "the COM scope's workbook id is the one the runtime issued for the page's session"
        );
        let get = |object: &calc_object_model::ObjectRef, name: &str, args| {
            model
                .invoke(
                    object,
                    &Call {
                        interface: object.interface,
                        member: Descriptor::get()
                            .member(object.interface, name, InvokeKind::Get)
                            .unwrap(),
                        args,
                        lcid: 0,
                    },
                )
                .unwrap()
        };
        let object = |value| {
            if let AutoValue::Object(object) = value {
                object
            } else {
                panic!("object");
            }
        };
        let app = model.application();
        let sheet = server.borrow().book().host().sheets()[0].id();
        server
            .borrow_mut()
            .book_mut()
            .saved_as("Named.xlsx".into(), calc_host::SpreadsheetFormat::Xlsx);
        server
            .borrow_mut()
            .set_file_location(r"C:\Models\Named.xlsx".into());
        let book = object(get(&app, "ActiveWorkbook", vec![]));
        assert_eq!(
            get(&book, "FullName", vec![]).as_text().as_deref(),
            Some(r"C:\Models\Named.xlsx")
        );
        let at = calc_value::CellKey::new(sheet, 1, 1).unwrap();
        assert!(
            server
                .borrow_mut()
                .book_mut()
                .dispatch(calc_host::SkinIntent::EnterCell {
                    at,
                    text: "7".into()
                })
                .accepted()
        );
        let range = object(get(&app, "Range", vec![AutoValue::text("A1")]));
        assert!(matches!(get(&range, "Value2", vec![]), AutoValue::R8(7.)));
        assert!(
            server
                .borrow_mut()
                .book_mut()
                .dispatch(calc_host::SkinIntent::EditAxis(
                    calc_host::AxisEdit::new(
                        sheet,
                        calc_host::Axis::Rows,
                        calc_host::AxisChange::Insert,
                        1,
                        1
                    )
                    .unwrap()
                ))
                .accepted()
        );
        assert_eq!(
            get(&range, "Address", vec![]).as_text().as_deref(),
            Some("$A$2")
        );
        assert!(
            server
                .borrow_mut()
                .book_mut()
                .dispatch(calc_host::SkinIntent::Command(
                    calc_host::WorkbookCommand::Sheet {
                        sheet: None,
                        change: calc_host::SheetChange::Add {
                            name: "Other".into()
                        }
                    }
                ))
                .accepted()
        );
        let other = server
            .borrow()
            .book()
            .host()
            .sheets()
            .iter()
            .find(|s| s.name().text().to_string_lossy() == "Other")
            .unwrap()
            .id();
        let active = calc_value::CellKey::new(other, 3, 2).unwrap();
        assert!(
            server
                .borrow_mut()
                .book_mut()
                .dispatch(calc_host::SkinIntent::Select(calc_host::Selection {
                    active: Some(active),
                    areas: vec![calc_value::GridArea::cell(active)]
                }))
                .accepted()
        );
        let active_sheet = object(get(&app, "ActiveSheet", vec![]));
        assert_eq!(
            get(&active_sheet, "Name", vec![]).as_text().as_deref(),
            Some("Other")
        );
        assert!(
            server
                .borrow_mut()
                .execute_current(dna_calc_worker::wire::Request::New, None)
                .reply
                .is_ok()
        );
        let member = Descriptor::get()
            .member(range.interface, "Address", InvokeKind::Get)
            .unwrap();
        assert!(
            model
                .invoke(
                    &range,
                    &Call {
                        interface: range.interface,
                        member,
                        args: vec![],
                        lcid: 0
                    }
                )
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

    /// Native-only: the page's first request for an empty workbook (New, or the stored default
    /// template) becomes the Open of the file named on the command line, in the page's own command
    /// envelope; the server answers it as an open, and no other request is touched.
    #[test]
    fn the_pages_startup_request_opens_the_named_file() {
        use dna_calc_worker::wire::{FromServer, Request, ToServer};
        let bytes = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_gf0/cut-base.xlsx");
        let folder = std::env::temp_dir().join(format!("dnacalc-open-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("named.xlsx");
        std::fs::write(&file, bytes).unwrap();
        let opening = read_open_file(&file).unwrap();
        assert_eq!(
            (opening.name.as_str(), opening.bytes.len()),
            ("named.xlsx", bytes.len())
        );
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
        let mut server = Server::new();
        let blank = server.workbook_id();
        let page = |server: &Server, request: Request| {
            wire::encode(&ToServer {
                id: 1,
                request: server.envelope(request),
            })
        };
        let mut request = PageMessage::decode(&page(&server, Request::New), None).unwrap();
        assert!(matches!(
            request.desktop_command(true),
            Some(DesktopCommand::OpenStartupFile)
        ));
        request.open_selected(opening.name.clone(), opening.bytes.clone());
        let (reply, _) = message::answer(&mut server, Ok(request));
        let reply: FromServer = wire::decode(&reply).unwrap();
        match reply {
            FromServer::Reply {
                reply: wire::Reply::Done {
                    outcome, opened, ..
                },
                ..
            } => {
                assert_eq!(outcome.error, None);
                assert!(opened.is_some(), "an open, not a new workbook");
            }
            other => panic!("not an open: {other:?}"),
        }
        assert_ne!(
            server.workbook_id(),
            blank,
            "the file replaced the blank workbook"
        );
        let reference = {
            let mut other = Server::new();
            let answer = other.execute_current(
                Request::Open {
                    name: "x.xlsx".into(),
                },
                Some(bytes.to_vec()),
            );
            assert!(answer.reply.is_ok());
            other.book().host().sheets().len()
        };
        assert_eq!(server.book().host().sheets().len(), reference);
    }
}
