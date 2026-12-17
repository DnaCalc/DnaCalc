//! `cargo xtask app bundle <app> [--out <dir>]` and `cargo xtask app smoke <app> [--bundle <dir>]
//! [--browser chromium|firefox] [--suite core|full] [--renderer dom|canvas] [--renderer-report <dir>] [--group <name>] [--case <substring>] [--list] [--workbook <file> [--edit <sheet>!<cell>=<text>]]`: the browser
//! bundle of an application and its smoke test, for DNA OneCalc (`onecalc`) and DNA Calc
//! (`calc`). `cargo xtask onecalc bundle|smoke ...` is the same command for `onecalc`.
//!
//! `bundle` builds the app's browser entry (`apps/<package>/src/bin/<package>-web.rs`) for
//! wasm32-unknown-unknown in the workspace's `web` profile (release, optimised for size), runs
//! wasm-bindgen 0.2.117 (`--target web`) over it, and copies `apps/<package>/web/index.html` and its
//! start module `web/boot.js` (the fault record and the loader, so the page holds no inline script)
//! beside the output, into `target/<app>-bundle` unless `--out` names another folder. It prints each
//! file's size and the total. Nothing is published: the folder is served only by `smoke`, on
//! 127.0.0.1.
//!
//! `smoke` builds the bundle (or takes the one `--bundle` names), serves it on 127.0.0.1 from a
//! port the system picks (or drives the page `--url` names: `cargo xtask site smoke` serves a
//! packed release with the site's headers, dc-ysl), and drives it in headless Chrome and headless Firefox through their
//! WebDriver servers (chromedriver and geckodriver, found as `cargo xtask accept` finds them:
//! `CHROMEDRIVER` or `GECKODRIVER` naming a file, else PATH). In each browser it loads the page,
//! starts each independent group in a fresh page and runs its cases in order (typing with WebDriver key input, the browser's own key and input
//! events; clicking; choosing a file for a file input) and reads back what the page shows. Every
//! expected value is derived by hand from Excel's documented behaviour. After every case it reads
//! the page's fault record: the panic message the app's panic hook writes on the root element and
//! every uncaught error and unhandled rejection the page recorded. A panic in a reactive effect,
//! which surfaces in a browser only as a trap (`RuntimeError: unreachable`) while the rest of the
//! page may still answer, fails the case there. A browser whose driver is missing fails the run;
//! it is never skipped.
//!
//! With no filters, `smoke` runs the core prefix of each scenario. `--suite full` runs every case;
//! sweep uses full bundle suites, and site smoke retains every ordinary case (worker-fault/latency
//! cases require a local bundle). `--group name`
//! selects an independent scenario; `--case substring` matches case names without regard to
//! case. Both flags can repeat, and combine as group AND case. Explicit filters search the
//! full suite unless `--suite core` is supplied. Earlier cases inside a selected group run
//! as prerequisites with their assertions intact; they are printed and timed separately.
//! `--list` lists selected names without building or opening a browser. A miss selects nothing
//! and fails with exit code 2. `--bundle` reuses an already built app; timings exclude builds.
//!
//! For DNA Calc, `--workbook` then opens a workbook from outside the repository through the page's
//! file input, optionally enters `<text>` in `<sheet>!<cell>` (`--edit`), opens the atlas, and
//! prints only what the page reports about it: the open and edit timings and the formula counts by
//! provenance. The workbook's content is not printed. With `--profile <file>`, Chrome's CPU profile
//! of the open (the DevTools protocol's Profiler, sampled every 200 microseconds, through
//! chromedriver's `goog/cdp/execute`) is written to the file, for dc-26q. With `--skins` (and
//! `--edit`), each of the grid, tree, canvas and ledger skins is shown in turn and the time it
//! takes to show is printed, then the edit is entered through the formula bar with that skin
//! shown (a number, one more for each skin, so each edit changes the cell) and the time until the
//! page's work for it is done is printed (dc-gf0): both measured in the page, from just before
//! the click or the Enter key to the first timer task that finds the skin's mark there.
//! Classic preview's `--workbook` compares the worker's open reply with the model revision shown
//! in the mounted Classic grid. Repeat the flag to open several workbooks in the same browser run.
//!
//! Exit code: 0 when every case passed in every browser run, 1 otherwise, 2 for a usage error.

use crate::accept::{BROWSERS, Browser, find_on_path, variable_file};
use crate::cargo::{self, WASM_TARGET, Workspace};
use crate::site::SiteHeaders;
#[cfg(windows)]
#[path = "app_clean.rs"]
pub(crate) mod clean;
#[path = "app_cast.rs"]
mod cast;
#[path = "app_paint.rs"]
mod paint;
#[path = "app_renderer.rs"]
mod renderer;
#[path = "app_xll.rs"]
mod xll;
#[path = "app_xll_calc.rs"]
mod xll_calc;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const USAGE: &str = "usage: cargo xtask app bundle onecalc|calc|classic-preview [--out <dir>] [--pack <file>]\n       cargo xtask app smoke onecalc|calc|classic-preview [--bundle <dir> | --url <page>] [--browser chromium|firefox] [--suite core|full] [--renderer dom|canvas] [--renderer-report <dir>] [--group <name>] [--case <substring>] [--list] [--workbook <file> [--edit <sheet>!<cell>=<text>] [--skins | --skin <manifest.json>] [--profile <cpuprofile.json>]]\n       cargo xtask app cast calc --out <dir>\n       cargo xtask app paint-compare calc --out <dir> [--bundle <dir>] [--reference <dir>] [--workbook <file>] [--zooms 75,100,150]\n       cargo xtask app xll-accept onecalc --exe <dna-onecalc-desktop.exe> --bundle <dir> --plan <plan.json> --out <dir> [--var NAME=VALUE]... [--set <name>]... [--transport in-process|surrogate]
       cargo xtask app xll-accept calc --exe <dna-calc-desktop.exe> --bundle <dir> --plan <plan.json> --out <dir> [--var NAME=VALUE]... [--set <name>]...
       cargo xtask onecalc bundle|smoke ... (the same, for onecalc)";

/// Independent page scenario. `core` is a prefix, so it has no omitted prerequisites.
pub struct CaseGroup {
    name: &'static str,
    start: usize,
    end: usize,
    core: usize,
    setup: &'static [Action],
}

/// Selection applies before building bundles or starting a browser. Explicit filters search
/// the full suite unless `--suite core` is also supplied.
#[derive(Default, Clone)]
pub(crate) struct SmokeSelection {
    /// `--desktop EXE`: drive the application's WebView2 through its DevTools port.
    desktop: Option<PathBuf>,
    /// The DevTools address of that running WebView2 (set by the run itself).
    attach: Option<String>,
    /// The folder the desktop exe saves downloads into without its save dialog (`--save-dir`);
    /// the session reads its downloads from there, as a browser session reads its own folder.
    save_dir: Option<PathBuf>,
    suite: Option<String>,
    groups: Vec<String>,
    cases: Vec<String>,
    list: bool,
    renderer: Option<String>,
}
impl SmokeSelection {
    fn selected(&self, group: &CaseGroup, index: usize, case: &Case) -> bool {
        let core = self.suite.as_deref() == Some("core")
            || (self.suite.is_none() && self.groups.is_empty() && self.cases.is_empty());
        (!core || index < group.start + group.core)
            && (self.groups.is_empty() || self.groups.iter().any(|g| g == group.name))
            && (self.cases.is_empty()
                || self
                    .cases
                    .iter()
                    .any(|s| case.name.to_lowercase().contains(&s.to_lowercase())))
    }
    fn count(&self, app: &App) -> usize {
        app.groups
            .iter()
            .map(|g| {
                (g.start..g.end)
                    .filter(|&i| self.selected(g, i, &app.cases[i]))
                    .count()
            })
            .sum()
    }
}

/// One browser application: its package, its entry, its page, and how its page reports itself.
#[derive(Clone)]
pub struct App {
    /// The name on the command line.
    pub key: &'static str,
    /// The prefix of the command's output lines.
    pub label: &'static str,
    /// The package and binary of the browser entry.
    pub package: &'static str,
    pub entry: &'static str,
    /// Worker packages and binaries built into the same asset folder.
    pub workers: &'static [(&'static str, &'static str)],
    /// The page, relative to the workspace root.
    pub page: &'static str,
    /// The wasm shadow stack of the page's module, in bytes (see [`PAGE_STACK_BYTES`]).
    pub stack_bytes: u64,
    /// Further scripts copied beside the page, relative to the workspace root (DNA Calc's
    /// calculation worker, `web/worker.js`, dc-p96).
    pub scripts: &'static [&'static str],
    /// Further files copied beside the page, relative to the workspace root, including the
    /// stylesheet's web fonts and their licence.
    pub files: &'static [&'static str],
    /// The stylesheets, relative to the workspace root, in order: the bundle's `app.css` is
    /// Strand's token stylesheet (`dna_strand::stylesheet`) followed by these (dc-xib).
    /// Other CSS files under the app's web/css folder follow in filename order, so a skin's
    /// scoped stylesheet needs no additional registration here.
    pub styles: &'static [&'static str],
    /// The default bundle folder, relative to the workspace root.
    pub default_out: &'static str,
    /// The attribute naming an element's role.
    pub role_attribute: &'static str,
    /// The root element's attribute holding a panic's message.
    pub panic_attribute: &'static str,
    /// The root element's attribute set once the app is mounted.
    pub ready_attribute: &'static str,
    /// The page's list of uncaught errors.
    pub faults: &'static str,
    pub cases: &'static [Case],
    pub groups: &'static [CaseGroup],
}

impl App {
    /// The page's start module (`web/boot.js` beside the page), relative to the workspace root.
    pub fn boot(&self) -> String {
        self.page.replace("index.html", "boot.js")
    }
}

pub(crate) const CALC_FONT_LICENCE: &str = "apps/dna-calc/web/fonts/LICENSE.txt";

/// The names of the icon files a page links and the site's page rewriting gives the asset prefix.
pub(crate) const PAGE_ICON_LINKS: [&str; 5] = [
    "favicon.ico",
    "dna-calc.svg",
    "formula-explorer.svg",
    "apple-touch-icon.png",
    "manifest.json",
];

/// The applications.
pub static APPS: [App; 3] = [
    App {
        key: "onecalc",
        label: "ONECALC",
        package: "dna-onecalc",
        entry: "dna-onecalc-web",
        workers: &[],
        page: "apps/dna-onecalc/web/index.html",
        stack_bytes: PAGE_STACK_BYTES,
        scripts: &[],
        // The icons index.html links; apps/dna-strand/icons/make-icons.py writes them (dc-9oe02).
        files: &[
            "apps/dna-onecalc/web/icons/favicon.ico",
            "apps/dna-strand/icons/formula-explorer.svg",
            "apps/dna-onecalc/web/icons/apple-touch-icon.png",
            "apps/dna-onecalc/web/icons/manifest.json",
            "apps/dna-onecalc/web/icons/icon-192.png",
            "apps/dna-onecalc/web/icons/icon-512.png",
        ],
        styles: &[
            "apps/dna-formula-ui/web/css/formula-field.css",
            "apps/dna-onecalc/web/css/surface.css",
            "apps/dna-kit/web/formula.css",
        ],
        default_out: "target/onecalc-bundle",
        role_attribute: "data-onecalc",
        panic_attribute: "data-onecalc-panic",
        ready_attribute: "data-onecalc-ready",
        faults: "__onecalcFaults",
        cases: ONECALC_CASES,
        groups: ONECALC_GROUPS,
    },
    App {
        key: "calc",
        label: "DNACALC",
        package: "dna-calc",
        entry: "dna-calc-web",
        workers: &[("dna-calc-worker", "dna-calc-worker-web")],
        page: "apps/dna-calc/web/index.html",
        stack_bytes: PAGE_STACK_BYTES,
        scripts: &["apps/dna-calc/web/worker.js"],
        files: &[
            "apps/dna-calc/web/fonts/selawik-regular.woff2",
            "apps/dna-calc/web/fonts/selawik-semibold.woff2",
            "apps/dna-calc/web/fonts/selawik-bold.woff2",
            "apps/dna-calc/web/fonts/calc-sans-regular.woff2",
            "apps/dna-calc/web/fonts/calc-sans-bold.woff2",
            "apps/dna-calc/web/fonts/calc-sans-italic.woff2",
            "apps/dna-calc/web/fonts/calc-sans-bold-italic.woff2",
            "apps/dna-calc/web/fonts/calc-serif-regular.woff2",
            "apps/dna-calc/web/fonts/calc-serif-bold.woff2",
            "apps/dna-calc/web/fonts/calc-serif-italic.woff2",
            "apps/dna-calc/web/fonts/calc-serif-bold-italic.woff2",
            "apps/dna-calc/web/fonts/calc-neo-sans-regular.woff2",
            "apps/dna-calc/web/fonts/calc-neo-sans-bold.woff2",
            "apps/dna-calc/web/fonts/calc-neo-sans-italic.woff2",
            "apps/dna-calc/web/fonts/calc-neo-sans-bold-italic.woff2",
            "apps/dna-calc/web/fonts/calc-book-serif-regular.woff2",
            "apps/dna-calc/web/fonts/calc-book-serif-bold.woff2",
            "apps/dna-calc/web/fonts/calc-book-serif-italic.woff2",
            "apps/dna-calc/web/fonts/calc-book-serif-bold-italic.woff2",
            "apps/dna-calc/web/fonts/calc-mono-regular.woff2",
            "apps/dna-calc/web/fonts/calc-mono-bold.woff2",
            "apps/dna-calc/web/fonts/calc-mono-italic.woff2",
            "apps/dna-calc/web/fonts/calc-mono-bold-italic.woff2",
            CALC_FONT_LICENCE,
            // The icons index.html links; apps/dna-strand/icons/make-icons.py writes them.
            "apps/dna-calc/web/icons/favicon.ico",
            "apps/dna-strand/icons/dna-calc.svg",
            "apps/dna-calc/web/icons/apple-touch-icon.png",
            "apps/dna-calc/web/icons/manifest.json",
            "apps/dna-calc/web/icons/icon-192.png",
            "apps/dna-calc/web/icons/icon-512.png",
        ],
        styles: &[
            "apps/dna-formula-ui/web/css/formula-field.css",
            "apps/dna-calc/web/css/shell.css",
            "apps/dna-calc/web/css/grid.css",
            "apps/dna-calc/web/css/printing.css",
            "apps/dna-calc/web/css/notebook.css",
            "apps/dna-calc/web/css/atlas.css",
            "apps/dna-calc/web/css/tree.css",
            "apps/dna-calc/web/css/canvas.css",
            "apps/dna-calc/web/css/ledger.css",
        ],
        default_out: "target/dnacalc-bundle",
        role_attribute: "data-dnacalc",
        panic_attribute: "data-dnacalc-panic",
        ready_attribute: "data-dnacalc-ready",
        faults: "__dnacalcFaults",
        cases: CALC_CASES,
        groups: CALC_GROUPS,
    },
    App {
        key: "classic-preview",
        label: "CLASSIC PREVIEW",
        package: "dna-calc-preview",
        entry: "dna-calc-preview-web",
        workers: &[
            ("dna-calc-preview-worker", "dna-calc-preview-worker-web"),
            ("dna-ext-sdk", "dna-ext-worker-web"),
        ],
        page: "apps/dna-calc-preview/web/index.html",
        stack_bytes: PAGE_STACK_BYTES,
        scripts: &[
            "apps/dna-calc-preview/web/worker.js",
            "apps/dna-calc-preview/web/extension-worker.js",
        ],
        files: &[],
        styles: &[
            "apps/dna-formula-ui/web/css/formula-field.css",
            "apps/dna-kit/web/formula.css",
            "apps/dna-kit/web/page.css",
        ],
        default_out: "target/classic-preview-bundle",
        role_attribute: "data-dnacalc",
        panic_attribute: "data-dnacalc-preview-panic",
        ready_attribute: "data-dnacalc-preview-ready",
        faults: "__dnacalcPreviewFaults",
        cases: PREVIEW_CASES,
        groups: PREVIEW_GROUPS,
    },
];

/// The shadow stack of a page's wasm module: 8 MiB. rust-lld gives a wasm32 module 1 MiB unless told
/// otherwise, placed first in linear memory, so an overflow runs below address 0 and traps as
/// "memory access out of bounds" in whatever frame is deepest. DNA Calc's mount (a Leptos view tree
/// whose closures each copy the Copy `Controller` and `FormulaAssist`, built by value on the stack)
/// used 1,038,408 of the 1,048,576 bytes when measured (dc-0f1k.9): 99%, so growing `FormulaAssist`
/// by 16 bytes crashed the mount. 8 MiB leaves the measured use at about an eighth of the stack, the
/// room for `Controller` and `FormulaAssist` to grow about seven-fold, at the price of virtual memory
/// the module touches only as the stack deepens. The `stack-margin` smoke case reads the use back
/// from the built module and fails a bundle that spends more than half of it.
pub const PAGE_STACK_BYTES: u64 = 8 * 1024 * 1024;

/// The wasm-bindgen CLI release the bundle needs: the one the apps' wasm-bindgen crate is pinned to.
const BINDGEN_VERSION: &str = "wasm-bindgen 0.2.117";

/// The cargo profile of the bundle: release, optimised for size (the workspace's `[profile.web]`).
const PROFILE: &str = "web";

/// How long a check waits for the page to show what it expects.
const SETTLE_SECONDS: u64 = 8;
/// A run in the desktop exe's WebView2 waits longer: its native worker is the workspace's debug
/// build (the calculation crates unoptimised), where the browsers run an optimised wasm module.
static DESKTOP_SETTLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn settle() -> Duration {
    // `DNACALC_SETTLE_SECONDS` lengthens every wait, to tell a slow page from a stuck one.
    if let Some(seconds) = std::env::var("DNACALC_SETTLE_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_secs(seconds);
    }
    Duration::from_secs(
        if DESKTOP_SETTLE.load(std::sync::atomic::Ordering::Relaxed) {
            4 * SETTLE_SECONDS
        } else {
            SETTLE_SECONDS
        },
    )
}

/// How long a step over a workbook from outside the repository may take.
const WORKBOOK_SETTLE: Duration = Duration::from_secs(900);

/// `cargo xtask onecalc ...`: the app command for DNA OneCalc.
pub fn run_onecalc(raw: &[String]) -> ExitCode {
    match raw {
        [command, rest @ ..] => {
            let mut args = vec![command.clone(), "onecalc".to_owned()];
            args.extend(rest.iter().cloned());
            run(&args)
        }
        [] => usage(raw),
    }
}

/// What `--workbook` asks of a smoke run.
pub(crate) struct WorkbookRun {
    paths: Vec<PathBuf>,
    /// The sheet, the cell and the text to enter.
    edit: Option<(String, String, String)>,
    /// Where to write Chrome's CPU profile of the open (`--profile`), through the DevTools
    /// protocol chromedriver relays; Firefox's run takes none.
    profile: Option<PathBuf>,
    /// Time each skin's showing and the edit with it shown (`--skins`).
    skins: bool,
    skin: Option<PathBuf>,
    renderer_report: Option<PathBuf>,
}

pub fn run(raw: &[String]) -> ExitCode {
    let ws = match std::env::current_dir()
        .map_err(|e| format!("no current directory: {e}"))
        .and_then(|cwd| Workspace::load(&cwd))
    {
        Ok(ws) => ws,
        Err(e) => {
            eprintln!("xtask app: cannot read the workspace: {e}");
            return ExitCode::from(1);
        }
    };
    let (command, app, rest) = match raw {
        [command, key, rest @ ..] => match APPS.iter().find(|app| app.key == key) {
            Some(app) => (command.as_str(), app, rest),
            None => return usage(raw),
        },
        _ => return usage(raw),
    };
    match command {
        "cast" if app.key == "calc" => match cast::run(rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("xtask app cast: {error}");
                ExitCode::FAILURE
            }
        },
        "paint-compare" if app.key == "calc" => paint::run(&ws, app, rest),
        "xll-accept" if app.key == "onecalc" => xll::run(&ws, rest),
        "xll-accept" if app.key == "calc" => xll_calc::run(&ws, rest),
        "bundle" => {
            let mut out = ws.root.join(app.default_out);
            let mut pack = None;
            let mut options = rest.iter();
            while let Some(flag) = options.next() {
                match (flag.as_str(), options.next()) {
                    ("--out", Some(dir)) => out = PathBuf::from(dir),
                    ("--pack", Some(file)) => pack = Some(PathBuf::from(file)),
                    _ => return usage(raw),
                }
            }
            let built = bundle(&ws, app, &out).and_then(|files| {
                if let Some(path) = pack {
                    let files = files.into_iter().map(|(name, _)| {
                        fs::read(out.join(&name)).map(|bytes| (name, bytes)).map_err(|e| e.to_string())
                    }).collect::<Result<Vec<_>, _>>()?;
                    fs::write(&path, calc_platform_desktop::assets::pack(&files)).map_err(|e| e.to_string())?;
                    println!("{} packed page {}", app.label, path.display());
                }
                Ok(())
            });
            match built {
                Ok(_) => ExitCode::SUCCESS,
                Err(e) => {
                    println!("{} RESULT failed: {e}", app.label);
                    ExitCode::from(1)
                }
            }
        }
        "smoke" => {
            let mut bundle_dir = None;
            let mut url: Option<String> = None;
            let mut only: Option<String> = None;
            let mut workbooks = Vec::new();
            let mut edit = None;
            let mut profile = None;
            let mut skins = false;
            let mut skin = None;
            let mut renderer_report = None;
            let mut selection = SmokeSelection::default();
            let mut args = rest.iter();
            while let Some(arg) = args.next() {
                if arg == "--list" {
                    selection.list = true;
                    continue;
                }
                if arg == "--skins" && app.key == "calc" {
                    skins = true;
                    continue;
                }
                match (arg.as_str(), args.next()) {
                    ("--renderer", Some(name))
                        if app.key == "calc" && matches!(name.as_str(), "dom" | "canvas") =>
                    {
                        selection.renderer = Some(name.clone())
                    }
                    ("--renderer-report", Some(path)) if app.key == "calc" => {
                        renderer_report = Some(PathBuf::from(path))
                    }
                    ("--suite", Some(suite)) if matches!(suite.as_str(), "core" | "full") => {
                        selection.suite = Some(suite.clone())
                    }
                    ("--group", Some(group)) => selection.groups.push(group.clone()),
                    ("--case", Some(case)) => selection.cases.push(case.clone()),
                    ("--bundle", Some(dir)) => bundle_dir = Some(PathBuf::from(dir)),
                    ("--url", Some(page)) => url = Some(page.clone()),
                    ("--browser", Some(name)) => only = Some(name.clone()),
                    ("--desktop", Some(exe)) => {
                        selection.desktop = Some(PathBuf::from(exe))
                    }
                    ("--skin", Some(path)) if matches!(app.key, "calc" | "classic-preview") => {
                        skin = Some(PathBuf::from(path));
                    }
                    ("--workbook", Some(path)) if matches!(app.key, "calc" | "classic-preview") => {
                        workbooks.push(PathBuf::from(path))
                    }
                    ("--profile", Some(path)) if app.key == "calc" => {
                        profile = Some(PathBuf::from(path))
                    }
                    ("--edit", Some(spec)) => match parse_edit(spec) {
                        Some(parsed) => edit = Some(parsed),
                        None => return usage(raw),
                    },
                    _ => return usage(raw),
                }
            }
            if app.key == "classic-preview" && edit.is_some() {
                return usage(raw);
            }
            if skin.is_some()
                && (workbooks.is_empty() || edit.is_some() || skins || renderer_report.is_some()
                    || profile.is_some() || selection.desktop.is_some() || selection.renderer.is_some()
                    || selection.list || selection.suite.is_some() || !selection.groups.is_empty()
                    || !selection.cases.is_empty())
            {
                return usage(raw);
            }
            if (edit.is_some() && workbooks.is_empty())
                || (skins && edit.is_none())
                || (renderer_report.is_some() && (workbooks.is_empty() || skins))
            {
                return usage(raw);
            }
            if workbooks.last().map(PathBuf::as_path) == Some(Path::new("@renderer-grid")) {
                let source = ws
                    .root
                    .join("crates/calc-doc/tests/fixtures/dc_5sr/features.xlsx");
                let generated = fs::read(source)
                    .map_err(|e| e.to_string())
                    .and_then(|b| calc_cases::fixtures::renderer_grid(&b));
                let path = ws.root.join("target/renderer-grid.xlsx");
                match generated.and_then(|b| fs::write(&path, b).map_err(|e| e.to_string())) {
                    Ok(()) => *workbooks.last_mut().expect("renderer path was supplied") = path,
                    Err(e) => {
                        eprintln!("renderer fixture: {e}");
                        return ExitCode::from(1);
                    }
                }
            }
            let app = if skin.is_some() {
                APPS.iter().find(|app| app.key == "classic-preview").expect("registered Classic preview")
            } else {
                app
            };
            if app.key != "classic-preview" || skin.is_some() {
                workbooks = workbooks.pop().into_iter().collect();
            }
            let workbook = (!workbooks.is_empty()).then_some(WorkbookRun {
                paths: workbooks,
                edit,
                profile,
                skins,
                skin,
                renderer_report,
            });
            let target = match (url, bundle_dir) {
                (Some(_), Some(_)) => return usage(raw),
                (Some(url), None) => SmokeTarget::Url(url),
                (None, dir) => SmokeTarget::Bundle(dir),
            };
            smoke_selected(
                &ws,
                app,
                target,
                only.as_deref(),
                workbook.as_ref(),
                &selection,
            )
        }
        _ => usage(raw),
    }
}

/// `<sheet>!<cell>=<text>` as its three parts; the sheet may be quoted.
fn parse_edit(spec: &str) -> Option<(String, String, String)> {
    let (target, text) = spec.split_once('=')?;
    let (sheet, cell) = target.rsplit_once('!')?;
    let sheet = sheet.trim_matches('\'');
    (!sheet.is_empty() && !cell.is_empty())
        .then(|| (sheet.to_owned(), cell.to_owned(), text.to_owned()))
}

fn usage(raw: &[String]) -> ExitCode {
    eprintln!("xtask app: unknown arguments {raw:?}\n{USAGE}");
    ExitCode::from(2)
}

// ---------------------------------------------------------------------------------------------
// The bundle.

pub(crate) fn web_bindgen() -> Result<PathBuf, String> {
    let bindgen = find_on_path("wasm-bindgen").ok_or("wasm-bindgen is not on PATH")?;
    let version = cargo::output(Command::new(&bindgen).arg("--version"))?;
    let version = cargo::text(&version.stdout).trim().to_owned();
    if version != BINDGEN_VERSION {
        return Err(format!(
            "{} is {version}, not {BINDGEN_VERSION}, the release the app's wasm-bindgen crate is pinned to",
            bindgen.display()
        ));
    }
    Ok(bindgen)
}

/// Build a browser entry and generate its web loader beside the resulting wasm.
pub(crate) fn bind_web_entry(
    ws: &Workspace,
    bindgen: &Path,
    package: &str,
    target: [&str; 2],
    stack: Option<u64>,
    out: &Path,
) -> Result<(), String> {
    let [target_kind, entry] = target;
    let wasm_path = if target_kind == "--example" {
        format!("examples/{entry}.wasm")
    } else {
        format!("{entry}.wasm")
    };
    fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let target_dir = ws.target_dir();
    let mut build = Command::new(cargo::cargo_program());
    // `cargo rustc` hands the link argument to the final binary alone, so no dependency is
    // rebuilt for it. The worker keeps the linker's default stack.
    build
        .current_dir(&ws.root)
        .args([
            if stack.is_some() { "rustc" } else { "build" },
            "--locked",
            "--profile",
            PROFILE,
            "-p",
            package,
            target_kind,
            entry,
        ])
        .args(["--target", WASM_TARGET])
        .arg("--target-dir")
        .arg(&target_dir);
    if let Some(bytes) = stack {
        build.args(["--", "-C", &format!("link-arg=-zstack-size={bytes}")]);
    }
    let built = cargo::output(&mut build)?;
    if !built.status.success() {
        return Err(format!(
            "cargo build failed:\n{}",
            cargo::tail(&built.stderr, 40)
        ));
    }
    let wasm = target_dir.join(WASM_TARGET).join(PROFILE).join(wasm_path);
    let generated = cargo::output(
        Command::new(bindgen)
            .args(["--target", "web", "--no-typescript", "--out-dir"])
            .arg(out)
            .arg(&wasm),
    )?;
    if !generated.status.success() {
        return Err(format!(
            "wasm-bindgen failed:\n{}",
            cargo::tail(&generated.stderr, 40)
        ));
    }
    Ok(())
}

/// Builds the bundle into `out` and returns its files with their sizes.
pub(crate) fn bundle(ws: &Workspace, app: &App, out: &Path) -> Result<Vec<(String, u64)>, String> {
    let bindgen = web_bindgen()?;
    for (package, entry) in std::iter::once((app.package, app.entry)).chain(app.workers.iter().copied()) {
        println!(
            "{} building {} for {WASM_TARGET} (profile {PROFILE})",
            app.label, entry
        );
        // Only the app's page needs the larger shadow stack.
        let stack = (entry == app.entry).then_some(app.stack_bytes);
        bind_web_entry(ws, &bindgen, package, ["--bin", entry], stack, out)?;
    }
    fs::copy(ws.root.join(app.page), out.join("index.html"))
        .map_err(|e| format!("cannot copy {}: {e}", app.page))?;
    let boot = app.boot();
    fs::copy(ws.root.join(&boot), out.join("boot.js"))
        .map_err(|e| format!("cannot copy {boot}: {e}"))?;
    for script in app.scripts.iter().chain(app.files) {
        let name = Path::new(script)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("{script} has no file name"))?;
        fs::copy(ws.root.join(script), out.join(name))
            .map_err(|e| format!("cannot copy {script}: {e}"))?;
    }
    let mut styles: Vec<_> = app.styles.iter().map(|style| ws.root.join(style)).collect();
    let style_dir = ws
        .root
        .join(app.page)
        .parent()
        .expect("application page folder")
        .join("css");
    let mut additional = Vec::new();
    for entry in
        fs::read_dir(&style_dir).map_err(|e| format!("cannot list {}: {e}", style_dir.display()))?
    {
        let path = entry
            .map_err(|e| format!("cannot list {}: {e}", style_dir.display()))?
            .path();
        if path.extension().is_some_and(|extension| extension == "css") && !styles.contains(&path) {
            additional.push(path);
        }
    }
    additional.sort();
    styles.extend(additional);
    let mut sheet = dna_strand::stylesheet();
    for style in styles {
        let text = fs::read_to_string(&style)
            .map_err(|e| format!("cannot read {}: {e}", style.display()))?;
        sheet.push_str(&text);
    }
    fs::write(out.join("app.css"), sheet).map_err(|e| format!("cannot write app.css: {e}"))?;
    let mut files = Vec::new();
    let mut names = vec![
        "index.html".to_owned(),
        "app.css".to_owned(),
        "boot.js".to_owned(),
        format!("{}.js", app.entry),
        format!("{}_bg.wasm", app.entry),
    ];
    names.extend(
        app.scripts
            .iter()
            .chain(app.files)
            .filter_map(|p| Path::new(p).file_name())
            .map(|n| n.to_string_lossy().into_owned()),
    );
    for (_, entry) in app.workers {
        names.extend([format!("{entry}.js"), format!("{entry}_bg.wasm")]);
    }
    for name in names {
        let size = fs::metadata(out.join(&name))
            .map_err(|e| format!("the bundle has no {name}: {e}"))?
            .len();
        files.push((name, size));
    }
    let total: u64 = files.iter().map(|(_, size)| size).sum();
    for (name, size) in &files {
        println!("{} bundle file {name}: {size} bytes", app.label);
    }
    println!(
        "{} bundle {}: {} files, {total} bytes",
        app.label,
        out.display(),
        files.len()
    );
    Ok(files)
}

// ---------------------------------------------------------------------------------------------
// The page server.

/// Serves the files of `dir` on 127.0.0.1 from a thread; returns the port. With `headers`, every
/// answer carries the headers the site's Caddy snippet sets for its path (`cargo xtask site
/// serve`, dc-ysl.4); without, `Cache-Control: no-store` alone.
pub(crate) fn serve(dir: PathBuf, headers: Option<Arc<SiteHeaders>>) -> Result<u16, String> {
    serve_on(dir, headers, 0)
}

/// [`serve`] on a given port (0: one the system picks).
pub(crate) fn serve_on(
    dir: PathBuf,
    headers: Option<Arc<SiteHeaders>>,
    port: u16,
) -> Result<u16, String> {
    serve_mode(dir, headers, port, false, false)
}

fn serve_mode(
    dir: PathBuf,
    headers: Option<Arc<SiteHeaders>>,
    port: u16,
    worker_fault: bool,
    worker_latency: bool,
) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("no local address: {e}"))?
        .port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let dir = dir.clone();
            let headers = headers.clone();
            thread::spawn(move || {
                let _ = answer(
                    stream,
                    &dir,
                    headers.as_deref(),
                    worker_fault,
                    worker_latency,
                );
            });
        }
    });
    Ok(port)
}

/// The content type of a served file, by its extension, as Caddy's types give it.
pub(crate) fn content_type(name: &str) -> &'static str {
    match Path::new(name).extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("atom") => "application/atom+xml",
        Some("ico") => "image/vnd.microsoft.icon",
        Some("md") => "text/markdown; charset=utf-8",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        Some("txt") => "text/plain; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => match name.rsplit('/').next() {
            Some("LICENSE") => "text/plain; charset=utf-8",
            _ => "application/octet-stream",
        },
    }
}

/// The file a request path names under the served folder: `/` is `index.html`; every segment is
/// plain (letters, digits, `-`, `_`, `.`), none is empty or `..`.
fn served_name(path: &str) -> Option<String> {
    let path = path.split('?').next().unwrap_or("/");
    let name = match path.trim_start_matches('/') {
        "" => "index.html".to_owned(),
        name => name.to_owned(),
    };
    let plain = name.split('/').all(|segment| {
        !segment.is_empty()
            && segment != ".."
            && segment != "."
            && segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    });
    plain.then_some(name)
}

/// Answers one request: a file of the folder by its path, `/` as `index.html`.
fn answer(
    mut stream: TcpStream,
    dir: &Path,
    headers: Option<&SiteHeaders>,
    worker_fault: bool,
    worker_latency: bool,
) -> std::io::Result<()> {
    let mut request = Vec::new();
    let mut buffer = [0u8; 4096];
    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
        let read = stream.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        request.extend_from_slice(&buffer[..read]);
    }
    let line = String::from_utf8_lossy(&request);
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let request_path = path.split('?').next().unwrap_or("/");
    let stem = request_path
        .strip_suffix('/')
        .filter(|stem| !stem.ends_with('/'))
        .unwrap_or(request_path);
    let mut name = served_name(stem);
    if let Some(file) = &mut name {
        if request_path.ends_with('/') && request_path != "/" {
            file.push_str("/index.html");
        } else if dir.join(&file).is_dir() {
            // Caddy's file server canonicalizes directory URLs with a trailing slash.
            let query = path.strip_prefix(request_path).unwrap_or_default();
            write!(
                stream,
                "HTTP/1.1 308 Permanent Redirect\r\nLocation: /{file}/{query}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            )?;
            return stream.flush();
        }
    }
    let body = if worker_fault && name.as_deref() == Some("worker.js") {
        // Tool-only network fault: exercise the actual Worker error path with no product hook.
        thread::sleep(Duration::from_secs(3));
        Some(b"setTimeout(()=>postMessage('{}'),200); throw new Error('Smoke worker startup failure');".to_vec())
    } else if worker_latency && name.as_deref() == Some("smoke-latency.js") {
        Some(br#"window.__dcHeldReplies=[];const NativeWorker=window.Worker;window.Worker=class extends NativeWorker {set onmessage(fn){this.handler=fn;super.onmessage=fn?event=>setTimeout(()=>{const deliver=()=>fn.call(this,event);if(window.__dcHoldReplies)window.__dcHeldReplies.push(deliver);else deliver();},300):null;}get onmessage(){return this.handler;}};"#.to_vec())
    } else if worker_latency && name.as_deref() == Some("index.html") {
        fs::read_to_string(dir.join("index.html")).ok().map(|html| {
            html.replacen(
                "<head>",
                "<head><script src=\"smoke-latency.js\"></script>",
                1,
            )
            .into_bytes()
        })
    } else {
        name.as_ref().and_then(|name| fs::read(dir.join(name)).ok())
    };
    let mut extra = String::new();
    match headers {
        Some(headers) => {
            for (header, value) in headers.for_path(path.split('?').next().unwrap_or("/")) {
                extra.push_str(&format!("{header}: {value}\r\n"));
            }
        }
        None => extra.push_str("Cache-Control: no-store\r\n"),
    }
    match (name, body) {
        (Some(name), Some(body)) => {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                content_type(&name),
                body.len()
            )?;
            stream.write_all(&body)?;
        }
        _ => {
            write!(
                stream,
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n{extra}Connection: close\r\n\r\n"
            )?;
        }
    }
    stream.flush()
}

// ---------------------------------------------------------------------------------------------
// WebDriver.

/// One HTTP request to a WebDriver server on 127.0.0.1; the response's JSON `value`, or the
/// error the server reported.
fn webdriver(port: u16, method: &str, path: &str, body: Option<&Value>) -> Result<Value, String> {
    // Thousands of short connections can use up Windows' ephemeral ports for a moment: connect
    // again when the system says the address is in use, which is not the driver refusing.
    let mut attempts = 0;
    let mut stream = loop {
        match TcpStream::connect(("127.0.0.1", port)) {
            Ok(stream) => break stream,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && attempts < 40 => {
                attempts += 1;
                thread::sleep(Duration::from_millis(250));
            }
            Err(e) => return Err(format!("cannot reach the driver on port {port}: {e}")),
        }
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(120)))
        .map_err(|e| e.to_string())?;
    let body = body.map(Value::to_string).unwrap_or_default();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .map_err(|e| format!("cannot write to the driver: {e}"))?;
    // A driver may keep the connection open whatever the request asks, so the answer is read to
    // its declared length (or its last chunk), not to the end of the stream.
    let mut response = Vec::new();
    let mut buffer = [0u8; 16384];
    let read_more = |stream: &mut TcpStream, response: &mut Vec<u8>, buffer: &mut [u8]| {
        let read = stream
            .read(buffer)
            .map_err(|e| format!("cannot read the driver's answer: {e}"))?;
        response.extend_from_slice(&buffer[..read]);
        Ok::<usize, String>(read)
    };
    let split = loop {
        if let Some(split) = response.windows(4).position(|w| w == b"\r\n\r\n") {
            break split;
        }
        if read_more(&mut stream, &mut response, &mut buffer)? == 0 {
            return Err("the driver's answer ended inside its header".to_owned());
        }
    };
    let head = String::from_utf8_lossy(&response[..split]).to_ascii_lowercase();
    let length = head.lines().find_map(|line| {
        line.strip_prefix("content-length:")
            .and_then(|n| n.trim().parse::<usize>().ok())
    });
    let chunked = head.contains("transfer-encoding: chunked");
    loop {
        let body = &response[split + 4..];
        let complete = match length {
            Some(length) => body.len() >= length,
            None if chunked => body.ends_with(b"0\r\n\r\n"),
            None => false,
        };
        if complete || read_more(&mut stream, &mut response, &mut buffer)? == 0 {
            break;
        }
    }
    let mut payload = response[split + 4..].to_vec();
    if let Some(length) = length {
        payload.truncate(length);
    } else if chunked {
        payload = unchunk(&payload)?;
    }
    let value: Value = serde_json::from_slice(&payload).map_err(|e| {
        format!(
            "the driver's answer is not JSON ({e}): {}",
            String::from_utf8_lossy(&payload)
        )
    })?;
    let value = value.get("value").cloned().unwrap_or(Value::Null);
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        let message = value.get("message").and_then(Value::as_str).unwrap_or("");
        return Err(format!("{method} {path}: {error}: {message}"));
    }
    Ok(value)
}

/// The body of a chunked HTTP response.
fn unchunk(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = data
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or("a chunk without a size line")?;
        let size_text = String::from_utf8_lossy(&data[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|e| format!("a chunk size {size_text:?}: {e}"))?;
        data = &data[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if data.len() < size {
            return Err("a chunk shorter than its size".to_owned());
        }
        out.extend_from_slice(&data[..size]);
        data = data.get(size + 2..).unwrap_or(&[]);
    }
}

/// A free port on 127.0.0.1, for a driver to listen on.
pub(crate) fn free_port() -> Result<u16, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    Ok(port)
}

/// A running WebDriver server, stopped when dropped.
pub(crate) struct DriverProcess {
    child: Child,
    port: u16,
}

impl Drop for DriverProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(dir) = SCRATCH
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&self.child.id()))
        {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// The run-owned temporary folder of each driver started here, by driver process id (dc-bxiyz: snap
/// Chromium left 382 `scoped_dir` folders, 24 GB, in /tmp when its runs were killed).
static SCRATCH: std::sync::Mutex<std::collections::BTreeMap<u32, PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn register_scratch(driver_pid: u32, dir: PathBuf) {
    if let Ok(mut map) = SCRATCH.lock() {
        map.insert(driver_pid, dir);
    }
}

fn process_is_gone(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        !Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        false // other platforms keep their folders until the run's download root is cleaned
    }
}

/// Creates `root/tmp-<xtask pid>-<port>` for one driver and removes the `tmp-<pid>-*` folders left by
/// runs whose process is gone (a killed browser skips its own cleanup).
fn driver_scratch(root: &Path, port: u16) -> Result<PathBuf, String> {
    // Chromium puts `org.chromium.Chromium.XXXXXX/SingletonSocket` (46 bytes) below TMPDIR and aborts when
    // the socket path passes the 107 bytes of a Unix socket address: a deep clone path needs a short root.
    let short;
    let root = if root.as_os_str().len() + "/tmp-4294967294-65535".len() + SOCKET_TAIL > SOCKET_PATH_LIMIT {
        short = if cfg!(unix) { PathBuf::from("/tmp") } else { std::env::temp_dir() }.join("dnacalc-smoke");
        fs::create_dir_all(&short).map_err(|error| format!("cannot create {}: {error}", short.display()))?;
        short.as_path()
    } else {
        root
    };
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let pid = name
                .strip_prefix("tmp-")
                .and_then(|rest| rest.split('-').next())
                .and_then(|text| text.parse::<u32>().ok());
            if pid.is_some_and(process_is_gone) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    let dir = root.join(format!("tmp-{}-{port}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    Ok(dir)
}

const SOCKET_PATH_LIMIT: usize = 107;
const SOCKET_TAIL: usize = "/org.chromium.Chromium.XXXXXX/SingletonSocket".len();

fn set_scratch_env(command: &mut Command, dir: &Path) {
    command.env("TMPDIR", dir).env("TEMP", dir).env("TMP", dir);
}

/// One browser session over a driver.
pub(crate) struct Session {
    port: u16,
    id: String,
    downloads: PathBuf,
    driver_pid: u32,
    bidi: Option<String>,
    /// Attached to a browser already running (the desktop exe's WebView2), not a headless one.
    attached: bool,
}

impl Session {
    fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        webdriver(
            self.port,
            "POST",
            &format!("/session/{}{path}", self.id),
            Some(&body),
        )
    }

    /// W3C browsingContext.setViewport, which changes CSS viewport dimensions rather
    /// than resizing Firefox's desktop window (whose minimum width is 500 px).
    fn viewport(&self, width: u32, height: u32) -> Result<(), String> {
        if self.bidi.is_none() {
            // Headless Chrome may clamp its desktop window to the host screen. Set the
            // CSS viewport explicitly for desktop sizes too; window/rect is not evidence
            // that innerWidth/innerHeight reached the requested dimensions.
            self.post(
                "/goog/cdp/execute",
                json!({"cmd":"Emulation.setDeviceMetricsOverride","params":{
                    "width":width,"height":height,"deviceScaleFactor":1,"mobile":width<1000
                }}),
            )?;
            return Ok(());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (width, height);
            Err("WebDriver viewport control is native-only".to_owned())
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let url = self
                .bidi
                .as_deref()
                .ok_or("the driver supplied no BiDi connection")?;
            let (mut socket, _) =
                tungstenite::connect(url).map_err(|e| format!("BiDi connect: {e}"))?;
            if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .map_err(|e| e.to_string())?;
                stream
                    .set_write_timeout(Some(Duration::from_secs(10)))
                    .map_err(|e| e.to_string())?;
            }
            let mut command = |id: u64, method: &str, params: Value| -> Result<Value, String> {
                socket
                    .send(tungstenite::Message::Text(
                        json!({"id":id,"method":method,"params":params})
                            .to_string()
                            .into(),
                    ))
                    .map_err(|e| e.to_string())?;
                loop {
                    let message = socket.read().map_err(|e| e.to_string())?;
                    let tungstenite::Message::Text(text) = message else {
                        continue;
                    };
                    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                    if value.get("id").and_then(Value::as_u64) == Some(id) {
                        if value.get("type").and_then(Value::as_str) == Some("success") {
                            return Ok(value["result"].clone());
                        }
                        return Err(format!("BiDi {method}: {value}"));
                    }
                }
            };
            let tree = command(1, "browsingContext.getTree", json!({}))?;
            let context = tree
                .pointer("/contexts/0/context")
                .and_then(Value::as_str)
                .ok_or("BiDi returned no top-level context")?;
            command(
                2,
                "browsingContext.setViewport",
                json!({"context":context,"viewport":{"width":width,"height":height},"devicePixelRatio":1}),
            )?;
            let _ = socket.close(None);
            Ok(())
        }
    }

    fn script(&self, script: &str) -> Result<Value, String> {
        self.post("/execute/sync", json!({ "script": script, "args": [] }))
    }

    /// The element `css` selects.
    fn element(&self, css: &str) -> Result<String, String> {
        let found = self.post("/element", json!({ "using": "css selector", "value": css }))?;
        found
            .as_object()
            .and_then(|o| o.values().next())
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("no element id for {css}"))
    }

    /// Clears the element `css` selects (WebDriver's Element Clear).
    fn clear(&self, css: &str) -> Result<(), String> {
        let element = self.element(css)?;
        self.post(&format!("/element/{element}/clear"), json!({}))?;
        Ok(())
    }

    fn keys(&self, css: &str, text: &str) -> Result<(), String> {
        let element = self.element(css)?;
        if self.bidi.is_none() && text.chars().any(|ch| ch as u32 > 0xffff) {
            // ChromeDriver's Element Send Keys rejects supplementary Unicode characters.
            // Focus through WebDriver, then send those characters as real browser key input
            // through CDP. Keep the ordinary text and WebDriver control keys on their existing
            // route, following focus when a key opens an editor. No DOM values are assigned.
            self.post(&format!("/element/{element}/value"), json!({"text":""}))?;
            let flush = |buffer: &mut String| -> Result<(), String> {
                if !buffer.is_empty() {
                    let active = self.element(":focus")?;
                    self.post(&format!("/element/{active}/value"), json!({"text":buffer}))?;
                    buffer.clear();
                }
                Ok(())
            };
            let mut buffer = String::new();
            for ch in text.chars() {
                if ch as u32 <= 0xffff {
                    buffer.push(ch);
                    continue;
                }
                flush(&mut buffer)?;
                let key = ch.to_string();
                self.post(
                    "/goog/cdp/execute",
                    json!({"cmd":"Input.dispatchKeyEvent","params":{
                        "type":"keyDown","key":key,"text":key,"unmodifiedText":key
                    }}),
                )?;
                self.post(
                    "/goog/cdp/execute",
                    json!({"cmd":"Input.dispatchKeyEvent","params":{
                        "type":"keyUp","key":key
                    }}),
                )?;
            }
            return flush(&mut buffer);
        }
        self.post(
            &format!("/element/{element}/value"),
            json!({ "text": text }),
        )?;
        Ok(())
    }

    fn end(&self) {
        let _ = webdriver(self.port, "DELETE", &format!("/session/{}", self.id), None);
    }

    /// Moves the session to a new tab and closes the one it was in. Chromium keeps one renderer
    /// process for every same-site page a tab loads, so a run that loads hundreds of pages in one
    /// tab loads each in an ever older process; a closed tab's process ends.
    fn fresh_tab(&self) -> Result<(), String> {
        let old = webdriver(self.port, "GET", &format!("/session/{}/window", self.id), None)?;
        let new = self.post("/window/new", json!({ "type": "tab" }))?;
        let handle = new
            .get("handle")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("the driver opened no tab: {new}"))?
            .to_owned();
        webdriver(self.port, "DELETE", &format!("/session/{}/window", self.id), None)?;
        self.post("/window", json!({ "handle": handle }))?;
        if old.as_str() == Some(handle.as_str()) {
            return Err("the new tab has the old tab's handle".to_owned());
        }
        // Switching to the tab does not make it the focused one; a native copy and paste
        // (DNA Calc's clipboard cases) needs the focused tab.
        self.post("/goog/cdp/execute", json!({ "cmd": "Page.bringToFront", "params": {} }))?;
        Ok(())
    }
}

/// Chrome's launch arguments. A host that restricts unprivileged user namespaces (Ubuntu 23.10+
/// AppArmor) cannot start Chrome's sandbox; `DNACALC_CHROME_NO_SANDBOX` adds `--no-sandbox` for
/// the throwaway headless smoke browser on such a host.
fn chrome_args(no_sandbox: bool) -> Vec<&'static str> {
    let mut args = vec!["--headless=new", "--disable-gpu", "--window-size=1280,1000"];
    if no_sandbox {
        args.push("--no-sandbox");
    }
    args
}

/// The browser executable a driver should start, from `variable` when it names one (a host that
/// keeps its browsers outside the driver's search path, such as Playwright's cache); JSON null
/// leaves the driver's own lookup.
fn browser_binary(variable: &str) -> serde_json::Value {
    binary_value(std::env::var(variable).ok())
}

fn binary_value(path: Option<String>) -> serde_json::Value {
    match path {
        Some(path) if !path.is_empty() => json!(path),
        _ => serde_json::Value::Null,
    }
}

/// Starts `browser`'s driver and a headless session in it.
fn open(browser: &Browser, download_root: &Path) -> Result<(DriverProcess, Session), String> {
    open_locale(browser, download_root, None)
}

fn open_locale(
    browser: &Browser,
    download_root: &Path,
    locale: Option<&str>,
) -> Result<(DriverProcess, Session), String> {
    open_attached(browser, download_root, locale, None, None)
}

/// Like [`open_locale`]; with `attach` (a `host:port` DevTools address) the driver attaches to the
/// browser already running there, as the WebView2 of `dna-calc-desktop --app --debug-port` is,
/// instead of starting a headless one.
pub(crate) fn open_attached(
    browser: &Browser,
    download_root: &Path,
    locale: Option<&str>,
    attach: Option<&str>,
    save_dir: Option<&Path>,
) -> Result<(DriverProcess, Session), String> {
    let program = variable_file(browser.variable)
        .or_else(|| find_on_path(browser.program))
        .ok_or_else(|| {
            format!(
                "{} is not on PATH and {} names no file",
                browser.program, browser.variable
            )
        })?;
    let port = free_port()?;
    // ubs:ignore — the executable comes from the local driver setting or PATH, never workbook data.
    let mut command = Command::new(&program);
    match browser.name {
        "firefox" => {
            // Geckodriver's fixed default BiDi port can belong to another test session.
            // A connection there returns 404 for this session's otherwise valid identity.
            let mut bidi_port = free_port()?;
            while bidi_port == port {
                bidi_port = free_port()?;
            }
            command.args([
                "--port",
                &port.to_string(),
                "--websocket-port",
                &bidi_port.to_string(),
                "--allow-system-access",
            ])
        }
        _ => command.arg(format!("--port={port}")),
    };
    let scratch = driver_scratch(download_root, port)?;
    set_scratch_env(&mut command, &scratch);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", program.display()))?;
    register_scratch(child.id(), scratch);
    let driver = DriverProcess { child, port };
    let started = Instant::now();
    loop {
        if let Ok(status) = webdriver(port, "GET", "/status", None)
            && status.get("ready").and_then(Value::as_bool) == Some(true)
        {
            break;
        }
        if started.elapsed() > Duration::from_secs(20) {
            return Err(format!("{} did not become ready", browser.program));
        }
        thread::sleep(Duration::from_millis(200));
    }
    // Keep actual downloads on the workspace filesystem. A full /tmp on this
    // Linux host left empty JSON files even when Firefox reported a completed
    // download. Reading and importing the real file remains part of the smoke.
    let downloads = save_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(|| download_root.join(format!("{}-{port}", std::process::id())));
    fs::create_dir_all(&downloads)
        .map_err(|error| format!("cannot create smoke download folder: {error}"))?;
    let downloads = downloads.canonicalize().map_err(|e| e.to_string())?;
    // Browser preferences require an absolute native path. Windows canonical paths carry a
    // Win32 prefix which Chrome/Firefox preferences do not accept.
    let download_text = downloads.to_string_lossy();
    let downloads = PathBuf::from(
        download_text
            .strip_prefix(r"\\?\")
            .unwrap_or(&download_text),
    );
    let mut capabilities = match browser.name {
        "firefox" => json!({
            "browserName": "firefox",
            "webSocketUrl": true,
            "moz:firefoxOptions": { "args": ["-headless", "-width=1280", "-height=1000"], "binary": browser_binary("DNACALC_FIREFOX_BINARY"), "prefs": {
                "browser.download.folderList":2,"browser.download.dir":downloads,"browser.download.useDownloadDir":true,
                "browser.helperApps.neverAsk.saveToDisk":"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet,application/octet-stream"
            } }
        }),
        _ => json!({
            "browserName": "chrome",
            "goog:chromeOptions": { "args": chrome_args(std::env::var_os("DNACALC_CHROME_NO_SANDBOX").is_some()), "binary": browser_binary("DNACALC_CHROME_BINARY"), "prefs": {"download.default_directory":downloads,"download.prompt_for_download":false} }
        }),
    };
    for options in ["moz:firefoxOptions", "goog:chromeOptions"] {
        if let Some(map) = capabilities.get_mut(options).and_then(|o| o.as_object_mut())
            && map.get("binary").is_some_and(|b| b.is_null())
        {
            map.remove("binary");
        }
    }
    if let Some(address) = attach {
        capabilities =
            json!({"browserName":"chrome","goog:chromeOptions":{"debuggerAddress":address}});
    }
    if let Some(locale) = locale {
        let options = if browser.name == "firefox" {
            "moz:firefoxOptions"
        } else {
            "goog:chromeOptions"
        };
        capabilities[options]["prefs"]["intl.accept_languages"] = json!(locale);
        if browser.name != "firefox" {
            capabilities[options]["args"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("--lang={locale}")));
        }
    }
    let created = webdriver(
        port,
        "POST",
        "/session",
        Some(&json!({ "capabilities": { "alwaysMatch": capabilities } })),
    )?;
    let id = created
        .get("sessionId")
        .and_then(Value::as_str)
        .ok_or("the driver gave no session id")?
        .to_owned();
    let session = Session {
        port: driver.port,
        id,
        downloads,
        driver_pid: driver.child.id(),
        attached: attach.is_some(),
        bidi: created
            .pointer("/capabilities/webSocketUrl")
            .and_then(Value::as_str)
            .map(str::to_owned),
    };
    // Required controls may mount after a worker reply. Use the WebDriver lookup timeout;
    // assertions retain their own settling deadline and still fail on missing controls.
    session.post("/timeouts", json!({"implicit":1000}))?;
    Ok((driver, session))
}

// ---------------------------------------------------------------------------------------------
// The cases.

/// WebDriver's codes for keys that are not characters.
const TAB: &str = "\u{E004}";
const ENTER: &str = "\u{E007}";
const CTRL_SHIFT_ENTER: &str = "\u{E009}\u{E008}\u{E007}\u{E000}";
const ESCAPE: &str = "\u{E00C}";
const DELETE: &str = "\u{E017}";
const F6: &str = "\u{E036}";
const F2: &str = "\u{E032}";

/// The selector of an element: a selector as written when `name` starts with `[` (or is `body`), otherwise the
/// element whose role attribute is `name`.
fn select(app: &App, name: &str) -> String {
    if name.starts_with('[') || name.starts_with('#') || name == "body" {
        name.to_owned()
    } else {
        format!("[{}=\"{name}\"]", app.role_attribute)
    }
}

/// What a case does. A name is a role or a selector ([`select`]).
pub enum Action {
    /// Tool-only delivery control: retain real Worker replies until native attention is established.
    HoldWorkerReplies(bool),
    RememberPrintPreview,
    /// Browser PDF of the application-generated print document, saved as base64 evidence.
    CapturePrintPdf(&'static str),
    /// Cell-boundary continuation in the bundled calculation worker, with an intervening Ping.
    WorkerCalculation,
    /// Web-wasm path persona in the bundled calculation worker (OPFS private C:, File System Access
    /// API session mounts in Chromium, OPFS-only + Excel-style refusal in Firefox, dc-8mc10).
    WorkerPathPersona,
    /// A native wheel gesture, with observation of its completed scroll.
    ScrollGrid(i32, i32),
    /// A native wheel gesture over the grid while Control is held.
    ZoomGrid(i32),
    /// Remember actual view/geometry for a later scroll or skin/sheet round trip.
    RememberView(&'static str),
    /// Put a table on the real system clipboard by copying from a temporary external editor.
    ExternalClipboard(&'static str, bool),
    /// DNA OneCalc: types into a grid cell, after clearing it.
    Grid(&'static str, &'static str),
    /// Clears the shared formula field through WebDriver, then sends these keys.
    Formula(&'static str),
    /// Opens the skin-0 route in the same bundled application.
    FormulaLink(&'static str),
    /// Types these keys into the element, without clearing it.
    Keys(&'static str, &'static str),
    /// Holds a modifier while pressing a key in the focused control.
    KeyChord(&'static str, &'static str),
    /// Chooses the option with this value in the select element.
    Choose(&'static str, &'static str),
    /// Clears the field and types this into it.
    Into(&'static str, &'static str),
    /// Opens a disclosure with a real summary click when it is closed.
    OpenDetails(&'static str),
    /// Puts a checkbox in this state by clicking it only when it is not in it, so a case does not
    /// depend on what an earlier case left.
    SetChecked(&'static str, bool),
    /// Clicks the element.
    Click(&'static str),
    /// Two real pointer clicks at the element's centre.
    DoubleClick(&'static str),
    /// Hold the primary pointer button at an element for this many milliseconds.
    HeldClick(&'static str, u32),
    ContextClick(&'static str, bool),
    /// Reload the actual application, preserving browser personal templates.
    Reload,
    /// Two real clicks on a trailing row or column header boundary.
    DoubleClickEdge(&'static str, bool),
    ShiftDoubleClickEdge(&'static str, bool),
    CtrlClick(&'static str),
    /// Click the element with Shift held.
    ShiftClick(&'static str),
    /// Drag beyond the grid and hold, using real pointer actions.
    DragOutside(&'static str),
    /// An explicit discard decision when replacing a smoke fixture; clean work needs none.
    DiscardReplacement,
    /// Only files in this browser session's own temporary download folder.
    ClearDownloads,
    /// Write a session workbook into the downloads folder, as a file a person might open: its
    /// name and its one formula's text as the file spells it (`_xlfn.SEQUENCE(2,2)`), at H1.
    WriteSession(&'static str, &'static str),
    /// Like [`Action::WriteSession`], with a plain formula (a legacy formula as a file stores it)
    /// over the constants A1 = 3 and A2 = 4.
    WritePlainSession(&'static str, &'static str),
    /// Generate one Design Book cast workbook in the browser session's download folder.
    WriteCast(&'static str),
    /// Write these bytes into the downloads folder under this name (a file that is no workbook).
    WriteDownload(&'static str, &'static [u8]),
    UploadDownload(&'static str),
    UploadDownloadTo(&'static str, &'static str),
    /// Prepare an explicitly manual cache fixture with the existing package-part editor.
    ManualDownloadFixture,
    ProtectedDownloadFixture,
    /// Import a documented OOXML view using the existing package-part fixture editor.
    ViewDownloadFixture(&'static str),
    /// The same view-part editor applied to a named downloaded workbook.
    ViewDownloadFixtureFor(&'static str, &'static str),
    StyledFixture,
    AlignmentFixture,
    ValidationFixture(&'static str),
    /// Observe delayed external events in fault cases.
    PauseMillis(u64),
    /// Read-only snapshot of the actual plan before a presentation event.
    RememberPresentation,
    /// Synthetic FontFaceSet completion exercises the browser adapter, without fetching a font.
    FontLoaded,
    /// Load an installed font through FontFaceSet and require its real browser completion event.
    LoadLocalFont,
    /// Load a real face under the family authored on the retained font-reflow fixture cell.
    LoadAppliedFont,
    /// A real pointer drag between two rendered elements.
    Drag(&'static str, &'static str),
    /// A real pointer drag between two rendered elements while Control is held.
    CtrlDrag(&'static str, &'static str),
    ShiftDrag(&'static str, &'static str),
    RightDrag(&'static str, &'static str),
    DragToCell(&'static str, u32, &'static str),
    /// Drag the existing selection border, with optional Ctrl-copy or Escape cancellation.
    DragSelectionToCell(u32, &'static str, bool, bool),
    /// Shift-drag the selection border. A preview selector cancels with Escape once it appears.
    InsertSelectionAt(u32, &'static str, Option<&'static str>),
    /// Drag the selected worksheet range's border with the right mouse button.
    RightDragSelectionToCell(u32, &'static str),
    /// Keep the selection border held while Alt-hovering a worksheet tab, then drop on that sheet.
    DragSelectionAcrossSheet(&'static str, Option<&'static str>),
    /// Move a scrollbar thumb using the primary pointer and check the page while held.
    DragThumb(&'static str, bool, Check),
    /// Drag a visible trailing header edge, optionally cancelling before release.
    ResizeHeader(&'static str, bool, i32, bool),
    SetPainter(&'static str),
    /// Synthetic IME events exercise the composition boundary; this is not a device IME test.
    Composing(&'static str, &'static str),
    CompositionEnd(&'static str),
    /// Wait for a worker-backed projection before the next gesture.
    Wait(Check),
    /// Wait for a complete generation on a large fixture.
    WaitWorkbook(Check),
    /// Chooses this file (relative to the workspace root) in the file input.
    Upload(&'static str, &'static str),
    /// Reuse a retained fixture with a different test-owned file identity.
    UploadAs(&'static str, &'static str, &'static str),
    /// Sets the browser window's size (WebDriver's Set Window Rect): a narrow screen (dc-xib).
    Window(u32, u32),
    /// Scrolls the element to this top and left offset, as a person's wheel or finger would move it,
    /// (the checks that follow wait for what the scroll event draws).
    ScrollTo(&'static str, i32, i32),
}

/// What a case expects the page to show. A name is a role or a selector ([`select`]).
pub enum Check {
    PrintRefreshed,
    /// Completed browser print frame, physical page rule and decoded drawings.
    PrintDocument(usize),
    /// Browser visibility, including closed native disclosure contents (not viewport clipping).
    Rendered(&'static str, bool),
    /// Read an actual session-owned OneCalc session workbook download through the codec: a field
    /// of the session it holds (`/formula`, `/array`, `/sheet`, `/cell/A1`, `/locale`,
    /// `/number-format`, `/cached`).
    DownloadedSession(&'static str, &'static str, &'static str),
    /// Retained XML in an actual browser XLSX download, using the shared package reader.
    DownloadedPartContains(&'static str, &'static str, &'static str),
    /// Exact semantic field from the renderer's live RenderPlan.
    PlanCell(&'static str, &'static str, &'static str),
    PlanAbsent(&'static str),
    PlanReady,
    PainterStable,
    HeaderHeightRetained,
    MinHeight(&'static str, u32),
    MaxWidth(&'static str, u32),
    CanvasInk(&'static str),
    MergedCell(&'static str, u32, u32),
    Editability(&'static str, bool),
    FontReflow(&'static str),
    ActiveSemantic(&'static str),
    /// Actual painted hash mask fits; adding one more glyph would overflow its content box.
    HashMask(&'static str),
    /// A named layout input changed, values and command count stayed fixed, and the plan rebuilt.
    PresentationChanged(&'static str),
    PinnedCell,
    /// Actual text bounds relative to its physical column, row and stored padding.
    Aligned(&'static str, &'static str, &'static str),
    /// Overflow stops at these physical column boundaries, irrespective of pixel widths.
    Spill(&'static str, &'static str, &'static str),
    Before(&'static str, &'static str),
    ViewRetained,
    FitsText(&'static str),
    TextBounds(&'static str),
    TextContains(&'static str, &'static str),
    /// The element's text.
    Text(&'static str, &'static str),
    /// The element's text starts with this.
    Starts(&'static str, &'static str),
    /// The list items under the element, in order.
    Items(&'static str, &'static [&'static str]),
    /// The element contains a list item starting with this text.
    Contains(&'static str, &'static str),
    /// No element is selected.
    Absent(&'static str),
    /// The field's value.
    Value(&'static str, &'static str),
    /// The field's actual native selected substring.
    SelectedText(&'static str, &'static str),
    /// The element owns keyboard focus.
    Focused(&'static str),
    /// Browser accessibility computation through the standard WebDriver endpoints.
    Role(&'static str, &'static str),
    Name(&'static str, &'static str),
    /// The whole element fits within the viewport, with rendered, reachable content.
    Reachable(&'static str),
    /// The browser hit test reaches the element's centre, including ancestor clipping.
    HitTarget(&'static str),
    /// The child fits wholly inside a clipping region.
    Contained(&'static str, &'static str),
    /// The selected element's solid text/background colours meet WCAG's normal-text ratio.
    Contrast(&'static str),
    Bounded(&'static str, usize),
    Count(&'static str, usize),
    ActiveDescendant(&'static str),
    DragExtended,
    PageAligned { horizontal: bool },
    ScrollAtEnd,
    /// The element's attribute.
    Attr(&'static str, &'static str, &'static str),
    /// The element's inline style sets each of these declarations (`"left:4px;color:#ff0000"`),
    /// compared as the browser holds them: each value is read back from the element's style and
    /// from a probe element given the expected value, so `#ff0000` and `rgb(255, 0, 0)` agree.
    /// The skins set styles through the CSS object model (dc-xib), whose serialisation is the
    /// browser's own.
    Style(&'static str, &'static str),
    /// The element's computed style has each of these declarations, compared as [`Check::Style`]
    /// compares (a probe element in the page gives the expected value its computed form).
    Computed(&'static str, &'static str),
    /// The page fits the window's width: no horizontal scroll of the document.
    Fits,
    /// The page's viewport is at most this many pixels wide (a narrow-screen case really is one).
    Narrow(u32),
    /// The page's wasm shadow stack (its module's memory in the named window global, its top in the
    /// root's `data-dna-stack-top`) is at least this many bytes, and the deepest point it has
    /// reached (the lowest memory that is not zero: the stack grows down from its top) spent at
    /// most half of it (dc-0f1k.9: a 1 MiB stack was 99% spent when the mount crashed).
    StackMargin(&'static str, u64),
    /// DNA OneCalc: the array result's cells, row by row.
    Array(&'static [&'static [&'static str]]),
    /// DNA OneCalc: the text of the highlighted run with this role.
    Highlighted(&'static str, &'static str),
    /// The element's scroll offset from the top, in whole pixels (`body` is the page).
    ScrollTop(&'static str, i64),
    /// The system clipboard's plain text, read back through a real paste into a probe field, starts
    /// with this (line ends compared as LF).
    Clipboard(&'static str),
    /// The text of a browser download contains this.
    DownloadedText(&'static str, &'static str),
    /// The assertion in words, followed by a JavaScript expression that should be true.
    Js(&'static str, &'static str),
}

pub struct Case {
    name: &'static str,
    actions: &'static [Action],
    checks: &'static [Check],
}

/// A cell of DNA Calc's grid, by its address.
macro_rules! cell {
    ($address:literal) => {
        concat!("[data-dnacalc=\"cell\"][data-cell=\"", $address, "\"]")
    };
}

#[path = "../../../apps/dna-calc/tests/smoke/cases.rs"]
mod calc_cases;
#[path = "../../../apps/dna-onecalc/tests/smoke/cases.rs"]
mod onecalc_cases;
use calc_cases::{CALC_CASES, CALC_GROUPS, CALC_LATENCY_CASES, CALC_WORKER_FAULT_CASES};
use onecalc_cases::{ONECALC_CASES, ONECALC_GROUPS};
#[path = "../../../apps/dna-calc-preview/tests/smoke/cases.rs"]
mod preview_cases;
use preview_cases::{PREVIEW_CASES, PREVIEW_GROUPS, PREVIEW_LATENCY_CASES, PREVIEW_LATENCY_GROUPS};
const BAR: &str = "[data-onecalc=\"formula\"]";

const READ_PLANS: &str = r#"var plans=Object.values(window.__dnacalcRenderPlans||{}).map(f=>{try{return JSON.parse(f());}catch(e){return null;}}).filter(s=>s&&s.active&&s.plan&&s.plan.publication&&!s.plan.interrupted);"#;

fn observe(app: &App, session: &Session, check: &Check) -> Result<Value, String> {
    if let Some(value) = renderer::core_observation(app, session, check)? {
        return Ok(value);
    }
    let q = |name: &str| {
        format!(
            "document.querySelector('{}')",
            select(app, name).replace('\'', "\\'")
        )
    };
    if let Check::Role(name, _) | Check::Name(name, _) = check {
        let element = session.element(&select(app, name))?;
        let endpoint = if matches!(check, Check::Role(..)) {
            "computedrole"
        } else {
            "computedlabel"
        };
        return webdriver(
            session.port,
            "GET",
            &format!("/session/{}/element/{element}/{endpoint}", session.id),
            None,
        );
    }
    if let Check::DownloadedSession(name, field, _) = check {
        let bytes = fs::read(session.downloads.join(name)).map_err(|e| e.to_string())?;
        return session_field(&bytes, field).map(Value::String);
    }
    if let Check::DownloadedPartContains(name, part, _) = check {
        let bytes = fs::read(session.downloads.join(name)).map_err(|e| e.to_string())?;
        let parts = crate::oracle_cases::package_parts(&bytes)?;
        let text = std::str::from_utf8(parts.get(*part).ok_or("download has no requested part")?)
            .map_err(|e| e.to_string())?;
        return Ok(Value::String(text.into()));
    }
    if let Check::DownloadedText(name, _) = check {
        let bytes = fs::read(session.downloads.join(name)).map_err(|e| e.to_string())?;
        return Ok(Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    }
    if let Check::Clipboard(_) = check {
        return clipboard_text(session);
    }
    let script = match check {
        Check::PrintRefreshed=>"const h=window.__dcPrintHold,p=document.querySelector('[data-dnacalc=print-workspace]'),c=p?.querySelector('canvas');return !!h&&!!p?.dataset.printEpoch&&p.dataset.printEpoch!==h.epoch&&!!c&&c.getAttribute('aria-label')!==h.values;".into(),
        Check::PrintDocument(pages)=>format!("const d=document.querySelector('#dc-print-frame')?.contentDocument;return !!d&&d.body.dataset.dnacalcPrintReady==='true'&&d.querySelectorAll('[data-dnacalc=print-page]').length==={pages}&&Array.from(d.images).length>0&&Array.from(d.images).every(i=>i.complete&&i.naturalWidth>0)&&Array.from(d.styleSheets).some(s=>Array.from(s.cssRules).some(r=>r.type===6&&r.cssText.includes('size:')));"),

        Check::MinHeight(name, pixels) => format!("var e={};return !!e&&e.getBoundingClientRect().height>={};",q(name),pixels),
        Check::Rendered(name, _) => format!("var e={};return e?e.checkVisibility():false;",q(name)),
        Check::DownloadedSession(..)
        | Check::DownloadedPartContains(..)
        | Check::DownloadedText(..)
        | Check::Clipboard(_) => unreachable!(),
        Check::HeaderHeightRetained => "var h=document.querySelector('.dc-mast')?.getBoundingClientRect().height,b=window.__dcHeaderHeight;return typeof h==='number'&&typeof b==='number'&&Math.abs(h-b)<1;".to_owned(),
        Check::PainterStable => format!("{READ_PLANS}return JSON.stringify(window.__dcPresentation)===JSON.stringify(plans[0]);"),
        Check::HashMask(address) => {
            let address = serde_json::to_string(address).unwrap();
            format!(r#"var e=document.querySelector('[data-dnacalc=cell][data-cell='+{address}+']'),t=e?.querySelector('.dc-cell-text');if(!e||!t||!/^#+$/.test(t.textContent))return false;var s=getComputedStyle(e),capacity=e.clientWidth-parseFloat(s.paddingLeft)-parseFloat(s.paddingRight),have=t.getBoundingClientRect().width,probe=document.createElement('span');probe.className='dc-fit-measure';probe.style.setProperty('font',s.font);probe.style.setProperty('white-space','pre');probe.textContent=t.textContent+'#';document.body.appendChild(probe);var unit=t.querySelector("span span"),extra=unit?(t.textContent.length+1)*unit.getBoundingClientRect().width:probe.getBoundingClientRect().width;probe.remove();return have<=capacity+0.1&&extra>capacity+0.1;"#)
        }
        Check::ActiveSemantic(address) => {
            let address = serde_json::to_string(address).unwrap();
            format!("{READ_PLANS}var p=plans[0],a=p?.plan.semantic_rows.flatMap(r=>r.cells).filter(c=>c.active),g=document.querySelector('[data-dnacalc=grid][data-grid-active=true]');return a?.length===1&&a[0].address==={address}&&g?.getAttribute('aria-activedescendant')==='dc-grid-cell-'+p.pane+'-'+a[0].row+'-'+a[0].col;")
        }
        Check::MergedCell(address, rows, cols) => {
            let address = serde_json::to_string(address).unwrap();
            format!(r#"{READ_PLANS}var p=plans[0],cells=p?.plan.cells.filter(c=>c.address==={address}),semantic=p?.plan.semantic_rows.flatMap(r=>r.cells),s=semantic?.find(c=>c.address==={address});if(!s||!cells.length)return {{ok:false}};
            var covered=semantic.filter(c=>c.row>=s.row&&c.row<s.row+{rows}&&c.col>=s.col&&c.col<s.col+{cols}),e=document.getElementById('dc-grid-cell-'+p.pane+'-'+s.row+'-'+s.col);
            return {{ok:cells.every(c=>c.row_span==={rows}&&c.col_span==={cols}&&c.anchor.w>0&&c.anchor.h>0)&&s.row_span==={rows}&&s.col_span==={cols}&&covered.length===1&&e?.getAttribute('aria-rowspan')==='{rows}'&&e?.getAttribute('aria-colspan')==='{cols}',paint:cells,semantic:s,covered:covered.map(c=>c.address)}};"#)
        }
        Check::Editability(address, allowed) => {
            let address = serde_json::to_string(address).unwrap();
            format!(r#"{READ_PLANS}var p=plans[0],s=p?.plan.semantic_rows.flatMap(r=>r.cells).find(c=>c.address==={address}),cells=p?.plan.cells.filter(c=>c.address==={address});if(!s)return {{ok:false}};var e=document.getElementById('dc-grid-cell-'+p.pane+'-'+s.row+'-'+s.col),a=s.editability;return {{ok:a.checked&&a.can_begin==={allowed}&&({allowed}||!!a.refusal)&&cells.every(c=>JSON.stringify(c.editability)===JSON.stringify(a))&&e?.getAttribute('aria-readonly')===String(!{allowed}),semantic:s}};"#)
        }
        Check::FontReflow(address) => {
            let address = serde_json::to_string(address).unwrap();
            format!(r#"{READ_PLANS}var a=window.__dcPresentation?.plan.cells.find(c=>c.address==={address}),b=plans[0]?.plan.cells.find(c=>c.address==={address}),e=document.querySelector('[data-dnacalc=cell][data-cell='+{address}+'] .dc-cell-text'),before=window.__dcTextBounds?.[{address}],after=e?.getBoundingClientRect().width;
            return {{ok:!!a&&!!b&&a.text_measured&&b.text_measured&&a.shown.text===b.shown.text&&Math.abs(b.text_advance-a.text_advance)>1&&b.rect.w>a.rect.w&&Number.isFinite(before)&&Math.abs(after-before)>1&&Math.abs(after-b.text_advance)<1&&getComputedStyle(e).fontFamily.includes('DnacalcReflow')&&window.__dcAppliedFont?.trusted===true,before:a,after:b,dom_before:before,dom_after:after}};"#)
        }
        Check::CanvasInk(address) => {
            if address.starts_with('[') {
                let selector=serde_json::to_string(address).unwrap();
                return session.script(&format!("const c=document.querySelector({selector});if(!c||!c.width||!c.height)return false;const d=c.getContext('2d').getImageData(0,0,c.width,c.height).data;for(let i=0;i<d.length;i+=4)if(d[i+3]>0&&Math.min(d[i],d[i+1],d[i+2])<160)return true;return false;"));
            }

            let address=serde_json::to_string(address).unwrap();
            format!(r#"{READ_PLANS}var p=plans[0]?.plan,c=p?.cells.find(c=>c.address==={address}),g=document.querySelector('[data-dnacalc=grid][data-grid-active=true]'),canvas=g?.querySelector('canvas');if(!c||!canvas||g.dataset.painter!=='canvas')return false;
            var r=c.anchor,d=devicePixelRatio,ctx=canvas.getContext('2d'),data=ctx.getImageData(Math.ceil((r.x+4)*d),Math.ceil((r.y+2)*d),Math.max(1,Math.floor((r.w-8)*d)),Math.max(1,Math.floor((r.h-4)*d))).data;
            var colors=new Set();for(var i=0;i<data.length;i+=4)colors.add([data[i],data[i+1],data[i+2],data[i+3]].join(','));return colors.size>4;"#)
        }

        Check::PlanCell(address, field, _) => {
            let address=serde_json::to_string(address).unwrap(); let field=serde_json::to_string(field).unwrap();
            format!("{READ_PLANS}var c=plans.flatMap(s=>s.plan.cells).find(c=>c.address==={address});if(!c)return null;var v={field}.split('.').reduce((v,k)=>v?.[k],c.shown);return typeof v==='boolean'||typeof v==='number'?String(v):v;")
        }
        Check::PlanAbsent(address) => {
            let address=serde_json::to_string(address).unwrap();
            format!("{READ_PLANS}return plans.length>0&&plans.every(s=>!s.plan.cells.some(c=>c.address==={address}));")
        }
        Check::PlanReady => format!("{READ_PLANS}return plans.length===1&&plans[0].pending===0&&!plans[0].plan.interrupted;"),
        Check::PresentationChanged(cause) => {
            let cause=serde_json::to_string(cause).unwrap();
            format!(r#"{READ_PLANS}var a=window.__dcPresentation,b=plans[0];if(!a||!b||b.pending)return {{ok:false,held:a,seen:b}};
            var x=a.plan,y=b.plan,cause={cause};var values=p=>p.cells.map(c=>[c.address,c.shown.text,c.shown.kind,c.shown.provenance,c.shown.formula,c.shown.format]);
            var input=cause==='resize'?(x.viewport.width!==y.viewport.width||x.viewport.height!==y.viewport.height):cause==='zoom'?x.scale!==y.scale:y.presentation.fonts>x.presentation.fonts;
            var same=a.commands===b.commands&&x.publication.workbook===y.publication.workbook&&x.publication.revision===y.publication.revision&&JSON.stringify(x.publication.calculation_through)===JSON.stringify(y.publication.calculation_through)&&JSON.stringify(values(x))===JSON.stringify(values(y));
            return {{ok:input&&same&&y.presentation.epoch>x.presentation.epoch,cause,input,same,held:a,seen:b}};"#)
        }
        Check::Spill(name, first, last) => {
            let first = serde_json::to_string(first).unwrap();
            let last = serde_json::to_string(last).unwrap();
            format!("var e={},a=document.querySelector('[data-dnacalc=column-header][data-column='+{first}+']'),b=document.querySelector('[data-dnacalc=column-header][data-column='+{last}+']');if(!e||!a||!b)return false;var r=e.getBoundingClientRect();return Math.abs(r.left-a.getBoundingClientRect().left)<1&&Math.abs(r.right-b.getBoundingClientRect().right)<1;",q(name))
        }
        Check::Aligned(name, horizontal, vertical) => {
            let h = serde_json::to_string(horizontal).unwrap();
            let v = serde_json::to_string(vertical).unwrap();
            format!(r#"var e={};if(!e)return false;var t=e.querySelector('.dc-cell-text'),r=e.getBoundingClientRect(),s=getComputedStyle(e),c=e.dataset.cell.match(/[A-Z]+/)[0],a=document.querySelector('[data-dnacalc=column-header][data-column='+c+']')?.getBoundingClientRect();if(!t||!a)return false;var b=t.getBoundingClientRect(),h={h},v={v},ok=true;
            if(h==='left')ok=Math.abs(b.left-(r.left+parseFloat(s.paddingLeft)))<1;
            if(h==='right')ok=Math.abs(b.right-(r.right-parseFloat(s.paddingRight)))<1;
            if(h==='center')ok=Math.abs((b.left+b.right-a.left-a.right)/2)<1;
            if(h.startsWith('across:')){{var z=document.querySelector('[data-dnacalc=column-header][data-column='+h.slice(7)+']')?.getBoundingClientRect();ok=!!z&&Math.abs((b.left+b.right-a.left-z.right)/2)<1;}}
            if(h==='spread'){{var w=document.createTreeWalker(t,NodeFilter.SHOW_TEXT),nodes=[];while(w.nextNode())if(w.currentNode.textContent.length)nodes.push(w.currentNode);if(!nodes.length)return false;var f=document.createRange(),l=document.createRange(),n=nodes[0],m=nodes[nodes.length-1];f.setStart(n,0);f.setEnd(n,1);l.setStart(m,m.length-1);l.setEnd(m,m.length);ok=Math.abs(f.getBoundingClientRect().left-r.left-parseFloat(s.paddingLeft))<1&&Math.abs(l.getBoundingClientRect().right-r.right+parseFloat(s.paddingRight))<1;}}
            var ts=getComputedStyle(t),fontProbe=document.createElement('canvas').getContext('2d');fontProbe.font=[s.fontStyle,s.fontWeight,s.fontSize,s.fontFamily].join(' ');var fm=fontProbe.measureText('Mg'),shift=ts.whiteSpace==='pre'&&ts.transform==='none'&&!t.textContent.includes('\n')?(fm.fontBoundingBoxAscent+fm.fontBoundingBoxDescent-parseFloat(s.fontSize))/2:0;
            if(v==='top')ok=ok&&Math.abs(b.top-r.top-parseFloat(s.paddingTop)-shift)<1;
            if(v==='bottom')ok=ok&&Math.abs(b.bottom-r.bottom+parseFloat(s.paddingBottom)+shift)<1;
            if(v==='center')ok=ok&&Math.abs((b.top+b.bottom-r.top-r.bottom)/2)<1;
            if(v==='justify'||v==='distributed'){{var lines=[...t.children].map(x=>x.getBoundingClientRect());ok=ok&&lines.length>1;var gap=lines.length>1?lines[1].top-lines[0].bottom:0;ok=ok&&gap>1&&lines.slice(1).every((l,i)=>Math.abs(l.top-lines[i].bottom-gap)<1);if(v==='justify')ok=ok&&Math.abs(lines[0].top-r.top)<1&&Math.abs(lines.at(-1).bottom-r.bottom)<1;else ok=ok&&lines[0].top>r.top+1&&lines.at(-1).bottom<r.bottom-1&&Math.abs(lines[0].top-r.top-(r.bottom-lines.at(-1).bottom))<1;}}
            return ok;"#,q(name))
        }
        Check::Before(first, last) => {
            let a = serde_json::to_string(&select(app, first)).unwrap();
            let b = serde_json::to_string(&select(app, last)).unwrap();
            format!(
                "var a=document.querySelector({a}),b=document.querySelector({b});return !!a&&!!b&&a.getBoundingClientRect().top<b.getBoundingClientRect().top;"
            )
        }

        Check::PinnedCell | Check::ViewRetained => {
            let pinned=matches!(check,Check::PinnedCell);
            format!(r#"var g=document.querySelector('[data-dnacalc=grid]'),key=document.querySelector('[data-dnacalc=sheet-tab][aria-selected=true]')?.dataset.sheet,h=(window.__dcViews||{{}})[key];if(!g||!h)return {{ok:false}};var e=document.querySelector(h.selector),r=e?.getBoundingClientRect()||window.__rendererCoreCheck?.({{op:'rect',selector:h.selector}}).seen;if(!r)return {{ok:false,held:h}};var b=g.getBoundingClientRect(),s={{x:r.left-b.left,y:r.top-b.top,w:r.width,h:r.height,left:g.scrollLeft,top:g.scrollTop,zoom:document.querySelector('[data-dnacalc=zoom]')?.textContent,address:document.querySelector('[data-dnacalc=name-box]')?.value}};var same=['x','y','w','h'].every(k=>Math.abs(s[k]-h[k])<2);return {{ok:same&&({}),held:h,seen:s}};"#,
                if pinned {"s.left>h.left+1&&s.top>h.top+1"} else {"Math.abs(s.left-h.left)<2&&Math.abs(s.top-h.top)<2&&s.zoom===h.zoom&&s.address===h.address"})
        }
        Check::TextBounds(name)=>format!("var e={};if(!e)return false;var t=e.querySelector('.dc-cell-text');if(!t)return false;var a=e.getBoundingClientRect(),b=t.getBoundingClientRect();return b.left>=a.left-1&&b.right<=a.right+1&&b.top>=a.top-1&&b.bottom<=a.bottom+1;",q(name)),
        Check::MaxWidth(name,_) => format!("var e={};return e?e.getBoundingClientRect().width:null;",q(name)),
        Check::FitsText(name) => format!("var e={};if(!e)return null;var s=getComputedStyle(e),c=document.createElement('canvas').getContext('2d');c.font=s.font;var t=e.querySelector('.dc-cell-text');return [t?t.getBoundingClientRect().width:c.measureText(e.value||e.textContent).width,e.clientWidth-parseFloat(s.paddingLeft)-parseFloat(s.paddingRight)];",q(name)),
        Check::Role(..) | Check::Name(..) => unreachable!(),
        Check::DragExtended => "var g=document.querySelector('[data-dnacalc=grid]'),s=document.querySelector('[data-dnacalc=selection]');if(!g||!s)return false;var a=s.dataset.area, n=Number(a.split(':')[1]?.match(/[0-9]+$/)?.[0]);return a.startsWith('A1:')&&n>g.querySelectorAll('[role=row]').length&&g.scrollTop>0;".to_owned(),
        Check::PageAligned { horizontal } => {
            let aligned = if *horizontal {
                "r.left>b.left+80&&r.right<b.right-20&&\
                 g.scrollLeft>g.clientWidth-2*r.width-16&&g.scrollLeft<g.clientWidth"
            } else {
                "r.top>b.top+22&&r.bottom<b.bottom-20&&g.scrollTop>0"
            };
            format!(
                "var g=document.querySelector('[data-dnacalc=grid]');\
                 var a=document.querySelector('[data-dnacalc=active-cell]');\
                 if(!g||!a)return false;\
                 var r=a.getBoundingClientRect(),b=g.getBoundingClientRect();return {aligned};"
            )
        }
        Check::ScrollAtEnd => "var g=document.querySelector('[data-dnacalc=grid]');return !!g&&g.scrollTop>0&&Math.abs(g.scrollHeight-g.clientHeight-g.scrollTop)<3&&g.scrollHeight<=8000001;".to_owned(),
        Check::ActiveDescendant(name) => format!(
            "var e={}; var id=e && e.getAttribute('aria-activedescendant'); var child=id && document.getElementById(id); return !!child && e.contains(child);",
            q(name)
        ),
        Check::Contained(child, parent) => format!(
            "var e={},p={};if(!e||!p)return false;var r=e.getBoundingClientRect(),b=p.getBoundingClientRect();return r.width>0&&r.height>0&&r.left>=b.left-1&&r.top>=b.top-1&&r.right<=b.right+1&&r.bottom<=b.bottom+1;",q(child),q(parent)),
        Check::Reachable(name) => format!(
            "var e={}; if(!e) return false; var r=e.getBoundingClientRect(); return r.width>0 && r.height>0 && r.left>=0 && r.top>=0 && r.right<=innerWidth+1 && r.bottom<=innerHeight+1 && getComputedStyle(e).visibility==='visible';",
            q(name)
        ),
        Check::HitTarget(name) => format!("var e={};if(!e)return false;var r=e.getBoundingClientRect(),hit=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);return !!hit&&e.contains(hit);",q(name)),
        Check::Bounded(name, _) | Check::Count(name,_) => format!(
            "return document.querySelectorAll('{}').length;",
            select(app, name).replace('\'', "\\'")
        ),
        Check::Contrast(name) => format!(
            "var e={}; if(!e) return null; var s=getComputedStyle(e); function lum(c) {{ var v=c.match(/[0-9.]+/g).slice(0,3).map(Number).map(x=>{{x/=255;return x<=0.04045?x/12.92:Math.pow((x+0.055)/1.055,2.4);}}); return v[0]*0.2126+v[1]*0.7152+v[2]*0.0722; }} var a=lum(s.color),b=lum(s.backgroundColor); return (Math.max(a,b)+0.05)/(Math.min(a,b)+0.05);",
            q(name)
        ),
        Check::Text(name, _) | Check::Starts(name, _) | Check::TextContains(name,_) => {
            format!("var e = {}; return e ? e.textContent : null;", q(name))
        }
        Check::Items(name, _) | Check::Contains(name, _) => format!(
            "var e = {}; return e ? Array.from(e.querySelectorAll('li')).map(function (l) {{ return l.textContent; }}) : null;",
            q(name)
        ),
        Check::Absent(name) => format!("return {} === null;", q(name)),
        Check::Value(name, _) => format!("var e = {}; return e ? (e.type===\"checkbox\" ? String(e.checked) : e.value) : null;", q(name)),
        Check::SelectedText(name, _) => format!("var e={};return e&&Number.isInteger(e.selectionStart)&&Number.isInteger(e.selectionEnd)?e.value.slice(e.selectionStart,e.selectionEnd):null;",q(name)),
        Check::Focused(name) => format!("return {} === document.activeElement;", q(name)),
        Check::Attr(name, attribute, _) => format!(
            "var e = {}; return e ? e.getAttribute('{attribute}') : null;",
            q(name)
        ),
        Check::Computed(name, declarations) => format!(
            "var e = {}; if (!e) {{ return null; }} var probe = document.createElement('div'); document.body.appendChild(probe); var out = []; '{declarations}'.split(';').forEach(function (d) {{ var i = d.indexOf(':'); if (i < 0) {{ return; }} var k = d.slice(0, i).trim(); probe.style.setProperty(k, d.slice(i + 1).trim()); out.push([k, getComputedStyle(e).getPropertyValue(k), getComputedStyle(probe).getPropertyValue(k)]); }}); probe.remove(); return out;",
            q(name)
        ),
        Check::Fits => {
            "return [document.documentElement.scrollWidth, window.innerWidth];".to_owned()
        }
        Check::Narrow(_) => "return window.innerWidth;".to_owned(),
        Check::StackMargin(memory, _) => format!(
            "var m=window.{memory},top=parseInt(document.documentElement.getAttribute('data-dna-stack-top'),10);if(!m||!(top>1024))return null;var w=new Uint32Array(m.buffer,0,top>>2),i=1;while(i<w.length&&w[i]===0)i++;return [top,top-i*4];"
        ),
        Check::Style(name, declarations) => format!(
            "var e = {}; if (!e) {{ return null; }} var probe = document.createElement('div'); var out = []; '{declarations}'.split(';').forEach(function (d) {{ var i = d.indexOf(':'); if (i < 0) {{ return; }} var k = d.slice(0, i).trim(); probe.style.setProperty(k, d.slice(i + 1).trim()); out.push([k, e.style.getPropertyValue(k), probe.style.getPropertyValue(k)]); }}); return out;",
            q(name)
        ),
        Check::Array(_) => format!(
            "var e = {}; return e ? Array.from(e.querySelectorAll('tbody tr:not([aria-hidden=true])')).map(function (r) {{ return Array.from(r.querySelectorAll('td')).map(function (c) {{ return c.textContent; }}); }}) : null;",
            q("result-array")
        ),
        Check::Highlighted(role_name, _) => format!(
            "return Array.from(document.querySelectorAll('[data-onecalc=\"highlight\"] [data-role=\"{role_name}\"]')).map(function (s) {{ return s.textContent; }});"
        ),
        Check::ScrollTop(name, _) => format!(
            "var e = {}; return e ? Math.round(e === document.body ? (document.scrollingElement || document.documentElement).scrollTop : e.scrollTop) : null;",
            q(name)
        ),
        Check::Js(_, expression) => format!("return !!({expression});"),
    };
    session.script(&script)
}

fn satisfied(check: &Check, seen: &Value) -> bool {
    match check {
        Check::Rendered(_, expected) => seen.as_bool() == Some(*expected),
        Check::PinnedCell
        | Check::ViewRetained
        | Check::PresentationChanged(_)
        | Check::MergedCell(..)
        | Check::Editability(..)
        | Check::FontReflow(_) => seen.get("ok").and_then(Value::as_bool) == Some(true),
        Check::MaxWidth(_, width) => seen
            .as_f64()
            .is_some_and(|n| n > 0. && n <= f64::from(*width)),
        Check::FitsText(_) => seen.as_array().is_some_and(|v| {
            v[0].as_f64()
                .zip(v[1].as_f64())
                .is_some_and(|(need, have)| need <= have + 1.0)
        }),
        Check::DownloadedSession(_, _, expected)
        | Check::Text(_, expected)
        | Check::PlanCell(_, _, expected)
        | Check::Value(_, expected)
        | Check::SelectedText(_, expected)
        | Check::Attr(_, _, expected)
        | Check::Role(_, expected)
        | Check::Name(_, expected) => seen.as_str() == Some(expected),
        Check::Starts(_, prefix) => seen.as_str().is_some_and(|text| text.starts_with(prefix)),
        Check::TextContains(_, part) | Check::DownloadedPartContains(_, _, part) => {
            seen.as_str().is_some_and(|text| text.contains(part))
        }
        Check::Fits => seen.as_array().is_some_and(|sizes| {
            match (
                sizes.first().and_then(Value::as_f64),
                sizes.get(1).and_then(Value::as_f64),
            ) {
                (Some(scroll), Some(window)) => window > 0.0 && scroll <= window,
                _ => false,
            }
        }),
        Check::Narrow(width) => seen
            .as_f64()
            .is_some_and(|seen| seen > 0.0 && seen <= f64::from(*width)),
        Check::StackMargin(_, least) => seen.as_array().is_some_and(|pair| {
            match (
                pair.first().and_then(Value::as_u64),
                pair.get(1).and_then(Value::as_u64),
            ) {
                (Some(size), Some(used)) => size >= *least && used * 2 <= size,
                _ => false,
            }
        }),
        Check::Style(..) | Check::Computed(..) => seen.as_array().is_some_and(|pairs| {
            !pairs.is_empty()
                && pairs.iter().all(|pair| {
                    pair.get(1)
                        .and_then(Value::as_str)
                        .is_some_and(|seen| !seen.is_empty())
                        && pair.get(1) == pair.get(2)
                })
        }),
        Check::Items(_, expected) => seen.as_array().is_some_and(|items| {
            items.len() == expected.len()
                && items
                    .iter()
                    .zip(expected.iter())
                    .all(|(a, b)| a.as_str() == Some(b))
        }),
        Check::Contains(_, wanted) => seen.as_array().is_some_and(|items| {
            items
                .iter()
                .any(|item| item.as_str().is_some_and(|text| text.starts_with(wanted)))
        }),
        Check::PrintRefreshed
        | Check::PrintDocument(_)
        | Check::Aligned(..)
        | Check::PlanAbsent(_)
        | Check::PlanReady
        | Check::PainterStable
        | Check::HeaderHeightRetained
        | Check::MinHeight(..)
        | Check::CanvasInk(_)
        | Check::ActiveSemantic(_)
        | Check::HashMask(_)
        | Check::Spill(..)
        | Check::TextBounds(_)
        | Check::Before(_, _)
        | Check::Absent(_)
        | Check::Focused(_)
        | Check::Contained(_, _)
        | Check::Reachable(_)
        | Check::HitTarget(_)
        | Check::ActiveDescendant(_)
        | Check::DragExtended
        | Check::PageAligned { .. }
        | Check::ScrollAtEnd => seen.as_bool() == Some(true),
        Check::Contrast(_) => seen.as_f64().is_some_and(|ratio| ratio >= 4.5),
        Check::Count(_, expected) => seen.as_u64() == Some(*expected as u64),
        Check::Bounded(_, limit) => seen
            .as_u64()
            .is_some_and(|count| count > 0 && count <= *limit as u64),
        Check::Array(rows) => seen.as_array().is_some_and(|seen_rows| {
            seen_rows.len() == rows.len()
                && seen_rows.iter().zip(rows.iter()).all(|(seen_row, row)| {
                    seen_row.as_array().is_some_and(|cells| {
                        cells.len() == row.len()
                            && cells
                                .iter()
                                .zip(row.iter())
                                .all(|(a, b)| a.as_str() == Some(b))
                    })
                })
        }),
        Check::Highlighted(_, text) => seen
            .as_array()
            .is_some_and(|runs| runs.iter().any(|run| run.as_str() == Some(text))),
        Check::ScrollTop(_, expected) => seen.as_i64() == Some(*expected),
        Check::Clipboard(prefix) => seen
            .as_str()
            .is_some_and(|text| text.replace("\r\n", "\n").starts_with(&prefix.replace("\r\n", "\n"))),
        Check::DownloadedText(_, part) => seen.as_str().is_some_and(|text| text.contains(part)),
        Check::Js(..) => seen.as_bool() == Some(true),
    }
}

fn describe(check: &Check) -> String {
    match check {
        Check::PrintRefreshed => {
            "recalculation replaces the preview epoch and its printed volatile value".into()
        }
        Check::PrintDocument(pages) => format!(
            "the completed application print document has {pages} physical pages and decoded drawings"
        ),
        Check::Rendered(name, expected) => {
            format!("the browser reports {name} rendered: {expected}")
        }
        Check::DownloadedSession(name, field, expected) => {
            format!("download {name} {field} is {expected:?}")
        }
        Check::DownloadedPartContains(name, part, expected) => {
            format!("download {name} part {part} contains {expected:?}")
        }
        Check::PlanCell(address, field, expected) => {
            format!("RenderPlan {address}.{field} is {expected:?}")
        }
        Check::PlanAbsent(address) => format!("RenderPlan has no painted {address}"),
        Check::PlanReady => {
            "the committed RenderPlan is ready and the transport has no pending requests".into()
        }
        Check::PainterStable => {
            "switching painter preserves the exact committed plan and command count".into()
        }
        Check::CanvasInk(address) => {
            if address.starts_with('[') {
                format!("Canvas2D has a nonwhite drawing in {address}")
            } else {
                format!("Canvas2D has rasterized text in {address}")
            }
        }
        Check::PresentationChanged(cause) => format!(
            "{cause} rebuilds the RenderPlan without changing values, model revision or submitting a workbook command"
        ),
        Check::MergedCell(address, rows, cols) => {
            format!("{address} has one semantic identity and {rows} by {cols} merged paint spans")
        }
        Check::Editability(address, allowed) => format!(
            "{address} has committed host preflight editability {allowed} in paint and accessibility"
        ),
        Check::FontReflow(address) => {
            format!("{address}'s applied real font changes measured and painted width and overflow")
        }
        Check::HashMask(address) => format!(
            "{address}'s painted numeric overflow mask is the largest hash run that fits its actual font"
        ),
        Check::ActiveSemantic(address) => {
            format!("{address} is the one active semantic cell and accessibility descendant")
        }
        Check::Aligned(name, h, v) => {
            format!("{name} text aligns {h}/{v} in its physical source cell")
        }
        Check::Spill(name, first, last) => {
            format!("{name} text clips between columns {first} and {last}")
        }
        Check::MinHeight(name, pixels) => {
            format!("{name} keeps at least {pixels} pixels of visible height")
        }
        Check::HeaderHeightRetained => {
            "the workbook title retains the header's measured height".to_owned()
        }
        Check::Before(first, last) => format!("{first} precedes {last} in the rendered layout"),
        Check::Text(name, expected) => format!("{name} is {expected:?}"),
        Check::Starts(name, prefix) => format!("{name} starts with {prefix:?}"),
        Check::TextContains(name, part) => format!("{name} contains {part:?}"),
        Check::Items(name, expected) => format!("{name} lists {expected:?}"),
        Check::Contains(name, wanted) => format!("{name} has an item starting {wanted:?}"),
        Check::Absent(name) => format!("no {name}"),
        Check::Value(name, expected) => format!("the field {name} holds {expected:?}"),
        Check::SelectedText(name, expected) => {
            format!("the native selection in {name} holds {expected:?}")
        }
        Check::Focused(name) => format!("{name} owns keyboard focus"),
        Check::Role(name, value) => format!("{name} has computed accessibility role {value}"),
        Check::Name(name, value) => format!("{name} has computed accessible name {value}"),
        Check::Reachable(name) => format!("{name} fits within the viewport"),
        Check::HitTarget(name) => format!("the browser hit test reaches {name}"),
        Check::Contained(child, parent) => format!("{child} fits inside {parent}"),
        Check::PinnedCell => {
            "the frozen cell keeps its rectangle while both scroll axes move".to_owned()
        }
        Check::ViewRetained => {
            "the sheet retains its selection, zoom, scroll and active-cell geometry".to_owned()
        }
        Check::TextBounds(name) => format!("{name}'s rendered text fits within its cell"),
        Check::FitsText(name) => format!("{name} displays its complete text"),
        Check::MaxWidth(name, width) => format!("{name} is no wider than {width}px"),
        Check::DragExtended => {
            "selection extends beyond the initial viewport after a real out-of-view drag".to_owned()
        }
        Check::PageAligned { horizontal } => format!(
            "{} moves the viewport and retains an interior active-cell position",
            if *horizontal { "Alt+PageDown" } else { "PageDown" },
        ),
        Check::ScrollAtEnd => {
            "physical scroll reaches the last worksheet row within browser bounds".to_owned()
        }
        Check::Contrast(name) => format!("{name} has text contrast at least 4.5:1"),
        Check::ActiveDescendant(name) => format!("{name} identifies a rendered active descendant"),
        Check::Count(name, expected) => format!("{name} has exactly {expected} elements"),
        Check::Bounded(name, limit) => format!("{name} has between 1 and {limit} elements"),
        Check::Attr(name, attribute, expected) => {
            format!("{name} has {attribute}={expected:?}")
        }
        Check::Style(name, declarations) => format!("{name}'s style sets {declarations:?}"),
        Check::Computed(name, declarations) => format!("{name} is shown with {declarations:?}"),
        Check::Fits => "the page fits the window's width".to_owned(),
        Check::Narrow(width) => format!("the viewport is at most {width} pixels wide"),
        Check::StackMargin(_, least) => format!(
            "the wasm shadow stack is at least {least} bytes and its deepest point spent at most half of it"
        ),
        Check::Array(rows) => format!("result-array is {rows:?}"),
        Check::Highlighted(role_name, text) => format!("{text:?} is highlighted as {role_name}"),
        Check::ScrollTop(name, top) => format!("{name} is scrolled {top} px from its top"),
        Check::Clipboard(text) => format!("the system clipboard's text starts with {text:?}"),
        Check::DownloadedText(name, part) => format!("download {name} contains {part:?}"),
        Check::Js(what, _) => (*what).to_owned(),
    }
}

/// The system clipboard's plain text, read back through a real keyboard paste into a probe field
/// (a paste the keyboard makes needs no clipboard permission).
fn clipboard_text(session: &Session) -> Result<Value, String> {
    session.script("var p=document.createElement('textarea');p.id='dc-clipboard-probe';document.body.appendChild(p);window.__dcClipboardSeen=null;window.__dcClipboardPaste=function(e){if(document.activeElement===p){window.__dcClipboardSeen=e.clipboardData.getData('text/plain');e.preventDefault();}};document.addEventListener('paste',window.__dcClipboardPaste,true);p.focus();return null;")?;
    let pasted = session.keys("#dc-clipboard-probe", "\u{E009}v\u{E000}");
    let seen = session.script("return window.__dcClipboardSeen;");
    session.script("document.removeEventListener('paste',window.__dcClipboardPaste,true);delete window.__dcClipboardPaste;delete window.__dcClipboardSeen;document.querySelector('#dc-clipboard-probe')?.remove();return null;")?;
    pasted?;
    seen
}

/// The page's fault record: the app's panic message and every uncaught error it recorded.
fn faults(app: &App, session: &Session) -> Result<Vec<String>, String> {
    let seen = session.script(&format!(
        "var out = []; var p = document.documentElement.getAttribute('{}'); if (p !== null) {{ out.push('panic: ' + p); }} (window.{} || ['the page has no fault record']).forEach(function (f) {{ out.push(f); }}); return out;",
        app.panic_attribute, app.faults
    ))?;
    Ok(seen
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_owned())
                .collect()
        })
        .unwrap_or_else(|| vec![format!("the fault record is not a list: {seen}")]))
}

fn capture_print_pdf(
    session: &Session,
    name: &str,
    width_cm: f64,
    height_cm: f64,
    prefer_css_page_size: bool,
) -> Result<(), String> {
    // The desktop WebView2 is headful and answers the DevTools operation used by WebDriver Print.
    let pdf = if session.attached {
        session.post("/goog/cdp/execute", json!({
            "cmd": "Page.printToPDF",
            "params": {
                "printBackground": true, "scale": 1, "landscape": false,
                "paperWidth": width_cm / 2.54, "paperHeight": height_cm / 2.54,
                "marginTop": 0, "marginBottom": 0, "marginLeft": 0, "marginRight": 0,
                "preferCSSPageSize": prefer_css_page_size,
            }
        }))?["data"].clone()
    } else {
        session.post("/print", json!({
            "background": true, "shrinkToFit": false, "scale": 1, "orientation": "portrait",
            "page": { "width": width_cm, "height": height_cm },
            "margin": { "top": 0, "bottom": 0, "left": 0, "right": 0 },
        }))?
    };
    let encoded = pdf
        .as_str()
        .filter(|s| s.starts_with("JVBERi0") && s.len() <= 48_000_000)
        .ok_or("Browser Print did not return a bounded PDF")?;
    let path = session
        .downloads
        .parent()
        .ok_or("Print capture folder")?
        .join(format!("print-{}-{name}", session.id));
    fs::write(&path, encoded).map_err(|e| e.to_string())?;
    println!("DNACALC browser PDF {}", path.display());
    Ok(())
}

fn act(ws: &Workspace, app: &App, session: &Session, action: &Action) -> Result<(), String> {
    match action {
        Action::WorkerCalculation => {
            let result = session.script(&calc_cases::fixtures::calculation_script())?;
            println!("{} WORKER finite calculation: {result}", app.label);
            Ok(())
        }
        Action::WorkerPathPersona => {
            let result = session.script(calc_cases::fixtures::path_persona_script())?;
            println!("{} WORKER browser path persona: {result}", app.label);
            Ok(())
        }
        Action::FormulaLink(fragment) => {
            let fragment = serde_json::to_string(fragment).expect("a serializable fragment");
            let url = session.script(&format!(
                "const url = new URL(location.href); url.searchParams.delete('skin'); url.hash = {fragment}; return url.href;"
            ))?;
            start_group(app, session, url.as_str().ok_or("No formula preview URL")?)
        }
        Action::Reload => {
            let url = session
                .script("return window.location.href;")?
                .as_str()
                .ok_or("No page URL")?
                .to_owned();
            session.post("/url", json!({"url":url}))?;
            Ok(())
        }
        Action::RememberView(name) => {
            // Name-box navigation resolves through the worker. Capture the selected view only
            // after that reply, rather than the input's temporary, still-typed range text.
            if let Some(reason) = wait_for(
                app,
                session,
                &Check::Absent("[data-dnacalc=skin-grid][disabled]"),
                settle(),
            ) {
                return Err(reason);
            }
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            let canvas_rect = renderer::cell_rect(app, session, name)?.unwrap_or(Value::Null);
            session.script(&format!(r#"var g=document.querySelector('[data-dnacalc=grid]'),e=document.querySelector({selector}),r=e?e.getBoundingClientRect():{canvas_rect},b=g.getBoundingClientRect(),key=document.querySelector('[data-dnacalc=sheet-tab][aria-selected=true]').dataset.sheet;window.__dcViews=window.__dcViews||{{}};window.__dcViews[key]={{selector:{selector},x:r.left-b.left,y:r.top-b.top,w:r.width,h:r.height,left:g.scrollLeft,top:g.scrollTop,zoom:document.querySelector('[data-dnacalc=zoom]').textContent,address:document.querySelector('[data-dnacalc=name-box]').value}};return null;"#))?;
            Ok(())
        }
        Action::ScrollGrid(dx, dy) => {
            let before=session.script("var g=document.querySelector('[data-dnacalc=grid]'),r=g.getBoundingClientRect();return [g.scrollLeft,g.scrollTop,Math.round(r.left+r.width/2),Math.round(r.top+r.height/2)];")?;
            session.post("/actions",json!({"actions":[{"type":"wheel","id":"wheel","actions":[{"type":"scroll","x":before[2],"y":before[3],"deltaX":dx,"deltaY":dy,"duration":100}]}]}))?;
            let start = Instant::now();
            let mut stable = Instant::now();
            let mut last = Value::Null;
            while start.elapsed() < settle() {
                let after=session.script("var g=document.querySelector('[data-dnacalc=grid]'),r=g.querySelector('[data-dnacalc=active-cell]')?.getBoundingClientRect();return [g.scrollLeft,g.scrollTop,r?.left,r?.top];")?;
                if last != after {
                    stable = Instant::now();
                    last = after.clone();
                }
                if (*dx == 0 || after[0] != before[0])
                    && (*dy == 0 || after[1] != before[1])
                    && stable.elapsed() >= Duration::from_millis(100)
                {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err("The wheel gesture did not settle after scrolling the worksheet".to_owned())
        }
        Action::ZoomGrid(dy) => {
            let grid = if app.key == "classic-preview" {
                "[data-dnacalc=grid]"
            } else {
                "[data-dnacalc=grid][data-grid-active=true]"
            };
            let center = session.script(&format!(
                "const grid = document.querySelector('{grid}');
                 const r = grid.getBoundingClientRect();
                 return [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)];",
            ))?;
            session.post("/actions", json!({"actions":[
                {"type":"key","id":"modifiers","actions":[{"type":"keyDown","value":"\u{E009}"},{"type":"pause"},{"type":"keyUp","value":"\u{E009}"}]},
                {"type":"wheel","id":"wheel","actions":[{"type":"pause"},{"type":"scroll","x":center[0],"y":center[1],"deltaX":0,"deltaY":dy}]}
            ]}))?;
            Ok(())
        }
        Action::Grid(cell, text) => {
            let css = format!("{}[data-cell=\"{cell}\"]", select(app, "grid-cell"));
            reveal(session, &css)?;
            session.clear(&css)?;
            session.keys(&css, text)
        }
        Action::Formula(text) => {
            let css = "[data-onecalc=\"formula\"]";
            session.clear(css)?;
            session.keys(css, text)
        }
        Action::Keys(name, keys) => session.keys(&select(app, name), keys),
        Action::ExternalClipboard(text, html) => {
            // Finish the preceding app command before focusing this external source editor:
            // a queued Go To reply would otherwise legitimately restore grid focus during Copy.
            if let Some(reason) = wait_for(
                app,
                session,
                &Check::Absent("[data-dnacalc=skin-grid][disabled]"),
                settle(),
            ) {
                return Err(reason);
            }
            let source_text = serde_json::to_string(text).unwrap();
            // The site's CSP rejects inline style attributes in innerHTML. For styled test
            // sources set the cell properties through the DOM before the real browser copy.
            let source = if *html {
                format!(r#"
                    e.contentEditable = 'true';
                    e.innerHTML = {source_text};
                    for (const cell of e.querySelectorAll('td[data-copy-style],th[data-copy-style]')) {{
                        cell.style.cssText = cell.dataset.copyStyle;
                        cell.removeAttribute('data-copy-style');
                    }}
                "#)
            } else {
                format!("e.value={source_text};")
            };
            let expected = session.script(&format!(
                "var e=document.createElement('{}');e.id='dc-external-clipboard';{source} document.body.appendChild(e);e.focus();{} return {};",
                if *html { "div" } else { "textarea" },
                if *html {
                    "var r=document.createRange();r.selectNodeContents(e);var s=getSelection();s.removeAllRanges();s.addRange(r);"
                } else {
                    "e.select();"
                },
                if *html { "e.innerText" } else { "e.value" },
            ))?;
            session.keys("#dc-external-clipboard", "\u{E009}c\u{E000}")?;
            // WebDriver can return before the OS copy has finished. Read it back through a real
            // native paste into another editor, rather than racing the app against an old clipboard.
            session.script("var p=document.createElement('textarea');p.id='dc-external-clipboard-probe';document.body.appendChild(p);window.__dcExternalPaste=function(e){if(document.activeElement===p){window.__dcExternalSeen={text:e.clipboardData.getData('text/plain'),html:e.clipboardData.getData('text/html')};e.preventDefault();}};document.addEventListener('paste',window.__dcExternalPaste,true);return null;")?;
            let started = Instant::now();
            let mut settled = false;
            while started.elapsed() < settle() {
                session.keys("#dc-external-clipboard-probe", "\u{E009}v\u{E000}")?;
                let seen = session.script("return window.__dcExternalSeen || null;")?;
                let plain = seen.get("text").and_then(Value::as_str).unwrap_or("");
                let markup = seen.get("html").and_then(Value::as_str).unwrap_or("");
                let normalize = |t: &str| t.replace("\r\n", "\n").replace('\r', "\n");
                let flat = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
                settled = if *html {
                    flat(plain) == flat(expected.as_str().unwrap_or(""))
                        && markup.to_ascii_lowercase().contains("<table")
                        && markup.contains("data-dnacalc-session")
                            == text.contains("data-dnacalc-session")
                } else {
                    normalize(plain) == normalize(text) && markup.is_empty()
                };
                if settled {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            session.script("document.removeEventListener('paste',window.__dcExternalPaste,true);delete window.__dcExternalPaste;delete window.__dcExternalSeen;document.querySelector('#dc-external-clipboard-probe').remove();document.querySelector('#dc-external-clipboard').remove();getSelection().removeAllRanges();document.querySelector('[data-dnacalc=grid]').focus();return null;")?;
            if settled {
                Ok(())
            } else {
                Err("The system clipboard did not contain the external test source".to_owned())
            }
        }
        Action::OpenDetails(name) => {
            let css = select(app, name);
            let quoted = serde_json::to_string(&css).unwrap();
            if session.script(&format!(
                "return document.querySelector({quoted})?.open===true;"
            ))? != json!(true)
            {
                let element = session.element(&format!("{css} > summary"))?;
                session.post(&format!("/element/{element}/click"), json!({}))?;
            }
            Ok(())
        }
        Action::SetChecked(name, want) => {
            let quoted = serde_json::to_string(&select(app, name)).unwrap();
            if session.script(&format!(
                "return document.querySelector({quoted})?.checked===true;"
            ))? != json!(*want)
            {
                act_click(app, session, name)?;
            }
            Ok(())
        }
        Action::Into(name, text) => {
            let css = select(app, name);
            act_click(app, session, name)?;
            session.keys(&css, "\u{E009}a\u{E000}")?;
            session.keys(&css, &format!("\u{E003}{text}"))
        }
        Action::PauseMillis(ms) => {
            thread::sleep(Duration::from_millis(*ms));
            Ok(())
        }
        Action::HoldWorkerReplies(hold) => {
            session.script(&format!("if(!Array.isArray(window.__dcHeldReplies))throw Error('Worker reply control requires the latency page');window.__dcHoldReplies={hold};if(!window.__dcHoldReplies)for(const deliver of window.__dcHeldReplies.splice(0))deliver();return null;"))?;
            Ok(())
        }
        Action::RememberPrintPreview => {
            session.script("const p=document.querySelector('[data-dnacalc=print-workspace]'),c=p?.querySelector('canvas');if(!p?.dataset.printEpoch||!c)throw new Error('Print values are not ready');window.__dcPrintHold={epoch:p.dataset.printEpoch,values:c.getAttribute('aria-label')};return null;")?;
            Ok(())
        }
        Action::CapturePrintPdf(name) => {
            // The Classic preview is the print document. Use its planned size for
            // WebDriver implementations that ignore CSS @page dimensions.
            let paper = session.script(
                "const p=document.querySelector('[data-dnacalc=classic-print-preview] [data-print-page]');                 return p ? [parseFloat(p.style.width),parseFloat(p.style.height)] : null;"
            )?;
            if let (Some(width), Some(height)) = (paper[0].as_f64(), paper[1].as_f64()) {
                return capture_print_pdf(session, name, width * 2.54 / 96., height * 2.54 / 96., true);
            }
            if session.script("return !!document.querySelector('[data-dnacalc=app-print-report]');")? == json!(true) {
                return capture_print_pdf(session, name, 21.0, 29.7, true);
            }
            if session.bidi.is_some() {
                // Firefox's native preview lives in browser UI, beyond content key input.
                // Control only this smoke session's print dialog, then restore content scope.
                // https://firefox-source-docs.mozilla.org/testing/geckodriver/Flags.html
                session.post("/moz/context", json!({"context":"chrome"}))?;
                let cancelled = (|| {
                    let started = Instant::now();
                    loop {
                        let count=session.script("const manager=gBrowser.getTabDialogBox(gBrowser.selectedBrowser).getTabDialogManager();const printing=Array.from(manager.dialogs).filter(d=>d._box.querySelector('.printSettingsBrowser'));for(const dialog of printing)dialog.close();return printing.length;")?;
                        if count.as_u64().is_some_and(|n| n > 0) {
                            return Ok(());
                        }
                        if started.elapsed() > Duration::from_secs(10) {
                            return Err(
                                "Firefox did not expose the native print preview to cancel"
                                    .to_owned(),
                            );
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                })();
                let restored = session.post("/moz/context", json!({"context":"content"}));
                cancelled.and(restored.map(|_| ()))?;
            }
            // Copy only the application's completed print document into the top-level context
            // because WebDriver Print operates on that context. No pagination is built here.
            let info=session.script(r#"const source=document.querySelector('#dc-print-frame')?.contentDocument;
                if(source?.body?.dataset.dnacalcPrintReady!=='true')throw new Error('Application print document is not ready');
                const page=source.querySelector('[data-dnacalc=print-page]'),box=page.getBoundingClientRect(),root=document.importNode(source.querySelector('[data-dnacalc=print-pages]'),true);
                const rule=Array.from(source.styleSheets).flatMap(s=>Array.from(s.cssRules)).find(r=>r.type===6)?.cssText;
                const sheet=Array.from(document.styleSheets).find(s=>s.href?.endsWith('/app.css'));
                if(!rule||!sheet)throw new Error('Application print paper rule is missing');
                window.__dcPrintPdfHold={sheet,index:sheet.cssRules.length};sheet.insertRule(rule,sheet.cssRules.length);
                sheet.insertRule('@media print {body>*:not(#dc-print-pdf-capture),dialog{display:none!important}#dc-print-pdf-capture{display:block!important;position:static!important;left:auto!important;top:auto!important}}',sheet.cssRules.length);
                root.id='dc-print-pdf-capture';document.body.appendChild(root);
                for(const e of root.querySelectorAll('[style]'))e.style.cssText=e.getAttribute('style');
                root.style.cssText='position:fixed;left:-20000px;top:0';
                return {width:parseFloat(page.style.width),height:parseFloat(page.style.height)};"#)?;
            let captured = (|| {
                // The application already awaited decode in the print frame. For imported
                // copies, poll their loaded resource and font state, with failure diagnostics.
                // Require every copied image to be complete and valid, and the fonts loaded.
                let started = Instant::now();
                loop {
                    let ready=session.script("const root=document.querySelector('#dc-print-pdf-capture'),images=Array.from(root?.querySelectorAll('img')||[]);return {ready:document.fonts.status==='loaded'&&images.length>0&&images.every(i=>i.complete&&i.naturalWidth>0),fonts:document.fonts.status,images:images.map(i=>({complete:i.complete,width:i.naturalWidth}))};")?;
                    if ready["ready"] == json!(true) {
                        break;
                    }
                    if started.elapsed() > Duration::from_secs(10) {
                        return Err(format!("Generated print images/fonts: {ready}"));
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                let width = info["width"].as_f64().ok_or("Print paper width")? * 2.54 / 96.;
                let height = info["height"].as_f64().ok_or("Print paper height")? * 2.54 / 96.;
                capture_print_pdf(session, name, width, height, false)
            })();
            let restored=session.script("const h=window.__dcPrintPdfHold;if(h){document.querySelector('#dc-print-pdf-capture')?.remove();h.sheet.deleteRule(h.index);h.sheet.deleteRule(h.index);delete window.__dcPrintPdfHold;}return null;");
            captured.and(restored.map(|_| ()))
        }
        Action::ClearDownloads => {
            for entry in fs::read_dir(&session.downloads).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                if entry.file_type().map_err(|e| e.to_string())?.is_file() {
                    fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        }
        Action::ManualDownloadFixture
        | Action::ProtectedDownloadFixture
        | Action::ViewDownloadFixture(_)
        | Action::ViewDownloadFixtureFor(_, _)
        | Action::StyledFixture
        | Action::AlignmentFixture
        | Action::ValidationFixture(_) => {
            #[cfg(target_arch = "wasm32")]
            {
                Err("Package fixture preparation is native-only".to_owned())
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let path = if matches!(action, Action::ValidationFixture(_)) {
                    ws.root
                        .join("crates/calc-host/tests/fixtures/dc_6yw/data-validation.xlsx")
                } else if matches!(action, Action::StyledFixture | Action::AlignmentFixture) {
                    ws.root
                        .join("crates/calc-doc/tests/fixtures/dc_5sr/features.xlsx")
                } else {
                    session.downloads.join(match action {
                        Action::ViewDownloadFixtureFor(name, _) => *name,
                        _ => "Book1.xlsx",
                    })
                };
                let bytes = downloaded_bytes(&path)?;
                if matches!(action, Action::AlignmentFixture) {
                    return fs::write(
                        session.downloads.join("alignment.xlsx"),
                        calc_cases::fixtures::alignment(&bytes)?,
                    )
                    .map_err(|e| e.to_string());
                }
                let parts = crate::oracle_cases::package_parts(&bytes)?;
                if let Action::ValidationFixture(kind) = action {
                    if matches!(
                        *kind,
                        "sort"
                            | "sort-pointwise"
                            | "sort-links"
                            | "sort-periods"
                            | "sort-rich"
                            | "filter-default-buttons"
                            | "filter-invalid-boolean"
                    ) {
                        return fs::write(
                            session.downloads.join(format!("validation-{kind}.xlsx")),
                            calc_cases::fixtures::sort_metadata(&bytes, kind)?,
                        )
                        .map_err(|e| e.to_string());
                    }
                    let name = "xl/worksheets/sheet1.xml";
                    let xml =
                        std::str::from_utf8(parts.get(name).ok_or("no validation worksheet")?)
                            .map_err(|e| e.to_string())?;
                    if *kind != "list" {
                        let mut xml = xml.to_owned();
                        if *kind == "audit" {
                            let cell = "<c r=\"A1\"><f>1</f><v>1</v></c>";
                            if let Some(start) = xml.find("<c r=\"A1\"") {
                                let end =
                                    start + xml[start..].find("</c>").ok_or("unclosed A1")? + 4;
                                xml.replace_range(start..end, cell);
                            } else if let Some(row) = xml.find("<row r=\"1\"") {
                                let start = row + xml[row..].find('>').ok_or("unclosed row")? + 1;
                                xml.insert_str(start, cell);
                            } else {
                                let start = xml.find("<sheetData>").ok_or("no sheet data")?
                                    + "<sheetData>".len();
                                xml.insert_str(start, &format!("<row r=\"1\">{cell}</row>"));
                            }
                        } else if *kind == "candidate" {
                            let rule = r#"<dataValidation type="custom" allowBlank="1" showErrorMessage="1" errorTitle="Positive only" error="Enter a positive result" sqref="M1:M5"><formula1>M1&gt;0</formula1></dataValidation>"#;
                            xml = xml
                                .replace(
                                    "<dataValidations count=\"8\">",
                                    "<dataValidations count=\"9\">",
                                )
                                .replace(
                                    "</dataValidations>",
                                    &format!("{rule}</dataValidations>"),
                                );
                        } else {
                            return Err("Unknown validation fixture variation".into());
                        }
                        let bytes = crate::oracle_cases::replace_package_parts(
                            &bytes,
                            &std::collections::BTreeMap::from([(
                                name.to_owned(),
                                xml.into_bytes(),
                            )]),
                        )?;
                        return fs::write(
                            session.downloads.join(format!("validation-{kind}.xlsx")),
                            bytes,
                        )
                        .map_err(|e| e.to_string());
                    }
                    if !xml.contains("\"Red,Green,Blue\"") {
                        return Err("The retained validation list fixture changed".into());
                    }
                    let items = (1..=40)
                        .map(|n| format!("V{n:02}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    let xml = xml
                        .replace("\"Red,Green,Blue\"", &format!("\"{items}\""))
                        .replace("sqref=\"A1:A5\"", "sqref=\"A1:A40\"")
                        .replace("promptTitle=\"Colour\"", "promptTitle=\"Choice\"")
                        .replace("Pick a colour", "Pick an item")
                        .replace("Choose Red, Green or Blue", "Choose an item from the list");
                    let bytes = crate::oracle_cases::replace_package_parts(
                        &bytes,
                        &std::collections::BTreeMap::from([(name.to_owned(), xml.into_bytes())]),
                    )?;
                    return fs::write(session.downloads.join("validation-list.xlsx"), bytes)
                        .map_err(|e| e.to_string());
                }
                if let Some(view) = match action {
                    Action::ViewDownloadFixture(view) | Action::ViewDownloadFixtureFor(_, view) => {
                        Some(view)
                    }
                    _ => None,
                } {
                    let name = "xl/worksheets/sheet1.xml";
                    let xml = std::str::from_utf8(parts.get(name).ok_or("no worksheet part")?)
                        .map_err(|e| e.to_string())?;
                    let xml = if let Some(start) = xml.find("<sheetViews") {
                        let end = start
                            + xml[start..].find("</sheetViews>").ok_or("unclosed views")?
                            + "</sheetViews>".len();
                        format!("{}{}{}", &xml[..start], view, &xml[end..])
                    } else {
                        xml.replacen("<sheetData", &format!("{view}<sheetData"), 1)
                    };
                    let bytes = crate::oracle_cases::replace_package_parts(
                        &bytes,
                        &std::collections::BTreeMap::from([(name.to_owned(), xml.into_bytes())]),
                    )?;
                    return fs::write(session.downloads.join("view.xlsx"), bytes)
                        .map_err(|e| e.to_string());
                }
                if matches!(action, Action::StyledFixture) {
                    let styles = "xl/styles.xml";
                    let sheet = "xl/worksheets/sheet1.xml";
                    let xml = std::str::from_utf8(parts.get(styles).ok_or("no styles")?)
                        .map_err(|e| e.to_string())?;
                    let mut xml = xml.replacen(
                        "<name val=\"Tahoma\"",
                        "<name val=\"DNA Calc Deliberately Absent Font 971p\"",
                        1,
                    );
                    // Extend the retained fixture's style table: rotation and indentation reuse its base font.
                    let count = xml
                        .split("<cellXfs count=\"")
                        .nth(1)
                        .and_then(|s| s.split('"').next())
                        .ok_or("cell formats")?
                        .parse::<usize>()
                        .map_err(|e| e.to_string())?;
                    xml=xml.replacen(&format!("<cellXfs count=\"{count}\""),&format!("<cellXfs count=\"{}\"",count+3),1).replacen("</cellXfs>","<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyAlignment=\"1\"><alignment textRotation=\"45\"/></xf><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyAlignment=\"1\"><alignment indent=\"2\"/></xf><xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>",1);
                    let sheet_xml = std::str::from_utf8(parts.get(sheet).ok_or("no worksheet")?)
                        .map_err(|e| e.to_string())?;
                    let sheet_xml=sheet_xml.replacen("</sheetData>",&format!("<row r=\"30\"><c r=\"A30\" s=\"{count}\" t=\"inlineStr\"><is><t>rotated wide text</t></is></c><c r=\"B30\" s=\"{}\" t=\"inlineStr\"><is><t>indented text</t></is></c><c r=\"D30\" s=\"{}\" t=\"inlineStr\"><is><t>unavailable font</t></is></c></row></sheetData>",count+1,count+2),1);
                    let bytes = crate::oracle_cases::replace_package_parts(
                        &bytes,
                        &std::collections::BTreeMap::from([
                            (styles.to_owned(), xml.into_bytes()),
                            (sheet.to_owned(), sheet_xml.into_bytes()),
                        ]),
                    )?;
                    return fs::write(session.downloads.join("styled.xlsx"), bytes)
                        .map_err(|e| e.to_string());
                }
                if matches!(action, Action::ProtectedDownloadFixture) {
                    let name = "xl/worksheets/sheet1.xml";
                    let xml = std::str::from_utf8(parts.get(name).ok_or("no worksheet part")?)
                        .map_err(|e| e.to_string())?;
                    let xml = xml.replacen(
                        "</sheetData>",
                        "</sheetData><sheetProtection sheet=\"1\"/>",
                        1,
                    );
                    let bytes = crate::oracle_cases::replace_package_parts(
                        &bytes,
                        &std::collections::BTreeMap::from([(name.to_owned(), xml.into_bytes())]),
                    )?;
                    return fs::write(session.downloads.join("protected.xlsx"), bytes)
                        .map_err(|e| e.to_string());
                }
                let xml =
                    std::str::from_utf8(parts.get("xl/workbook.xml").ok_or("no workbook part")?)
                        .map_err(|e| e.to_string())?;
                let start = xml
                    .find("<calcPr ")
                    .ok_or("manual smoke fixture has no calcPr")?;
                let end = start + xml[start..].find('>').ok_or("unterminated calcPr")?;
                let properties = &xml[start..end];
                let manual_properties = if properties.contains("calcMode=\"auto\"") {
                    properties.replacen("calcMode=\"auto\"", "calcMode=\"manual\"", 1)
                } else if properties.contains("calcMode=\"manual\"") {
                    properties.to_owned()
                } else if properties.contains("calcMode=") {
                    return Err(
                        "manual smoke fixture has an unsupported calculation mode".to_owned()
                    );
                } else {
                    properties.replacen("<calcPr ", "<calcPr calcMode=\"manual\" ", 1)
                };
                let manual = xml.replacen(properties, &manual_properties, 1);
                let bytes = crate::oracle_cases::replace_package_parts(
                    &bytes,
                    &std::collections::BTreeMap::from([(
                        "xl/workbook.xml".to_owned(),
                        manual.into_bytes(),
                    )]),
                )?;
                fs::write(session.downloads.join("manual-cache.xlsx"), bytes)
                    .map_err(|e| e.to_string())
            }
        }
        Action::WriteSession(name, formula) => {
            let file = calc_doc::SessionFile {
                sheet: "Sheet1".to_owned(),
                formula: Some(calc_doc::SessionFormula {
                    row: 1,
                    column: 8,
                    text: formula.to_string(),
                    array: calc_doc::SessionArray::Dynamic,
                }),
                constants: Vec::new(),
                custom: None,
                date_1904: false,
                cached: None,
                vba: None,
                look: None,
            };
            let bytes = calc_doc::write_session(&file).map_err(|e| e.to_string())?;
            fs::write(session.downloads.join(name), bytes).map_err(|e| e.to_string())
        }
        Action::WritePlainSession(name, formula) => {
            // A plain `<f>` (no array marker) over A1 = 3 and A2 = 4, entered in H1.
            let file = calc_doc::SessionFile {
                sheet: "Sheet1".to_owned(),
                formula: Some(calc_doc::SessionFormula {
                    row: 1,
                    column: 8,
                    text: formula.to_string(),
                    array: calc_doc::SessionArray::Plain,
                }),
                constants: vec![
                    calc_doc::SessionConstant {
                        row: 1,
                        column: 1,
                        value: calc_doc::SessionValue::Number(3.0),
                    },
                    calc_doc::SessionConstant {
                        row: 2,
                        column: 1,
                        value: calc_doc::SessionValue::Number(4.0),
                    },
                ],
                custom: None,
                date_1904: false,
                cached: None,
                vba: None,
                look: None,
            };
            let bytes = calc_doc::write_session(&file).map_err(|e| e.to_string())?;
            fs::write(session.downloads.join(name), bytes).map_err(|e| e.to_string())
        }
        Action::WriteCast(name) => {
            let bytes = cast::fixture(name)?;
            fs::write(session.downloads.join(format!("{name}.xlsx")), bytes).map_err(|e| e.to_string())
        }
        Action::WriteDownload(name, bytes) => {
            fs::write(session.downloads.join(name), bytes).map_err(|e| e.to_string())
        }
        Action::UploadDownload(name) | Action::UploadDownloadTo(name, _) => {
            // On failure say what the page and the folder show: a file that exists but is not a
            // package means the save had not finished (or never started), not a bad package.
            let path = saved_download(&session.downloads, name).map_err(|error| {
                let status = session
                    .script("return document.querySelector('[data-dnacalc=status]')?.textContent??null;")
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default();
                let folder = fs::read_dir(&session.downloads)
                    .map(|entries| {
                        entries
                            .flatten()
                            .map(|e| format!("{} ({} bytes)", e.file_name().to_string_lossy(), e.metadata().map_or(0, |m| m.len())))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                format!("{error}; page status \"{status}\"; downloads folder: [{folder}]")
            })?;
            upload(
                app,
                session,
                match action {
                    Action::UploadDownloadTo(_, role) => role,
                    _ => {
                        if app.key == "onecalc" {
                            "file-input"
                        } else {
                            "open-file"
                        }
                    }
                },
                &path,
            )
        }
        Action::DiscardReplacement => {
            let (dialog, confirm, pending) = if app.key == "classic-preview" {
                (
                    "[data-dnacalc=close-workbook][open]",
                    "[data-command='file.replace-workbook']",
                    "[data-dnacalc=close-workbook][open]",
                )
            } else {
                (
                    "[data-dnacalc=replace-dialog][open]",
                    "discard-work",
                    "[data-dnacalc=app][inert]",
                )
            };
            let opened = format!("return !!document.querySelector({});", json!(dialog));
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(2) {
                if session.script(&opened)?.as_bool() == Some(true) {
                    let element = session.element(&select(app, confirm))?;
                    session.post(&format!("/element/{element}/click"), json!({}))?;
                    // The replacement finishes asynchronously and the app is inert until it does. An
                    // action that follows (opening a details panel, choosing in a list) must act on
                    // the new workbook: on the old page it is lost when the page is replaced
                    // (a reopened chart case found its chart tools closed, dc-0f1k.11.3).
                    if let Some(failure) = wait_for(
                        app,
                        session,
                        &Check::Absent(pending),
                        settle(),
                    ) {
                        return Err(format!(
                            "the replacement workbook did not become interactive: {failure}"
                        ));
                    }
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(50));
            }
            Ok(())
        }
        Action::KeyChord(modifiers, key) => session.post("/actions", json!({
            "actions": [{
                "type": "key",
                "id": "keyboard",
                // One or more modifier keys, pressed in order and released in reverse.
                "actions": modifiers.chars().map(|modifier| json!({"type": "keyDown", "value": modifier.to_string()}))
                    .chain([json!({"type": "keyDown", "value": key}), json!({"type": "keyUp", "value": key})])
                    .chain(modifiers.chars().rev().map(|modifier| json!({"type": "keyUp", "value": modifier.to_string()})))
                    .collect::<Vec<_>>(),
            }],
        })).map(|_| ()),
        Action::Click(name) => match act_click(app, session, name) {
            // A Classic group can reach its first worksheet cell while the worker is loading it.
            // Wait for the actual rendered cell before issuing another WebDriver click.
            Err(reason) if app.key == "classic-preview" && name.starts_with("[data-cell=")
                && reason.contains("no such element") =>
            {
                let started = Instant::now();
                if let Some(error) = wait_for(app, session, &Check::Rendered(name, true), settle()) {
                    return Err(format!("{reason}; {error}"));
                }
                println!("{} SMOKE waited for {name} to render ({:.0} ms)",
                    app.label, started.elapsed().as_secs_f64() * 1000.0);
                act_click(app, session, name)
            }
            result => result,
        },
        Action::CtrlClick(name) | Action::ShiftClick(name) => {
            let modifier = if matches!(action, Action::CtrlClick(_)) { "\u{E009}" } else { "\u{E008}" };
            if renderer::cell_rect(app, session, name)?.is_some() {
                session.post("/actions",json!({"actions":[{"type":"key","id":"modifiers","actions":[{"type":"keyDown","value":modifier}]}]}))?;
                let clicked = renderer::click_cell(app, session, name, false);
                let released=session.post("/actions",json!({"actions":[{"type":"key","id":"modifiers","actions":[{"type":"keyUp","value":modifier}]}]}));
                clicked?;
                released?;
                return Ok(());
            }
            let element = session.element(&select(app, name))?;
            session.post("/actions",json!({"actions":[
                {"type":"key","id":"modifiers","actions":[{"type":"keyDown","value":modifier},{"type":"pause"},{"type":"pause"},{"type":"keyUp","value":modifier}]},
                {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerMove","duration":0,"origin":{"element-6066-11e4-a52e-4f735466cecf":element},"x":0,"y":0},{"type":"pointerDown","button":0},{"type":"pointerUp","button":0},{"type":"pause"}]}
            ]}))?;
            Ok(())
        }
        Action::DragOutside(name) => {
            let (origin, start_x, start_y) = if let Some(rect) =
                renderer::cell_rect(app, session, name)?
            {
                if rect["reachable"] != true {
                    return Err(format!("Canvas drag source is obscured or clipped: {rect}"));
                }
                (
                    json!("viewport"),
                    rect["visible_point"][0]
                        .as_f64()
                        .ok_or("missing drag x")?
                        .round() as i64,
                    rect["visible_point"][1]
                        .as_f64()
                        .ok_or("missing drag y")?
                        .round() as i64,
                )
            } else {
                (
                    json!({"element-6066-11e4-a52e-4f735466cecf":session.element(&select(app,name))?}),
                    0,
                    0,
                )
            };
            let coordinates=session.script("var r=document.querySelector('[data-dnacalc=grid]').getBoundingClientRect();return [Math.round(r.left+90),Math.min(innerHeight-2,Math.round(r.bottom+24))];")?;
            let x = coordinates[0].as_i64().ok_or("drag x")?;
            let y = coordinates[1].as_i64().ok_or("drag y")?;
            session.post("/actions",json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                {"type":"pointerMove","duration":0,"origin":origin,"x":start_x,"y":start_y},{"type":"pointerDown","button":0},
                {"type":"pointerMove","duration":200,"origin":"viewport","x":x,"y":y},{"type":"pause","duration":700},{"type":"pointerUp","button":0}
            ]}]}))?;
            Ok(())
        }
        Action::DoubleClickEdge(name, rows) | Action::ShiftDoubleClickEdge(name, rows) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            session.script(&format!(r#"window.__dcResizeTrace=[];
                var selector={selector},node=document.querySelector(selector),grid=node.closest('[data-dnacalc=grid]');
                function capture(e){{var r=document.querySelector(selector)?.getBoundingClientRect(),g=grid.getBoundingClientRect(),hit=document.elementFromPoint(e.clientX,e.clientY);window.__dcResizeTrace.push({{type:e.type,x:e.clientX,y:e.clientY,header:r?.toJSON(),grid:g.toJSON(),target:e.target?.getAttribute('data-dnacalc'),hit:hit?.getAttribute('data-dnacalc'),hitColumn:hit?.getAttribute('data-column'),resizing:grid.dataset.resizing,time:performance.now(),active:document.querySelector('[data-dnacalc=name-box]')?.value,focus:document.activeElement?.getAttribute('data-dnacalc'),status:document.querySelector('[data-dnacalc=status]')?.textContent,areas:Array.from(document.querySelectorAll('[data-dnacalc=selection]')).map(e=>e.dataset.area),zoom:document.querySelector('[data-dnacalc=zoom]')?.textContent}});if(e.type==='mouseup'){{document.removeEventListener('mousedown',capture,true);document.removeEventListener('mouseup',capture,true);}}}}
                document.addEventListener('mousedown',capture,true);document.addEventListener('mouseup',capture,true);return null;"#))?;
            let xy = session.script(&format!(
                "var r=document.querySelector({selector}).getBoundingClientRect();window.__dcResizeTrace.push({{type:'sample',time:performance.now(),header:r.toJSON()}});return [{},{}];",
                if *rows {
                    "Math.round(r.left+r.width/2)"
                } else {
                    "Math.round(r.right-1)"
                },
                if *rows {
                    "Math.round(r.bottom-1)"
                } else {
                    "Math.round(r.top+r.height/2)"
                }
            ))?;
            let mut actions = vec![json!({"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                {"type":"pointerMove","duration":0,"origin":"viewport","x":xy[0],"y":xy[1]},
                {"type":"pointerDown","button":0},{"type":"pointerUp","button":0},
                {"type":"pointerDown","button":0},{"type":"pointerUp","button":0}
            ]})];
            if matches!(action, Action::ShiftDoubleClickEdge(..)) {
                actions.push(json!({"type":"key","id":"modifiers","actions":[
                    {"type":"keyDown","value":"\u{E008}"},{"type":"pause"},{"type":"pause"},
                    {"type":"pause"},{"type":"pause"},{"type":"keyUp","value":"\u{E008}"}
                ]}));
            }
            session.post("/actions",json!({"actions":actions}))?;
            Ok(())
        }
        Action::ContextClick(name, shift) => {
            let element = session.element(&select(app, name))?;
            let mut actions = vec![
                json!({"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerMove","duration":0,"origin":{"element-6066-11e4-a52e-4f735466cecf":element},"x":0,"y":0},{"type":"pointerDown","button":2},{"type":"pointerUp","button":2}]}),
            ];
            if *shift {
                actions.push(json!({"type":"key","id":"context-modifier","actions":[{"type":"keyDown","value":"\u{E008}"},{"type":"pause"},{"type":"pause"},{"type":"keyUp","value":"\u{E008}"}]}));
            }
            session.post("/actions", json!({"actions":actions}))?;
            Ok(())
        }
        Action::DoubleClick(name) | Action::HeldClick(name, _) => {
            if matches!(action, Action::DoubleClick(_)) && renderer::click_cell(app, session, name, true)? {
                return Ok(());
            }
            let element = session.element(&select(app, name))?;
            let mut clicks = vec![
                json!({"type":"pointerMove","duration":0,"origin":{"element-6066-11e4-a52e-4f735466cecf":element},"x":0,"y":0}),
                json!({"type":"pointerDown","button":0}),
            ];
            if let Action::HeldClick(_, duration) = action {
                clicks.push(json!({"type":"pause","duration":duration}));
            } else {
                clicks.push(json!({"type":"pointerUp","button":0}));
                clicks.push(json!({"type":"pointerDown","button":0}));
            }
            clicks.push(json!({"type":"pointerUp","button":0}));
            session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":clicks}]}))?;
            Ok(())
        }
        Action::Drag(from, to) | Action::CtrlDrag(from, to)
        | Action::ShiftDrag(from, to) | Action::RightDrag(from, to) => {
            let point = |name: &str| -> Result<Value, String> {
                if let Some(rect) = renderer::cell_rect(app, session, name)? {
                    if rect["reachable"] != true {
                        return Err(format!(
                            "Canvas drag endpoint is obscured or clipped: {rect}"
                        ));
                    }
                    Ok(
                        json!({"type":"pointerMove","duration":200,"origin":"viewport","x":rect["visible_point"][0].as_f64().ok_or("missing drag x")?.round() as i64,"y":rect["visible_point"][1].as_f64().ok_or("missing drag y")?.round() as i64}),
                    )
                } else {
                    Ok(
                        json!({"type":"pointerMove","duration":200,"origin":{"element-6066-11e4-a52e-4f735466cecf":session.element(&select(app,name))?},"x":0,"y":0}),
                    )
                }
            };
            let mut start = point(from)?;
            start["duration"] = json!(0);
            let end = point(to)?;
            let button = if matches!(action, Action::RightDrag(..)) { 2 } else { 0 };
            let mut actions = vec![json!({"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                start,
                {"type":"pointerDown","button":button},
                end,
                {"type":"pointerUp","button":button}
            ]})];
            let modifier = match action {
                Action::CtrlDrag(..) => Some("\u{E009}"),
                Action::ShiftDrag(..) => Some("\u{E008}"),
                _ => None,
            };
            if let Some(modifier) = modifier {
                actions.push(json!({"type":"key","id":"modifiers","actions":[
                    {"type":"keyDown","value":modifier},{"type":"pause"},{"type":"pause"},{"type":"pause"},
                    {"type":"keyUp","value":modifier}
                ]}));
            }
            session.post("/actions", json!({"actions":actions}))?;
            Ok(())
        }
        Action::DragThumb(name, rows, check) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            let points = session.script(&format!(
                "const r=document.querySelector({selector}).getBoundingClientRect();const v={rows};\
                 return [v?r.left+r.width/2:r.left+7,v?r.top+7:r.top+r.height/2,\
                         v?r.left+r.width/2:r.left+r.width*.8,v?r.top+r.height*.8:r.top+r.height/2].map(Math.round);"
            ))?;
            let start = json!({"type":"pointerMove","origin":"viewport","x":points[0],"y":points[1]});
            let end = json!({"type":"pointerMove","duration":200,"origin":"viewport","x":points[2],"y":points[3]});
            session.post("/actions",json!({"actions":[
                {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[start,{"type":"pointerDown","button":0},end]}
            ]}))?;
            let error = wait_for(app, session, check, Duration::from_secs(5));
            session.post("/actions",json!({"actions":[
                {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerUp","button":0}]}
            ]}))?;
            error.map_or(Ok(()), Err)
        }
        Action::ResizeHeader(name, rows, delta, cancel) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            session.script(&format!(r#"window.__dcResizeTrace=[];
                var selector={selector},node=document.querySelector(selector),grid=node.closest('[data-dnacalc=grid]');
                function capture(e){{var r=document.querySelector(selector)?.getBoundingClientRect(),g=grid.getBoundingClientRect(),hit=document.elementFromPoint(e.clientX,e.clientY);window.__dcResizeTrace.push({{type:e.type,x:e.clientX,y:e.clientY,header:r?.toJSON(),grid:g.toJSON(),target:e.target?.getAttribute('data-dnacalc'),hit:hit?.getAttribute('data-dnacalc'),hitColumn:hit?.getAttribute('data-column'),resizing:grid.dataset.resizing,time:performance.now(),active:document.querySelector('[data-dnacalc=name-box]')?.value,focus:document.activeElement?.getAttribute('data-dnacalc'),status:document.querySelector('[data-dnacalc=status]')?.textContent,areas:Array.from(document.querySelectorAll('[data-dnacalc=selection]')).map(e=>e.dataset.area),zoom:document.querySelector('[data-dnacalc=zoom]')?.textContent}});if(e.type==='mouseup'){{document.removeEventListener('mousedown',capture,true);document.removeEventListener('mouseup',capture,true);}}}}
                document.addEventListener('mousedown',capture,true);document.addEventListener('mouseup',capture,true);return null;"#))?;
            let xy = session.script(&format!(
                "var r=document.querySelector({selector}).getBoundingClientRect();window.__dcResizeTrace.push({{type:'sample',time:performance.now(),header:r.toJSON()}});return [{},{}];",
                if *rows {
                    "Math.round(r.left+r.width/2)"
                } else {
                    "Math.round(r.right-1)"
                },
                if *rows {
                    "Math.round(r.bottom-1)"
                } else {
                    "Math.round(r.top+r.height/2)"
                }
            ))?;
            let x = xy[0].as_i64().ok_or("resize x")?;
            let y = xy[1].as_i64().ok_or("resize y")?;
            session.post("/actions",json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                {"type":"pointerMove","duration":0,"origin":"viewport","x":x,"y":y},{"type":"pointerDown","button":0},
                {"type":"pointerMove","duration":200,"origin":"viewport","x":x+if *rows {0} else {i64::from(*delta)},"y":y+if *rows {i64::from(*delta)} else {0}}
            ]}]}))?;
            if *cancel {
                if session
                    .script("return !!document.querySelector('[data-dnacalc=resize-preview]');")?
                    != Value::Bool(true)
                {
                    return Err("No live resize preview before Escape".to_owned());
                }
                session.keys(&select(app, "grid"), "\u{E00C}")?;
            }
            session.post("/actions",json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerUp","button":0}]}]}))?;
            println!(
                "{} RESIZE {}: {}",
                app.label,
                name,
                session.script("return window.__dcResizeTrace;")?
            );
            Ok(())
        }
        Action::DragSelectionToCell(row, col, _, _)
        | Action::InsertSelectionAt(row, col, _)
        | Action::RightDragSelectionToCell(row, col) => {
            let (modifier, preview) = match action {
                Action::DragSelectionToCell(_, _, copy, cancel) => (
                    copy.then_some("\u{e009}"),
                    cancel.then_some("move-preview"),
                ),
                Action::InsertSelectionAt(_, _, preview) => (Some("\u{e008}"), *preview),
                Action::RightDragSelectionToCell(_, _) => (None, None),
                _ => unreachable!("only range drags enter this arm"),
            };
            let xy = if app.key == "classic-preview" {
                session.script(&format!(concat!(
                    "const origin = document.querySelector('td.dna-active').getBoundingClientRect();",
                    "const target = document.querySelector('[data-cell={col}{row}]').getBoundingClientRect();",
                    "return [Math.ceil(origin.left)+1, Math.round(origin.top+origin.height/2),",
                    "Math.round(target.left+target.width/2), Math.round(target.top+target.height/2)];",
                ), col = col, row = row))?
            } else {
                session.script(&format!("var s=document.querySelector('[data-dnacalc=selection]').getBoundingClientRect();var c=document.querySelector('[data-dnacalc=column-header][data-column=\"{col}\"]').getBoundingClientRect();var r=document.querySelector('[data-dnacalc=row-header][data-row=\"{row}\"]').getBoundingClientRect();return [Math.round(s.left+4),Math.round(s.top+3),Math.round(c.left+c.width/2),Math.round(r.top+r.height/2)];"))?
            };
            let start = json!({"type":"pointerMove","duration":0,"origin":"viewport","x":xy[0],"y":xy[1]});
            let end = json!({"type":"pointerMove","duration":200,"origin":"viewport","x":xy[2],"y":xy[3]});
            if matches!(action, Action::RightDragSelectionToCell(..)) {
                // Chromium's WebDriver restores a different buttons mask between action calls.
                session.post("/actions", json!({"actions":[
                    {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                        start,{"type":"pointerDown","button":2},end,{"type":"pointerUp","button":2}
                    ]}
                ]}))?;
                return Ok(());
            }
            let modifier_step = modifier.map_or_else(
                || json!({"type":"pause","duration":0}),
                |value| json!({"type":"keyDown","value":value}),
            );
            let result = (|| -> Result<(), String> {
                session.post("/actions",json!({"actions":[
                    {"type":"key","id":"range-modifier","actions":[modifier_step,{"type":"pause","duration":0},{"type":"pause","duration":0}]},
                    {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                        start,{"type":"pointerDown","button":0},end
                    ]}
                ]}))?;
                if let Some(preview) = preview {
                    if let Some(reason) = wait_for(
                        app,
                        session,
                        &Check::Rendered(preview, true),
                        Duration::from_secs(5),
                    ) {
                        return Err(reason);
                    }
                    session.post("/actions",json!({"actions":[{"type":"key","id":"range-cancel","actions":[{"type":"keyDown","value":"\u{E00C}"},{"type":"keyUp","value":"\u{E00C}"}]}]}))?;
                }
                Ok(())
            })();
            let release = session.post("/actions",json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerUp","button":0}]}]}));
            if let Some(value) = modifier {
                session.post("/actions",json!({"actions":[{"type":"key","id":"range-modifier","actions":[{"type":"keyUp","value":value}]}]}))?;
            }
            result?;
            release?;
            Ok(())
        }
        Action::DragSelectionAcrossSheet(tab, destination) => {
            let (origin_selector, tab_selector) = (json!("td.dna-active"), json!(tab));
            let xy = session.script(&format!(concat!(
                "const origin = document.querySelector({origin_selector}).getBoundingClientRect();",
                "const tab = document.querySelector({tab_selector}).getBoundingClientRect();",
                "return [Math.ceil(origin.left)+1, Math.round(origin.top+origin.height/2),",
                "Math.round(tab.left+tab.width/2), Math.round(tab.top+tab.height/2)];"
            ), origin_selector = origin_selector, tab_selector = tab_selector))?;
            let result = (|| -> Result<(), String> {
                session.post("/actions", json!({"actions": [
                    {"type":"key","id":"range-modifier","actions":[
                        {"type":"pause","duration":0},{"type":"pause","duration":0},
                        {"type":"keyDown","value":"\u{e00a}"},{"type":"pause","duration":0}
                    ]},
                    {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                        {"type":"pointerMove","duration":0,"origin":"viewport","x":xy[0],"y":xy[1]},
                        {"type":"pointerDown","button":0},
                        {"type":"pointerMove","duration":100,"origin":"viewport","x":xy[0].as_i64().unwrap_or(0) + 12,"y":xy[1]},
                        {"type":"pointerMove","duration":200,"origin":"viewport","x":xy[2],"y":xy[3]}
                    ]}
                ]}))?;
                if let Some(reason) = wait_for(
                    app, session, &Check::Attr(tab, "aria-current", "true"), Duration::from_secs(5),
                ) {
                    return Err(reason);
                }
                let xy = if let Some(destination) = destination {
                    if let Some(reason) = wait_for(
                        app, session, &Check::Rendered(destination, true), Duration::from_secs(5),
                    ) {
                        return Err(reason);
                    }
                    session.script(&format!(concat!(
                        "const cell = document.querySelector({}).getBoundingClientRect();",
                        "return [Math.round(cell.left+cell.width/2), Math.round(cell.top+cell.height/2)];"
                    ), json!(destination)))?
                } else {
                    // Move before releasing so the old grid reports lost capture while the button is still held.
                    json!([xy[2].as_i64().unwrap_or(0) + 6, xy[3]])
                };
                session.post("/actions",json!({"actions":[
                    {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                        {"type":"pointerMove","duration":200,"origin":"viewport","x":xy[0],"y":xy[1]}
                    ]}
                ]}))?;
                Ok(())
            })();
            let release = session.post("/actions",json!({"actions":[
                {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                    {"type":"pointerUp","button":0}
                ]}
            ]}));
            session.post("/actions",json!({"actions":[
                {"type":"key","id":"range-modifier","actions":[{"type":"keyUp","value":"\u{e00a}"}]}
            ]}))?;
            result?;
            release?;
            Ok(())
        }
        Action::DragToCell(from, row, col) => {
            // Like RememberView, wait for name-box navigation to finish before reading
            // geometry: the old handle can exist while the new target headers do not.
            if let Some(reason) = wait_for(
                app,
                session,
                &Check::Absent("[data-dnacalc=skin-grid][disabled]"),
                settle(),
            ) {
                return Err(reason);
            }
            if let Some(reason) = wait_for(app, session, &Check::PlanReady, settle()) {
                return Err(reason);
            }
            let started = Instant::now();
            let xy = loop {
                let xy=session.script(&format!(r#"
                    var g=document.querySelector('[data-dnacalc=grid]'),b=g.getBoundingClientRect();
                    var c=document.querySelector('[data-dnacalc=column-header][data-column="{col}"]'),r=document.querySelector('[data-dnacalc=row-header][data-row="{row}"]');
                    var cr=c?.getBoundingClientRect(),rr=r?.getBoundingClientRect(),x=cr?cr.left+cr.width/2:0,y=rr?rr.top+rr.height/2:0;
                    var left=b.left+(rr?.width||0),top=b.top+(cr?.height||0),right=b.left+g.clientWidth,bottom=b.top+g.clientHeight;
                    var rows=Array.from(document.querySelectorAll('[data-dnacalc=row-header]')).map(e=>+e.dataset.row),cols=Array.from(document.querySelectorAll('[data-dnacalc=column-header]')).map(e=>e.dataset.column);
                    var dx=cr?(x<=left+2?-1:x>=right-2?1:0):cols.length&&('{col}'.length<cols[0].length||'{col}'.length===cols[0].length&&'{col}'<cols[0])?-1:1;
                    var dy=rr?(y<=top+2?-1:y>=bottom-2?1:0):rows.length&&{row}<Math.min(...rows)?-1:1;
                    if(cr&&rr&&cr.width>0&&rr.height>0&&!dx&&!dy)return [Math.round(x),Math.round(y)];
                    return {{dx,dy}};
                "#))?;
                if xy.is_array() {
                    break xy;
                }
                if started.elapsed() >= settle() {
                    return Err(format!(
                        "Fill target {col}{row} did not acquire rendered headers"
                    ));
                }
                // Use the same real wheel action as ScrollGrid, without changing selection.
                let dx = 8 * xy["dx"].as_i64().unwrap_or(0) as i32;
                let dy = 8 * xy["dy"].as_i64().unwrap_or(0) as i32;
                if dx != 0 || dy != 0 {
                    act(ws, app, session, &Action::ScrollGrid(dx, dy))?;
                    if let Some(reason) = wait_for(app, session, &Check::PlanReady, settle()) {
                        return Err(reason);
                    }
                } else {
                    thread::sleep(Duration::from_millis(20));
                }
            };
            let from = session.element(&select(app, from))?;
            session.post("/actions",json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerMove","duration":0,"origin":{"element-6066-11e4-a52e-4f735466cecf":from},"x":0,"y":0},{"type":"pointerDown","button":0},{"type":"pointerMove","duration":200,"origin":"viewport","x":xy[0],"y":xy[1]},{"type":"pointerUp","button":0}]}]}))?;
            Ok(())
        }
        Action::Composing(name, text) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            let text = serde_json::to_string(text).unwrap();
            session.script(&format!("var e = document.querySelector({selector}); e.focus(); e.dispatchEvent(new CompositionEvent('compositionstart', {{bubbles:true}})); var s=e.selectionStart, t=e.selectionEnd; e.setRangeText({text},s,t,'end'); e.dispatchEvent(new InputEvent('input', {{bubbles:true,inputType:'insertCompositionText',data:{text},isComposing:true}})); e.dispatchEvent(new KeyboardEvent('keydown', {{key:'Enter',keyCode:229,isComposing:true,bubbles:true,cancelable:true}})); return null;"))?;
            Ok(())
        }
        Action::CompositionEnd(name) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            session.script(&format!("document.querySelector({selector}).dispatchEvent(new CompositionEvent('compositionend', {{bubbles:true}})); return null;"))?;
            Ok(())
        }
        Action::SetPainter(mode) => {
            act(ws, app, session, &Action::OpenDetails("pane-tools"))?;
            let css = select(app, "grid-painter");
            session.keys(
                &css,
                if *mode == "canvas" {
                    "c\u{E007}"
                } else {
                    "d\u{E007}"
                },
            )?;
            if let Some(reason) = wait_for(
                app,
                session,
                &Check::Attr("grid", "data-painter", mode),
                settle(),
            ) {
                return Err(reason);
            }
            session.keys(&select(app, "grid"), ESCAPE)
        }
        Action::RememberPresentation => {
            if let Some(reason) = wait_for(app, session, &Check::PlanReady, settle()) {
                return Err(reason);
            }
            let started = Instant::now();
            loop {
                let current=session.script(&format!("{READ_PLANS}var p=plans[0],g=document.querySelector('[data-dnacalc=grid][data-grid-active=true]');return !!p&&!p.pending&&!!g&&p.plan.viewport.width===g.clientWidth&&p.plan.viewport.height===g.clientHeight;"))?;
                if current.as_bool() == Some(true) {
                    break;
                }
                if started.elapsed() > settle() {
                    return Err(
                        "The committed viewport does not match the actual active grid".into(),
                    );
                }
                thread::sleep(Duration::from_millis(100));
            }
            session.script(&format!(
                "{READ_PLANS}window.__dcPresentation=plans[0];window.__dcHeaderHeight=document.querySelector('.dc-mast')?.getBoundingClientRect().height;window.__dcTextBounds=Object.fromEntries(Array.from(document.querySelectorAll('[data-dnacalc=cell]')).map(e=>[e.dataset.cell,e.querySelector('.dc-cell-text')?.getBoundingClientRect().width]));return null;"
            ))?;
            Ok(())
        }
        Action::FontLoaded => {
            session
                .script("document.fonts.dispatchEvent(new Event('loadingdone'));return null;")?;
            Ok(())
        }
        Action::LoadLocalFont | Action::LoadAppliedFont => {
            let applied = matches!(action, Action::LoadAppliedFont);
            let script = r#"return (async function() {
                const applied = $APPLIED, family = applied ? 'DnacalcReflow' : 'DnacalcSmokeFont';
                const face = new FontFace(family, applied ? 'local("DejaVu Sans Mono"), local("Liberation Mono"), local("Courier New")' : 'local("DejaVu Sans"), local("Liberation Sans"), local("Arial"), local("Segoe UI")');
                let finish, timer;
                const completed = new Promise((resolve, reject) => {
                    timer = setTimeout(() => reject(new Error('The local font did not complete within 8 seconds')), 8000);
                    finish = event => {
                    if (event.fontfaces.includes(face)) resolve(event.isTrusted);
                }; });
                document.fonts.addEventListener('loadingdone', finish);
                document.fonts.add(face);
                try {
                    const [faces, trusted] = await Promise.all([document.fonts.load('13px '+family, 'iiii123'), completed]);
                    if (!trusted || face.status !== 'loaded' || !faces.includes(face)) throw new Error('No real FontFaceSet completion for the loaded font');
                    const result = { status: face.status, trusted, faces: faces.length };
                    if (applied) window.__dcAppliedFont = result;
                    return result;
                } finally {
                    clearTimeout(timer);
                    document.fonts.removeEventListener('loadingdone', finish);
                    if (!applied) document.fonts.delete(face);
                }
            })();"#.replace("$APPLIED", if applied {"true"}else{"false"});
            let result = session.script(&script)?;
            println!("{} FONT completion: {result}", app.label);
            Ok(())
        }
        Action::Wait(check) => wait_for(app, session, check, settle()).map_or(Ok(()), Err),
        Action::WaitWorkbook(check) => wait_for(app, session, check, Duration::from_secs(120)).map_or(Ok(()), Err),
        Action::Choose(name, value) => {
            let option =
                session.element(&format!("{} option[value=\"{value}\"]", select(app, name)))?;
            session.post(&format!("/element/{option}/click"), json!({}))?;
            Ok(())
        }
        Action::Upload(name, path) => {
            let path = ws.root.join(path);
            upload(app, session, name, &path)
        }
        Action::UploadAs(name, path, filename) => {
            if Path::new(filename).file_name().and_then(|n| n.to_str()) != Some(filename) {
                return Err("Use one test filename".into());
            }
            let target = session.downloads.join(filename);
            fs::copy(ws.root.join(path), &target).map_err(|e| e.to_string())?;
            upload(app, session, name, &target)
        }
        Action::ScrollTo(name, top, left) => {
            let quoted = serde_json::to_string(&select(app, name)).unwrap();
            session.script(&format!(
                "var e=document.querySelector({quoted});if(!e)return false;e.scrollTo({{top:{top},left:{left},behavior:'instant'}});return true;"
            ))?;
            Ok(())
        }
        Action::Window(width, height) => {
            if *width >= 1000 {
                session.post("/window/rect", json!({ "width": width, "height": height }))?;
            }
            session.viewport(*width, *height)
        }
    }
}

/// A browser may create its final download name before finishing the file.
/// Use the existing package reader to wait for complete workbook bytes.
/// One field of the OneCalc session a downloaded workbook holds, read through calc-doc.
fn session_field(bytes: &[u8], field: &str) -> Result<String, String> {
    const NAMESPACE: &str = "urn:dnacalc:onecalc-session";
    let file = calc_doc::read_session(bytes.to_vec(), NAMESPACE).map_err(|e| e.to_string())?;
    let option = |name: &str| -> String {
        let text = file
            .custom
            .as_ref()
            .map(|item| String::from_utf8_lossy(&item.content).into_owned())
            .unwrap_or_default();
        let marker = format!("{name}=\"");
        text.split_once(marker.as_str())
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(value, _)| value.to_owned())
            .unwrap_or_default()
    };
    Ok(match field {
        "/formula" => file
            .formula
            .as_ref()
            .map(|f| f.text.clone())
            .unwrap_or_default(),
        "/array" => file
            .formula
            .as_ref()
            .map(|f| format!("{:?}", f.array))
            .unwrap_or_default(),
        "/sheet" => file.sheet.clone(),
        "/locale" => option("locale"),
        "/number-format" => option("numberFormat"),
        "/date-system" => if file.date_1904 { "1904" } else { "1900" }.to_owned(),
        "/cached" => file
            .cached
            .as_ref()
            .map(|v| format!("{v:?}"))
            .unwrap_or_default(),
        other => {
            let address = other
                .strip_prefix("/cell/")
                .ok_or(format!("no field {other}"))?;
            let split = address
                .find(|c: char| c.is_ascii_digit())
                .ok_or("an address")?;
            let (letters, digits) = address.split_at(split);
            let column = letters.bytes().fold(0u32, |n, b| {
                n * 26 + u32::from(b.to_ascii_uppercase() - b'A' + 1)
            });
            let row: u32 = digits.parse().map_err(|_| "a row")?;
            match file
                .constants
                .iter()
                .find(|c| (c.row, c.column) == (row, column))
                .map(|c| &c.value)
            {
                Some(calc_doc::SessionValue::Number(n)) => n.to_string(),
                Some(calc_doc::SessionValue::Text(t)) => t.clone(),
                Some(calc_doc::SessionValue::Logical(b)) => b.to_string().to_uppercase(),
                Some(calc_doc::SessionValue::Error(code)) => format!("{code:?}"),
                None => String::new(),
            }
        }
    })
}

/// The file's bytes if they are a whole file of their kind (a package that opens, JSON that parses,
/// anything else non-empty).
fn read_download_once(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| {
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if matches!(ext, "xlsx" | "xlsm" | "xltx" | "xltm" | "xlsb") {
            crate::oracle_cases::package_parts(&bytes)?;
        } else if ext == "json" {
            serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string())?;
        } else if bytes.is_empty() {
            return Err("download is empty".into());
        }
        Ok(bytes)
    })
}

/// The file the browser saved for a download named `name`. Firefox reserves the name with an empty
/// file and writes `name(1).ext` when the name is taken: a 0 byte `name` that a late earlier
/// download left behind made the next save land beside it and the case read the empty one
/// (dc-0f1k.11.3). The newest whole file among `name` and `stem(N).ext` is the save.
fn saved_download(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let started = Instant::now();
    loop {
        let mut candidates: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| {
                        let file = e.file_name().to_string_lossy().into_owned();
                        file == name
                            || file
                                .strip_prefix(stem)
                                .and_then(|rest| rest.strip_suffix(&ext))
                                .and_then(|rest| rest.strip_prefix('(')?.strip_suffix(')'))
                                .is_some_and(|n| {
                                    !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                                })
                    })
                    .map(|e| {
                        (
                            e.metadata()
                                .and_then(|m| m.modified())
                                .unwrap_or(std::time::UNIX_EPOCH),
                            e.path(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        let mut last_error = format!("no file named {name} was saved");
        for (_, candidate) in &candidates {
            match read_download_once(candidate) {
                Ok(_) => return Ok(candidate.clone()),
                Err(error) => last_error = format!("{}: {error}", candidate.display()),
            }
        }
        if started.elapsed() >= settle() {
            return Err(format!("download {name} is incomplete: {last_error}"));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn downloaded_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let started = Instant::now();
    loop {
        let result = read_download_once(path);
        match result {
            Ok(bytes) => return Ok(bytes),
            Err(error) if started.elapsed() >= settle() => {
                return Err(format!(
                    "download {} is incomplete: {error}",
                    path.display()
                ));
            }
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Chooses the file `path` in the file input `name`.
fn upload(app: &App, session: &Session, name: &str, path: &Path) -> Result<(), String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("no file {}: {e}", path.display()))?;
    let text = path.display().to_string();
    // Windows' canonical form starts with \\?\, which a browser's file input does not take.
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned();
    session.keys(&select(app, name), &text)
}

/// Waits until `check` holds or `settle` passes; the failure, if any.
fn wait_for(app: &App, session: &Session, check: &Check, settle: Duration) -> Option<String> {
    let started = Instant::now();
    let mut last: Value;
    loop {
        match observe(app, session, check) {
            Ok(seen) if satisfied(check, &seen) => return None,
            Ok(seen) => last = seen,
            Err(e) => last = Value::String(format!("(script failed: {e})")),
        }
        if started.elapsed() > settle {
            let geometry = if let Check::Reachable(name) = check {
                session.script(&format!("var e=document.querySelector('{}');return {{viewport:[innerWidth,innerHeight],scroll:[scrollX,scrollY],rect:e?.getBoundingClientRect().toJSON(),ancestors:e?Array.from((function*(n){{for(;n;n=n.parentElement)yield n;}})(e)).slice(0,8).map(n=>({{tag:n.tagName,role:n.getAttribute('data-dnacalc'),rect:n.getBoundingClientRect().toJSON(),overflow:getComputedStyle(n).overflow}})):[]}};",select(app,name))).map(|v|format!("; geometry {v}")).unwrap_or_default()
            } else if matches!(check, Check::PlanCell(..) | Check::PlanAbsent(_)) {
                session.script(&format!(r#"{READ_PLANS}return {{held:window.__dcViews,active:document.querySelector('[data-dnacalc=name-box]')?.value,status:document.querySelector('[data-dnacalc=status]')?.textContent,plans:plans.map(p=>({{pane:p.pane,pending:p.pending,viewport:p.plan.viewport,scale:p.plan.scale,range:[p.plan.cells[0]?.address,p.plan.cells.at(-1)?.address],cells:p.plan.cells.filter(c=>c.shown.text).slice(-16).map(c=>[c.address,c.shown.text,c.shown.provenance])}}))}};"#)).map(|v|format!("; rendered state {v}")).unwrap_or_default()
            } else {
                String::new()
            };
            return Some(format!(
                "expected {}; saw {last}{geometry}",
                describe(check)
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// A step that took over a second is named, so a slow late-run case shows which step is slow
/// (dc-0f1k.11.3) rather than only that its wait ran out.
fn note_slow_step(
    app: &App,
    session: &Session,
    case: &Case,
    kind: &str,
    number: usize,
    started: Instant,
) {
    let elapsed = started.elapsed();
    if elapsed >= Duration::from_secs(1) {
        // The page's own diagnostics line separates the worker's time from the browser's:
        // "last operation" is the worker's measured time for the last intent.
        let worker = session
            .script("const p=[...document.querySelectorAll('p')].find(p=>p.textContent.includes('last operation'));return p?p.textContent:null;")
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let stalls = session
            .script(&"const s=window.__dcStalls||[];const w=window.__dcWork||[];const now=performance.now();const out=JSON.stringify({stalls:s.slice(-12),worker:w.filter(e=>e[1]>now-ELAPSED-100).slice(-24)});s.length=0;w.length=0;return out;".replace("ELAPSED", &format!("{:.0}", elapsed.as_secs_f64() * 1000.)))
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        println!(
            "{} SLOW {kind} {number} of \"{}\": {:.0} ms; main-thread stalls [start ms, length ms] {stalls}; {worker}",
            app.label,
            case.name,
            elapsed.as_secs_f64() * 1000.
        );
    }
}

/// Runs one case: its actions, then each check until it holds or [`settle()`] passes, then the fault
/// record. Returns the failures.
fn run_case(ws: &Workspace, app: &App, session: &Session, case: &Case) -> Vec<String> {
    let mut failures = Vec::new();
    let mut rendered_state_recorded = false;
    for (index, action) in case.actions.iter().enumerate() {
        let step_started = Instant::now();
        let acted = act(ws, app, session, action);
        note_slow_step(app, session, case, "action", index + 1, step_started);
        if let Err(e) = acted {
            failures.push(format!("action {} failed: {e}", index + 1));
            if matches!(action, Action::Keys(..) | Action::Wait(Check::Focused(_))) {
                if let Ok(state) = session.script(r#"return {focus:document.activeElement?.getAttribute('data-dnacalc'),tag:document.activeElement?.tagName,dialogs:Array.from(document.querySelectorAll('dialog[open]')).map(e=>e.getAttribute('data-dnacalc')),grids:Array.from(document.querySelectorAll('[data-dnacalc=grid]')).map(e=>({active:e.dataset.gridActive,inert:e.inert,tabindex:e.tabIndex,rect:e.getBoundingClientRect().toJSON()})),status:document.querySelector('[data-dnacalc=status]')?.textContent};"#) {
                    failures.push(format!("keyboard page state: {state}"));
                }
            }
            record_input_trace(session, &mut failures);
            return failures;
        }
    }
    for (index, check) in case.checks.iter().enumerate() {
        let step_started = Instant::now();
        let checked = wait_for(app, session, check, settle());
        note_slow_step(app, session, case, "check", index + 1, step_started);
        if let Some(failure) = checked {
            failures.push(failure);
            if !rendered_state_recorded
                && matches!(check, Check::PlanCell(..) | Check::PlanAbsent(_))
            {
                rendered_state_recorded = true;
                if let Ok(state) = session.script(&format!(r#"{READ_PLANS}return {{window:[innerWidth,innerHeight],active:document.querySelector('[data-dnacalc=name-box]')?.value,status:document.querySelector('[data-dnacalc=status]')?.textContent,grids:Array.from(document.querySelectorAll('[data-dnacalc=grid]')).map(g=>({{rect:g.getBoundingClientRect().toJSON(),scroll:[g.scrollLeft,g.scrollTop]}})),plans:plans.map(p=>({{pane:p.pane,pending:p.pending,viewport:p.plan.viewport,publication:p.plan.publication,range:[p.plan.cells[0]?.address,p.plan.cells.at(-1)?.address],formulas:p.plan.cells.filter(c=>c.shown.formula).slice(0,32).map(c=>[c.address,c.shown.text,c.shown.formula,c.shown.provenance])}}))}};"#)) {
                    failures.push(format!("rendered page state: {state}"));
                }
            }
            if matches!(check, Check::PainterStable) {
                if let Ok(state) = session.script(&format!(r#"{READ_PLANS}var changes=[];function compare(a,b,path){{if(JSON.stringify(a)===JSON.stringify(b)||changes.length>=32)return;if(a&&b&&typeof a==='object'&&typeof b==='object'){{for(var k of new Set([...Object.keys(a),...Object.keys(b)]))compare(a[k],b[k],path+'.'+k);}}else changes.push({{path,before:a,after:b}});}}compare(window.__dcPresentation,plans[0],'plan');return changes;"#)) {
                    failures.push(format!("presentation differences: {state}"));
                }
            }
        }
    }
    match faults(app, session) {
        Ok(list) if list.is_empty() => {}
        Ok(list) => failures.extend(list.into_iter().map(|f| format!("page fault: {f}"))),
        Err(e) => failures.push(format!("cannot read the fault record: {e}")),
    }
    record_input_trace(session, &mut failures);
    failures
}

/// Optional diagnostics from a locally instrumented bundle; ordinary pages have no trace.
fn record_input_trace(session: &Session, failures: &mut Vec<String>) {
    if failures.is_empty() {
        return;
    }
    if let Ok(state)=session.script(&format!(r#"if(!window.__dcInputTrace)return null;{READ_PLANS}return {{trace:window.__dcInputTrace.slice(-3000),focus:document.activeElement?.getAttribute('data-dnacalc'),active:document.querySelector('[data-dnacalc=name-box]')?.value,grids:Array.from(document.querySelectorAll('[data-dnacalc=grid]')).map(g=>({{rect:g.getBoundingClientRect().toJSON(),scroll:[g.scrollLeft,g.scrollTop]}})),plans:plans.map(p=>({{pane:p.pane,pending:p.pending,viewport:p.plan.viewport,publication:p.plan.publication,range:[p.plan.cells[0]?.address,p.plan.cells.at(-1)?.address],cells:p.plan.cells.filter(c=>c.shown.text||c.shown.formula).slice(0,24).map(c=>[c.address,c.shown.text,c.shown.formula])}}))}};"#)){
        if !state.is_null(){failures.push(format!("input trace: {state}"));}
    }
}

/// The text of the element `name` selects, or why it could not be read.
fn text_of(app: &App, session: &Session, name: &str) -> String {
    let script = format!(
        "var e = document.querySelector('{}'); return e ? e.textContent : null;",
        select(app, name).replace('\'', "\\'")
    );
    match session.script(&script) {
        Ok(Value::String(text)) => text,
        Ok(other) => format!("(no text: {other})"),
        Err(e) => format!("(script failed: {e})"),
    }
}

/// Opens a workbook from outside the repository, enters the edit, and reports what the page says
/// about it: timings and counts only.
/// Starts (or restarts) the page's freeze meter (dc-p96): a timer task that runs as often as the
/// page lets it and keeps the longest gap between two runs, the longest the page's main thread
/// was busy and could not answer input.
fn freeze_reset(session: &Session) {
    let _ = session.script(
        "window.__dcFreezeMax = 0; if (!window.__dcFreezeTick) { window.__dcFreezeLast = performance.now(); window.__dcFreezeTick = function () { var now = performance.now(); window.__dcFreezeMax = Math.max(window.__dcFreezeMax, now - window.__dcFreezeLast); window.__dcFreezeLast = now; setTimeout(window.__dcFreezeTick, 0); }; setTimeout(window.__dcFreezeTick, 0); } else { window.__dcFreezeLast = performance.now(); } return null;",
    );
}

/// The longest gap the freeze meter saw since [`freeze_reset`], after letting it run once more.
fn freeze_read(session: &Session) -> String {
    thread::sleep(Duration::from_millis(300));
    match session
        .script("return window.__dcFreezeMax || null;")
        .ok()
        .and_then(|v| v.as_f64())
    {
        Some(ms) => format!("{ms:.0} ms"),
        None => "an unknown time".to_owned(),
    }
}

fn run_preview_workbook(
    app: &App,
    session: &Session,
    browser: &str,
    path: &Path,
) -> Result<(), String> {
    let name = path.file_name().ok_or("The workbook path has no file name")?;
    let name = serde_json::to_string(&name.to_string_lossy()).map_err(|e| e.to_string())?;
    session.script(r#"
        const worker = window.__dnaWorker;
        if (!worker) throw Error('Classic workbook worker is missing');
        const envelope = data => {
            const text = Array.isArray(data) ? data[0] : data;
            return typeof text === 'string' ? JSON.parse(text) : null;
        };
        const post = worker.postMessage;
        let request;
        worker.postMessage = function (data, ...args) {
            const packet = envelope(data);
            if (packet?.message?.WorkbookRequest?.Open) request = packet.request;
            return post.call(this, data, ...args);
        };
        window.__dcWorkbookOpen = null;
        worker.addEventListener('message', function opened(event) {
            if (request === undefined) return;
            const packet = envelope(event.data);
            if (packet?.request !== request) return;
            window.__dcWorkbookOpen = packet.message;
            worker.postMessage = post;
            worker.removeEventListener('message', opened);
        });
        return true;
    "#)?;
    upload(app, session, "open-file", path)?;
    let started = Instant::now();
    let probe = format!(r#"
        const page = window.__dnaProbe?.();
        return {{
            open: window.__dcWorkbookOpen,
            shown: page?.stamp,
            view: page?.view,
            ready: document.querySelector('.dna-book-title')?.textContent === {name}
                && (document.querySelector('[data-dnacalc=grid] [role=gridcell]') !== null
                    || document.querySelector('[data-dnacalc=chart-sheet] img')?.naturalWidth > 0),
        }};
    "#);
    loop {
        let evidence = session.script(&probe)?;
        if let Some(failure) = evidence["open"].get("Failure") {
            return Err(format!("The workbook did not open: {failure}"));
        }
        if evidence["ready"] == json!(true)
            && !evidence["shown"].is_null()
            && let Some(opened) = evidence["open"]["WorkbookReply"].get("Stamp")
        {
            let before: calc_skin::Stamp = serde_json::from_value(opened.clone())
                .map_err(|e| format!("Invalid workbook open stamp: {e}"))?;
            let after: calc_skin::Stamp = serde_json::from_value(evidence["shown"].clone())
                .map_err(|e| format!("Invalid Classic model stamp: {e}"))?;
            if before.workbook == after.workbook {
                if evidence["view"] != json!("classic") {
                    return Err(format!("The workbook opened in view {}", evidence["view"]));
                }
                if before.model != after.model {
                    return Err(format!("Opening Classic changed model revision {} → {}", before.model.0, after.model.0));
                }
                let faults = faults(app, session)?;
                if !faults.is_empty() {
                    return Err(format!("Classic reported faults during workbook open: {faults:?}"));
                }
                println!("{} WORKBOOK {browser} {} model {} → {} in {:.3} s",
                    app.label, path.display(), before.model.0, after.model.0, started.elapsed().as_secs_f64());
                return Ok(());
            }
        }
        if started.elapsed() > WORKBOOK_SETTLE {
            return Err("The open reply and the mounted Classic view did not resolve to the same workbook".into());
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn run_workbook(app: &App, session: &Session, browser: &str, run: &WorkbookRun) -> Vec<String> {
    let Some(path) = run.paths.first() else {
        return vec!["There is no workbook to open".to_owned()];
    };
    let mut failures = Vec::new();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let label = app.label;
    let profiling = run.profile.is_some() && browser == "chromium";
    if profiling {
        for (cmd, params) in [
            ("Profiler.enable", json!({})),
            ("Profiler.setSamplingInterval", json!({ "interval": 200 })),
            ("Profiler.start", json!({})),
        ] {
            if let Err(e) =
                session.post("/goog/cdp/execute", json!({ "cmd": cmd, "params": params }))
            {
                return vec![format!("the profiler did not start ({cmd}): {e}")];
            }
        }
    }
    if run.renderer_report.is_some() {
        if let Err(e) = renderer::prepare(session, browser) {
            return vec![e];
        }
    }
    if run.renderer_report.is_none() {
        freeze_reset(session);
    }
    let paint_workbook = match session.script("return document.querySelector('[data-dnacalc=grid][data-grid-active=true]')?.dataset.paintWorkbook || null;") {
        Ok(value) => value,
        Err(e) => return vec![format!("the current workbook paint could not be read: {e}")],
    };
    if let Err(e) = upload(app, session, "open-file", path) {
        return vec![format!("the workbook was not chosen: {e}")];
    }
    let started = Instant::now();
    loop {
        let status = text_of(app, session, "status");
        // A calculation can replace the transient open status before it is observed.
        // The document and changed paint identity still prove the replacement appeared.
        let painted_new = text_of(app, session, "document") == name
            && session.script("return document.querySelector('[data-dnacalc=grid][data-grid-active=true]')?.dataset.paintWorkbook || null;")
                .is_ok_and(|current| !current.is_null() && current != paint_workbook);
        if painted_new {
            println!("{label} WORKBOOK {browser} open: {status}");
            if run.renderer_report.is_none() {
                println!(
                    "{label} WORKBOOK {browser} open froze the page for at most {}",
                    freeze_read(session)
                );
            }
            if profiling && let Some(path) = &run.profile {
                match session.post(
                    "/goog/cdp/execute",
                    json!({ "cmd": "Profiler.stop", "params": {} }),
                ) {
                    Ok(stopped) => match fs::write(path, stopped.to_string()) {
                        Ok(()) => {
                            println!("{label} WORKBOOK {browser} profile: {}", path.display())
                        }
                        Err(e) => failures.push(format!("the profile was not written: {e}")),
                    },
                    Err(e) => failures.push(format!("the profiler did not stop: {e}")),
                }
            }
            break;
        }
        if status.contains("did not open") || started.elapsed() > WORKBOOK_SETTLE {
            failures.push(format!("the workbook did not open: {status}"));
            return failures;
        }
        thread::sleep(Duration::from_millis(200));
    }
    if run.renderer_report.is_some() {
        if let Err(e) = renderer::after_open(session) {
            return vec![e];
        }
    }
    if run.skins
        && let Some(edit) = &run.edit
    {
        failures.extend(measure_skins(app, session, browser, edit));
        if !failures.is_empty() {
            return failures;
        }
    }
    if let Some((sheet, cell, text)) = run.edit.as_ref().filter(|_| !run.skins) {
        let tab = format!("[data-dnacalc=\"sheet-tab\"][data-sheet=\"{sheet}\"]");
        let split = text.chars().next().map_or(0, char::len_utf8);
        let (first, rest) = text.split_at(split);
        let started_edit = (|| {
            // The tab is clicked in the page: a long row of tabs may hide it from a pointer.
            session.script(&format!(
                "document.querySelector('{}').click(); return null;",
                tab.replace('\'', "\\'")
            ))?;
            // Use the same focus and input events as the smoke cases; WebDriver Clear
            // does not necessarily update the name box's reactive edit state.
            act_click(app, session, "name-box")?;
            session.keys(&select(app, "name-box"), "\u{E009}a\u{E000}")?;
            session.keys(&select(app, "name-box"), &format!("\u{E003}{cell}{ENTER}"))?;
            if let Some(reason) = wait_for(
                app,
                session,
                &Check::Focused("grid"),
                Duration::from_secs(30),
            ) {
                return Err(reason);
            }
            let selected = session.script("return document.querySelector('[data-dnacalc=name-box]').value;")?;
            if !selected.as_str().is_some_and(|at| at.eq_ignore_ascii_case(cell)) {
                return Err(format!("navigation selected {selected} instead of {cell}"));
            }
            session.keys(&select(app, "grid"), first)
        })();
        if let Err(e) = started_edit {
            failures.push(format!("the edit did not start: {e}"));
            return failures;
        }
        let before = text_of(app, session, "status");
        let before_paint = match session.script("return document.querySelector('[data-dnacalc=grid][data-grid-active=true]')?.dataset.paintRevision || null;") {
            Ok(value) => value,
            Err(e) => return vec![format!("the current edit paint could not be read: {e}")],
        };
        if run.renderer_report.is_none() {
            freeze_reset(session);
        }
        if let Err(e) = session.keys(&select(app, "cell-editor"), &format!("{rest}{ENTER}")) {
            failures.push(format!("the edit was not entered: {e}"));
            return failures;
        }
        let started = Instant::now();
        if run.renderer_report.is_some() {
            match session.script("return window.__rendererMeasurement.editPromise ? window.__rendererMeasurement.editPromise.then(()=>true) : false;") {
                Ok(Value::Bool(true)) => println!(
                    "{label} WORKBOOK {browser} edit {sheet}!{cell}: {} (painted after {:.1} s)",
                    text_of(app, session, "status"), started.elapsed().as_secs_f64()
                ),
                other => {
                    failures.push(format!("the edit's paint publication was not observed: {other:?}"));
                    return failures;
                }
            }
        } else {
            loop {
                let status = text_of(app, session, "status");
                let painted = session.script("return document.querySelector('[data-dnacalc=grid][data-grid-active=true]')?.dataset.paintRevision || null;")
                    .is_ok_and(|current| !current.is_null() && current != before_paint);
                if painted {
                    println!(
                        "{label} WORKBOOK {browser} edit {sheet}!{cell}: {status} (seen after {:.1} s)",
                        started.elapsed().as_secs_f64()
                    );
                    println!(
                        "{label} WORKBOOK {browser} edit froze the page for at most {}",
                        freeze_read(session)
                    );
                    break;
                }
                if status != before && (status.contains("refused") || status.contains("failed")) {
                    failures.push(format!("the edit did not complete: {status}"));
                    return failures;
                }
                if started.elapsed() > WORKBOOK_SETTLE {
                    failures.push("the edit's status never came".to_owned());
                    return failures;
                }
                thread::sleep(Duration::from_millis(200));
            }
        }
    }
    let started = Instant::now();
    if let Some(dir) = &run.renderer_report {
        return match renderer::finish(session, browser, path, dir) {
            Ok(()) => faults(app, session).unwrap_or_else(|e| vec![e]),
            Err(e) => vec![e],
        };
    }
    if let Err(e) = act_click(app, session, "skin-atlas") {
        failures.push(e);
        return failures;
    }
    // The totals are computed once the atlas is shown; wait for a non-empty line.
    loop {
        let totals = text_of(app, session, "atlas-totals");
        if totals.contains("formula cells") {
            println!(
                "{label} WORKBOOK {browser} atlas: {totals} (shown after {:.1} s)",
                started.elapsed().as_secs_f64()
            );
            println!(
                "{label} WORKBOOK {browser} {}",
                text_of(app, session, "atlas-timings")
            );
            println!(
                "{label} WORKBOOK {browser} {}",
                text_of(app, session, "atlas-memory")
            );
            break;
        }
        if started.elapsed() > WORKBOOK_SETTLE {
            failures.push("the atlas never showed its totals".to_owned());
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    match faults(app, session) {
        Ok(list) if list.is_empty() => {}
        Ok(list) => failures.extend(list.into_iter().map(|f| format!("page fault: {f}"))),
        Err(e) => failures.push(format!("cannot read the fault record: {e}")),
    }
    failures
}

/// The skins `--skins` times, each with the selector of what shows it is there.
const TIMED_SKINS: [(&str, &str); 4] = [
    ("grid", "[data-skin=\"grid\"]"),
    ("tree", "[data-dnacalc=\"tree-row\"][data-kind=\"cell\"]"),
    (
        "canvas",
        "[data-dnacalc=\"canvas-node\"][data-center=\"true\"]",
    ),
    ("ledger", "[data-dnacalc=\"ledger-row\"]"),
];

/// Milliseconds in the page from the mark `window.__dcT0` until `css` selects an element, seen
/// from a timer task: one runs only once the page's work for the click or the key (the handler,
/// the intent, the reactive updates it queued) is done.
fn painted_after_mark(session: &Session, css: &str) -> Result<f64, String> {
    let script = format!(
        "var done = arguments[arguments.length - 1]; var sel = '{}';\
         function check() {{ var ms = performance.now() - window.__dcT0; if (document.querySelector(sel)) {{ done(ms); }} else if (ms > 100000) {{ done(-1); }} else {{ setTimeout(check, 2); }} }} setTimeout(check, 0);",
        css.replace('\'', "\\'")
    );
    let value = session.post("/execute/async", json!({ "script": script, "args": [] }))?;
    match value.get("value").unwrap_or(&value).as_f64() {
        Some(ms) if ms >= 0.0 => Ok(ms),
        Some(_) => Err(format!("nothing matched {css} within 100 s")),
        None => Err(format!("no time from the page: {value}")),
    }
}

/// `--skins`: shows each skin of [`TIMED_SKINS`] and enters the edit with it shown, printing the
/// times the page measured.
fn measure_skins(
    app: &App,
    session: &Session,
    browser: &str,
    (sheet, cell, text): &(String, String, String),
) -> Vec<String> {
    let label = app.label;
    if let Err(e) = session.post("/timeouts", json!({ "script": 600_000 })) {
        return vec![format!("the script timeout was not set: {e}")];
    }
    let base: f64 = text.parse().unwrap_or(1.0);
    for (index, (skin, mark)) in TIMED_SKINS.iter().enumerate() {
        let shown = (|| {
            session.script("window.__dcT0 = performance.now(); return null;")?;
            act_click(app, session, &format!("skin-{skin}"))?;
            painted_after_mark(session, mark)
        })();
        let shown = match shown {
            Ok(ms) => ms,
            Err(e) => return vec![format!("the {skin} skin did not show: {e}")],
        };
        let value = base + index as f64;
        let edited = (|| {
            // The tab is clicked in the page: a long row of tabs may hide it from a pointer.
            let tab = format!("[data-dnacalc=\"sheet-tab\"][data-sheet=\"{sheet}\"]");
            session.script(&format!(
                "document.querySelector('{}').click(); return null;",
                tab.replace('\'', "\\'")
            ))?;
            session.clear(&select(app, "name-box"))?;
            session.keys(&select(app, "name-box"), &format!("{cell}{ENTER}"))?;
            session.clear(BAR)?;
            session.keys(BAR, &value.to_string())?;
            session.script("window.__dcT0 = performance.now(); return null;")?;
            session.keys(BAR, ENTER)?;
            painted_after_mark(session, mark)
        })();
        let edited = match edited {
            Ok(ms) => ms,
            Err(e) => return vec![format!("the edit with the {skin} skin shown failed: {e}")],
        };
        println!(
            "{label} WORKBOOK {browser} skin {skin}: shown in {shown:.0} ms; edit {sheet}!{cell}={value} done in {edited:.0} ms; {}",
            text_of(app, session, "status")
        );
    }
    Vec::new()
}

/// Opens, with a real click on its summary as a person would, the closed disclosure that holds the
/// element, so that an action on a control inside one (DNA OneCalc's Inputs) reaches it.
fn reveal(session: &Session, css: &str) -> Result<(), String> {
    let quoted = serde_json::to_string(css).unwrap();
    for _ in 0..4 {
        let closed = session.script(&format!(
            "var e=document.querySelector({quoted});if(!e)return false;if(e.tagName==='SUMMARY')e=e.parentElement.parentElement;if(!e)return false;var d=e.closest('details:not([open])');if(!d)return false;d.setAttribute('data-revealing','1');return true;"
        ))?;
        if closed != Value::Bool(true) {
            return Ok(());
        }
        let summary = session.element("details[data-revealing=\"1\"] > summary")?;
        session.post(&format!("/element/{summary}/click"), json!({}))?;
        session.script("document.querySelectorAll('details[data-revealing]').forEach(function(d){d.removeAttribute('data-revealing');});return true;")?;
    }
    Ok(())
}

fn act_click(app: &App, session: &Session, name: &str) -> Result<(), String> {
    if renderer::click_cell(app, session, name, false)? {
        return Ok(());
    }
    let selector = select(app, name);
    if app.role_attribute == "data-onecalc" {
        reveal(session, &selector)?;
    }
    if name.starts_with("skin-") || matches!(name, "save" | "new" | "name-manager" | "format-apply")
    {
        // These buttons are disabled until earlier workbook input has answered. WebDriver
        // reports a successful click on a disabled button without dispatching it. Wait for
        // the same availability a person sees before making the ordinary pointer click.
        let quoted = serde_json::to_string(&selector).unwrap();
        let started = Instant::now();
        let mut waited = false;
        loop {
            if session.script(&format!(
                "var e=document.querySelector({quoted});return !!e&&!e.disabled;"
            ))? == Value::Bool(true)
            {
                break;
            }
            if started.elapsed() >= settle() {
                return Err(format!("{name} did not become enabled before the click"));
            }
            waited = true;
            thread::sleep(Duration::from_millis(20));
        }
        if waited {
            println!(
                "{} SMOKE action waited for {name} to become enabled ({:.0} ms)",
                app.label,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
    let element = session.element(&selector)?;
    match session.post(&format!("/element/{element}/click"), json!({})) {
        // A worker reply can replace a control between lookup and click. The stale-reference
        // response means no click was dispatched; reacquire once, including field clicks.
        Err(error) if error.contains("stale element reference") => {
            let current = session.element(&selector)?;
            session.post(&format!("/element/{current}/click"), json!({}))?;
        }
        other => {
            other?;
        }
    }
    Ok(())
}

/// The page setup's steps and their times. A setup over [`SLOW_SETUP`] is printed with the new
/// document's own navigation timing, so a slow group start says whether the browser was slow to
/// begin the navigation (leaving the old document), to load the new one, or the app to start.
struct SetupPhases {
    started: Instant,
    last: Instant,
    steps: Vec<(&'static str, Duration)>,
}

const SLOW_SETUP: Duration = Duration::from_secs(2);

impl SetupPhases {
    fn new() -> Self {
        let now = Instant::now();
        SetupPhases { started: now, last: now, steps: Vec::new() }
    }

    fn mark(&mut self, step: &'static str) {
        let now = Instant::now();
        self.steps.push((step, now - self.last));
        self.last = now;
    }

    fn report(&self, app: &App, session: &Session) {
        let total = self.started.elapsed();
        if total < SLOW_SETUP {
            return;
        }
        let steps = self
            .steps
            .iter()
            .map(|(step, took)| format!("{step} {:.0} ms", took.as_secs_f64() * 1000.))
            .collect::<Vec<_>>()
            .join(", ");
        // The document's age and its navigation entry, in ms from its time origin.
        let document = session
            .script("const n=performance.getEntriesByType('navigation')[0];return JSON.stringify({age:Math.round(performance.now()),unload:n&&Math.round(n.unloadEventEnd),response:n&&Math.round(n.responseEnd),interactive:n&&Math.round(n.domInteractive),load:n&&Math.round(n.loadEventEnd)});")
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        println!(
            "{} SLOW page setup: {:.0} ms ({steps}); new document {document}",
            app.label,
            total.as_secs_f64() * 1000.
        );
    }
}

/// Navigate each group to a new document, clear retained browser storage and downloads, and
/// restore the desktop viewport. Only cases inside a group may share page state.
fn start_group(app: &App, session: &Session, page: &str) -> Result<(), String> {
    let mut phases = SetupPhases::new();
    session.script(
        "try { localStorage.clear(); sessionStorage.clear(); } catch (_) {} return true;",
    )?;
    phases.mark("storage cleared");
    // dc-9k7y4: in one Chromium tab the app's start grew from 0.4 s to over 30 s across a run's
    // 330 groups (WebDriver's script timeout then stopped the browser); each group in a new tab
    // starts in a new renderer process. Firefox's starts do not grow; it keeps its tab.
    if session.bidi.is_none() && !session.attached {
        session.fresh_tab()?;
        phases.mark("new tab");
    }
    session.post("/window/rect", json!({"width":1280,"height":1000}))?;
    session.viewport(1280, 1000)?;
    phases.mark("window sized");
    for entry in fs::read_dir(&session.downloads).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_file() {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    if page.contains('#') {
        // A fragment-only navigation can keep the previous document and its running app.
        session.post("/url", json!({ "url": "about:blank" }))?;
    }
    session.post("/url", json!({ "url": page }))?;
    phases.mark("navigated");
    let started = Instant::now();
    loop {
        let ready = session.script(&format!(
            "return document.documentElement.getAttribute('{}');",
            app.ready_attribute
        ))?;
        let worker_ready = app.key != "calc"
            || app.groups[0].name == "worker-fault"
            || session
                .script("return document.documentElement.getAttribute('data-dnacalc-worker')")?
                .as_str()
                == Some("ready");
        if ready.as_str() == Some("true") && worker_ready {
            // A heartbeat records every stretch the page's main thread was blocked, so a slow
            // step can say whether the page or the worker was busy (see `note_slow_step`).
            session.script("if(!window.__dcStalls){window.__dcStalls=[];let last=performance.now();setInterval(()=>{const now=performance.now();if(now-last>250)window.__dcStalls.push([Math.round(last),Math.round(now-last)]);last=now;},50);window.__dcWork=[];const note=(kind,data)=>{const text=typeof data==='string'?data:(Array.isArray(data)&&typeof data[0]==='string'?data[0]:'');window.__dcWork.push([kind,Math.round(performance.now()),text.slice(0,48)]);};const send=Worker.prototype.postMessage;Worker.prototype.postMessage=function(message,...rest){if(!this.__dcTraced){this.__dcTraced=true;this.addEventListener('message',e=>note('reply',e.data));}note('send',message);return send.call(this,message,...rest);};}return true;")?;
            phases.mark("app ready");
            phases.report(app, session);
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(30) {
            return Err(format!(
                "the app did not start within 30 s; faults {:?}",
                faults(app, session)?
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Why a group cannot run in the desktop exe's WebView2 (the app's own page is the same; only the
/// harness's need for a browser feature the exe's window does not have differs), or `None` when it
/// runs. The reason names what the browsers have and the WebView2 window lacks.
fn desktop_skip(app: &App, group: &CaseGroup, _selected: &[usize]) -> Option<&'static str> {
    // OneCalc's desktop saves through its own native dialog, which needs a person.
    if app.key == "onecalc" && group.name.ends_with("-browser") {
        return Some(
            "the native save dialog needs a person; the browser's own download folder is read",
        );
    }
    // The fault page serves a worker script that fails to start; the desktop's worker is the native
    // server and has no script to fail, so the browser's Worker startup error cannot occur there.
    if app.key == "calc" && group.name == "worker-fault" {
        return Some(
            "a browser Worker whose script fails to start has no desktop equivalent: the desktop worker is native",
        );
    }
    None
}

/// Drive a manifest through the operator's Studio and confirm the workbook identity and
/// model revision stay fixed. The images show the declared preview and the three base themes.
fn run_skin_workbook(
    ws: &Workspace,
    session: &Session,
    browser: &str,
    workbook: &Path,
    manifest: &Path,
) -> Result<(), String> {
    let workbook = fs::canonicalize(workbook).map_err(|error| error.to_string())?;
    let source = fs::read_to_string(manifest).map_err(|error| error.to_string())?;
    let skin: calc_skin::SkinManifest =
        serde_json::from_str(&source).map_err(|error| error.to_string())?;
    session.keys("[data-dnacalc=open-file]", &workbook.to_string_lossy())?;
    let file = serde_json::to_string(&workbook.file_name().unwrap_or_default().to_string_lossy())
        .map_err(|error| error.to_string())?;
    let before = wait_skin(session, &format!(
        "const probe = window.__dnaProbe?.(); return document.querySelector('.dna-book-title')?.textContent === {file} && probe?.stamp && probe?.seam === 'idle' ? probe.stamp : null;"
    ), "the workbook failed to open")?;
    let classic = session.element("[data-command='view.classic']")?;
    session.post(&format!("/element/{classic}/click"), json!({}))?;
    wait_skin(session,
        "return window.__dnaProbe?.().view === 'classic' && !!document.querySelector('.dna-sheet tbody tr');",
        "Classic did not show the worksheet"
    )?;
    wait_skin(session,
        "return document.querySelector('[data-dnacalc=calculation]')?.dataset.running === 'false';",
        "The opening calculation did not finish"
    )?;
    let out = ws.root.join("target/app-smoke-skins").join(std::process::id().to_string()).join(browser);
    fs::create_dir_all(&out).map_err(|error| error.to_string())?;
    let after = skin_trial(session, &out, &source, "declared", &skin.theme.base, &before)?;
    for theme in ["cockpit-light", "cockpit-dark", "high-contrast"] {
        let sample = json!({
            "schema": "dna.skin/1",
            "id": "smoke-base-theme",
            "name": theme,
            "theme": { "base": theme, "density": "working" },
        });
        skin_trial(session, &out, &sample.to_string(), theme, theme, &before)?;
    }
    println!(
        "SKIN {browser} · {} · model {} → {} · 4 images in {}",
        skin.name, before["model"], after["model"], out.display()
    );
    Ok(())
}

fn skin_trial(
    session: &Session,
    out: &Path,
    source: &str,
    image: &str,
    theme: &str,
    before: &Value,
) -> Result<Value, String> {
    let click = |command: &str| {
        let button = session.element(&format!("[data-command='{command}']"))?;
        session.post(&format!("/element/{button}/click"), json!({})).map(|_| ())
    };
    const SOURCE: &str = "[data-dnacalc=skin-source]";
    click("studio.open")?;
    wait_skin(session, &format!("return !!document.querySelector({});", json!(SOURCE)),
        "Studio did not open")?;
    // Insert the whole declaration once through the textarea's native input event. In
    // particular, multiline JSON remains one draft instead of repeatedly starting validation.
    session.script(&format!(
        "const field=document.querySelector({}); field.value={}; field.dispatchEvent(new Event('input', {{bubbles:true}})); return true;",
        json!(SOURCE), json!(source)
    ))?;
    click("studio.try-on")?;
    let skin: calc_skin::SkinManifest = serde_json::from_str(source).map_err(|error| error.to_string())?;
    let tokens = dna_strand::theme::Theme::ALL.into_iter()
        .find(|variant| variant.id() == theme)
        .ok_or_else(|| format!("Unknown Strand theme {theme}"))?
        .tokens();
    let colour = |token, default: dna_strand::Rgb| {
        skin.theme.overrides.get(token).cloned().unwrap_or_else(|| default.to_hex())
    };
    let applied = wait_skin(session, &format!(
        r#"const book=document.querySelector('.dna-workbook');
        if (book?.dataset.dnaTheme !== {} || !document.querySelector('[data-dnacalc=skin-try-on]')) return null;
        const sample=document.createElement('span');
        const matches=(selector, colour) => {{
            sample.style.backgroundColor=colour;
            return getComputedStyle(book.querySelector(selector)).backgroundColor === sample.style.backgroundColor;
        }};
        return matches('.dna-book-stage', {}) && matches('.dna-book-mast', {}) ? window.__dnaProbe().stamp : null;"#,
        json!(theme), json!(colour("paper", tokens.paper)), json!(colour("chrome", tokens.chrome)),
    ), "Studio did not mount the declared skin")?;
    if ["workbook", "model", "view"].into_iter().any(|field| before[field] != applied[field]) {
        return Err(format!("The workbook changed during Try-On ({before} → {applied})"));
    }
    paint::paint_frames(session)?;
    let screenshot = webdriver(session.port, "GET", &format!("/session/{}/screenshot", session.id), None)?;
    fs::write(
        out.join(format!("{image}.png.base64")),
        screenshot.as_str().ok_or("WebDriver returned no screenshot")?,
    ).map_err(|error| error.to_string())?;
    click("studio.discard")?;
    Ok(applied)
}

fn wait_skin(session: &Session, script: &str, message: &str) -> Result<Value, String> {
    let start = Instant::now();
    loop {
        let value = session.script(script)?;
        if !value.is_null() && value != Value::Bool(false) {
            return Ok(value);
        }
        if start.elapsed() > Duration::from_secs(15) {
            let notice = session.script("return window.__dnaProbe?.().notice ?? null;")?;
            return Err(format!("{message}. {notice}"));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Runs `app`'s selected groups in one new session of `browser`, from group `from` (an index into
/// `app.groups`, then into the workbook paths after them). A group that cannot start stops the run
/// with what ran before it ([`Interrupted`]); a case's failure is counted and the run goes on.
fn run_browser(
    ws: &Workspace,
    app: &App,
    browser: &Browser,
    page: &str,
    workbook: Option<&WorkbookRun>,
    selection: &SmokeSelection,
    from: usize,
) -> Result<(usize, usize, usize), Interrupted> {
    let before_any = |error: String| Interrupted { error, resume: from, counts: (0, 0, 0) };
    if let Some(run) = workbook.filter(|r| r.renderer_report.is_some()) {
        return renderer::run_measurements(ws, app, browser, page, run)
            .map(|(p, f)| (p, f, 0))
            .map_err(before_any);
    }
    let (_driver, session) = open_attached(
        browser,
        &ws.root.join("target/app-smoke-downloads"),
        None,
        selection.attach.as_deref(),
        selection.save_dir.as_deref(),
    )
    .map_err(before_any)?;
    let page = renderer::page(page, selection.renderer.as_deref());
    let page = page.as_str();
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    let outcome = (|| -> Result<(), (String, usize)> {
        let groups = app.groups.iter().enumerate().skip(from);
        for (group_index, group) in groups.filter(|_| !workbook.is_some_and(|run| run.skin.is_some())) {
            let stopped = |error: String| (error, group_index);
            let selected: Vec<usize> = (group.start..group.end)
                .filter(|&i| selection.selected(group, i, &app.cases[i]))
                .collect();
            let Some(&last) = selected.last() else {
                continue;
            };
            // A run in the desktop exe's WebView2 reports what only a browser can do as skipped,
            // with the reason, and counts it: never as a pass.
            if selection.attach.is_some() {
                if let Some(reason) = desktop_skip(app, group, &selected) {
                    skipped += selected.len();
                    for &index in &selected {
                        println!(
                            "{} SMOKE {} skipped: {} ({reason})",
                            app.label, browser.name, app.cases[index].name
                        );
                    }
                    println!(
                        "{} GROUP {} {}: {} skipped ({reason})",
                        app.label,
                        browser.name,
                        group.name,
                        selected.len()
                    );
                    continue;
                }
            }
            let started = Instant::now();
            if app.key == "onecalc" && !group.name.starts_with("skin-0") {
                let (url, fragment) = page.find('#').map_or((page, ""), |hash| page.split_at(hash));
                let join = if url.contains('?') { '&' } else { '?' };
                let legacy = format!("{url}{join}skin=legacy{fragment}");
                start_group(app, &session, &legacy).map_err(stopped)?;
            } else {
                start_group(app, &session, page).map_err(stopped)?;
            }
            for (number, action) in group.setup.iter().enumerate() {
                if let Err(error) = act(ws, app, &session, action) {
                    // Which step of the group's setup, and where the keys were going.
                    let state = session
                        .script(r#"return {focus:document.activeElement?.getAttribute('data-dnacalc')??document.activeElement?.tagName,editing:window.__dnaProbe?.().draft??null,dialogs:Array.from(document.querySelectorAll('dialog[open],[data-dialog]')).map(e=>e.getAttribute('data-dialog')||e.getAttribute('data-dnacalc')),status:document.querySelector('[data-dnacalc=status]')?.textContent};"#)
                        .map(|state| format!("; page state {state}"))
                        .unwrap_or_default();
                    return Err(stopped(format!(
                        "group {} setup action {} failed: {error}{state}",
                        group.name,
                        number + 1
                    )));
                }
            }
            let (mut gp, mut gf, mut prerequisites) = (0, 0, 0);
            // Earlier cases are explicit prerequisites, including all their assertions. A
            // failed prerequisite fails the run even when its name did not match the filter.
            for index in group.start..=last {
                let case = &app.cases[index];
                let requested = selected.contains(&index);
                let case_started = Instant::now();
                let failures = run_case(ws, app, &session, case);
                if !requested {
                    prerequisites += 1;
                }
                if failures.is_empty() {
                    if requested {
                        passed += 1;
                        gp += 1;
                    }
                    println!(
                        "{} SMOKE {} {}passed: {} ({:.0} ms)",
                        app.label,
                        browser.name,
                        if requested { "" } else { "prerequisite " },
                        case.name,
                        case_started.elapsed().as_secs_f64() * 1000.
                    );
                } else {
                    failed += 1;
                    gf += 1;
                    println!(
                        "{} SMOKE {} {}failed: {}",
                        app.label,
                        browser.name,
                        if requested { "" } else { "prerequisite " },
                        case.name
                    );
                    for failure in failures {
                        println!("    {failure}");
                    }
                    // An open dialog usually says why a command was refused.
                    if let Ok(dialogs)=session.script("return Array.from(document.querySelectorAll('dialog[open]')).map(d=>(d.getAttribute('data-dnacalc')||'dialog')+': '+d.textContent.replace(/ +/g,' ').slice(0,400));") {
                        if dialogs.as_array().is_some_and(|d|!d.is_empty()) {
                            println!("{} OPEN DIALOGS AT FAILURE: {dialogs}",app.label);
                        }
                    }
                    if case
                        .actions
                        .iter()
                        .any(|action| matches!(action, Action::ResizeHeader(..)))
                    {
                        if let Ok(context)=session.script(r#"return {resize:window.__dcResizeTrace,active:document.querySelector('[data-dnacalc=name-box]')?.value,status:document.querySelector('[data-dnacalc=status]')?.textContent,focus:document.activeElement?.getAttribute('data-dnacalc'),zoom:document.querySelector('[data-dnacalc=zoom]')?.textContent};"#) {
                            println!("{} RESIZE FAILURE CONTEXT: {context}",app.label);
                        }
                    }
                }
            }
            println!(
                "{} GROUP {} {}: {gp} passed, {gf} failed, {prerequisites} prerequisites; {:.3} s (page setup included)",
                app.label,
                browser.name,
                group.name,
                started.elapsed().as_secs_f64()
            );
        }
        if let Some(run) = workbook {
            for (offset, path) in run.paths.iter().enumerate() {
                let index = app.groups.len() + offset;
                if index < from {
                    continue;
                }
                let started = Instant::now();
                start_group(app, &session, page).map_err(|error| (error, index))?;
                let failures = if let Some(manifest) = &run.skin {
                    run_skin_workbook(ws, &session, browser.name, path, manifest)
                        .err().into_iter().collect()
                } else if app.key == "classic-preview" {
                    run_preview_workbook(app, &session, browser.name, path)
                        .err().into_iter().collect()
                } else {
                    run_workbook(app, &session, browser.name, run)
                };
                if failures.is_empty() {
                    passed += 1;
                } else {
                    failed += 1;
                    for failure in failures {
                        println!("    {failure}");
                    }
                }
                println!(
                    "{} GROUP {} workbook: {:.3} s ({})",
                    app.label,
                    browser.name,
                    started.elapsed().as_secs_f64(),
                    path.display()
                );
            }
        }
        Ok(())
    })();
    session.end();
    match outcome {
        Ok(()) => Ok((passed, failed, skipped)),
        Err((error, resume)) => Err(Interrupted { error, resume, counts: (passed, failed, skipped) }),
    }
}

/// A browser run that stopped before a group could start: why, the group to resume from (as
/// [`run_browser`]'s `from`), and the passed, failed and skipped counts of the groups before it.
#[derive(Debug, PartialEq)]
struct Interrupted {
    error: String,
    resume: usize,
    counts: (usize, usize, usize),
}

/// Whether `error` is the WebDriver session failing (the driver not answering, the browser or its
/// page gone, a script the page did not run in the driver's time), not the app failing a step.
fn session_failure(error: &str) -> bool {
    const TRANSPORT: [&str; 4] = [
        "cannot reach the driver",
        "cannot read the driver's answer",
        "cannot write to the driver",
        "the driver's answer ended inside its header",
    ];
    const CODES: [&str; 6] = [
        "script timeout",
        "timeout",
        "invalid session id",
        "no such window",
        "session not created",
        "unknown error",
    ];
    if TRANSPORT.iter().any(|prefix| error.starts_with(prefix)) {
        return true;
    }
    // `webdriver` reports a driver error as "<METHOD> /session<path>: <code>: <message>".
    let Some((_, rest)) = error.split_once(" /session") else {
        return false;
    };
    let Some((_, after_path)) = rest.split_once(": ") else {
        return false;
    };
    let code = after_path.split(": ").next().unwrap_or_default();
    CODES.contains(&code)
}

/// Runs a browser (`run(from)`, as [`run_browser`]) from its first group; when its session fails
/// ([`session_failure`]), once more in a new session from the group it could not start, with the
/// retry printed. Returns the counts and the number of retries, or why the browser did not finish.
fn with_session_retry(
    label: &str,
    browser: &str,
    mut run: impl FnMut(usize) -> Result<(usize, usize, usize), Interrupted>,
) -> Result<((usize, usize, usize), usize), String> {
    match run(0) {
        Ok(counts) => Ok((counts, 0)),
        Err(first) if session_failure(&first.error) => {
            let (p, f, s) = first.counts;
            println!(
                "{label} SMOKE {browser} RETRY in a new session from group {} ({p} passed, {f} failed before it) after: {}",
                first.resume, first.error
            );
            match run(first.resume) {
                Ok((p2, f2, s2)) => Ok(((p + p2, f + f2, s + s2), 1)),
                Err(second) => Err(format!(
                    "{} (after one retry in a new session; the first session failed with: {})",
                    second.error, first.error
                )),
            }
        }
        Err(first) => Err(first.error),
    }
}

/// What a smoke run drives: a bundle folder it serves itself (built first when none is named), or
/// a page already served at a URL (`--url`; `cargo xtask site smoke` serves a packed release with
/// the site's headers and passes its URL).
pub(crate) enum SmokeTarget {
    Bundle(Option<PathBuf>),
    Url(String),
}

pub(crate) fn smoke(
    ws: &Workspace,
    app: &App,
    target: SmokeTarget,
    only: Option<&str>,
    workbook: Option<&WorkbookRun>,
) -> ExitCode {
    smoke_selected(
        ws,
        app,
        target,
        only,
        workbook,
        &SmokeSelection {
            suite: Some("full".into()),
            ..Default::default()
        },
    )
}

fn smoke_selected(
    ws: &Workspace,
    app: &App,
    target: SmokeTarget,
    only: Option<&str>,
    workbook: Option<&WorkbookRun>,
    selection: &SmokeSelection,
) -> ExitCode {
    const FAULT_GROUPS: [CaseGroup; 1] = [CaseGroup {
        name: "worker-fault",
        start: 0,
        end: CALC_WORKER_FAULT_CASES.len(),
        core: 0,
        setup: &[],
    }];
    const LATENCY_GROUPS: [CaseGroup; 4] = [
        CaseGroup {
            name: "worker-latency",
            start: 0,
            end: 22,
            core: 0,
            setup: &[],
        },
        CaseGroup {
            name: "array-detail-latency",
            start: 22,
            end: 24,
            core: 0,
            setup: &[],
        },
        CaseGroup {
            name: "review-latency",
            start: 24,
            end: 27,
            core: 0,
            setup: &[],
        },
        CaseGroup {
            name: "namebox-latency",
            start: 27,
            end: CALC_LATENCY_CASES.len(),
            core: 0,
            setup: &[],
        },
    ];
    let mut fault_app = app.clone();
    fault_app.cases = CALC_WORKER_FAULT_CASES;
    fault_app.groups = &FAULT_GROUPS;
    let mut latency_app = app.clone();
    let preview_latency = app.key == "classic-preview" && selection.desktop.is_none();
    if preview_latency {
        latency_app.cases = PREVIEW_LATENCY_CASES;
        latency_app.groups = PREVIEW_LATENCY_GROUPS;
    } else {
        latency_app.cases = CALC_LATENCY_CASES;
        latency_app.groups = &LATENCY_GROUPS;
    }
    let local = matches!(&target, SmokeTarget::Bundle(_));
    let run_fault = local && app.key == "calc";
    let run_latency = local && (app.key == "calc" || preview_latency);
    let count = selection.count(app)
        + if run_fault { selection.count(&fault_app) } else { 0 }
        + if run_latency { selection.count(&latency_app) } else { 0 };
    if count == 0 && workbook.is_none() {
        eprintln!("{} SMOKE: no cases match the selection", app.label);
        return ExitCode::from(2);
    }
    if selection.list {
        for variant in std::iter::once(app)
            .chain(run_fault.then_some(&fault_app))
            .chain(run_latency.then_some(&latency_app))
        {
            for group in variant.groups {
                for index in group.start..group.end {
                    if selection.selected(group, index, &variant.cases[index]) {
                        println!("{} {}: {}", app.key, group.name, variant.cases[index].name);
                    }
                }
            }
        }
        return ExitCode::SUCCESS;
    }
    let mut fault_page = None;
    let mut latency_page = None;
    let page = match target {
        SmokeTarget::Url(url) => {
            println!("{} driving the page at {url}", app.label);
            url
        }
        SmokeTarget::Bundle(bundle_dir) => {
            let dir = match bundle_dir {
                Some(dir) => dir,
                None => {
                    let dir = ws.root.join(app.default_out);
                    if let Err(e) = bundle(ws, app, &dir) {
                        println!("{} RESULT failed: {e}", app.label);
                        return ExitCode::from(1);
                    }
                    dir
                }
            };
            let headers = match SiteHeaders::load(ws) {
                Ok(headers) => Arc::new(headers),
                Err(e) => {
                    println!("{} RESULT failed: {e}", app.label);
                    return ExitCode::from(1);
                }
            };
            let port = match serve(dir.clone(), Some(headers.clone())) {
                Ok(port) => port,
                Err(e) => {
                    println!("{} RESULT failed: {e}", app.label);
                    return ExitCode::from(1);
                }
            };
            if run_fault && selection.count(&fault_app) > 0 {
                match serve_mode(dir.clone(), Some(headers.clone()), 0, true, false) {
                    Ok(port) => fault_page = Some(format!("http://127.0.0.1:{port}/index.html")),
                    Err(error) => {
                        println!("{} RESULT failed: {error}", app.label);
                        return ExitCode::from(1);
                    }
                }
            }
            if run_latency && selection.count(&latency_app) > 0 {
                match serve_mode(dir.clone(), Some(headers), 0, false, true) {
                    Ok(port) => latency_page = Some(format!("http://127.0.0.1:{port}/index.html")),
                    Err(error) => {
                        println!("{} RESULT failed: {error}", app.label);
                        return ExitCode::from(1);
                    }
                }
            }
            let page = format!("http://127.0.0.1:{port}/index.html");
            println!("{} serving {} at {page}", app.label, dir.display());
            page
        }
    };
    let mut all_passed = true;
    let mut summary = Vec::new();
    // The desktop exe's WebView2, started here and stopped when this function ends.
    let mut desktop_app = None;
    let attached;
    DESKTOP_SETTLE.store(
        selection.desktop.is_some(),
        std::sync::atomic::Ordering::Relaxed,
    );
    let selection = if let Some(exe) = &selection.desktop {
        let upstream = match free_port() {
            Ok(port) => port,
            Err(e) => {
                println!("{} DESKTOP did not start: {e}", app.label);
                return ExitCode::from(1);
            }
        };
        // DNA Calc saves through a download; the desktop exe writes it here instead of asking.
        let save_dir = matches!(app.key, "calc" | "classic-preview").then(|| {
            ws.root
                .join("target/app-smoke-downloads")
                .join(format!("desktop-{}", std::process::id()))
        });
        if let Some(dir) = &save_dir {
            if let Err(e) = fs::create_dir_all(dir) {
                println!("{} DESKTOP cannot make {}: {e}", app.label, dir.display());
                return ExitCode::from(1);
            }
        }
        let mut command = Command::new(exe);
        command.args([
            "--app",
            "--url",
            &page,
            "--debug-port",
            &upstream.to_string(),
            "--size",
            "1280x1000",
        ]);
        if let Some(dir) = &save_dir {
            command.arg("--save-dir").arg(dir).arg("--no-print-ui");
        }
        if app.key == "classic-preview" {
            command.args(["--macros", "off"]);
        }
        let child = match command.stdin(Stdio::null()).spawn() {
            Ok(child) => child,
            Err(e) => {
                println!("{} DESKTOP cannot start {}: {e}", app.label, exe.display());
                return ExitCode::from(1);
            }
        };
        desktop_app = Some(DriverProcess {
            child,
            port: upstream,
        });
        let started = Instant::now();
        while TcpStream::connect(("127.0.0.1", upstream)).is_err() {
            if started.elapsed() > Duration::from_secs(60) {
                println!("{} DESKTOP did not open its DevTools port", app.label);
                return ExitCode::from(1);
            }
            thread::sleep(Duration::from_millis(200));
        }
        let version = variable_file(BROWSERS[0].variable)
            .or_else(|| find_on_path(BROWSERS[0].program))
            .and_then(|driver| cargo::output(Command::new(driver).arg("--version")).ok())
            .map(|out| cargo::text(&out.stdout))
            .and_then(|text| text.split_whitespace().nth(1).map(str::to_owned))
            .unwrap_or_default();
        let proxy = match paint::devtools_proxy(upstream, format!("Chrome/{version}")) {
            Ok(port) => port,
            Err(e) => {
                println!("{} DESKTOP proxy: {e}", app.label);
                return ExitCode::from(1);
            }
        };
        attached = SmokeSelection {
            attach: Some(format!("127.0.0.1:{proxy}")),
            save_dir: save_dir.clone(),
            ..selection.clone()
        };
        &attached
    } else {
        selection
    };
    let only = if selection.desktop.is_some() {
        Some("chromium")
    } else {
        only
    };
    for browser in BROWSERS
        .iter()
        .filter(|b| only.is_none_or(|name| b.name == name))
    {
        let started = Instant::now();
        // The app's own page, then the fault and latency pages a local bundle adds, each in its
        // own session; a session that fails at a group's start is retried once (dc-an35g).
        let runs = [
            (app, Some(page.as_str()), workbook),
            (&fault_app, fault_page.as_deref(), None),
            (&latency_app, latency_page.as_deref(), None),
        ];
        let mut retries = 0;
        let mut result = Ok((0, 0, 0));
        for (variant, variant_page, variant_workbook) in runs {
            let (Some(variant_page), Ok((passed, failed, skipped))) = (variant_page, &result) else {
                continue;
            };
            let (passed, failed, skipped) = (*passed, *failed, *skipped);
            result = with_session_retry(app.label, browser.name, |from| {
                run_browser(ws, variant, browser, variant_page, variant_workbook, selection, from)
            })
            .map(|((p, f, k), retried)| {
                retries += retried;
                (passed + p, failed + f, skipped + k)
            });
        }
        match result {
            Ok((passed, failed, skipped)) => {
                all_passed &= failed == 0;
                summary.push(format!(
                    "{}: {passed} passed, {failed} failed{}{}, {:.3} s",
                    browser.name,
                    if skipped > 0 {
                        format!(", {skipped} skipped")
                    } else {
                        String::new()
                    },
                    match retries {
                        0 => String::new(),
                        1 => ", 1 session retried".to_owned(),
                        n => format!(", {n} sessions retried"),
                    },
                    started.elapsed().as_secs_f64()
                ));
            }
            Err(e) => {
                all_passed = false;
                println!("{} SMOKE {} did not run: {e}", app.label, browser.name);
                summary.push(format!("{}: did not run", browser.name));
            }
        }
    }
    drop(desktop_app);
    if summary.is_empty() {
        println!("{} RESULT failed: no browser named {only:?}", app.label);
        return ExitCode::from(2);
    }
    if workbook.is_some_and(|r| r.renderer_report.is_some()) {
        println!(
            "{} RESULT {}: 6 renderer trials per browser; {}",
            app.label,
            if all_passed { "passed" } else { "failed" },
            summary.join("; ")
        );
    } else if workbook.is_some_and(|run| run.skin.is_some()) {
        println!(
            "{} RESULT {}: 1 skin workbook per browser; {}",
            app.label,
            if all_passed { "passed" } else { "failed" },
            summary.join("; ")
        );
    } else {
        let workbooks = match workbook.map_or(0, |run| run.paths.len()) {
            0 => String::new(),
            1 => " and the workbook".to_owned(),
            count => format!(" and {count} workbooks"),
        };
        println!(
            "{} RESULT {}: {} cases per browser{}; {}",
            app.label,
            if all_passed { "passed" } else { "failed" },
            count,
            workbooks,
            summary.join("; ")
        );
    }
    if all_passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// dc-an35g: the 2026-12-07 content publishes lost chromium's whole Classic preview run to one
    /// `execute/sync: script timeout` at a group's start. The WebDriver session failing is told
    /// apart from the app failing a step.
    #[test]
    fn a_session_failure_is_a_driver_or_browser_error_not_an_app_step() {
        for error in [
            "POST /session/1bc6/execute/sync: script timeout: script timeout\n  (Session info: chrome=158.0.8127.36)",
            "POST /session/1bc6/url: timeout: Timed out receiving message from renderer: 300.000",
            "POST /session/1bc6/execute/sync: invalid session id: session deleted",
            "POST /session/1bc6/url: unknown error: session deleted because of page crash",
            "POST /session/1bc6/window/rect: no such window: target window already closed",
            "cannot reach the driver on port 4444: Connection refused (os error 111)",
            "cannot read the driver's answer: Resource temporarily unavailable (os error 11)",
            "the driver's answer ended inside its header",
        ] {
            assert!(session_failure(error), "{error}");
        }
        for error in [
            "the app did not start within 30 s; faults []",
            "POST /session/1bc6/element: no such element: Unable to locate element",
            "POST /session/1bc6/execute/sync: javascript error: x is not defined",
            "expected recovery-outcome-text is \"Restored\"; saw null",
        ] {
            assert!(!session_failure(error), "{error}");
        }
    }

    /// A browser whose session fails at a group's start runs again once, in a new session, from
    /// that group; the counts add up and the retry is counted. A second session failure, or an app
    /// failure, still stops the browser.
    #[test]
    fn a_failed_session_resumes_once_from_the_group_it_could_not_start() {
        let timeout = || "POST /session/a/execute/sync: script timeout: script timeout".to_owned();
        let mut starts = Vec::new();
        let outcome = with_session_retry("TEST", "chromium", |from| {
            starts.push(from);
            if from == 0 {
                Err(Interrupted { error: timeout(), resume: 5, counts: (10, 1, 0) })
            } else {
                Ok((3, 0, 2))
            }
        });
        assert_eq!(starts, [0, 5]);
        assert_eq!(outcome, Ok(((13, 1, 2), 1)));

        let mut starts = Vec::new();
        let outcome = with_session_retry("TEST", "chromium", |from| {
            starts.push(from);
            Err(Interrupted { error: timeout(), resume: from + 2, counts: (1, 0, 0) })
        });
        assert_eq!(starts, [0, 2]);
        let error = outcome.unwrap_err();
        assert!(error.contains("after one retry in a new session"), "{error}");

        let mut starts = Vec::new();
        let outcome = with_session_retry("TEST", "chromium", |from| {
            starts.push(from);
            Err(Interrupted {
                error: "the app did not start within 30 s; faults []".into(),
                resume: 3,
                counts: (2, 0, 0),
            })
        });
        assert_eq!(starts, [0]);
        assert_eq!(outcome, Err("the app did not start within 30 s; faults []".into()));

        assert_eq!(with_session_retry("TEST", "firefox", |_| Ok((4, 0, 0))), Ok(((4, 0, 0), 0)));
    }

    /// A browser executable named by the host reaches the driver; an unset or empty name leaves the
    /// driver's own lookup (null, which the capabilities builder drops).
    #[test]
    fn browser_binary_is_named_only_when_the_host_names_one() {
        assert_eq!(binary_value(Some("/opt/b/chrome".to_owned())), json!("/opt/b/chrome"));
        assert!(binary_value(Some(String::new())).is_null());
        assert!(binary_value(None).is_null());
    }

    /// A deep clone path put Chromium's singleton socket past 107 bytes (`Socket path too long`, session not
    /// created): the scratch folder moves to the system temp folder when the root is too long.
    #[test]
    fn chrome_runs_without_its_sandbox_only_when_asked() {
        assert!(!chrome_args(false).contains(&"--no-sandbox"));
        assert!(chrome_args(true).contains(&"--no-sandbox"));
    }

    #[test]
    #[cfg_attr(windows, ignore = "the limit is that of a Linux socket path")]
    fn the_driver_scratch_keeps_chromium_singleton_socket_paths_short() {
        let deep = Path::new("/home/koderbot/projects/DnaCalc/DnaCalc-func/target/app-smoke-downloads");
        let scratch = driver_scratch(deep, 44929).unwrap();
        let socket = scratch.join("org.chromium.Chromium.IPwjkN").join("SingletonSocket");
        assert!(socket.as_os_str().len() <= 107, "{}", socket.display());
        let _ = fs::remove_dir_all(&scratch);
    }

    /// dc-bxiyz: a headless Chromium made 382 `scoped_dir` folders (24 GB) in /tmp; the driver and its
    /// browser now get a run-owned temporary folder that is removed with the driver, and leftovers of
    /// runs that died are swept.
    #[test]
    #[cfg_attr(windows, ignore = "dead runs are found in /proc")]
    fn the_driver_gets_a_run_owned_temp_folder_removed_with_it_and_dead_runs_are_swept() {
        let root = if cfg!(unix) { PathBuf::from("/tmp") } else { std::env::temp_dir() }.join(format!("dc-bxiyz-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        // a folder left by a run whose process no longer exists, and one of a live run (this process)
        let dead = root.join("tmp-4294967294-1");
        let live = root.join(format!("tmp-{}-2", std::process::id()));
        for dir in [&dead, &live] {
            fs::create_dir_all(dir.join("org.chromium.Chromium.scoped_dir.x")).unwrap();
        }
        let scratch = driver_scratch(&root, 3).unwrap();
        assert!(!dead.exists(), "the dead run's folder is swept");
        assert!(live.exists(), "a live run's folder is left alone");
        assert!(scratch.starts_with(&root));
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.arg("--list").stdout(Stdio::null());
        set_scratch_env(&mut command, &scratch);
        let child = command.spawn().unwrap();
        let pid = child.id();
        register_scratch(pid, scratch.clone());
        fs::write(scratch.join("leftover"), b"x").unwrap();
        drop(DriverProcess { child, port: 3 });
        assert!(!scratch.exists(), "the driver's folder goes with the driver");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn served_paths_stay_inside_the_folder() {
        assert_eq!(served_name("/").as_deref(), Some("index.html"));
        assert_eq!(
            served_name("/build.json?x=1").as_deref(),
            Some("build.json")
        );
        assert_eq!(
            served_name("/assets/0123456789abcdef/boot.js").as_deref(),
            Some("assets/0123456789abcdef/boot.js")
        );
        assert_eq!(served_name("/assets/../../secret"), None);
        assert_eq!(served_name("/assets//boot.js"), None);
        assert_eq!(served_name("/a/./b"), None);
        assert_eq!(served_name("/a%2fb"), None);
        assert_eq!(content_type("assets/x/a_bg.wasm"), "application/wasm");
        assert_eq!(content_type("LICENSE"), "text/plain; charset=utf-8");
        assert_eq!(content_type("assets/x/icon-192.png"), "image/png");
        assert_eq!(content_type("assets/x/dna-calc.svg"), "image/svg+xml");
    }

    #[test]
    fn group_ranges_cover_every_case_once_and_core_has_no_missing_prerequisite() {
        let default = SmokeSelection::default();
        let core = SmokeSelection {
            suite: Some("core".into()),
            ..Default::default()
        };
        let full = SmokeSelection {
            suite: Some("full".into()),
            ..Default::default()
        };
        for app in &APPS {
            let mut next = 0;
            let mut names = std::collections::BTreeSet::new();
            for group in app.groups {
                let label = format!("{} {}", app.key, group.name);
                assert_eq!(group.start, next, "{label}");
                assert!(
                    group.end > group.start && group.end <= app.cases.len(),
                    "{label}"
                );
                assert!(group.core <= group.end - group.start, "{label}");
                assert!(names.insert(group.name), "duplicate group {label}");
                let core_end = group.start + group.core;
                for (selection, end) in
                    [(&default, core_end), (&core, core_end), (&full, group.end)]
                {
                    let selected = (group.start..group.end)
                        .filter(|&i| selection.selected(group, i, &app.cases[i]))
                        .collect::<Vec<_>>();
                    assert_eq!(
                        selected,
                        (group.start..end).collect::<Vec<_>>(),
                        "{label}, suite {:?}",
                        selection.suite
                    );
                }
                next = group.end;
            }
            assert_eq!(next, app.cases.len(), "{}", app.key);
            assert_eq!(full.count(app), app.cases.len(), "{}", app.key);
            assert_eq!(
                default.count(app),
                app.groups.iter().map(|group| group.core).sum::<usize>(),
                "{}",
                app.key
            );
        }
    }

    /// dc-0f1k.9: the stack check passes a stack of the size the bundle asks for with half of it
    /// free, and fails the stack the crash happened on (1 MiB, 99% spent), a stack spent past half
    /// and a page that reports nothing.
    #[test]
    fn the_stack_margin_check_fails_a_thin_or_missing_stack() {
        let check = Check::StackMargin("__dnacalcMemory", 8_000_000);
        assert!(satisfied(
            &check,
            &serde_json::json!([8_388_531u64, 1_041_051u64])
        ));
        assert!(satisfied(
            &check,
            &serde_json::json!([8_388_531u64, 4_194_265u64])
        ));
        assert!(!satisfied(
            &check,
            &serde_json::json!([8_388_531u64, 4_194_267u64])
        ));
        assert!(
            !satisfied(&check, &serde_json::json!([1_048_531u64, 1_038_408u64])),
            "the 1 MiB stack the mount crashed on"
        );
        assert!(
            !satisfied(&check, &serde_json::json!([1_048_531u64, 100_000u64])),
            "a stack the build did not enlarge"
        );
        assert!(
            !satisfied(&check, &Value::Null),
            "no memory or stack top in the page"
        );
    }

    #[test]
    fn filters_search_full_names_and_a_missing_case_selects_nothing() {
        let app = &APPS[0];
        let filter = SmokeSelection {
            cases: vec!["REPLACE ITS CODE".into()],
            ..Default::default()
        };
        assert_eq!(filter.count(app), 1);
        assert_eq!(
            SmokeSelection {
                suite: Some("core".into()),
                cases: filter.cases.clone(),
                ..Default::default()
            }
            .count(app),
            0
        );
        assert_eq!(
            SmokeSelection {
                groups: vec!["vba".into()],
                ..Default::default()
            }
            .count(app),
            4
        );
        assert_eq!(
            SmokeSelection {
                cases: vec!["no such case".into()],
                ..Default::default()
            }
            .count(app),
            0
        );
    }

    #[test]
    fn chunked_bodies_join() {
        assert_eq!(
            unchunk(b"4\r\nWiki\r\n5;x=1\r\npedia\r\n0\r\n\r\n").unwrap(),
            b"Wikipedia"
        );
        assert!(unchunk(b"zz\r\n").is_err());
    }

    #[test]
    fn style_checks_need_every_declaration_as_the_browser_holds_it() {
        let check = Check::Style("r", "color:#010203");
        assert!(satisfied(
            &check,
            &json!([["color", "rgb(1, 2, 3)", "rgb(1, 2, 3)"]])
        ));
        assert!(!satisfied(
            &check,
            &json!([["color", "rgb(9, 9, 9)", "rgb(1, 2, 3)"]])
        ));
        assert!(!satisfied(&check, &json!([["color", "", ""]])));
        assert!(!satisfied(&check, &json!([])));
        assert!(!satisfied(&check, &Value::Null));
    }

    #[test]
    fn checks_compare_what_the_page_shows() {
        assert!(satisfied(&Check::Text("r", "a"), &json!("a")));
        assert!(!satisfied(&Check::Text("r", "a"), &Value::Null));
        assert!(satisfied(&Check::Items("r", &[]), &json!([])));
        assert!(!satisfied(&Check::Items("r", &[]), &Value::Null));
        assert!(satisfied(
            &Check::Array(&[&["1", "2"]]),
            &json!([["1", "2"]])
        ));
        assert!(!satisfied(&Check::Array(&[&["1", "2"]]), &json!([["1"]])));
        assert!(satisfied(
            &Check::Contains("r", "SU"),
            &json!(["AB", "SUM"])
        ));
        assert!(satisfied(&Check::Attr("r", "x", "1"), &json!("1")));
        assert!(!satisfied(&Check::Value("r", "1"), &Value::Null));
    }

    #[test]
    fn roles_and_selectors_select() {
        assert_eq!(select(&APPS[0], "formula"), "[data-onecalc=\"formula\"]");
        assert_eq!(select(&APPS[1], "grid"), "[data-dnacalc=\"grid\"]");
        assert_eq!(select(&APPS[1], BAR), BAR);
        assert_eq!(cell!("A3"), "[data-dnacalc=\"cell\"][data-cell=\"A3\"]");
    }

    #[test]
    fn an_edit_names_a_sheet_a_cell_and_a_text() {
        assert_eq!(
            parse_edit("'Inputs 2'!B5=12.5"),
            Some(("Inputs 2".to_owned(), "B5".to_owned(), "12.5".to_owned()))
        );
        assert_eq!(
            parse_edit("Calc!C3==A1*2"),
            Some(("Calc".to_owned(), "C3".to_owned(), "=A1*2".to_owned()))
        );
        assert_eq!(parse_edit("B5=1"), None);
        assert_eq!(parse_edit("Sheet1!B5"), None);
    }
}
