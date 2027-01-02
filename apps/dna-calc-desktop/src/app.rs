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
mod dialog_wait;
mod files;
mod macro_tools;
mod manage_addins;
mod update;
mod window;
mod windows;
mod workshop;
#[cfg(windows)]
mod classic_com;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod native_panes;
#[cfg(windows)]
mod sheet_controls;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod title_bar;
#[cfg(not(windows))]
#[path = "app/no_com.rs"]
mod com;
mod characters;
#[cfg(target_os = "linux")]
mod host_desktop;
#[cfg(target_os = "linux")]
pub(crate) use host_desktop::describe as describe_desktop;

use crate::carrier::{CHANNEL_MARK, channel_of, is_skin_handshake};
use com::Com;
use crate::fetch::ThreadedFetch;
use crate::file_import::LocalFiles;
use calc_addin_host::{AddinHost, Document};
use calc_platform_desktop::{
    Shell, ThreadMessage, TimerWatch, run_message_loop, split_message, start_time::note,
};
use window::Window;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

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
    /// Add-ins of any kind to load for this run, as the Add-ins window loads them.
    addins: Vec<PathBuf>,
    /// `--windows-compatibility`: for the add-ins above and the macros of every workbook of this run.
    windows_compatibility: bool,
    debug_port: Option<u16>,
    size: (i32, i32),
    /// Write the WebView2 and WebGPU measurement here and exit.
    probe: Option<PathBuf>,
    /// Extra Chromium switches, for measuring a flag.
    webview_args: String,
    hidden: bool,
    /// Save here without a dialog, workbooks too: for the smoke suite, where nobody answers. An open dialog holds the
    /// program's tick, so nothing would calculate behind it for the rest of the run.
    save_dir: Option<PathBuf>,
    /// Answer the page's print requests without the native print dialog, which blocks the page
    /// until a person closes it (a headless browser's `print()` also returns at once).
    no_print_ui: bool,
    /// Show every workbook in the one window, as the page in a browser does, for tests that drive that window.
    one_window: bool,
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
    /// `--debugging`, or `DNACALC_DEBUGGING=1` as Excel-DNA's entry for Visual Studio has it, because a DNA Calc from
    /// before the option ignores that and refuses the other: a debugger started the program and may end it at any moment, which is no crash. Nothing is offered for
    /// recovery, now or at the next start, and the program doesn't update itself.
    debugging: bool,
    /// `--edit-macros`: the shown workbook's macros are in a folder that a code editor opens, and
    /// its edits come into the workbook.
    edit_macros: bool,
    /// `--editor`: the program that opens macros in this run, whatever the person chose in the Workshop.
    editor: Option<PathBuf>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        url: None,
        assets: None,
        deployment: None,
        xlls: Vec::new(),
        addins: Vec::new(),
        windows_compatibility: false,
        debug_port: None,
        size: SIZE,
        probe: None,
        webview_args: String::new(),
        hidden: false,
        save_dir: None,
        no_print_ui: false,
        one_window: false,
        open: None,
        automation: false,
        embedding: false,
        headless: false,
        trust_macros: false,
        macros: None,
        debug_vba: false,
        debugging: std::env::var_os("DNACALC_DEBUGGING").is_some_and(|value| value == "1"),
        edit_macros: false,
        editor: None,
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
            "--addin" => o.addins.push(PathBuf::from(value()?)),
            "--windows-compatibility" if cfg!(windows) => {
                return Err("--windows-compatibility is for DNA Calc on other systems: on Windows everything runs as it was built".into());
            }
            "--windows-compatibility" => o.windows_compatibility = true,
            "--debug-port" => {
                o.debug_port = Some(value()?.parse().map_err(|_| "--debug-port needs a port")?)
            }
            "--probe" => o.probe = Some(PathBuf::from(value()?)),
            "--webview-args" => o.webview_args = value()?,
            "--hidden" => o.hidden = true,
            "--no-print-ui" => o.no_print_ui = true,
            "--one-window" => o.one_window = true,
            "--save-dir" => o.save_dir = Some(PathBuf::from(value()?)),
            "--open" => o.open = Some(PathBuf::from(value()?)),
            "--trust-macros" => o.trust_macros = true,
            "--debug-vba" => o.debug_vba = true,
            "--debugging" => o.debugging = true,
            "--edit-macros" => o.edit_macros = true,
            "--editor" => {
                let program = PathBuf::from(value()?);
                if !program.is_absolute() || !program.is_file() {
                    return Err(format!("--editor needs the full path of a program, not {}", program.display()));
                }
                o.editor = Some(program);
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
/// The inside of a new window, where nothing says another size.
const SIZE: (i32, i32) = (1280, 900);
const TICK_MS: u32 = 8;
const TICK_ID: usize = 0x444e41;

/// The host of the page's address (`calc_platform_desktop::page_url`).
const HOST: &str = "dnacalc.app";

/// The workbook name the add-ins see.
const WORKBOOK: &str = "Book1";

/// A workbook that no page shows yet, and the file it is from.
struct StartupWorkbook {
    session: calc_host::HostSession,
    file: Option<calc_platform_desktop::origin::OpenedFile>,
}

struct App {
    /// What COM clients and COM add-ins have of the program: on Windows only.
    com: Com,
    startup_error: RefCell<Option<String>>,
    /// The workbook the program holds until Classic's page connects: the one a COM client of a
    /// headless start (`-Embedding` with no page) works on. It leaves the runtime when Classic's
    /// workbook opens.
    provisional: RefCell<Option<calc_skin_host::SkinHost>>,
    /// The open windows, in opening order. There is always one.
    windows: RefCell<Vec<Rc<Window>>>,
    /// The window the person works in.
    active: RefCell<Rc<Window>>,
    /// Where each open workbook has a window of its own; else the one window shows the active workbook.
    own_windows: Option<windows::Windows>,
    /// What the program was started with, for its further windows.
    options: Rc<Options>,
    /// The windows whose pages the program is answering, the latest last ([`App::window`]).
    serving: RefCell<Vec<Rc<Window>>>,
    /// The native add-in set: what `--xll` loaded at start and what the person loads in the Add-ins window. It
    /// always exists. It is borrowed while an add-in loads or ends, which can come back here through its messages.
    addins: RefCell<AddinHost>,
    /// The list the Add-ins window shows, and the VBA add-ins: hidden workbooks of the program's runtime.
    addin_list: crate::addins::Addins,
    fetch: Rc<ThreadedFetch>,
    quit: Cell<bool>,
    /// The workbook's revision when live-data topics that no formula reads were last let go.
    topics_kept_at: Cell<Option<calc_host::AuthoredRevision>>,
    /// A hidden COM start whose page has not connected by then shows its window rather than keep
    /// the client waiting for a server that is never published.
    show_by: Cell<Option<Instant>>,
    /// The add-ins' functions, bound to each workbook Classic's page opens (a page's load opens a new one).
    functions: RefCell<Option<calc_host::CallableTable>>,
    rtd: Rc<dyn calc_host::RtdConnector>,
    /// The file named on the command line, given to the first worker the page starts.
    opening: RefCell<Option<calc_platform_desktop::origin::OpenedFile>>,
    /// The first page's workbook, read while the page was still loading.
    prepared: RefCell<Option<Result<StartupWorkbook, String>>>,
    /// The default macro security, or the level the program was started with (dc-15dk), and the
    /// per-user folder the person's choice is stored in (never a level the flag or the variable pins).
    macro_policy: Cell<calc_macro_security::MacroPolicy>,
    /// Whether macros may read and change macro code, as it is stored.
    macro_code_access: Cell<bool>,
    settings: PathBuf,
    /// What the person chose for single workbooks.
    chosen_workbooks: Rc<crate::workbooks::ChosenWorkbooks>,
    /// `--debug-vba`, or the page's command: debug the project of each workbook whose macros the person enabled.
    debug_vba: Cell<bool>,
    /// Classic's workbook under the VBA debugger (dc-21icn), and the workbook last tried, so a
    /// refusal is reported once.
    vba_debugging: RefCell<Option<crate::vba_debug::VbaDebugging>>,
    vba_debug_tried: Cell<Option<calc_skin::WorkbookId>>,
    calc_ide_start: macro_tools::CalcIdeStart,
    /// The add-ins of the command line that did not load, until the page has said so.
    not_loaded: RefCell<Vec<PathBuf>>,
    /// What opens once the person has chosen an editor in the Workshop.
    waiting: RefCell<Option<workshop::Waiting>>,
    /// The page's messages that arrived while VBA was stopped and wait for the stopped call to return,
    /// in order, and whether they are being delivered now.
    break_held: RefCell<VecDeque<(Rc<Window>, String)>>,
    replaying: Cell<bool>,
    /// Newer versions of the program (update.rs).
    updates: Rc<update::Updates>,
    /// What the pages and the workbooks' forms tell each other, and the window that shows each open form.
    forms: RefCell<Option<Rc<calc_vba::calcforms::MessageLink>>>,
    form_homes: RefCell<std::collections::BTreeMap<u64, std::rc::Weak<Window>>>,
    /// The other windows wait while one of these forms is open, which a macro waits for.
    modal_forms: RefCell<std::collections::BTreeMap<u64, windows::Asking>>,
    /// What Finder and the menu bar asked for and the page has not been told yet.
    #[cfg(target_os = "macos")]
    asked: RefCell<VecDeque<calc_platform_desktop::Asked>>,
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

/// The file that `--open` names or the person chose: its file name and bytes. On a Mac the name has its accents whole.
fn read_open_file(
    path: &std::path::Path,
) -> Result<calc_platform_desktop::origin::OpenedFile, String> {
    let whole = calc_host_vba::macro_files::whole_name(path.to_owned());
    calc_platform_desktop::origin::open_file(&whole).map_err(|e| format!("{}: {e}", path.display()))
}

/// What runs while VBA is stopped in the debugger: the window's messages. Stopped inside a
/// calculation, external COM calls are turned down meanwhile (RPC_E_CALL_REJECTED), as Excel
/// rejects them there (dba1's VBE answers D1 a; dc-kimh9); stopped in a macro or event run they
/// are served, as in Excel.
fn vba_pump(window: std::rc::Weak<Window>) -> Box<dyn FnMut(crate::vba_debug::Stopped)> {
    let mut told = false;
    Box::new(move |stopped| {
        if let Some(window) = window.upgrade() {
            window.show_macro_stop(true);
        }
        let refusing = com::refuse_calls(stopped, &mut told);
        calc_platform_desktop::pump_window_messages();
        drop(refusing);
    })
}

thread_local! {
    /// Whether a macro's `Application.Wait` holds this thread and the pump below dispatches its messages.
    static HOLDING: Cell<bool> = const { Cell::new(false) };
    /// Whether the page told of Escape while the pump dispatched its messages.
    static ESCAPED: Cell<bool> = const { Cell::new(false) };
    /// Whether an add-in's message box or dialog box waits for the person, while the add-in's macro has the workbook.
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

/// The window's messages while `Application.Wait` holds the thread, as in an add-in's `Auto_Open` (dc-hgdyh). A macro
/// of the page's own workbook is parked instead, and the page goes on meanwhile. Escape stops the wait, as it
/// interrupts a macro in Excel, and so does closing the window.
fn wait_pump(closed: impl Fn() -> bool) -> bool {
    let held = HOLDING.replace(true);
    let escaped = calc_platform_desktop::pump_window_messages();
    HOLDING.set(held);
    // With WebView2 the keys go to the browser's process, and only the page sees them.
    ESCAPED.take() || escaped || closed()
}

/// An add-in's message box. The program takes no other work until the person answers it, as the add-in's macro has the
/// workbook. `buttons` is `MsgBox`'s number, and so is the answer.
fn ask_for_addin(frame: *mut std::ffi::c_void, text: &str, title: &str, buttons: i32) -> Option<i32> {
    use calc_platform_desktop::dialogs::{self, Buttons, Pressed};
    let (choices, ok) = match buttons & 7 {
        0 => (Buttons::Ok, 1),
        1 => (Buttons::OkCancel, 1),
        3 => (Buttons::YesNoCancel, 1),
        4 => (Buttons::YesNo, 1),
        // Retry and Cancel. The box says OK for Retry.
        5 => (Buttons::OkCancel, 4),
        _ => return None,
    };
    let stop = buttons & 0x70 == 0x10;
    let (held, asked) = (HOLDING.replace(true), ASKING.replace(true));
    let pressed = dialogs::message(frame, title, text, choices, stop);
    HOLDING.set(held);
    ASKING.set(asked);
    Some(match pressed {
        Pressed::Ok => ok,
        Pressed::Cancel => 2,
        Pressed::Yes => 6,
        Pressed::No => 7,
    })
}

impl App {
    fn post(&self, text: &str, bytes: Option<&[u8]>) {
        self.post_to(0, text, bytes);
    }

    /// Posts one message. Its bytes go inside the string (`text U+0001 base64`), so the page gets every message in the
    /// order it was posted. A WebView2 shared buffer would not do: it can arrive after a string posted later.
    fn post_to(&self, channel: u32, text: &str, bytes: Option<&[u8]>) {
        let channel_text;
        let text = if channel == 0 {
            text
        } else {
            channel_text = format!("@{channel}{CHANNEL_MARK}{text}");
            &channel_text
        };
        let window = self.window();
        let Some(web) = &window.web else {
            return;
        };
        if let Err(why) = web.post(text, bytes) {
            eprintln!("dna-calc-desktop: {why}");
        }
    }

    /// Reads the workbook that the first page is going to ask for: the file the program was started with, or an empty
    /// one. No page, runtime or macro has it yet.
    fn prepare_startup_workbook(&self) {
        let window = self.window();
        let first = self.provisional.borrow().is_some() && window.given.borrow().is_none();
        let connected = window.skin.try_borrow().map_or(true, |skin| skin.has_primary());
        if first && !connected && self.prepared.borrow().is_none() {
            let workbook = self.read_startup_workbook();
            note("workbook read");
            *self.prepared.borrow_mut() = Some(workbook);
        }
    }

    fn read_startup_workbook(&self) -> Result<StartupWorkbook, String> {
        let file = self.opening.borrow_mut().take();
        let options = crate::carrier::regional_options();
        let session = match &file {
            Some(file) => {
                let mut session = calc_host::HostSession::open_named(
                    std::sync::Arc::new(calc_host::MemorySource::new(file.bytes.clone())),
                    &calc_host::OpenPolicy::default(),
                    options,
                    &file.name,
                )
                .map_err(|error| format!("open startup workbook: {error:?}"))?;
                session.set_file_location(file.path.to_string_lossy().into_owned());
                session
            }
            None => calc_host::HostSession::open(
                std::sync::Arc::new(calc_host::MemorySource::new(calc_host::blank_package())),
                &calc_host::OpenPolicy::default(),
                options,
            )
            .map_err(|error| format!("open blank workbook: {error:?}"))?,
        };
        Ok(StartupWorkbook { session, file })
    }

    fn open_skin_primary(&self) -> Result<calc_skin_host::WireSession, String> {
        let prepared = self.prepared.borrow_mut().take();
        let StartupWorkbook { mut session, file } = prepared.unwrap_or_else(|| self.read_startup_workbook())?;
        let origin = file.as_ref().map(|file| file.origin).unwrap_or_default();
        // The file's own level is known when `start_file_macros` has it. Until then its formulas reach nothing.
        let level = match &file {
            Some(_) => calc_macro_security::MacroSecurity::Off,
            None => self.macro_policy.get().level(),
        };
        let read = file.map(|file| {
            self.window().opened.replace(Some((file.name, file.bytes.clone())));
            file.bytes
        });
        session.set_calculation_budget(calc_host::WorkBudget::evaluations(64));
        session.set_fetch_route(self.fetch.clone());
        session.set_import_route(Rc::new(LocalFiles));
        if let Ok(addins) = self.addins.try_borrow() {
            session.set_async_source(crate::addins::async_source(Rc::downgrade(&addins.native_handle())));
        }
        session.set_formula_policy(calc_host::FormulaPolicy::for_workbook_level(level));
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
        self.window().workbook.set(Some(workbook));
        // Read the machine clock at open and at each requested calculation.
        let wire = calc_skin_host::WireSession::from_host(host);
        wire.host().set_wall_clock(calc_platform_desktop::local_serial_clock);
        wire.host().set_function_info_reader(calc_addin_host::function_info_beside);
        wire.host().set_number_shortcuts(crate::carrier::computer_shortcuts());
        // Before the functions, whose cells may read live data. Each workbook that opens later gets it too.
        wire.host().set_rtd_connector(crate::office::beside(&self.addin_list.office.borrow(), self.rtd.clone()));
        if let Some(functions) = self.functions.borrow().clone() {
            wire.host().set_external_functions(functions)?;
        }
        match &self.own_windows {
            Some(windows) => wire.host().keep_to_own_window(&windows.desk),
            None => wire.host().follow_active_workbook(),
        }
        wire.host().offer_addins(self.addin_list.desk.clone());
        wire.host().remember_choices(self.chosen_workbooks.clone(), read.as_deref());
        wire.host().start_file_macros(calc_skin_host::MacroCarrier::Desktop, self.macro_policy.get(), origin)
            .map_err(|why| format!("Classic macro policy: {why:?}"))?;
        Ok(wire)
    }

    /// A frame's tile fragments must reach the page before the frame that names them ("Worksheet window is incomplete"
    /// otherwise), which [`Self::post_to`]'s order gives.
    fn post_skin_packets(&self, channel: u32, packets: Vec<(String, Option<Vec<u8>>)>) {
        for (control, bytes) in packets {
            self.post_to(channel, &control, bytes.as_deref());
        }
    }

    /// What Classic's workbook has published since: its frames and tiles, for the page.
    pub(super) fn post_primary_packets(&self) {
        let window = self.window();
        let packets = match window.skin.try_borrow() {
            Ok(carrier) => carrier.primary().map(|skin| skin.drain_packets()).unwrap_or_default(),
            Err(_) => return,
        };
        self.post_skin_packets(0, packets);
    }

    /// The page went to another of the open workbooks, by View, Switch Windows or because a macro, an add-in or a COM
    /// client activated it: the program's own parts go along. One that a macro made gets the program's routes to
    /// web pages and files, as each workbook opened in the page has them.
    fn follow_shown_workbook(&self) {
        let Some(held) = self.window().workbook.get() else { return };
        let Some(shown) = self.with_shown_host(|host| host.shown_workbook()).flatten() else { return };
        if shown == held {
            return;
        }
        if let Some(session) = calc_host::automation::HostRuntime::thread_default().session_of(shown) {
            // Once the workbook is free.
            let Ok(mut session) = session.try_borrow_mut() else { return };
            session.set_fetch_route(self.fetch.clone());
            session.set_import_route(Rc::new(LocalFiles));
            if let Ok(addins) = self.addins.try_borrow() {
                session.set_async_source(crate::addins::async_source(Rc::downgrade(&addins.native_handle())));
            }
        }
        self.window().workbook.set(Some(shown));
        self.switch_classic_automation();
    }

    /// Runs `call` on the workbook on show: Classic's when its page is connected, else the
    /// provisional workbook. `None` while it is busy.
    pub(super) fn with_shown_host<R>(&self, call: impl FnOnce(&calc_skin_host::SkinHost) -> R) -> Option<R> {
        let window = self.window();
        let carrier = window.skin.try_borrow().ok()?;
        if let Some(primary) = carrier.primary() {
            return Some(call(primary.host()));
        }
        drop(carrier);
        let provisional = self.provisional.try_borrow().ok()?;
        provisional.as_ref().map(call)
    }

    /// One message from the page.
    fn request(&self, message: &str) {
        if dialog_wait::takes(message) {
            return;
        }
        if message == "desktop:escape" {
            // Elsewhere the window saw the key itself.
            return ESCAPED.set(cfg!(windows) && HOLDING.get());
        }
        // Moving the window takes nothing from the workbook, so a macro that runs does not hold it back.
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        if let Some(asked) = message.strip_prefix("desktop:title-bar:") {
            return self.title_bar(asked);
        }
        if HOLDING.get() {
            // The waiting macro may hold the workbook: the page is answered when it has gone on.
            return self.break_held.borrow_mut().push_back((self.window(), message.to_owned()));
        }
        if self.in_vba_break() {
            return self.request_in_vba_break(message);
        }
        match message.strip_prefix(FORM_MARK) {
            Some(message) => self.form_message(message),
            // An add-in's dialog or a call to another program pumps this message while the window's workbook answers
            // an earlier one or calculates. The program's own commands see to that themselves.
            None if !message.starts_with("desktop:") && self.window().skin.try_borrow_mut().is_err() => {
                return self.break_held.borrow_mut().push_back((self.window(), message.to_owned()));
            }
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
            if input { self.form_input_came() } else { Ok(()) }
        });
        if let Err(why) = served {
            eprintln!("dna-calc-desktop: UserForm: {why}");
        }
    }

    /// The input goes to the workbook of the window it came from. When that one runs nothing that takes it, the macro
    /// that waits for the form is another workbook's.
    fn form_input_came(&self) -> Result<(), String> {
        let from = self.window();
        let others = self.open_windows().into_iter().filter(|window| !Rc::ptr_eq(window, &from));
        for window in std::iter::once(from.clone()).chain(others) {
            let _for = self.serving(&window);
            let taken = self.with_shown_host(|host| host.form_input_came()).transpose()?;
            if taken.is_some() {
                self.post_primary_packets();
            }
            if taken == Some(true) {
                break;
            }
        }
        Ok(())
    }

    /// The page's messages held while VBA was stopped or held the thread, once the stopped call returned, in order.
    fn deliver_held(&self) {
        if self.in_vba_break() || HOLDING.get() || self.replaying.replace(true) {
            return;
        }
        loop {
            // A window that is still busy would only hold its message again.
            if self.break_held.borrow().front().is_some_and(|(window, _)| window.skin.try_borrow_mut().is_err()) {
                break;
            }
            let next = self.break_held.borrow_mut().pop_front();
            let Some((window, message)) = next else { break };
            let _for = self.serving(&window);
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
            return self.break_held.borrow_mut().push_back((self.window(), message.to_owned()));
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
                    let _others = self.asking();
                    calc_platform_desktop::dialogs::message(
                        self.window().frame,
                        crate::vba_debug::BREAK_MODE_TITLE,
                        crate::vba_debug::BREAK_MODE,
                        calc_platform_desktop::dialogs::Buttons::Ok,
                        false,
                    );
                }
                self.post_to(channel, &refusal.reply, None);
            }
            None => self.break_held.borrow_mut().push_back((self.window(), message.to_owned())),
        }
    }

    /// After a call into Classic's workbook returned: the edits the IDE made go into the workbook's
    /// VBA project; another file opened in the page ends debugging (its agent goes); with
    /// `--debug-vba`, a workbook whose macros run starts it.
    fn sync_vba_debugging(&self) {
        let shown = self.window();
        let (Ok(mut debugging), Ok(carrier)) = (self.vba_debugging.try_borrow_mut(), shown.skin.try_borrow()) else {
            return;
        };
        let Some(window) = carrier.primary().map(|wire| wire.host()) else {
            // The page went: its workbook's debugging goes with it.
            *debugging = None;
            return;
        };
        if let Some(current) = debugging.as_ref() {
            match current.settle(window) {
                Ok(false) => {}
                Ok(true) => {
                    if let Ok(mut editing) = shown.macros.editing.try_borrow_mut()
                        && let Some(editing) = editing.as_mut()
                        && let Err(why) = editing.show(window)
                    {
                        eprintln!("dna-calc-desktop: the editor doesn't have the debugger's edit: {why}");
                    }
                }
                Err(why) => eprintln!("dna-calc-desktop: the IDE's edit is not in the workbook: {why}"),
            }
            if !current.debugs(window) {
                *debugging = None;
            }
        }
        let Some(workbook) = window.workbook_id() else {
            return;
        };
        if debugging.is_some()
            || !self.debug_vba.get()
            || !window.file_macros_enabled()
            || self.vba_debug_tried.replace(Some(workbook)) == Some(workbook)
        {
            return;
        }
        let files = shown.macros.editing.try_borrow().ok()
            .and_then(|editing| editing.as_ref().filter(|editing| editing.edits(window)).map(crate::macro_editing::MacroEditing::files))
            .unwrap_or_default();
        // Requests reach the agent on the 8 ms tick (`tick` calls `idle`), so the waker has
        // nothing to post.
        match crate::vba_debug::VbaDebugging::start(window, files, std::sync::Arc::new(|| {}), vba_pump(Rc::downgrade(&shown))) {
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

    /// The page of this window has its workbook. The first one takes over from the provisional workbook; `had` is the
    /// workbook that a page had before it loaded again.
    fn bind_window(&self, had: Option<u64>) {
        if self.provisional.borrow().is_some() {
            return self.bind_classic_automation();
        }
        let runtime = calc_host::automation::HostRuntime::thread_default();
        if let Some(had) = had.filter(|had| Some(*had) != self.window().workbook.get()) {
            runtime.detach_workbook(had);
        }
        if Rc::ptr_eq(&self.window(), &self.active.borrow()) {
            self.switch_classic_automation();
        }
    }

    /// Whether every window has closed.
    fn windows_gone(&self) -> bool {
        self.open_windows().iter().all(|window| calc_platform_desktop::client_size(window.frame).is_none())
    }

    fn request_to_server(&self, message: &str) {
        let (channel, message) = channel_of(message);
        let window = self.window();
        if channel != 0 {
            if is_skin_handshake(message) {
                if let Err(why) = window.skin.borrow_mut().open_extra(channel) {
                    eprintln!("dna-calc-desktop: {why}");
                }
                return;
            }
            if message == "bye" {
                window.skin.borrow_mut().close_extra(channel);
                return;
            }
            let (text, bytes) = split_message(message);
            match window.skin.borrow_mut().handle_message(channel, text, bytes) {
                Some(packets) => self.post_skin_packets(channel, packets),
                None => eprintln!("dna-calc-desktop: worker {channel} has no workbook; its message is dropped"),
            }
            return;
        }
        // A close acknowledgement can arrive during an add-in's nested message loop.
        if let Some(ticket) = message.strip_prefix("desktop:close-ready:") {
            if let Ok(ticket) = ticket.parse() && let Ok(mut carrier) = window.skin.try_borrow_mut() {
                carrier.close_ready(ticket);
            }
            return;
        }
        #[cfg(windows)]
        if let Some(places) = message.strip_prefix("desktop:sheet-controls:") {
            return self.com.sheet_controls.placed(window.shell.hwnd(), places);
        }
        // Classic's page asks the program to open or save its file (dc-7e5b6).
        if let Some(command) = message.strip_prefix("desktop:") {
            return self.desktop_command(command);
        }
        if is_skin_handshake(message) {
            note("the page connects");
            #[cfg(windows)]
            self.com.page_connects();
            // A page that loads again gets an empty workbook, and the one it had goes.
            let had = window.workbook.get();
            let given = window.given.take();
            if self.options.one_window && had.is_some() {
                // Each test begins with a page of its own: no workbook of the one before may stay open behind it.
                let runtime = calc_host::automation::HostRuntime::thread_default();
                for other in runtime.open_workbook_ids().into_iter().filter(|other| Some(*other) != had) {
                    runtime.detach_workbook(other);
                }
                // Nor what that one cut or copied.
                let _ = runtime.execute_app(calc_host::automation::Actor::User, calc_host::automation::AppCommand::ClearMark);
            }
            match given.map_or_else(|| self.open_skin_primary(), Ok) {
                Ok(wire) => {
                    note("workbook open");
                    window.skin.borrow_mut().set_primary(wire);
                    window.skin_tick.set(Instant::now());
                    self.bind_window(had);
                    if let Some((name, bytes)) = window.opened.take() {
                        self.post(&format!("desktop:opened:{name}"), Some(&bytes));
                    }
                    if window.journal_anew.take() {
                        self.begin_journal_anew();
                    }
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
            if let Some(path) = &self.options.probe {
                if let Err(why) = std::fs::write(path, json) {
                    eprintln!("dna-calc-desktop: cannot write the probe: {why}");
                }
            }
            self.quit.set(true);
            return;
        }
        let (text, bytes) = split_message(message);
        if !window.skin.borrow().has_primary() && calc_skin_host::is_skin_control(text) {
            if let Ok(wire) = self.open_skin_primary() {
                window.skin.borrow_mut().set_primary(wire);
                self.bind_window(None);
                window.skin_tick.set(Instant::now());
            }
        }
        if window.skin.borrow().has_primary() {
            if let Some(packets) = window.skin.borrow_mut().handle_message(0, text, bytes) {
                self.post_skin_packets(0, packets);
            }
            // The default alone: what the person chose for the open workbook is kept with that workbook.
            let policy = window.skin.borrow().primary().map(|wire| wire.host().macro_policy().for_any_file());
            if let Some(policy) = policy.filter(|policy| *policy != self.macro_policy.get()) {
                self.store_macro_policy(policy);
            }
            self.keep_macro_code_access();
            self.follow_shown_workbook();
            self.sync_classic_automation();
            return;
        }
        eprintln!("dna-calc-desktop: a message that is not Classic's is dropped: {:?}", text.chars().take(40).collect::<String>());
    }

    /// Stores the default macro security the person chose in the page, per user (dc-15dk).
    fn store_macro_policy(&self, now: calc_macro_security::MacroPolicy) {
        let previous = self.macro_policy.replace(now);
        if previous.level() != now.level() {
            self.admit_com_addins();
        }
        if let Err(why) = persist_macro_policy(&self.settings, previous, now) {
            eprintln!("dna-calc-desktop: the macro security level is not stored: {why}");
        }
    }

    /// Stores whether macros may read and change macro code, once the person changed it.
    fn keep_macro_code_access(&self) {
        let allowed = calc_host::automation::HostRuntime::thread_default().macro_code_access();
        if self.macro_code_access.replace(allowed) != allowed
            && let Err(why) = calc_platform_desktop::macro_security::save_code_access(&self.settings, allowed)
        {
            eprintln!("dna-calc-desktop: the choice about macro code is not stored: {why}");
        }
    }

    /// The fetches that finished: each resumes its waiting cell, in whichever workbook asked.
    fn fetched(&self) {
        let completed: Vec<_> =
            self.fetch.take().into_iter().map(|(request, kind, reply)| (request, reply.into_value(kind))).collect();
        if !completed.is_empty() {
            self.complete_async(&completed);
        }
    }

    /// Hands answers to the cells that wait for them. The numbers of the requests are the program's, so each finds the
    /// one workbook that asked.
    fn complete_async(&self, answers: &[(u64, calc_value::CalcValue)]) {
        for window in self.open_windows() {
            let _for = self.serving(&window);
            self.with_shown_host(|host| {
                host.with_session(calc_skin::SelectionCause::Open, |session| {
                    for (request, value) in answers {
                        let token = session.host().pending_async().into_iter().find(|token| token.request == *request);
                        if let Some(token) = token {
                            session.complete_async(&token, value.clone());
                        }
                    }
                })
            });
            self.post_primary_packets();
        }
    }

    fn tick(&self) {
        if ASKING.get() {
            return;
        }
        if self.show_by.get().is_some_and(|by| Instant::now() >= by) {
            self.show_by.set(None);
            if self.com.waits_for_page() {
                eprintln!(
                    "dna-calc-desktop: the page has not connected in a hidden COM start; showing the window"
                );
                calc_platform_desktop::show_window(self.window().shell.hwnd(), true);
            }
        }
        if let Ok(debugging) = self.vba_debugging.try_borrow()
            && let Some(debugging) = debugging.as_ref()
        {
            debugging.idle();
        }
        for window in self.open_windows() {
            window.show_macro_stop(false);
            #[cfg(any(target_os = "linux", target_os = "macos", windows))]
            window.tell_bar_active();
        }
        self.tick_server();
        self.sync_macro_editing();
        self.sync_vba_debugging();
        self.deliver_held();
        self.serve_macro_files();
        self.serve_addins();
        self.say_what_did_not_load();
        #[cfg(target_os = "macos")]
        self.do_what_was_asked();
    }

    /// Once the page is there, a line for the add-ins that the command line named and that did not load.
    fn say_what_did_not_load(&self) {
        if self.not_loaded.borrow().is_empty() || !self.window().skin.try_borrow().is_ok_and(|skin| skin.has_primary()) {
            return;
        }
        for path in self.not_loaded.take() {
            let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
            self.say_of_macros(&format!("{name} could not be loaded. The Add-ins window on the Developer tab says why."));
        }
    }

    /// Native returns, RTD, calculation and the windows' sizes, once per tick.
    fn tick_server(&self) {
        self.update_ribbon();
        // Windows can drop the message that says so.
        self.fetched();
        self.follow_registrations();
        self.take_in_from_addins();
        self.let_topics_go();
        // Classic's workbook calculates in the carrier's tick; the provisional one here.
        if let Ok(provisional) = self.provisional.try_borrow()
            && let Some(host) = provisional.as_ref()
        {
            let started = Instant::now();
            while host.has_pending_calculation() && started.elapsed() < Duration::from_millis(6) {
                host.advance();
            }
        }
        for window in self.open_windows() {
            let _for = self.serving(&window);
            self.tick_window(&window);
        }
        self.follow_shown_workbook();
    }

    /// The add-ins' asynchronous returns and RTD values go to the workbooks that wait for them.
    fn take_in_from_addins(&self) {
        let Ok(addins) = self.addins.try_borrow() else { return };
        let returned = addins.take_async_returns();
        let windows = self.open_windows();
        let evaluating = windows.iter().any(|window| {
            let _for = self.serving(window);
            self.with_shown_host(|host| host.has_pending_calculation()).unwrap_or(false)
        });
        let all_again = windows.iter().any(|window| {
            let _for = self.serving(window);
            self.with_shown_host(|host| host.calculates_everything()).unwrap_or(false)
        });
        let polled = if all_again { Ok(Vec::new()) } else { addins.poll_rtd(evaluating) };
        let rtd_inputs = polled.unwrap_or_else(|why| {
            eprintln!("RTD: {why}");
            Vec::new()
        });
        if !returned.is_empty() {
            let answers: Vec<_> = returned
                .into_iter()
                .map(|returned| {
                    let failed = |_| calc_value::CalcValue::error(calc_value::WorksheetErrorCode::Value);
                    (returned.request, returned.value.unwrap_or_else(failed))
                })
                .collect();
            self.complete_async(&answers);
        }
        if rtd_inputs.is_empty() {
            return;
        }
        for window in windows {
            let _for = self.serving(&window);
            self.with_shown_host(|host| {
                host.with_session(calc_skin::SelectionCause::Open, |session| {
                    // A workbook takes only the values of the topics it is connected to.
                    for input in &rtd_inputs {
                        session.update_rtd(input.topic.clone(), input.lease, input.sequence, input.value.clone());
                    }
                })
            });
            self.post_primary_packets();
        }
    }

    /// A server hears soon that the last cell with its topic was cleared, as in Excel. A topic's cells do not say which
    /// workbook they are in, so with more than one open it waits until the server's add-in goes.
    fn let_topics_go(&self) {
        let Ok(addins) = self.addins.try_borrow() else { return };
        let Some(rtd) = addins.rtd() else { return };
        if self.open_windows().len() != 1 || rtd.callers().is_empty() {
            return;
        }
        self.with_shown_host(|host| {
            host.with_session(calc_skin::SelectionCause::Open, |session| {
                let revision = Some(session.host().revision());
                if self.topics_kept_at.get() == revision || session.has_pending_calculation() || rtd.has_pending_inputs() {
                    return;
                }
                match crate::addins::release_unread(rtd, session) {
                    Ok(()) => self.topics_kept_at.set(revision),
                    Err(why) => eprintln!("dna-calc-desktop: live data: {why}"),
                }
            })
        });
    }

    /// One window's share of a tick: its size, its workbook's calculation and what its page gets.
    fn tick_window(&self, window: &Window) {
        if let Some(web) = &window.web {
            web.sync_parent();
        }
        if let Ok(office) = self.addin_list.office.try_borrow()
            && self.with_shown_host(|host| !host.busy() && crate::office::tend(&office, host)).unwrap_or(false)
        {
            self.post_primary_packets();
        }
        if let Ok(addins) = self.addins.try_borrow()
            && addins.native().hears_calculations()
            && let Some(ended) = self.with_shown_host(|host| host.take_calculation_endings())
        {
            addins.native().tell_calculations(ended.cancelled, ended.completed);
        }
        let elapsed = window.skin_tick.replace(Instant::now()).elapsed();
        // Posting can bring a message of the page in at once, so nothing is held then.
        let (packets, connected) = {
            let Ok(carrier) = window.skin.try_borrow() else { return };
            (carrier.tick(elapsed, Duration::from_millis(6)), carrier.primary().is_some())
        };
        for (channel, control, bytes) in packets {
            self.post_to(channel, &control, bytes.as_deref());
        }
        // The macros of a workbook that opened into this new window can show their forms now, in opening order.
        let earlier_loads = self.open_windows().iter().take_while(|open| !std::ptr::eq(Rc::as_ptr(open), window))
            .any(|open| open.given.borrow().is_some());
        if connected && !earlier_loads && !HOLDING.get() && !self.in_vba_break()
            && self.with_shown_host(|host| host.start_with_page()).unwrap_or(false)
        {
            self.post_primary_packets();
        }
        #[cfg(windows)]
        self.follow_native_panes();
        #[cfg(windows)]
        self.follow_sheet_controls();
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    note("program runs");
    let o = Rc::new(options(args)?);
    let settings = calc_platform_desktop::macro_security::default_folder();
    // Before a window shows: while an update exchanges the program's files, the new program opens what this one was given.
    let Some(updates) = update::Updates::enter(&o, &settings) else { return Ok(()) };
    #[cfg(windows)]
    crate::updates::follow_move();
    let opening = o.open.as_deref().map(read_open_file).transpose()?;
    #[cfg(not(windows))]
    if o.automation {
        return Err("--automation and -Embedding serve COM clients, which only Windows has".into());
    }
    // WebView2 is the app's window: say clearly what is missing and where to get it.
    #[cfg(windows)]
    if !o.headless && o.probe.is_none() && calc_platform_desktop::runtime_version().is_none() {
        let text = crate::embedded::missing_runtime_message();
        eprintln!("dna-calc-desktop: {text}");
        if crate::embedded::has_page()
            && calc_platform_desktop::dialogs::message(
                std::ptr::null_mut(),
                calc_identity::THIS.name,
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
    #[cfg(windows)]
    calc_platform_desktop::per_monitor_dpi_aware();
    let shell = Rc::new(Shell::new(calc_identity::THIS.name)?);
    let frame = shell.workbook_hwnd();
    #[cfg(any(target_os = "macos", windows))]
    window::prepare(&shell)?;
    // A COM start (dc-4ov5z) is not the person's until a client shows it: hidden, and it ends when
    // its last client lets go. With no page there is nothing to show (dc-j5c2s).
    com::started(!o.embedding, !o.headless);
    if !o.headless {
        if o.embedding {
            shell.size(o.size.0, o.size.1);
        } else if cfg!(target_os = "macos") && o.size == SIZE {
            #[cfg(target_os = "macos")]
            shell.show_where_it_was(SIZE.0, SIZE.1);
        } else {
            shell.show(o.size.0, o.size.1);
        }
    }
    note("window");
    // The browser's processes start beside what the program does next.
    let browser = Window::begin(&shell, &o);
    note("browser asked for");
    // Each workbook gets an object model for macros as it opens.
    calc_host_vba::read_object_model_ahead();
    // The provisional workbook, which COM clients and the add-ins see until Classic's page connects:
    // with the desktop's fetch route, add-ins and RTD, as each workbook Classic opens has them.
    let macro_policy =
        calc_platform_desktop::macro_security::policy(&settings, o.trust_macros, o.macros);
    let fetch = Rc::new(ThreadedFetch::new());
    let runtime = calc_host::automation::HostRuntime::thread_default();
    runtime.show_file_dialogs();
    runtime.set_macro_code_access(calc_platform_desktop::macro_security::code_access(&settings));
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
    note("blank workbook");
    #[cfg(windows)]
    calc_platform_desktop::pump_pending();
    // The add-in set always exists: the page loads add-ins into it whenever the person asks.
    let mut functions = None;
    let mut vba_addins = calc_host_vba::VbaAddins::default();
    let com;
    let mut not_loaded = Vec::new();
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
            #[cfg(windows)]
            &shell,
            &Document {
                workbook: WORKBOOK,
                active_sheet: None,
                sheets: &sheet_refs,
            },
        )?;
        com = Com::bind(&set, &session, &runtime, provisional_book, o.automation, shell.hwnd())?;
        // The add-ins below load before Classic's workbook opens.
        runtime.set_regional_options(&crate::carrier::regional_options());
        runtime.set_wait_pump(move || wait_pump(|| calc_platform_desktop::client_size(frame).is_none()));
        runtime.set_scheduled_macro_clock(calc_host_vba::files::native_vba_clock());
        runtime.set_message_box(Rc::new(move |text, title, buttons| ask_for_addin(frame, text, title, buttons)));
        #[cfg(windows)]
        set.native().set_escape_watch(crate::addins::escape_watch(calc_platform_desktop::escape_key, Duration::from_secs(3)));
        let opening = Rc::downgrade(&runtime);
        set.native().set_opening_handler(Rc::new(move |command, operands| {
            let runtime = opening.upgrade().ok_or((calc_xll_abi::FAILED, "DNA Calc is closing".to_owned()))?;
            calc_host::c_api_macros::opening_xlc(&runtime, command, operands)
        }));
        runtime.set_addin_calls(set.calls());
        #[cfg(not(windows))]
        {
            set.serve_function_objects(|lend| {
                let functions = calc_skin_host::AddinFunctions::follow(&runtime, lend);
                Rc::new(move |operands| functions.call(operands))
            });
        }
        com::admit(&set, &crate::addins::com_admission_at_start(macro_policy))?;
        for xll in &o.xlls {
            let level = macro_policy.level();
            match crate::addins::load_named(&mut set, &mut vba_addins, &runtime, level, xll, o.windows_compatibility) {
                Ok(notes) => notes.iter().for_each(|note| eprintln!("dna-calc-desktop: {}: {note}", xll.display())),
                // A person gets DNA Calc without it, as from Excel. A script hears of it by the exit code.
                Err(why) if !o.automation && !o.headless && o.probe.is_none() => {
                    eprintln!("dna-calc-desktop: {}: {why}", xll.display());
                    not_loaded.push((xll.clone(), why));
                }
                Err(why) => return Err(why),
            }
        }
        set.enable_async_continuations()?;
        let rtd: Rc<dyn calc_host::RtdConnector> = set.enable_rtd()?;
        session.borrow_mut().set_rtd_connector(rtd.clone());
        session.borrow_mut().set_async_source(crate::addins::async_source(Rc::downgrade(&set.native_handle())));
        if !o.xlls.is_empty() {
            let table = vba_addins.functions(&set.callables()?)?;
            session.borrow_mut().set_user_functions(table.clone());
            functions = Some(table);
        }
        (set, rtd)
    };
    note("add-ins and COM");
    let window = Rc::new(Window::new(shell.clone(), browser, &o, crate::journal::Number::first(&calc_platform_desktop::folders::page_data(), o.debugging))?);
    note("page prepared");
    drop(session);
    let provisional = calc_skin_host::SkinHost::attach(
        runtime.clone(),
        provisional_book,
        false,
        calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local()),
    )
    .ok_or("the runtime did not hold the blank workbook")?;
    provisional.set_wall_clock(calc_platform_desktop::local_serial_clock);
    provisional.set_function_info_reader(calc_addin_host::function_info_beside);
    // As in Excel, a start for a COM client brings no add-ins: the client loads what it needs.
    let addin_list =
        crate::addins::Addins::new(runtime.clone(), &addins, vba_addins, &settings, !o.embedding, macro_policy);
    addin_list.debugging.set(o.debugging);
    for (path, why) in &not_loaded {
        addin_list.failed_at_start(path, why);
    }
    for path in &o.addins {
        addin_list.load_for_this_run(path, o.windows_compatibility, macro_policy)?;
    }
    // Declared after the shell so that it drops first: the add-ins close while their windows exist.
    let app = Rc::new(App {
        com,
        startup_error: RefCell::default(),
        provisional: RefCell::new(Some(provisional)),
        windows: RefCell::new(vec![window.clone()]),
        active: RefCell::new(window.clone()),
        serving: RefCell::default(),
        // A COM client's program shows its workbooks in the window that `Application.Hwnd` names.
        own_windows: (!o.automation && !o.headless && !o.one_window && o.probe.is_none()).then(|| windows::Windows::new(o.debugging)),
        options: o.clone(),
        addins: RefCell::new(addins),
        addin_list,
        fetch,
        quit: Cell::new(false),
        topics_kept_at: Cell::new(None),
        show_by: Cell::new(
            (o.embedding && !o.headless).then(|| Instant::now() + Duration::from_secs(15)),
        ),
        functions: RefCell::new(functions),
        rtd,
        opening: RefCell::new(opening),
        prepared: RefCell::default(),
        macro_policy: Cell::new(macro_policy),
        macro_code_access: Cell::new(runtime.macro_code_access()),
        chosen_workbooks: Rc::new(crate::workbooks::ChosenWorkbooks::read(&settings, o.windows_compatibility)),
        settings,
        debug_vba: Cell::new(o.debug_vba),
        vba_debugging: RefCell::new(None),
        vba_debug_tried: Cell::new(None),
        calc_ide_start: macro_tools::CalcIdeStart::default(),
        not_loaded: RefCell::new(not_loaded.into_iter().map(|(path, _)| path).collect()),
        waiting: RefCell::default(),
        break_held: RefCell::default(),
        replaying: Cell::new(false),
        updates: Rc::new(updates),
        forms: RefCell::default(),
        form_homes: RefCell::default(),
        modal_forms: RefCell::default(),
        #[cfg(target_os = "macos")]
        asked: RefCell::default(),
    });
    {
        let weak = Rc::downgrade(&app);
        runtime.set_wait_pump(move || wait_pump(|| weak.upgrade().is_none_or(|app| app.windows_gone())));
        let weak = Rc::downgrade(&app);
        runtime.set_message_box(Rc::new(move |text, title, buttons| {
            let app = weak.upgrade()?;
            let _others = app.asking();
            ask_for_addin(app.window().frame, text, title, buttons)
        }));
        let weak = Rc::downgrade(&app);
        let show = Rc::new(move |form: &str, hear: &mut dyn FnMut(&str) -> calc_host::c_api_macros::DialogStep| weak.upgrade().is_some_and(|app| app.show_addin_dialog(form, hear)));
        runtime.set_dialog_box(calc_host::c_api_macros::DialogScreen { show, files: true });
    }
    runtime.let_macros_quit();
    #[cfg(not(windows))]
    app.let_events_ask_addins();
    #[cfg(windows)]
    app.hear_new_workbooks();
    #[cfg(windows)]
    {
        app.addin_list.desk.runs_commands_with(Rc::new(manage_addins::Commands(Rc::downgrade(&app))));
        let weak = Rc::downgrade(&app);
        runtime.set_addin_loader(Rc::new(move |path| weak.upgrade().ok_or("DNA Calc is closing.")?.register_xll(path)));
        let weak = Rc::downgrade(&app);
        app.com.objects.shows_messages(Rc::new(move |text, title, buttons| {
            let app = weak.upgrade()?;
            let _others = app.asking();
            ask_for_addin(app.window().frame, text, title, buttons)
        }));
    }
    app.connect(&window)?;
    if window.web.is_some() {
        app.connect_forms();
        app.bind_sheets();
        note("asks for the page");
        window.load(&o)?;
    } else {
        // Headless: the runtime is the app. The COM server is published now, over the workbook
        // the runtime already holds, and no page connects (dc-fxdaz).
        app.bind_sheets();
        app.publish_automation()?;
        app.publish_workbook();
        app.start_com_addins_when_workbook_ready();
    }
    // The program's list holds it from here on, so that it goes when it closes.
    drop(window);
    let _ = o.hidden;
    #[cfg(target_os = "linux")]
    let _desktop = host_desktop::follow(&app);
    note("waits for messages");
    let timer = TimerWatch::start(TICK_ID, TICK_MS)?;
    // The loop ends when the page asks (the probe), when the person closes the window, or when a
    // COM client's Application.Quit is not cancelled (dc-4ov5z).
    run_message_loop(
        || {
            timer.check();
            if app.finish_pending_close()
                || app.quits_when_asked()
                || app.closes_when_asked()
            {
                app.quit.set(true);
            }
            if app.nobody_left() {
                app.quit.set(true);
            }
            app.quit.get() || app.windows_gone()
        },
        |message| match message {
            ThreadMessage::Timer(TICK_ID) => {
                timer.tick(|| {
                    app.tick();
                    app.tend_windows();
                    app.tend_updates();
                });
                timer.note_calculation(|| {
                    app.with_shown_host(|host| host.describe_calculation())
                        .unwrap_or_else(|| "the workbook is in use".into())
                });
            }
            ThreadMessage::Background => app.fetched(),
            _ => {}
        },
    );
    drop(timer);
    let startup_error = app.startup_error.take();
    #[cfg(not(windows))]
    app.close_com_addins();
    let shutdown = app.addins.borrow().close_addins();
    #[cfg(windows)]
    calc_xll_abi::log(|| format!("add-ins closed: {shutdown:?}"));
    let updates = app.updates.clone();
    drop(app);
    #[cfg(windows)]
    calc_xll_abi::log(|| "windows and workbooks closed".into());
    drop(shell);
    // Last, because an update takes the program's files from here on.
    updates.leave();
    startup_error.map_or(shutdown, Err)
}

#[cfg(test)]
mod tests {
    /// Native-only: creates the native projection over a workbook in the program's runtime, as the
    /// program binds its object model.
    #[cfg(windows)]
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
        // A Mac may keep a name's accents apart; macros have them whole.
        if cfg!(target_os = "macos") {
            let apart = folder.join("cafe\u{301}.xlsx");
            std::fs::write(&apart, bytes).unwrap();
            let opening = read_open_file(&apart).unwrap();
            assert_eq!(opening.name, "caf\u{e9}.xlsx");
            assert!(opening.path.ends_with("caf\u{e9}.xlsx"));
        }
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
