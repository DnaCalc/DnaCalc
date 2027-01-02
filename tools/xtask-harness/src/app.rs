//! `cargo xtask app bundle <app> [--out <dir>]` and `cargo xtask app smoke <app> [--bundle <dir>]
//! [--browser chromium|firefox|safari] [--suite core|full] [--group <name>] [--case <substring>] [--share <k>/<n>] [--list] [--workbook <file> [--skin <manifest.json>]]`: the browser
//! bundle of an application and its smoke test, for DNA OneCalc (`onecalc`) and DNA Calc
//! (`classic-preview`). `cargo xtask onecalc bundle|smoke ...` is the same command for `onecalc`.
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
//! Classic preview's `--workbook` compares the worker's open reply with the model revision shown
//! in the mounted Classic grid. Repeat the flag to open several workbooks in the same browser run.
//!
//! Exit code: 0 when every case passed in every browser run, 1 otherwise, 2 for a usage error.

use crate::accept::{BROWSERS, Browser, SAFARI, find_on_path, variable_file};
use crate::cargo::{self, WASM_TARGET, Workspace};
use crate::site::SiteHeaders;
#[cfg(windows)]
#[path = "app_clean.rs"]
pub(crate) mod clean;
#[path = "app_cast.rs"]
mod cast;
#[path = "app_commands.rs"]
mod commands;
#[path = "app_paint.rs"]
mod paint;
#[path = "app_forms_code.rs"]
mod forms_code;
#[path = "app_fuzz.rs"]
mod fuzz;
#[path = "app_play.rs"]
mod play;
#[path = "app_xll.rs"]
mod xll;
#[path = "app_fixtures/fixtures.rs"]
mod fixtures;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub const USAGE: &str = "usage: cargo xtask app bundle onecalc|classic-preview [--out <dir>] [--pack <file>]\n       cargo xtask app smoke onecalc|classic-preview [--bundle <dir> | --url <page>] [--browser chromium|firefox|safari] [--suite core|full] [--group <name>] [--case <substring>] [--share <k>/<n>] [--list] [--workbook <file> [--skin <manifest.json>]]\n       cargo xtask app commands classic-preview [--out <file>] [--bundle <dir> | --url <page>] [--attach <host:port>]\n       cargo xtask app cast classic-preview --out <dir>\n       cargo xtask app play classic-preview <scenario.txt>... [--bundle <dir>] [--out <dir>]\n       cargo xtask app fuzz classic-preview [--bundle <dir>] [--seconds <s>] [--seed <n>] [--out <dir>] [--replay <case.json>]\n       cargo xtask app paint-compare classic-preview --out <dir> [--bundle <dir>] [--reference <dir>] [--workbook <file>] [--zooms 75,100,150]\n       cargo xtask app xll-accept onecalc --exe <dna-onecalc-desktop.exe> --bundle <dir> --plan <plan.json> --out <dir> [--var NAME=VALUE]... [--set <name>]... [--transport in-process|surrogate]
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
    /// `--share K/N`: of the groups only every Nth, from the Kth. The program's window starts its page slower with every
    /// group (a browser gets a new tab for each), so a long run goes in several starts of the program.
    share: Option<(usize, usize)>,
    list: bool,
}
impl SmokeSelection {
    fn selected(&self, group: &CaseGroup, index: usize, case: &Case) -> bool {
        let core = self.suite.as_deref() == Some("core")
            || (self.suite.is_none() && self.groups.is_empty() && self.cases.is_empty());
        (!core || index < group.start + group.core)
            && self.share.is_none_or(|(which, of)| group.start % of == which - 1)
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

pub(crate) const CALC_FONT_LICENCE: &str = "apps/dna-calc-preview/web/fonts/LICENSE.txt";

/// The names of the icon files a page links and the site's page rewriting gives the asset prefix.
pub(crate) const PAGE_ICON_LINKS: [&str; 5] = [
    "favicon.ico",
    "dna-calc.svg",
    "formula-explorer.svg",
    "apple-touch-icon.png",
    "manifest.json",
];

/// The applications.
pub static APPS: [App; 2] = [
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
            "apps/dna-calc-preview/web/form-carrier.js",
            "apps/dna-calc-preview/web/calcforms.js",
            "apps/dna-calc-preview/web/own-forms.js",
            "apps/dna-calc-preview/web/userform.js",
            "crates/calc-js-host/src/browser_worker.js",
        ],
        // The worker fetches the fonts when a macro first asks where the texts of a chart stand.
        files: &[
            "apps/dna-calc-preview/web/office-frame.html",
            "crates/calc-chart-render/fonts/Carlito-Regular.ttf",
            "crates/calc-chart-render/fonts/Carlito-Bold.ttf",
            "crates/calc-chart-render/fonts/Carlito-Italic.ttf",
            "crates/calc-chart-render/fonts/Carlito-BoldItalic.ttf",
            "crates/calc-chart-render/fonts/OFL-Carlito.txt",
            "crates/calc-chart-render/fonts/MorrowSansNarrow-Regular.woff2",
            "crates/calc-chart-render/fonts/MorrowSansNarrow-Bold.woff2",
            "crates/calc-chart-render/fonts/MorrowSansNarrow-Italic.woff2",
            "crates/calc-chart-render/fonts/MorrowSansNarrow-BoldItalic.woff2",
            "crates/calc-chart-render/fonts/MorrowSans-Regular.woff2",
            "crates/calc-chart-render/fonts/MorrowSans-Bold.woff2",
            "crates/calc-chart-render/fonts/MorrowSansDisplay-Regular.woff2",
            "crates/calc-chart-render/fonts/MorrowSansDisplay-Bold.woff2",
            "crates/calc-chart-render/fonts/OFL-Morrow.txt",
        ],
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

/// `DNACALC_WEB_PROFILE=dev` builds the page in the development profile: minutes instead of the release
/// build's half hour, for looking at a change. Published pages never set it. Set it also for a run
/// over a page built that way (`--bundle`), so that the cases wait as long as such a page needs.
fn profile() -> String {
    std::env::var("DNACALC_WEB_PROFILE").ok().filter(|name| !name.is_empty()).unwrap_or_else(|| PROFILE.into())
}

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
    ) * slow_page()
}

/// How many times longer a page in the development profile may take. Its calculation is unoptimised: on
/// 26 December 2026 the Sales notebook group took 332 seconds on one machine and 52 on another there, and 20
/// in an optimised page; opening the Inherited workbook took 63 seconds against 24. With the release waits
/// eight cases of the views failed on such a page that pass on an optimised one.
const DEV_PAGE: u32 = 8;

fn slow_page() -> u32 {
    if profile() == "dev" { DEV_PAGE } else { 1 }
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
    skin: Option<PathBuf>,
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
        "cast" if app.key == "classic-preview" => match cast::run(rest) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("xtask app cast: {error}");
                ExitCode::FAILURE
            }
        },
        "commands" if app.key == "classic-preview" => commands::run(&ws, app, rest),
        "fuzz" if app.key == "classic-preview" => fuzz::run(&ws, app, rest),
        "play" if app.key == "classic-preview" => play::run(&ws, app, rest),
        "paint-compare" if app.key == "classic-preview" => paint::run(&ws, app, rest),
        "xll-accept" if app.key == "onecalc" => xll::run(&ws, rest),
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
            let built = bundle_page(&ws, app, &out, pack.is_none()).and_then(|files| {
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
            let mut skin = None;
            let mut selection = SmokeSelection::default();
            let mut args = rest.iter();
            while let Some(arg) = args.next() {
                if arg == "--list" {
                    selection.list = true;
                    continue;
                }
                match (arg.as_str(), args.next()) {
                    ("--suite", Some(suite)) if matches!(suite.as_str(), "core" | "full") => {
                        selection.suite = Some(suite.clone())
                    }
                    ("--group", Some(group)) => selection.groups.push(group.clone()),
                    ("--share", Some(share)) => {
                        let parts = share.split_once('/').and_then(|(which, of)| Some((which.parse().ok()?, of.parse().ok()?)));
                        let Some((which, of)) = parts.filter(|(which, of)| (1..=*of).contains(which)) else {
                            return usage(raw);
                        };
                        selection.share = Some((which, of));
                    }
                    ("--case", Some(case)) => selection.cases.push(case.clone()),
                    ("--bundle", Some(dir)) => bundle_dir = Some(PathBuf::from(dir)),
                    ("--url", Some(page)) => url = Some(page.clone()),
                    ("--browser", Some(name)) => only = Some(name.clone()),
                    ("--desktop", Some(exe)) => {
                        selection.desktop = Some(PathBuf::from(exe))
                    }
                    ("--skin", Some(path)) if app.key == "classic-preview" => {
                        skin = Some(PathBuf::from(path));
                    }
                    ("--workbook", Some(path)) if app.key == "classic-preview" => {
                        workbooks.push(PathBuf::from(path))
                    }
                    _ => return usage(raw),
                }
            }
            if skin.is_some()
                && (workbooks.is_empty() || selection.desktop.is_some()
                    || selection.list || selection.suite.is_some() || !selection.groups.is_empty()
                    || !selection.cases.is_empty())
            {
                return usage(raw);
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
                skin,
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
    links: &[&str],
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
    let profile = profile();
    let mut build = Command::new(cargo::cargo_program());
    // `cargo rustc` hands link arguments to the final binary alone, so no dependency is rebuilt
    // for them.
    build
        .current_dir(&ws.root)
        .args([
            "rustc",
            "--locked",
            "--profile",
            &profile,
            "-p",
            package,
            target_kind,
            entry,
        ])
        .args(["--target", WASM_TARGET])
        .arg("--target-dir")
        .arg(&target_dir)
        .arg("--");
    if profile != "dev" {
        let flags = std::env::var("RUSTFLAGS").unwrap_or_default();
        build.env("RUSTFLAGS", cargo::without_builders_folders(&ws.root, &flags)?);
    }
    for link in links {
        build.args(["-C", &format!("link-arg={link}")]);
    }
    let built = cargo::output(&mut build)?;
    if !built.status.success() {
        return Err(format!(
            "cargo build failed:\n{}",
            cargo::tail(&built.stderr, 40)
        ));
    }
    let wasm = target_dir.join(WASM_TARGET)
        .join(if profile == "dev" { "debug" } else { &profile }).join(wasm_path);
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
    bundle_page(ws, app, out, true)
}

/// Desktop packages have their own native forms code and need no WASI build.
pub(crate) fn bundle_page(
    ws: &Workspace,
    app: &App,
    out: &Path,
    browser: bool,
) -> Result<Vec<(String, u64)>, String> {
    let bindgen = web_bindgen()?;
    let with_forms_code = browser && app.key == "classic-preview";
    if with_forms_code {
        // Check the prerequisites and replace any old code before writing a new worker.
        // If the writer fails, the previous bundle is still intact.
        forms_code::write(ws, out)?;
    }
    for (package, entry) in std::iter::once((app.package, app.entry)).chain(app.workers.iter().copied()) {
        println!(
            "{} building {} for {WASM_TARGET} (profile {})",
            app.label, entry, profile()
        );
        let stack = format!("-zstack-size={}", app.stack_bytes);
        let links: &[&str] = if entry == app.entry {
            // Only the app's page needs the larger shadow stack.
            &[&stack]
        } else {
            // For the worker that runs VBA: its JIT adds functions to the program's table, and gives a
            // macro that can wait a stack of its own. The other worker is no different for it.
            &["--growable-table", "--export=__stack_pointer"]
        };
        bind_web_entry(ws, &bindgen, package, ["--bin", entry], links, out)?;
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
    if with_forms_code {
        names.push("forms.code".into());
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
    serve_mode(dir, headers, port, false, None)
}

/// What reached the page last, for a case that fails, and how many presses did.
const HEAR: &str = r#"if (!window.__dcEvents) {
window.__dcEvents = [];
window.__dcPresses = 0;
addEventListener("pointerdown", () => { __dcPresses++; }, true);
for (const type of ["pointerdown", "mouseup", "keydown", "input", "change", "focusin", "paste"]) addEventListener(type, event => {
  const at = event.target, place = event.clientX === undefined ? "" : ` ${Math.round(event.clientX)},${Math.round(event.clientY)}*${event.detail}`;
  __dcEvents.push([Math.round(performance.now()) + place, type, at.dataset?.command || at.dataset?.dnacalc || at.dataset?.cell || at.tagName || "", event.key || at.files?.length || "", String(at.value ?? "").slice(0, 20)].join(" "));
  __dcEvents.splice(0, __dcEvents.length - 24);
}, true);
} return true;"#;

/// Every 2D canvas in memory and none for WebGL, so that the sheet is the table: on every page that a Safari run shows.
/// GitHub's Macs have no graphics chip, and Safari waits 15 seconds there for each drawing in its graphics process,
/// which then fails.
static PLAIN_CANVAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy)]
enum WorkerTest {
    Latency,
    FormsCode { missing: bool },
}

fn serve_mode(
    dir: PathBuf,
    headers: Option<Arc<SiteHeaders>>,
    port: u16,
    worker_fault: bool,
    mode: Option<WorkerTest>,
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
                    mode,
                );
            });
        }
    });
    Ok(port)
}

/// What makes a page cross-origin isolated, so that an add-in in a Worker of its own can answer in the middle
/// of a calculation. `deploy/caddy/headers.caddy` sends the same on the sites.
const ISOLATED: &str = "Cross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Embedder-Policy: require-corp\r\n";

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
        Some("ttf") => "font/ttf",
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

/// What the name of a file's ready-compressed copy ends in (`site pack` makes them).
pub(crate) const BROTLI: &str = ".br";

/// Whether a request's `Accept-Encoding` header names Brotli.
fn accepts_brotli(request: &str) -> bool {
    request.lines().skip(1).filter_map(|line| line.split_once(':')).any(|(name, value)| {
        name.trim().eq_ignore_ascii_case("accept-encoding")
            && value.split(',').any(|coding| coding.split(';').next().unwrap_or_default().trim() == "br")
    })
}

/// Answers one request: a file of the folder by its path, `/` as `index.html`.
fn answer(
    mut stream: TcpStream,
    dir: &Path,
    headers: Option<&SiteHeaders>,
    worker_fault: bool,
    mode: Option<WorkerTest>,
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
    let worker_latency = matches!(mode, Some(WorkerTest::Latency));
    let plain_canvas = PLAIN_CANVAS.load(std::sync::atomic::Ordering::Relaxed);
    let body = if worker_fault && name.as_deref() == Some("worker.js") {
        // Tool-only network fault: exercise the actual Worker error path with no product hook.
        thread::sleep(Duration::from_secs(3));
        Some(b"setTimeout(()=>postMessage('{}'),200); throw new Error('Smoke worker startup failure');".to_vec())
    } else if matches!(mode, Some(WorkerTest::FormsCode { missing: true }))
        && name.as_deref() == Some("forms.code")
    {
        None
    } else if matches!(mode, Some(WorkerTest::FormsCode { .. }))
        && name.as_deref() == Some("worker.js")
    {
        fs::read(dir.join("worker.js")).ok().map(|mut worker| {
            worker.extend_from_slice(include_bytes!("app_fixtures/forms-code.js"));
            worker
        })
    } else if worker_latency && name.as_deref() == Some("smoke-latency.js") {
        Some(br#"window.__dcHeldReplies=[];const NativeWorker=window.Worker;window.Worker=class extends NativeWorker {set onmessage(fn){this.handler=fn;super.onmessage=fn?event=>setTimeout(()=>{const deliver=()=>fn.call(this,event);if(window.__dcHoldReplies)window.__dcHeldReplies.push(deliver);else deliver();},300):null;}get onmessage(){return this.handler;}};"#.to_vec())
    } else if plain_canvas && name.as_deref() == Some("smoke-canvas.js") {
        Some(br#"for (const kind of [HTMLCanvasElement, OffscreenCanvas]) { const own = kind.prototype.getContext; kind.prototype.getContext = function (name, options) { return name === "webgl2" ? null : own.call(this, name, name === "2d" ? { ...options, willReadFrequently: true } : options); }; }"#.to_vec())
    } else if (worker_latency || plain_canvas) && name.as_deref() == Some("index.html") {
        let scripts: String = [(plain_canvas, "smoke-canvas.js"), (worker_latency, "smoke-latency.js")].iter()
            .filter(|(wanted, _)| *wanted).map(|(_, script)| format!("<script src=\"{script}\"></script>")).collect();
        fs::read_to_string(dir.join("index.html")).ok().map(|html| {
            html.replacen(
                "<head>",
                &format!("<head>{scripts}"),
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
        None => {
            extra.push_str(&format!("Cache-Control: no-store\r\n{ISOLATED}"));
            // The sandbox gives a task pane an origin of its own, for which Firefox asks.
            if name.as_deref() == Some("office-frame.html") {
                extra.push_str("Cross-Origin-Resource-Policy: cross-origin\r\n");
            }
        }
    }
    match (name, body) {
        (Some(name), Some(mut body)) => {
            // As Caddy's `precompressed br` does (deploy/caddy/sites.caddy).
            if headers.is_some()
                && accepts_brotli(&line)
                && let Ok(small) = fs::read(dir.join(format!("{name}{BROTLI}")))
            {
                body = small;
                extra.push_str("Content-Encoding: br\r\nVary: Accept-Encoding\r\n");
            }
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
        // npm's chromedriver is a script that starts the real one, which outlives it: end the whole group.
        #[cfg(unix)]
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", self.child.id())])
            .stderr(Stdio::null())
            .status();
        // A Firefox that outlives geckodriver keeps our output open, and a job that waits for its end stands for hours.
        #[cfg(windows)]
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &self.child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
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
    #[cfg(target_os = "macos")]
    {
        // Signal 0 only asks. A process of another person answers EPERM, so it is there.
        // A number too large for a process id was never one.
        libc::pid_t::try_from(pid).map_or(true, |pid| {
            let answer = unsafe { libc::kill(pid, 0) };
            answer != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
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
    /// Safari, which has neither Chrome's commands nor Firefox's second connection.
    safari: bool,
    began: std::time::SystemTime,
}

/// WebDriver's keys that stay down until they come again or `\u{E000}` lets go of all: Shift, Ctrl, Alt and Command.
const MODIFIERS: [char; 4] = ['\u{E008}', '\u{E009}', '\u{E00A}', '\u{E03D}'];

/// The presses of a text for Element Send Keys as a keyboard's own actions.
fn key_presses(text: &str) -> Vec<Value> {
    let press = |kind: &str, key: char| json!({"type":kind,"value":key.to_string()});
    let mut held = Vec::new();
    let mut presses = Vec::new();
    for key in text.chars() {
        if key == '\u{E000}' {
            presses.extend(held.drain(..).rev().map(|key| press("keyUp", key)));
        } else if let Some(at) = held.iter().position(|&down| down == key) {
            held.remove(at);
            presses.push(press("keyUp", key));
        } else {
            presses.push(press("keyDown", key));
            if MODIFIERS.contains(&key) {
                held.push(key);
            } else {
                presses.push(press("keyUp", key));
            }
        }
    }
    presses.extend(held.drain(..).rev().map(|key| press("keyUp", key)));
    presses
}

/// The same keys as a person presses them on a Mac, where the system's own text boxes select all, copy, cut and paste with
/// Command. Ctrl+A there only moves the caret to the start of the line.
fn on_a_mac(text: &str) -> String {
    ["a", "c", "v", "x"].iter().fold(text.to_owned(), |text, key| {
        text.replace(&format!("\u{E009}{key}"), &format!("\u{E03D}{key}"))
    })
}

/// Safari's driver sends a named key beside Shift or Option as the control character macOS has for it (Shift+Right as U+001D),
/// and Shift+Space as a dead key, which no keyboard does; only the key's place on the keyboard is right. This gives the page
/// the key itself. It also moves the caret of a text box for Home and End, for which a Mac has Command with an arrow.
const SAFARI_KEYS: &str = r#"
if (window.__dcKeys) return;
window.__dcKeys = true;
const named = /^(Arrow(Left|Right|Up|Down)|Page(Up|Down)|Home|End|Delete|F\d+)$/;
for (const kind of ["keydown", "keyup"]) window.addEventListener(kind, event => {
  const key = event.keyCode === 45 ? "Insert" : event.key === "Dead" ? " " : event.code, line = /^(Home|End)$/.test(key) && event.target.matches("textarea, input:not([type]), input[type=text], input[type=search]");
  if (!event.isTrusted || key !== "Insert" && key !== " " && !named.test(key) || event.key === key && !line) return;
  event.stopImmediatePropagation();
  event.preventDefault();
  const taken = !event.target.dispatchEvent(new KeyboardEvent(kind, { key, code: key === " " ? "Space" : key, bubbles: true, cancelable: true, composed: true,
    repeat: event.repeat, ctrlKey: event.ctrlKey, shiftKey: event.shiftKey, altKey: event.altKey, metaKey: event.metaKey }));
  // A key that the page leaves alone moves the caret of a text box.
  const box = document.activeElement;
  if (kind === "keydown" && !taken && line && !event.shiftKey && box === event.target) {
    const at = box.selectionStart, end = box.value.indexOf("\n", at);
    const to = key === "Home" ? box.value.lastIndexOf("\n", at - 1) + 1 : end < 0 ? box.value.length : end;
    box.setSelectionRange(to, to);
  } else if (kind === "keydown" && !taken && /^(Arrow|Home|End)/.test(key)) getSelection().modify(event.shiftKey ? "extend" : "move",
    /Left|Up|Home/.test(key) ? "backward" : "forward", line ? "lineboundary" : /Up|Down/.test(key) ? "line" : event.altKey ? "word" : "character");
}, true);"#;

impl Session {
    /// Presses keys through WebDriver's actions in the control that has the focus.
    fn press(&self, presses: Vec<Value>) -> Result<(), String> {
        if self.safari {
            self.script(SAFARI_KEYS)?;
        }
        self.post("/actions", json!({"actions":[{"type":"key","id":"keys","actions":presses}]}))?;
        if self.safari { self.let_go() } else { Ok(()) }
    }

    /// The key that adds to a selection and copies what is dragged. Ctrl with a click opens the shortcut menu on a Mac.
    fn control(&self) -> &'static str {
        if self.safari { "\u{E03D}" } else { "\u{E009}" }
    }

    /// Lets go of every key and button. Safari's driver can take a key for held after the case that pressed it, and then
    /// leaves it out of all that is typed later.
    fn let_go(&self) -> Result<(), String> {
        webdriver(self.port, "DELETE", &format!("/session/{}/actions", self.id), None)?;
        Ok(())
    }

    fn send(&self, path: &str, body: &Value) -> Result<Value, String> {
        webdriver(
            self.port,
            "POST",
            &format!("/session/{}{path}", self.id),
            Some(body),
        )
    }

    /// Posts a command. For Safari the page says where the middle of a part is, right before the press: its driver finds no
    /// place, or a wrong one, on a part of an SVG drawing, and looks so late that a part drawn anew is gone by then.
    fn post(&self, path: &str, body: Value) -> Result<Value, String> {
        if !self.safari || path != "/actions" {
            return self.send(path, &body);
        }
        let mut placed = body;
        for action in placed["actions"].as_array_mut().into_iter().flatten()
            .flat_map(|source| source["actions"].as_array_mut().into_iter().flatten())
            .filter(|action| action["origin"].is_object())
        {
            let middle = self.post("/execute/sync", json!({
                "script": "const r=arguments[0].getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2];",
                "args": [action["origin"]]
            }))?;
            for (axis, index) in [("x", 0), ("y", 1)] {
                action[axis] = json!((middle[index].as_f64().unwrap_or(0.) + action[axis].as_f64().unwrap_or(0.)).round());
            }
            action["origin"] = json!("viewport");
        }
        self.send(path, &placed)
    }

    /// Safari saves where its own settings say, by default in the person's Downloads folder. This brings a file that it saved
    /// there since the session began to the session's folder.
    fn fetch_download(&self, name: &str) {
        let Some(home) = std::env::var_os("HOME").filter(|_| self.safari) else { return };
        let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
        let ours = |file: &str| file == name || file.strip_prefix(stem)
            .and_then(|rest| rest.strip_suffix(ext)?.strip_suffix('.')?.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        for entry in fs::read_dir(PathBuf::from(home).join("Downloads")).into_iter().flatten().flatten() {
            let new = entry.metadata().and_then(|about| about.modified()).is_ok_and(|at| at >= self.began);
            if new && ours(&entry.file_name().to_string_lossy()) {
                let to = self.downloads.join(name);
                // The folder can stand on another disk.
                if fs::rename(entry.path(), &to).is_err() && fs::copy(entry.path(), &to).is_ok() {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    /// W3C browsingContext.setViewport, which changes CSS viewport dimensions rather
    /// than resizing Firefox's desktop window (whose minimum width is 500 px).
    fn viewport(&self, width: u32, height: u32) -> Result<(), String> {
        if self.safari {
            // Only the window has a size here: make it larger by what its frame takes.
            let frame = self.script("return [outerWidth - innerWidth, outerHeight - innerHeight];")?;
            let frame = |index: usize| frame[index].as_u64().unwrap_or(0);
            let size = json!({ "width": u64::from(width) + frame(0), "height": u64::from(height) + frame(1) });
            self.post("/window/rect", size)?;
            return Ok(());
        }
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

    /// The move of the pointer to the middle of an element. Firefox's driver finds no place in a group of an SVG
    /// drawing, and Firefox itself puts a group with a drawing inside at a wrong place, so there it goes to the
    /// middle of the group's last shape or text.
    fn place(&self, element: &str) -> Result<Value, String> {
        let origin = json!({"element-6066-11e4-a52e-4f735466cecf":element});
        if self.bidi.is_some() {
            let middle = self.post("/execute/sync", json!({
                "script":"if(arguments[0].localName!=='g')return null;var e=[...arguments[0].querySelectorAll('rect,path,line,circle,text')].pop();if(!e)return null;var r=e.getBoundingClientRect();return [Math.round(r.x+r.width/2),Math.round(r.y+r.height/2)];",
                "args":[origin]
            }))?;
            if middle.is_array() {
                return Ok(json!({"type":"pointerMove","duration":0,"origin":"viewport","x":middle[0],"y":middle[1]}));
            }
        }
        Ok(json!({"type":"pointerMove","duration":0,"origin":origin,"x":0,"y":0}))
    }

    /// Clears the element `css` selects (WebDriver's Element Clear).
    fn clear(&self, css: &str) -> Result<(), String> {
        let element = self.element(css)?;
        self.post(&format!("/element/{element}/clear"), json!({}))?;
        Ok(())
    }

    fn keys(&self, css: &str, text: &str) -> Result<(), String> {
        let element = self.element(css)?;
        if self.bidi.is_none() && !self.safari && text.chars().any(|ch| ch as u32 > 0xffff) {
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
        if self.bidi.is_some() && text.chars().count() > 1 && text.contains(|key| ('\u{E000}'..='\u{F8FF}').contains(&key)) {
            // Firefox's driver gives all keys of one Element Send Keys in a single turn of the page, which no keyboard
            // does: a key would not see what the one before it did. It also lets go of a modifier before it presses the
            // key: Alt+F1 begins with a press of Alt alone, which shows the key tips. These come one by one.
            self.post(&format!("/element/{element}/value"), json!({"text":""}))?;
            return self.press(key_presses(text));
        }
        if self.safari && !text.lines().all(|line| Path::new(line).is_file()) {
            // Safari's driver loses text that comes in one piece, and keeps a modifier of Element Send Keys down after the
            // command: the text typed next would come as Ctrl+2, Ctrl+1. After any Element Send Keys it also loses the next
            // Command+A. So all keys come one by one here; only a file for a file field goes the other way.
            let css = serde_json::to_string(css).expect("a serializable selector");
            self.script(&format!("document.querySelector({css}).focus();"))?;
            return self.press(key_presses(&on_a_mac(text).replace('\n', "\u{E007}")));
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

/// Like [`open_locale`]; with `attach` (a `host:port` DevTools address) the driver attaches to the
/// browser already running there, as the WebView2 of `dna-calc-desktop --app --debug-port` is,
/// instead of starting a headless one. A Safari that does not start is tried again, each time with
/// its own driver and after a longer pause: in an hour on a hosted Mac it opens some hundred times,
/// and one of them fails.
pub(crate) fn open_attached(
    browser: &Browser,
    download_root: &Path,
    locale: Option<&str>,
    attach: Option<&str>,
    save_dir: Option<&Path>,
) -> Result<(DriverProcess, Session), String> {
    let mut pauses = [5, 20, 60].into_iter();
    loop {
        let opened = open_once(browser, download_root, locale, attach, save_dir);
        let (Err(error), "safari") = (&opened, browser.name) else {
            return opened;
        };
        let Some(pause) = pauses.next().filter(|_| session_failure(error)) else {
            return opened;
        };
        println!("SMOKE safari did not start, again in {pause} s: {error}");
        // The Safari that hangs holds the next one up. Only on a hosted machine: elsewhere it can be a person's own.
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            let _ = Command::new("killall").args(["-KILL", "Safari"]).stderr(Stdio::null()).status();
        }
        thread::sleep(Duration::from_secs(pause));
    }
}

fn open_once(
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
        "safari" => command.args(["--port", &port.to_string()]),
        _ => command.arg(format!("--port={port}")),
    };
    let scratch = driver_scratch(download_root, port)?;
    set_scratch_env(&mut command, &scratch);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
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
        // Safari saves where its own settings say, and takes no other place from its driver.
        "safari" => json!({ "browserName": "safari" }),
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
    if let Some(locale) = locale
        && browser.name != "safari"
    {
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
        safari: browser.name == "safari",
        began: std::time::SystemTime::now(),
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

/// The selector of an element: a selector as written when `name` starts with `[`, `#` or `.` (or is `body`), otherwise the
/// element whose role attribute is `name`.
fn select(app: &App, name: &str) -> String {
    if name.starts_with(['[', '#', '.']) || name == "body" {
        name.to_owned()
    } else {
        format!("[{}=\"{name}\"]", app.role_attribute)
    }
}

/// What a case does. A name is a role or a selector ([`select`]).
pub enum Action {
    /// Tool-only delivery control: retain real Worker replies until native attention is established.
    HoldWorkerReplies(bool),
    /// Browser PDF of the application-generated print document, saved as base64 evidence.
    CapturePrintPdf(&'static str),
    /// A native wheel gesture, with observation of its completed scroll.
    ScrollGrid(i32, i32),
    /// A native wheel gesture over the grid while Control is held.
    ZoomGrid(i32),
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
    /// Presses each key in turn in the focused control, as a person types: WebDriver key actions
    /// with this many milliseconds between keys (33 is 30 keys a second).
    Typed(&'static str, u64),
    /// Text that arrives without a key press (an IME's commit, dictation, the emoji panel): the
    /// element ("": the one with the focus now) is focused and gets a cancelable `beforeinput` of type `insertText`. A text field the
    /// page leaves it to receives the text as the browser would insert it. Synthetic; not a device
    /// IME test.
    InsertText(&'static str, &'static str),
    /// A whole composition on an element without a key press: `compositionstart`, the composed text
    /// written where the browser writes it, `compositionend` with that text. Synthetic.
    ComposeText(&'static str, &'static str),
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
    /// Opens Classic's print preview as a person does, from the File page. `true` then chooses Print Selection.
    Print(bool),
    /// Clicks its way through the ribbon as a person does: the tab, when it is not the one shown, then each
    /// place in turn, opening the menus on the way.
    Ribbon(&'static str, &'static [&'static str]),
    /// Two real pointer clicks at the element's centre.
    DoubleClick(&'static str),
    /// Hold the primary pointer button at an element for this many milliseconds.
    HeldClick(&'static str, u32),
    ContextClick(&'static str, bool),
    /// Reload the actual application, preserving browser personal templates.
    Reload,
    /// Click the filter arrow drawn over the end of a cell.
    ClickArrow(&'static str),
    /// Click this many pixels from the element's left edge, halfway down.
    ClickInset(&'static str, u32),
    /// Two real clicks on a trailing row or column header boundary.
    DoubleClickEdge(&'static str, bool),
    ShiftDoubleClickEdge(&'static str, bool),
    CtrlClick(&'static str),
    /// Click the element with Shift held.
    ShiftClick(&'static str),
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
    /// Choose several files of the downloads folder at once in one file input. They need not be workbooks.
    UploadDownloadsTo(&'static [&'static str], &'static str),
    /// Prepare an explicitly manual cache fixture with the existing package-part editor.
    ManualDownloadFixture,
    /// The same view-part editor applied to a named downloaded workbook.
    ViewDownloadFixtureFor(&'static str, &'static str),
    /// Observe delayed external events in fault cases.
    PauseMillis(u64),
    /// A real pointer drag between two rendered elements.
    Drag(&'static str, &'static str),
    /// A real pointer drag between two rendered elements while Control is held.
    CtrlDrag(&'static str, &'static str),
    /// Drag to an element and hold the button there until the check passes.
    DragHeld(&'static str, &'static str, Check),
    ShiftDrag(&'static str, &'static str),
    /// Press the primary button on an element, with this modifier key held ("": none), and keep it down until the
    /// check passes.
    PressHeld(&'static str, &'static str, Check),
    RightDrag(&'static str, &'static str),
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
    /// Synthetic IME events exercise the composition boundary; this is not a device IME test.
    Composing(&'static str, &'static str),
    CompositionEnd(&'static str),
    /// Wait for a worker-backed projection before the next gesture.
    Wait(Check),
    /// Wait for a complete generation on a large fixture.
    WaitWorkbook(Check),
    /// Chooses this file (relative to the workspace root) in the file input.
    Upload(&'static str, &'static str),
    /// Sets the browser window's size (WebDriver's Set Window Rect): a narrow screen (dc-xib).
    Window(u32, u32),
    /// Scrolls the element to this top and left offset, as a person's wheel or finger would move it,
    /// (the checks that follow wait for what the scroll event draws).
    ScrollTo(&'static str, i32, i32),
}

/// What a case expects the page to show. A name is a role or a selector ([`select`]).
pub enum Check {
    /// Browser visibility, including closed native disclosure contents (not viewport clipping).
    Rendered(&'static str, bool),
    /// Read an actual session-owned OneCalc session workbook download through the codec: a field
    /// of the session it holds (`/formula`, `/array`, `/sheet`, `/cell/A1`, `/locale`,
    /// `/number-format`, `/cached`).
    DownloadedSession(&'static str, &'static str, &'static str),
    Before(&'static str, &'static str),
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
    Bounded(&'static str, usize),
    Count(&'static str, usize),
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

#[path = "../../../apps/dna-onecalc/tests/smoke/cases.rs"]
mod onecalc_cases;
use onecalc_cases::{ONECALC_CASES, ONECALC_GROUPS};
#[path = "../../../apps/dna-calc-preview/tests/smoke/cases.rs"]
mod preview_cases;
use preview_cases::{PREVIEW_CASES, PREVIEW_GROUPS, PREVIEW_LATENCY_CASES, PREVIEW_LATENCY_GROUPS};

fn observe(app: &App, session: &Session, check: &Check) -> Result<Value, String> {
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
        session.fetch_download(name);
        let bytes = fs::read(session.downloads.join(name)).map_err(|e| e.to_string())?;
        return session_field(&bytes, field).map(Value::String);
    }
    if let Check::DownloadedText(name, _) = check {
        session.fetch_download(name);
        let bytes = fs::read(session.downloads.join(name)).map_err(|e| e.to_string())?;
        return Ok(Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    }
    if let Check::Clipboard(_) = check {
        return clipboard_text(session);
    }
    let script = match check {

        Check::Rendered(name, _) => format!("var e={};return e?(e.closest('option')?.closest('select')??e).checkVisibility():false;",q(name)),
        Check::DownloadedSession(..) | Check::DownloadedText(..) | Check::Clipboard(_) => unreachable!(),
        Check::Before(first, last) => {
            let a = serde_json::to_string(&select(app, first)).unwrap();
            let b = serde_json::to_string(&select(app, last)).unwrap();
            format!(
                "var a=document.querySelector({a}),b=document.querySelector({b});return !!a&&!!b&&a.getBoundingClientRect().top<b.getBoundingClientRect().top;"
            )
        }
        Check::Role(..) | Check::Name(..) => unreachable!(),
        Check::Reachable(name) => format!(
            "var e={}; if(!e) return false; var r=e.getBoundingClientRect(); return r.width>0 && r.height>0 && r.left>=0 && r.top>=0 && r.right<=innerWidth+1 && r.bottom<=innerHeight+1 && getComputedStyle(e).visibility==='visible';",
            q(name)
        ),
        Check::Bounded(name, _) | Check::Count(name,_) => format!(
            "return document.querySelectorAll('{}').length;",
            select(app, name).replace('\'', "\\'")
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
        Check::DownloadedSession(_, _, expected) | Check::Text(_, expected) | Check::Value(_, expected) | Check::SelectedText(_, expected) | Check::Attr(_, _, expected) | Check::Role(_, expected) | Check::Name(_, expected) => seen.as_str() == Some(expected),
        Check::Starts(_, prefix) => seen.as_str().is_some_and(|text| text.starts_with(prefix)),
        Check::TextContains(_, part) => {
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
        Check::Before(_, _) | Check::Absent(_) | Check::Focused(_) | Check::Reachable(_) => seen.as_bool() == Some(true),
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

        Check::Rendered(name, expected) => {
            format!("the browser reports {name} rendered: {expected}")
        }
        Check::DownloadedSession(name, field, expected) => {
            format!("download {name} {field} is {expected:?}")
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
/// The field takes the text: after a paste that a page cancels, Safari's driver soon sends no more of them.
fn clipboard_text(session: &Session) -> Result<Value, String> {
    session.script("var p=document.createElement('textarea');p.id='dc-clipboard-probe';document.body.appendChild(p);window.__dcClipboardSeen=null;window.__dcClipboardPaste=function(e){if(document.activeElement===p){window.__dcClipboardSeen=e.clipboardData.getData('text/plain');}};document.addEventListener('paste',window.__dcClipboardPaste,true);p.focus();return null;")?;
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
    if session.safari {
        // Safari's driver has no Print: the case goes on with what the page shows.
        println!("DNACALC browser PDF {name} not made: Safari's driver cannot print");
        return Ok(());
    }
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

/// Whether `there` is `text` without one of its letters, or in a long text without a few.
fn lost_letters(there: &str, text: &str) -> bool {
    let (kept, all) = (there.chars().count(), text.chars().count());
    let mut rest = text.chars();
    kept < all && all - kept <= 1 + all / 15 && there.chars().all(|letter| rest.any(|next| next == letter))
}

/// An action, and for Safari the same once more when the part it goes to was drawn anew between the look and the press.
fn act_in(ws: &Workspace, app: &App, session: &Session, action: &Action) -> Result<(), String> {
    match act(ws, app, session, action) {
        Err(error) if session.safari && error.contains("stale element reference") => {
            session.let_go()?;
            act(ws, app, session, action)
        }
        other => other,
    }
}

fn act(ws: &Workspace, app: &App, session: &Session, action: &Action) -> Result<(), String> {
    if session.attached && chooses_guarded(action) {
        return Ok(());
    }
    // The print preview keeps the last pages on the screen while it fetches new ones, and takes no change until then.
    if let Action::Click(name) | Action::Choose(name, _) | Action::Into(name, _) | Action::Keys(name, _) = action
        && name.starts_with("print-")
    {
        let there = serde_json::to_string(&select(app, name)).expect("a serializable selector");
        let ready = format!("return !document.querySelector('[data-dnacalc=classic-print-preview][aria-busy=true]') && !!document.querySelector({there});");
        wait_skin(session, &ready, &format!("The print preview does not offer {name}"))?;
    }
    match action {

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
        Action::ScrollGrid(dx, dy) => {
            // The position on the sheet: a grid that draws only the cells in view (dc-necv1) shows it
            // on its scroll bars, while its own scroll offset returns near where it was each time
            // the drawn window moves.
            const POSITION: &str = "var g=document.querySelector('[data-dnacalc=grid]'),bar=a=>document.querySelector('[data-sheet-scroll='+a+']'),at=(a,own)=>bar(a)?Number(bar(a).value):own;";
            let before=session.script(&format!("{POSITION}var r=g.getBoundingClientRect();return [at('column',g.scrollLeft),at('row',g.scrollTop),Math.round(r.left+r.width/2),Math.round(r.top+r.height/2)];"))?;
            session.post("/actions",json!({"actions":[{"type":"wheel","id":"wheel","actions":[{"type":"scroll","x":before[2],"y":before[3],"deltaX":dx,"deltaY":dy,"duration":100}]}]}))?;
            // Safari's driver counts the next scroll from this one until the actions are released.
            session.let_go()?;
            let start = Instant::now();
            let mut stable = Instant::now();
            let mut last = Value::Null;
            while start.elapsed() < settle() {
                let after=session.script(&format!("{POSITION}var r=g.querySelector('[data-dnacalc=active-cell]')?.getBoundingClientRect();return [at('column',g.scrollLeft),at('row',g.scrollTop),r?.left,r?.top];"))?;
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
            session.script("var p=document.createElement('textarea');p.id='dc-external-clipboard-probe';document.body.appendChild(p);window.__dcExternalPaste=function(e){if(document.activeElement===p){window.__dcExternalSeen={text:e.clipboardData.getData('text/plain'),html:e.clipboardData.getData('text/html')};}};document.addEventListener('paste',window.__dcExternalPaste,true);return null;")?;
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
                "const e=document.querySelector({quoted});return e?.checked===true||e?.getAttribute('aria-checked')==='true';"
            ))? != json!(*want)
            {
                act_click(app, session, name)?;
            }
            Ok(())
        }
        Action::Into(name, text) => {
            let css = select(app, name);
            act_click(app, session, name)?;
            // A Mac's fields select everything with Command.
            session.keys(&css, if session.safari { "\u{E03D}a\u{E000}" } else { "\u{E009}a\u{E000}" })?;
            session.keys(&css, &format!("\u{E003}{text}"))?;
            // Safari's driver loses a letter now and then.
            let quoted = serde_json::to_string(&css).unwrap();
            let typed = || session.script(&format!("return document.querySelector({quoted})?.value;"));
            for _ in 0..3 {
                if !session.safari || !typed()?.as_str().is_some_and(|there| lost_letters(there, text)) {
                    break;
                }
                session.keys(&css, "\u{E03D}a\u{E000}")?;
                session.keys(&css, &format!("\u{E003}{text}"))?;
            }
            Ok(())
        }
        Action::PauseMillis(ms) => {
            thread::sleep(Duration::from_millis(*ms));
            Ok(())
        }
        Action::HoldWorkerReplies(hold) => {
            session.script(&format!("if(!Array.isArray(window.__dcHeldReplies))throw Error('Worker reply control requires the latency page');window.__dcHoldReplies={hold};if(!window.__dcHoldReplies)for(const deliver of window.__dcHeldReplies.splice(0))deliver();return null;"))?;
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
        Action::ManualDownloadFixture | Action::ViewDownloadFixtureFor(_, _) => {
            #[cfg(target_arch = "wasm32")]
            {
                Err("Package fixture preparation is native-only".to_owned())
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let path = session.downloads.join(match action {
                    Action::ViewDownloadFixtureFor(name, _) => *name,
                    _ => "Book1.xlsx",
                });
                session.fetch_download(&path.file_name().unwrap_or_default().to_string_lossy());
                let bytes = downloaded_bytes(&path)?;
                let parts = crate::oracle_cases::package_parts(&bytes)?;
                if let Action::ViewDownloadFixtureFor(_, view) = action {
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
            let path = saved_download(session, name).map_err(|error| {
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
                &own_copy(session, &path)?,
            )
        }
        Action::UploadDownloadsTo(names, role) => {
            let paths: Vec<PathBuf> = names.iter().map(|name| session.downloads.join(name)).collect();
            let started = Instant::now();
            while let Some(missing) = paths.iter().find(|path| !path.is_file()) {
                if started.elapsed() > Duration::from_secs(10) {
                    return Err(format!("{} was never downloaded", missing.display()));
                }
                session.fetch_download(&missing.file_name().unwrap_or_default().to_string_lossy());
                thread::sleep(Duration::from_millis(50));
            }
            let paths = paths.iter().map(|path| own_copy(session, path)).collect::<Result<Vec<_>, _>>()?;
            choose_files(session, &select(app, role), &paths)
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
        Action::Typed(keys, pause) => session.post("/actions", json!({
            "actions": [{
                "type": "key",
                "id": "keyboard",
                "actions": keys.chars().flat_map(|key| [
                    json!({"type": "keyDown", "value": key.to_string()}),
                    json!({"type": "keyUp", "value": key.to_string()}),
                    json!({"type": "pause", "duration": pause}),
                ]).collect::<Vec<_>>(),
            }],
        })).map(|_| ()),
        Action::InsertText(name, text) => {
            let element = match *name {
                "" => "document.activeElement".to_owned(),
                name => format!("document.querySelector({})", serde_json::to_string(&select(app, name)).unwrap()),
            };
            let text = serde_json::to_string(text).unwrap();
            session.script(&format!("var e = {element}; e.focus(); var b = new InputEvent('beforeinput', {{bubbles:true,cancelable:true,inputType:'insertText',data:{text}}}); if (e.dispatchEvent(b) && 'setRangeText' in e) {{ e.setRangeText({text}, e.selectionStart, e.selectionEnd, 'end'); e.dispatchEvent(new InputEvent('input', {{bubbles:true,inputType:'insertText',data:{text}}})); }} return null;"))?;
            Ok(())
        }
        Action::ComposeText(name, text) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            let text = serde_json::to_string(text).unwrap();
            session.script(&format!("var e = document.querySelector({selector}); e.focus(); e.dispatchEvent(new CompositionEvent('compositionstart', {{bubbles:true,data:''}})); var a = e.querySelector('.dna-sheet-ime'); if (a) {{ a.textContent = {text}; }} e.dispatchEvent(new InputEvent('beforeinput', {{bubbles:true,cancelable:false,inputType:'insertCompositionText',data:{text},isComposing:true}})); e.dispatchEvent(new InputEvent('input', {{bubbles:true,inputType:'insertCompositionText',data:{text},isComposing:true}})); e.dispatchEvent(new CompositionEvent('compositionend', {{bubbles:true,data:{text}}})); return null;"))?;
            Ok(())
        }
        // One or more modifier keys, pressed in order and released in reverse.
        Action::KeyChord("\u{E009}", key @ ("a" | "c" | "v" | "x")) if session.safari => {
            session.press(key_presses(&on_a_mac(&format!("\u{E009}{key}"))))
        }
        Action::KeyChord(modifiers, key) => session.press(
            modifiers.chars().map(|modifier| json!({"type": "keyDown", "value": modifier.to_string()}))
                    .chain([json!({"type": "keyDown", "value": key}), json!({"type": "keyUp", "value": key})])
                    .chain(modifiers.chars().rev().map(|modifier| json!({"type": "keyUp", "value": modifier.to_string()})))
                    .collect(),
        ),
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
        Action::Ribbon(tab, places) => {
            let shown = format!("[data-ribbon-tab='{tab}'][aria-selected=true]");
            let press = |selector: &str| -> Result<(), String> {
                let started = Instant::now();
                loop {
                    let found = session.element(selector)
                        .and_then(|element| session.post(&format!("/element/{element}/click"), json!({})));
                    match found {
                        Err(reason) if started.elapsed() < settle() && !reason.contains("intercepted") => {
                            std::thread::sleep(Duration::from_millis(30));
                        }
                        result => return result.map(|_| ()).map_err(|reason| format!("{selector}: {reason}")),
                    }
                }
            };
            if session.element(&shown).is_err() {
                press(&format!("[data-ribbon-tab='{tab}']"))?;
            }
            let (last, menus) = places.split_last().ok_or("A ribbon click names a place")?;
            // In a narrow window a group is one button. A person opens the group that holds the place; so
            // does this, trying the groups in turn. The groups give way a frame after the tab is drawn.
            let first = places[0];
            let here = || session.element(&format!("[data-node='{first}'],[data-node-open='{first}']")).is_ok();
            let started = Instant::now();
            while !here() && started.elapsed() < settle() {
                for at in 1..=16 {
                    let button = format!("[role=tabpanel] [data-narrow=true]:nth-child({at}) > [class~=dna-ribbon-group-button]");
                    let Ok(element) = session.element(&button) else { continue };
                    if session.post(&format!("/element/{element}/click"), json!({})).is_err() {
                        continue;
                    }
                    if here() {
                        break;
                    }
                    // Not in this group: close it again.
                    if let Ok(element) = session.element(&button) {
                        let _ = session.post(&format!("/element/{element}/click"), json!({}));
                    }
                }
                if !here() {
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
            for menu in menus {
                // A split opens at its arrow, a menu at its button.
                let arrow = format!("[data-node-open='{menu}']");
                let split = session.element(&arrow).is_ok();
                press(&if split { arrow } else { format!("[data-node='{menu}']") })?;
            }
            press(&format!("[data-node='{last}']"))
        }
        Action::CtrlClick(name) | Action::ShiftClick(name) => {
            let modifier = if matches!(action, Action::CtrlClick(_)) { session.control() } else { "\u{E008}" };
            let element = session.element(&select(app, name))?;
            session.post("/actions",json!({"actions":[
                {"type":"key","id":"modifiers","actions":[{"type":"keyDown","value":modifier},{"type":"pause"},{"type":"pause"},{"type":"keyUp","value":modifier}]},
                {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[{"type":"pointerMove","duration":0,"origin":{"element-6066-11e4-a52e-4f735466cecf":element},"x":0,"y":0},{"type":"pointerDown","button":0},{"type":"pointerUp","button":0},{"type":"pause"}]}
            ]}))?;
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
        Action::ClickArrow(name) | Action::ClickInset(name, _) => {
            let selector = serde_json::to_string(&select(app, name)).unwrap();
            let place = match action {
                Action::ClickInset(_, inset) => format!("[Math.round(r.left+{inset}),Math.round(r.top+r.height/2)]"),
                _ => "[Math.round(r.right-8),Math.round(r.bottom-8)]".to_owned(),
            };
            // The page can draw the cell anew between the press and the release, and Firefox then tells of no click. So
            // first the cell has to be the same one, at the same place, for a tenth of a second.
            let mut xy = Value::Null;
            for _ in 0..50 {
                let now = anew_if_stale(|| session.script(&format!(
                    "var e=document.querySelector({selector}),r=e.getBoundingClientRect(),same=window.__dcArrow===e;window.__dcArrow=e;return [same,{place}];"
                )))?;
                let still = now[0] == Value::Bool(true) && now[1] == xy;
                xy = now[1].clone();
                if still {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                {"type":"pointerMove","duration":0,"origin":"viewport","x":xy[0],"y":xy[1]},
                {"type":"pointerDown","button":0},{"type":"pointerUp","button":0}
            ]}]}))?;
            Ok(())
        }
        Action::ContextClick(name, shift) => {
            anew_if_stale(|| {
                let element = session.element(&select(app, name))?;
                let mut actions = vec![
                    json!({"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[session.place(&element)?,{"type":"pointerDown","button":2},{"type":"pointerUp","button":2}]}),
                ];
                if *shift {
                    actions.push(json!({"type":"key","id":"context-modifier","actions":[{"type":"keyDown","value":"\u{E008}"},{"type":"pause"},{"type":"pause"},{"type":"keyUp","value":"\u{E008}"}]}));
                }
                session.post("/actions", json!({"actions":actions}))
            })?;
            Ok(())
        }
        Action::DoubleClick(name) | Action::HeldClick(name, _) => {
            let mut clicks = vec![json!({"type":"pointerDown","button":0})];
            if let Action::HeldClick(_, duration) = action {
                clicks.push(json!({"type":"pause","duration":duration}));
            } else {
                clicks.push(json!({"type":"pointerUp","button":0}));
                clicks.push(json!({"type":"pointerDown","button":0}));
            }
            clicks.push(json!({"type":"pointerUp","button":0}));
            anew_if_stale(|| {
                let element = session.element(&select(app, name))?;
                let origin = json!({"element-6066-11e4-a52e-4f735466cecf":element});
                let mut actions = vec![json!({"type":"pointerMove","duration":0,"origin":origin,"x":0,"y":0})];
                actions.extend(clicks.iter().cloned());
                session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":actions}]}))
            })?;
            Ok(())
        }
        Action::Drag(from, to) | Action::CtrlDrag(from, to)
        | Action::ShiftDrag(from, to) | Action::RightDrag(from, to) => {
            anew_if_stale(|| {
                let point = |name: &str| -> Result<Value, String> {
                    Ok(json!({"type":"pointerMove","duration":200,"origin":{"element-6066-11e4-a52e-4f735466cecf":session.element(&select(app,name))?},"x":0,"y":0}))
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
                    Action::CtrlDrag(..) => Some(session.control()),
                    Action::ShiftDrag(..) => Some("\u{E008}"),
                    _ => None,
                };
                if let Some(modifier) = modifier {
                    actions.push(json!({"type":"key","id":"modifiers","actions":[
                        {"type":"keyDown","value":modifier},{"type":"pause"},{"type":"pause"},{"type":"pause"},
                        {"type":"keyUp","value":modifier}
                    ]}));
                }
                session.post("/actions", json!({"actions":actions}))
            })?;
            Ok(())
        }
        Action::DragHeld(from, to, check) => {
            let place = |name: &str, duration: u32| -> Result<Value, String> {
                Ok(json!({"type":"pointerMove","duration":duration,"origin":{"element-6066-11e4-a52e-4f735466cecf":session.element(&select(app,name))?},"x":0,"y":0}))
            };
            let mouse = |actions: Value| session.post("/actions", json!({"actions":[
                {"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":actions}
            ]}));
            anew_if_stale(|| mouse(json!([place(from, 0)?, {"type":"pointerDown","button":0}, place(to, 200)?])))?;
            let error = wait_for(app, session, check, Duration::from_secs(10));
            mouse(json!([{"type":"pointerUp","button":0}]))?;
            error.map_or(Ok(()), Err)
        }
        Action::PressHeld(name, modifier, check) => {
            let modifier = if *modifier == "\u{E009}" { session.control() } else { modifier };
            let act = |keys: Value, moves: Value| {
                let mut actions = vec![json!({"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":moves})];
                if !modifier.is_empty() {
                    actions.push(json!({"type":"key","id":"modifiers","actions":keys}));
                }
                session.post("/actions", json!({"actions":actions}))
            };
            anew_if_stale(|| {
                let element = session.element(&select(app, name))?;
                act(json!([{"type":"keyDown","value":modifier}]), json!([
                    {"type":"pointerMove","duration":0,"origin":{"element-6066-11e4-a52e-4f735466cecf":element},"x":0,"y":0},
                    {"type":"pointerDown","button":0}
                ]))
            })?;
            let error = wait_for(app, session, check, Duration::from_secs(10));
            act(json!([{"type":"pause"},{"type":"keyUp","value":modifier}]), json!([{"type":"pointerUp","button":0}]))?;
            error.map_or(Ok(()), Err)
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
                    copy.then_some(session.control()),
                    cancel.then_some("move-preview"),
                ),
                Action::InsertSelectionAt(_, _, preview) => (Some("\u{e008}"), *preview),
                Action::RightDragSelectionToCell(_, _) => (None, None),
                _ => unreachable!("only range drags enter this arm"),
            };
            let xy = if app.key == "classic-preview" {
                anew_if_stale(|| session.script(&format!(concat!(
                    "const origin = document.querySelector('td.dna-active').getBoundingClientRect();",
                    "const target = document.querySelector('[data-cell={col}{row}]').getBoundingClientRect();",
                    "return [Math.ceil(origin.left)+1, Math.round(origin.top+origin.height/2),",
                    "Math.round(target.left+target.width/2), Math.round(target.top+target.height/2)];",
                ), col = col, row = row)))?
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
        Action::Wait(check) => wait_for(app, session, check, settle()).map_or(Ok(()), Err),
        Action::WaitWorkbook(check) => wait_for(app, session, check, Duration::from_secs(120) * slow_page()).map_or(Ok(()), Err),
        Action::Print(selection) => {
            act_click(app, session, "[data-ribbon-tab=f]")?;
            const ITEM: &str = "[data-dnacalc=file-page] [data-command='file.print']";
            wait_skin(session, &format!("return !!document.querySelector(\"{ITEM}\");"), "The File page did not open")?;
            act_click(app, session, ITEM)?;
            if *selection {
                const SCOPE: &str = "[data-dnacalc='print-scope'] option[value='selection']";
                wait_skin(session, &format!("return !!document.querySelector(\"{SCOPE}\");"), "The print preview did not open")?;
                let option = session.element(SCOPE)?;
                session.post(&format!("/element/{option}/click"), json!({}))?;
            }
            Ok(())
        }
        Action::Choose(name, value) if session.safari => {
            // Safari's driver clicks no option of a closed list. The page hears what it would hear from a choice.
            let list = serde_json::to_string(&select(app, name)).unwrap();
            let value = serde_json::to_string(value).unwrap();
            let chosen = session.script(&format!(
                "const list=document.querySelector({list});if(!list||list.disabled||![...list.options].some(option=>option.value==={value}&&!option.disabled))return false;\
                 list.focus();list.value={value};for(const kind of ['input','change'])list.dispatchEvent(new Event(kind,{{bubbles:true}}));return true;"
            ))?;
            if chosen == json!(true) { Ok(()) } else { Err(format!("{name} offers no {value}")) }
        }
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
        Action::ScrollTo(name, top, left) => {
            let quoted = serde_json::to_string(&select(app, name)).unwrap();
            session.script(&format!(
                "var e=document.querySelector({quoted});if(!e)return false;window.__dcScrolled=false;e.scrollTo({{top:{top},left:{left},behavior:'instant'}});requestAnimationFrame(()=>requestAnimationFrame(()=>{{window.__dcScrolled=true;}}));return true;"
            ))?;
            // The page hears of it with its next frame, and closes an open menu then. The next action comes after that.
            wait_skin(session, "return window.__dcScrolled!==false;", "The page drew no frame after the scroll").map(drop)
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
fn saved_download(session: &Session, name: &str) -> Result<PathBuf, String> {
    let dir = &session.downloads;
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let started = Instant::now();
    loop {
        session.fetch_download(name);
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

/// A copy of a file that the browser just saved, to choose in its place. Chrome on Windows still marks a saved file as
/// one from the web when it has its name already, and a page can't read a file that changed after it was chosen.
fn own_copy(session: &Session, path: &Path) -> Result<PathBuf, String> {
    static COPIES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if session.attached || session.safari {
        return Ok(path.to_owned());
    }
    let count = COPIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let place = session.downloads.join("chosen").join(count.to_string());
    fs::create_dir_all(&place).map_err(|e| format!("{}: {e}", place.display()))?;
    let copy = place.join(path.file_name().unwrap_or_default());
    fs::write(&copy, downloaded_bytes(path)?).map_err(|e| format!("{}: {e}", copy.display()))?;
    Ok(copy)
}

/// Chooses the file `path` in the file input `name`.
fn upload(app: &App, session: &Session, name: &str, path: &Path) -> Result<(), String> {
    choose_files(session, &select(app, name), &[path.to_owned()])
}

/// Chooses `paths` in the file input `css` selects.
fn choose_files(session: &Session, css: &str, paths: &[PathBuf]) -> Result<(), String> {
    if session.safari {
        // Safari doesn't let the page read a file that its driver chose (NotReadableError), so the page gets the contents.
        let mut files = Vec::new();
        for path in paths {
            let bytes = fs::read(path).map_err(|e| format!("no file {}: {e}", path.display()))?;
            files.push(json!([path.file_name().unwrap_or_default().to_string_lossy(), bytes]));
        }
        let css = serde_json::to_string(css).map_err(|e| e.to_string())?;
        return session.script(&format!(
            "const given = new DataTransfer(), at = document.querySelector({css}); for (const [name, bytes] of {}) given.items.add(new File([new Uint8Array(bytes)], name, {{ type: name.endsWith('.png') ? 'image/png' : '' }})); at.files = given.files; for (const type of ['input', 'change']) at.dispatchEvent(new Event(type, {{ bubbles: true }}));",
            Value::from(files)
        )).map(|_| ());
    }
    // WebDriver takes several files as one text with a line for each.
    let lines = paths.iter().map(|path| uploadable(path)).collect::<Result<Vec<_>, _>>()?;
    session.keys(css, &lines.join("\n"))
}

/// A file's full path as a browser's file input takes it.
fn uploadable(path: &Path) -> Result<String, String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("no file {}: {e}", path.display()))?;
    let text = path.display().to_string();
    // Windows' canonical form starts with \\?\, which a browser's file input does not take.
    Ok(text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned())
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

/// Whether Safari shows its window, and how many milliseconds its ways to draw take here. A Mac without a screen of its own
/// may keep the page waiting for them.
const DRAWING: &str = r#"
const took = work => { const from = performance.now(); let said; try { said = work(); } catch (e) { said = String(e); } return [Math.round(performance.now() - from), said]; };
const context = (kind, options) => new OffscreenCanvas(64, 64).getContext(kind, options);
// Which kinds of element break the page's own rule for styles when they are only made.
window.__dcStyled = [];
(async () => {
  let broken = 0;
  document.addEventListener("securitypolicyviolation", () => { broken += 1; });
  const inputs = ["text", "checkbox", "radio", "number", "range", "color", "search", "date", "file", "password"].map(type => "input:" + type);
  for (const kind of [...inputs, "textarea", "select", "button", "dialog", "details", "summary", "iframe", "canvas", "img", "video", "audio",
    "progress", "meter", "datalist", "output", "label", "fieldset", "table", "td", "a", "div", "span", "style", "link", "template"]) {
    const [tag, type] = kind.split(":"), before = broken;
    const made = document.createElement(tag);
    if (type) made.type = type;
    await new Promise(done => setTimeout(done, 20));
    if (broken > before) window.__dcStyled.push(kind);
  }
})();
return JSON.stringify({
  visible: document.visibilityState, focus: document.hasFocus(), screen: [screen.width, screen.height], window: [outerWidth, outerHeight, screenX, screenY],
  pixels: took(() => { const c = context("2d"); c.fillRect(0, 0, 9, 9); return c.getImageData(1, 1, 1, 1).data[3]; }),
  element: took(() => { const e = document.createElement("canvas"); e.width = e.height = 64; const c = e.getContext("2d"); c.fillRect(0, 0, 9, 9); return c.getImageData(1, 1, 1, 1).data[3]; }),
  webgl2: took(() => !!context("webgl2", { failIfMajorPerformanceCaveat: true })),
});"#;

/// Runs one case: its actions, then each check until it holds or [`settle()`] passes, then the fault
/// record. Returns the failures.
fn run_case(ws: &Workspace, app: &App, session: &Session, case: &Case) -> Vec<String> {
    let mut failures = Vec::new();
    for (index, action) in case.actions.iter().enumerate() {
        let step_started = Instant::now();
        let acted = act_in(ws, app, session, action);
        note_slow_step(app, session, case, "action", index + 1, step_started);
        if let Err(e) = acted {
            failures.push(format!("action {} failed: {e}", index + 1));
            // A fault before it can be why.
            failures.extend(faults(app, session).unwrap_or_default().into_iter().map(|fault| format!("page fault: {fault}")));
            if matches!(action, Action::Keys(..) | Action::Wait(Check::Focused(_))) {
                if let Ok(state) = session.script(r#"return {focus:document.activeElement?.getAttribute('data-dnacalc'),tag:document.activeElement?.tagName,dialogs:Array.from(document.querySelectorAll('dialog[open]')).map(e=>e.getAttribute('data-dnacalc')),grids:Array.from(document.querySelectorAll('[data-dnacalc=grid]')).map(e=>({active:e.dataset.gridActive,inert:e.inert,tabindex:e.tabIndex,rect:e.getBoundingClientRect().toJSON()})),status:document.querySelector('[data-dnacalc=status]')?.textContent};"#) {
                    failures.push(format!("keyboard page state: {state}"));
                }
            }
            return failures;
        }
    }
    for (index, check) in case.checks.iter().enumerate() {
        let step_started = Instant::now();
        let checked = wait_for(app, session, check, settle());
        note_slow_step(app, session, case, "check", index + 1, step_started);
        if let Some(failure) = checked {
            failures.push(failure);
        }
    }
    match faults(app, session) {
        Ok(list) if list.is_empty() => {}
        Ok(list) => {
            if session.safari && let Ok(kinds) = session.script("return (window.__dcStyled||[]).join();") {
                println!("{} STYLED {kinds}", app.label);
            }
            // Safari says that a new `select` element breaks the page's rule for styles, whoever makes one. It still works.
            let own = |fault: &String| session.safari && fault.starts_with("style-src-attr at");
            failures.extend(list.into_iter().filter(|fault| !own(fault)).map(|f| format!("page fault: {f}")));
        }
        Err(e) => failures.push(format!("cannot read the fault record: {e}")),
    }
    failures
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

/// A view, a panel or the look is chosen in the title bar's menu, unless the page itself has a button for it.
fn open_view_menu(session: &Session, selector: &str) -> Result<(), String> {
    let quoted = serde_json::to_string(selector).unwrap();
    session.script(&format!(
        "if (![...document.querySelectorAll({quoted})].some(e => e.getClientRects().length)) \
         document.querySelector(\"[data-dnacalc=view-menu] [data-node='views']\")?.click(); return null;"
    ))?;
    // A panel and the look stand in the menu's short lists: open the one that holds the entry.
    let list = if selector.contains("studio.open") { "views.customize" } else { "views.panels" };
    if !selector.contains("data-command='view.") {
        let open = format!(
            "if ([...document.querySelectorAll({quoted})].some(e => e.getClientRects().length)) return true; \
             const list = [...document.querySelectorAll(\"[data-node='{list}']\")].find(e => e.getClientRects().length); \
             if (list && list.getAttribute('aria-expanded') !== 'true') list.click(); return false;"
        );
        let started = Instant::now();
        while session.script(&open)? != Value::Bool(true) && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Ok(())
}

fn act_click(app: &App, session: &Session, name: &str) -> Result<(), String> {
    let selector = select(app, name);
    if name.starts_with("[data-command='view.") || matches!(name, "[data-command='inspector.dock']" | "[data-command='studio.open']") {
        open_view_menu(session, &selector)?;
    }
    if app.role_attribute == "data-onecalc" {
        reveal(session, &selector)?;
    }
    // A long menu scrolls to the row that gets the keys.
    let row = format!(
        "const row=document.querySelector({}),menu=row?.closest('.dna-form [role=menu]');if(!menu||menu===row)return true;\
         const r=row.getBoundingClientRect(),m=menu.getBoundingClientRect();if(r.top>=m.top&&r.bottom<=m.bottom)return true;\
         row.focus({{preventScroll:true}});return false;",
        serde_json::to_string(&selector).unwrap()
    );
    let started = Instant::now();
    while session.script(&row)? != Value::Bool(true) {
        if started.elapsed() >= settle() {
            return Err(format!("{name} did not come into view in its menu"));
        }
        thread::sleep(Duration::from_millis(20));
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
    if session.safari {
        // Its driver looks for the place first and clicks later, and by then a card that gets its text has moved.
        let quoted = serde_json::to_string(&selector).unwrap();
        let place = || session.script(&format!("const r=document.querySelector({quoted})?.getBoundingClientRect();return r&&[r.x,r.y,r.width,r.height];"));
        let mut before = place()?;
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(60));
            let now = place()?;
            if now == before {
                break;
            }
            before = now;
        }
    }
    let element = session.element(&selector)?;
    // An entry of a list is chosen without a press, and a second choice takes the first one back.
    let hears = session.safari
        && session.script(&format!("return !document.querySelector({})?.closest('option');", json!(selector)))? == json!(true);
    let presses = || session.script("return window.__dcPresses ?? null;").ok().and_then(|count| count.as_u64()).filter(|_| hears);
    let before = presses();
    let clicked = session.post(&format!("/element/{element}/click"), json!({}));
    // Safari's driver says that it clicked, but no press reached the page when the part was drawn anew just then: a cell
    // after the change to another sheet. A page that is left by the click starts a count of its own.
    if clicked.is_ok() && before.is_some() && before == presses() {
        println!("{} SMOKE safari pressed nothing at {selector}, once more", app.label);
        let current = session.element(&selector)?;
        session.post(&format!("/element/{current}/click"), json!({}))?;
        return Ok(());
    }
    match clicked {
        // A worker reply can replace a control between lookup and click. The stale-reference
        // response means no click was dispatched; reacquire once, including field clicks.
        Err(error) if error.contains("stale element reference") => {
            let current = session.element(&selector)?;
            session.post(&format!("/element/{current}/click"), json!({}))?;
        }
        // A card that still gets its text moves its buttons between the look at the place and the click. Safari's driver
        // also looks for a control where a bar of the page can lie over it.
        Err(error) if error.contains("click intercepted") => {
            thread::sleep(Duration::from_millis(300));
            let quoted = serde_json::to_string(&selector).unwrap();
            session.script(&format!("document.querySelector({quoted})?.scrollIntoView({{block:'center',inline:'nearest'}});"))?;
            let current = session.element(&selector)?;
            session.post(&format!("/element/{current}/click"), json!({})).map_err(|error| {
                let there = session.script(&format!(
                    "const r=document.querySelector({quoted}).getBoundingClientRect(),e=document.elementFromPoint(r.left+r.width/2,r.top+r.height/2);\
                     return [r.left,r.top,r.width,r.height,innerWidth,innerHeight].map(Math.round).join()+' '+(e?.outerHTML||'nothing').slice(0,200);"
                )).unwrap_or_default();
                format!("{error}; at its place: {there}")
            })?;
        }
        Err(error) if error.contains("Element <g> could not be scrolled into view") => {
            let there = session.place(&element)?;
            session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                there, {"type":"pointerDown","button":0}, {"type":"pointerUp","button":0}
            ]}]}))?;
        }
        Err(error) if session.safari && error.contains("element not interactable") => {
            // Safari's driver clicks neither a row of a list box nor a part of an SVG drawing.
            let origin = json!({"element-6066-11e4-a52e-4f735466cecf":element});
            let choose = |element: &str| session.post("/execute/sync", json!({
                "script": "const row=arguments[0],list=row.localName==='option'&&row.closest('select');if(!list||row.disabled)return false;\
                    list.focus();list.value=row.value;for(const kind of ['input','change'])list.dispatchEvent(new Event(kind,{bubbles:true}));return true;",
                "args": [{"element-6066-11e4-a52e-4f735466cecf":element}]
            }));
            // The list can be drawn anew after the lookup, as above.
            let chosen = match choose(&element) {
                Err(error) if error.contains("stale element reference") => choose(&session.element(&selector)?)?,
                other => other?,
            };
            if chosen != json!(true) {
                session.post("/actions", json!({"actions":[{"type":"pointer","id":"mouse","parameters":{"pointerType":"mouse"},"actions":[
                    {"type":"pointerMove","duration":0,"origin":origin,"x":0,"y":0}, {"type":"pointerDown","button":0}, {"type":"pointerUp","button":0}
                ]}]}))?;
            }
        }
        other => {
            other?;
        }
    }
    Ok(())
}

/// Does a pointer action, and once more when an answer replaced its element between the lookup and the move to it:
/// the browser then did nothing. The same where the place to go to was not on the page at that moment.
fn anew_if_stale<T>(act: impl Fn() -> Result<T, String>) -> Result<T, String> {
    match act() {
        Err(error) if error.contains("stale element reference") => act(),
        Err(error) if error.contains("of null (reading 'getBoundingClientRect')") => {
            thread::sleep(Duration::from_millis(200));
            act()
        }
        other => other,
    }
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
    if session.bidi.is_none() && !session.attached && !session.safari {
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
    if session.safari {
        session.let_go()?;
    }
    session.post("/url", json!({ "url": page }))?;
    phases.mark("navigated");
    let started = Instant::now();
    loop {
        let ready = session.script(&format!(
            "return document.documentElement.getAttribute('{}');",
            app.ready_attribute
        ))?;
        if ready.as_str() == Some("true") {
            // A heartbeat records every stretch the page's main thread was blocked, so a slow
            // step can say whether the page or the worker was busy (see `note_slow_step`).
            session.script("if(!window.__dcStalls){window.__dcStalls=[];let last=performance.now();setInterval(()=>{const now=performance.now();if(now-last>250)window.__dcStalls.push([Math.round(last),Math.round(now-last)]);last=now;},50);window.__dcWork=[];const note=(kind,data)=>{const text=typeof data==='string'?data:(Array.isArray(data)&&typeof data[0]==='string'?data[0]:'');window.__dcWork.push([kind,Math.round(performance.now()),text.slice(0,text.includes('Failure')?300:48)]);};const send=Worker.prototype.postMessage;Worker.prototype.postMessage=function(message,...rest){if(!this.__dcTraced){this.__dcTraced=true;this.addEventListener('message',e=>note('reply',e.data));}note('send',message);return send.call(this,message,...rest);};}return true;")?;
            session.script(HEAR)?;
            phases.mark("app ready");
            phases.report(app, session);
            if session.safari {
                println!("{} DRAWING {}", app.label, session.script(DRAWING)?.as_str().unwrap_or_default());
                // The first replies still draw parts of the page anew, and a click of Safari's driver is lost in that.
                thread::sleep(Duration::from_millis(400));
            }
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
    None
}

/// The choice of Guarded in the panel that runs a macro. The program has no such buttons: there the cases run with
/// Guarded for the whole run.
const GUARDED: &str = "[data-dnacalc=macro-card] [role=group] button:nth-of-type(2)";

/// Whether `action` chooses Guarded there, or waits until it is chosen.
fn chooses_guarded(action: &Action) -> bool {
    match action {
        Action::Click(name) => *name == GUARDED,
        Action::Wait(Check::Attr(name, "aria-pressed", _) | Check::Rendered(name, true)) => *name == GUARDED,
        Action::Wait(Check::Js(_, script)) => script.contains("button:nth-of-type(2)')?.getAttribute('aria-pressed') === 'true'"),
        _ => false,
    }
}

/// Cases of the page that say what only a browser's page does, by the start of their name, with what the program does.
const ONLY_IN_A_BROWSER: &[(&str, &str)] = &[
    ("Classic recovers what was committed when the workbook engine stops", "the program calculates itself and has no worker to stop"),
    ("A second tab keeps its unsaved work", "the program has windows, not tabs, and numbers the journal of each itself"),
    ("The File page: New, Save As", "the program can save to the file, so Save is there"),
    ("File, New and Open put workbooks beside", "the program asks with a box of the system when a workbook closes"),
    ("Agentic takes speech only", "the program says that speech is not tried there yet"),
    ("Agentic builds a small model by chat", "the program has its own way to connect an agent"),
    ("Add-ins loads an .xlam from a file", "the program on Windows lists the computer's COM add-ins"),
    ("Options calculates with the last digits", "the program can offer its own processor"),
    ("Customize the Ribbon shows the Developer tab", "the program has the Developer tab from the start"),
    ("Classic runs a reviewed workbook macro at Guarded", "the program knows where a file came from and says so"),
    ("Classic gives a macro the files a person chooses", "the program asks with the system's own dialog"),
    ("An Office Add-in's streaming function", OWN_ADDINS),
    ("An Office Add-in's asynchronous function", OWN_ADDINS),
    ("An Office Add-in's task pane", OWN_ADDINS),
    ("An add-in's functions are proposed", OWN_ADDINS),
    ("Add-ins loads an Office Add-in's .zip", OWN_ADDINS),
    ("Add-ins loads a C add-in rebuilt as a .wasm file", OWN_ADDINS),
    ("An Excel-DNA add-in published for a browser", OWN_ADDINS),
    ("A workbook's button updates its chart after one press", "the run starts the program at Guarded, so nothing asks"),
    ("A Goal Seek through a slow macro function", "the run starts the program at Guarded, so nothing asks"),
    ("What-if asks before it spends long", "the run starts the program at Guarded, so nothing asks"),
    ("View, Switch Windows shows the workbooks", "the program asks with a box of the system when it closes"),
];

const OWN_ADDINS: &str = "the program takes an add-in from its own computer and not from a page";

/// Cases that the test machine's Safari can't play, and why.
const NOT_IN_SAFARI: &[(&str, &str)] = &[
    ("Classic keeps its keys under a skin", OPTION),
    ("Classic Visible Cells Only", OPTION),
    ("Classic Alt+Semicolon", OPTION),
    ("Classic Alt+=", OPTION),
    ("Classic Format Cells follows Excel's dialog keys", OPTION),
    ("Retro starts from the window", OPTION),
    ("An add-in's functions are proposed", OPTION),
    ("Classic Ctrl+wheel scales", "Safari's driver leaves Ctrl out when it turns the wheel"),
];
const OPTION: &str = "it presses Option for Alt, which a Mac uses for characters";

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
    const CLASSIC: &str = "[data-command='view.classic']";
    open_view_menu(session, CLASSIC)?;
    let classic = session.element(CLASSIC)?;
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

/// How many groups of cases one Safari shows, each in a page of its own.
const GROUPS_PER_SAFARI: usize = 5;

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
    let open = || open_attached(
        browser,
        &ws.root.join("target/app-smoke-downloads"),
        None,
        selection.attach.as_deref(),
        selection.save_dir.as_deref(),
    );
    let (mut driver, mut session) = open().map_err(before_any)?;
    let mut on_this_browser = 0;
    let (mut passed, mut failed, mut skipped) = (0, 0, 0);
    let outcome = (|| -> Result<(), (String, usize)> {
        let groups = app.groups.iter().enumerate().skip(from);
        let mut groups: std::collections::VecDeque<_> = groups.filter(|_| !workbook.is_some_and(|run| run.skin.is_some())).collect();
        let mut repeated = None;
        'groups: while let Some((group_index, group)) = groups.pop_front() {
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
            // Safari keeps the memory of the pages before it in one process: after some ten of them it does little else
            // than look for memory, and in the end a page doesn't load.
            if session.safari && on_this_browser == GROUPS_PER_SAFARI {
                session.end();
                drop(driver);
                (driver, session) = open().map_err(stopped)?;
                on_this_browser = 0;
            }
            on_this_browser += 1;
            if app.key == "onecalc" && !group.name.starts_with("skin-0") {
                let (url, fragment) = page.find('#').map_or((page, ""), |hash| page.split_at(hash));
                let join = if url.contains('?') { '&' } else { '?' };
                let legacy = format!("{url}{join}skin=legacy{fragment}");
                start_group(app, &session, &legacy).map_err(stopped)?;
            } else {
                // A page whose files did not all arrive gets one more try in the same session.
                start_group(app, &session, page).or_else(|error| {
                    if !error.contains("Load failed") {
                        return Err(error);
                    }
                    println!("{} SMOKE {} group {} loads again after: {error}", app.label, browser.name, group.name);
                    start_group(app, &session, page)
                }).map_err(stopped)?;
            }
            let mut unprepared = None;
            for (number, action) in group.setup.iter().enumerate() {
                if let Err(error) = act_in(ws, app, &session, action) {
                    // Which step of the group's setup, and where the keys were going.
                    let state = session
                        .script(r#"return {focus:document.activeElement?.getAttribute('data-dnacalc')??document.activeElement?.tagName,editing:window.__dnaProbe?.().draft??null,dialogs:Array.from(document.querySelectorAll('dialog[open],[data-dialog]')).map(e=>e.getAttribute('data-dialog')||e.getAttribute('data-dnacalc')),status:document.querySelector('[data-dnacalc=status]')?.textContent};"#)
                        .map(|state| format!("; page state {state}"))
                        .unwrap_or_default();
                    let why = format!("group {} setup action {} failed: {error}{state}", group.name, number + 1);
                    if session_failure(&error) {
                        return Err(stopped(why));
                    }
                    unprepared = Some(why);
                    break;
                }
            }
            // Its cases can't run, but the groups after it can.
            if let Some(why) = unprepared {
                failed += selected.len();
                for &index in &selected {
                    println!("{} SMOKE {} failed: {}\n    {why}", app.label, browser.name, app.cases[index].name);
                }
                continue;
            }
            let (mut gp, mut gf, mut prerequisites) = (0, 0, 0);
            // Earlier cases are explicit prerequisites, including all their assertions. A
            // failed prerequisite fails the run even when its name did not match the filter.
            for index in group.start..=last {
                let case = &app.cases[index];
                let requested = selected.contains(&index);
                let only = ONLY_IN_A_BROWSER.iter().filter(|_| selection.attach.is_some())
                    .chain(NOT_IN_SAFARI.iter().filter(|_| session.safari))
                    .find(|(name, _)| case.name.starts_with(name));
                if let Some((_, reason)) = only {
                    skipped += usize::from(requested);
                    println!("{} SMOKE {} skipped: {} ({reason})", app.label, browser.name, case.name);
                    continue;
                }
                let case_started = Instant::now();
                let failures = run_case(ws, app, &session, case);
                // A Safari that ended says nothing of the case: the group gets a new one, once.
                if session.safari && repeated != Some(group_index) && failures.iter().any(|failure| failure.contains("invalid session id")) {
                    println!("{} SMOKE {} ended in group {}, which starts again in a new one", app.label, browser.name, group.name);
                    repeated = Some(group_index);
                    groups.push_front((group_index, group));
                    passed -= gp;
                    failed -= gf;
                    on_this_browser = GROUPS_PER_SAFARI;
                    continue 'groups;
                }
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
                    if let Ok(state) = session.script("return JSON.stringify({events: window.__dcEvents, status: document.querySelector('[data-dnacalc=status]')?.textContent, seam: window.__dnaProbe?.().seam, stamp: window.__dnaProbe?.().stamp, view: window.__dnaProbe?.().view, notice: window.__dnaProbe?.().notice, \
                        now: Math.round(performance.now()), menu: [...document.querySelectorAll('.dna-form [role=menu]')].map(e => {const r = e.getBoundingClientRect(); return [e.getAttribute('aria-label'), r.x, r.y, r.width, r.height].join(' ')}), isolated: window.crossOriginIsolated, bar: document.querySelector('[data-dnacalc=formula-bar]')?.value, title: document.querySelector('.dna-book-title')?.textContent});") {
                        println!("{} STATE AT FAILURE: {}", app.label, state.as_str().unwrap_or_default());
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
                let opened = match &run.skin {
                    Some(manifest) => run_skin_workbook(ws, &session, browser.name, path, manifest),
                    None => run_preview_workbook(app, &session, browser.name, path),
                };
                match opened {
                    Ok(()) => passed += 1,
                    Err(failure) => {
                        failed += 1;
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
/// page gone, a script the page did not run in the driver's time) or a page whose own files did not arrive,
/// not the app failing a step.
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
    // A request for one of the page's own files that didn't get through, as each browser words it.
    const FETCH: [&str; 3] =
        ["Failed to fetch", "NetworkError when attempting to fetch", "TypeError: Load failed"];
    if error.starts_with("the app did not start within") && FETCH.iter().any(|text| error.contains(text)) {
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

/// Those of `groups` that this app has, in one browser.
pub(crate) fn smoke_groups(
    ws: &Workspace,
    app: &App,
    target: SmokeTarget,
    browser: &str,
    groups: &[&str],
) -> ExitCode {
    let selection = SmokeSelection {
        groups: groups.iter().map(|g| (*g).to_owned()).collect(),
        ..Default::default()
    };
    smoke_selected(ws, app, target, Some(browser), None, &selection)
}

#[cfg(test)]
pub(crate) fn has_group(app: &App, name: &str) -> bool {
    app.groups.iter().any(|g| g.name == name)
}

fn smoke_selected(
    ws: &Workspace,
    app: &App,
    target: SmokeTarget,
    only: Option<&str>,
    workbook: Option<&WorkbookRun>,
    selection: &SmokeSelection,
) -> ExitCode {
    // These cases need a server we control. Each variant gets its own origin.
    let mut variants = Vec::new();
    if matches!(&target, SmokeTarget::Bundle(_))
        && app.key == "classic-preview"
        && selection.desktop.is_none()
    {
        let mut add = |mode, cases, groups| {
            let variant = App {
                cases,
                groups,
                ..app.clone()
            };
            if selection.count(&variant) > 0 {
                variants.push((mode, variant));
            }
        };
        add(
            WorkerTest::Latency,
            PREVIEW_LATENCY_CASES,
            PREVIEW_LATENCY_GROUPS,
        );
        add(
            WorkerTest::FormsCode { missing: false },
            preview_cases::FORMS_USED,
            preview_cases::FORMS_GROUP,
        );
        add(
            WorkerTest::FormsCode { missing: true },
            preview_cases::FORMS_MISSING,
            preview_cases::FORMS_GROUP,
        );
    }
    let count = selection.count(app)
        + variants
            .iter()
            .map(|(_, variant)| selection.count(variant))
            .sum::<usize>();
    if count == 0 && workbook.is_none() {
        eprintln!("{} SMOKE: no cases match the selection", app.label);
        return ExitCode::from(2);
    }
    if selection.list {
        for variant in std::iter::once(app).chain(variants.iter().map(|(_, variant)| variant)) {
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
    let mut variant_pages = Vec::new();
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
            PLAIN_CANVAS.store(only == Some("safari"), std::sync::atomic::Ordering::Relaxed);
            let port = match serve_mode(dir.clone(), Some(headers.clone()), 0, false, None) {
                Ok(port) => port,
                Err(e) => {
                    println!("{} RESULT failed: {e}", app.label);
                    return ExitCode::from(1);
                }
            };
            for (mode, variant) in &variants {
                match serve_mode(dir.clone(), Some(headers.clone()), 0, false, Some(*mode)) {
                    Ok(port) => {
                        variant_pages.push((variant, format!("http://127.0.0.1:{port}/index.html")))
                    }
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
        let save_dir = (app.key == "classic-preview").then(|| {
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
            command.arg("--save-dir").arg(dir).args(["--no-print-ui", "--one-window"]);
        }
        // Settings of its own, as a first start has them, and no person's is changed.
        if app.key == "classic-preview" {
            command.args(["--macros", "guarded"]);
            let settings = ws.root.join("target/app-smoke-settings").join(std::process::id().to_string());
            command.env("DNACALC_WEBVIEW2_DATA", settings.join("page"));
            command.env(if cfg!(windows) { "LOCALAPPDATA" } else { "XDG_CONFIG_HOME" }, &settings);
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
        .chain((only == Some(SAFARI.name)).then_some(&SAFARI))
    {
        let started = Instant::now();
        // The app's own page, then the fault and latency pages a local bundle adds, each in its
        // own session; a session that fails at a group's start is retried once (dc-an35g).
        let runs = std::iter::once((app, page.as_str(), workbook)).chain(
            variant_pages
                .iter()
                .map(|(variant, url)| (*variant, url.as_str(), None)),
        );
        let mut retries = 0;
        let mut result = Ok((0, 0, 0));
        for (variant, variant_page, variant_workbook) in runs {
            let Ok((passed, failed, skipped)) = &result else {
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
    if workbook.is_some_and(|run| run.skin.is_some()) {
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

    /// A page that asks for a font file the bundle leaves out would quietly show another font.
    #[test]
    fn the_bundle_has_the_font_files_its_page_loads() {
        let app = APPS.iter().find(|app| app.key == "classic-preview").unwrap();
        let boot = include_str!("../../../apps/dna-calc-preview/web/boot.js");
        assert!(boot.contains("`Carlito-${file}.ttf`") && boot.contains("`${file}-${style}.woff2`"));
        for file in ["Regular", "Bold", "Italic", "BoldItalic"] {
            assert!(boot.contains(&format!("[\"{file}\", ")), "{file}");
            assert!(app.files.iter().any(|own| own.ends_with(&format!("/Carlito-{file}.ttf"))), "{file}");
        }
        for (name, styles) in [("MorrowSansNarrow", &["Regular", "Bold", "Italic", "BoldItalic"][..]), ("MorrowSans", &["Regular", "Bold"]), ("MorrowSansDisplay", &["Regular", "Bold"])] {
            let list = styles.iter().map(|style| format!("\"{style}\"")).collect::<Vec<_>>().join(", ");
            assert!(boot.contains(&format!("[\"{name}\", [{list}]]")), "{name}");
            assert!(styles.iter().all(|style| app.files.iter().any(|own| own.ends_with(&format!("/{name}-{style}.woff2")))), "{name}");
        }
    }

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
            "the app did not start within 30 s; faults [\"TypeError: Failed to fetch\"]",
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

    #[test]
    fn a_mac_copies_and_pastes_with_command() {
        assert_eq!(on_a_mac("\u{E009}a\u{E000}"), "\u{E03D}a\u{E000}");
        assert_eq!(on_a_mac("\u{E009}z\u{E000}\u{E009}\u{E007}"), "\u{E009}z\u{E000}\u{E009}\u{E007}");
    }

    #[test]
    fn a_modifier_is_held_while_its_keys_are_pressed() {
        let presses: Vec<String> = key_presses("\u{E00A}\u{E031}\u{E000}a")
            .iter()
            .map(|press| format!("{} {:x}", press["type"].as_str().unwrap(), press["value"].as_str().unwrap().chars().next().unwrap() as u32))
            .collect();
        assert_eq!(presses, ["keyDown e00a", "keyDown e031", "keyUp e031", "keyUp e00a", "keyDown 61", "keyUp 61"]);
    }

    /// A browser whose session fails at a group's start runs again once, in a new session, from
    /// that group; the counts add up and the retry is counted. A second session failure, or an app
    /// failure, still stops the browser.
    #[test]
    fn letters_that_safari_lost_are_told_from_another_text() {
        let text = "North East South West North East South West";
        assert!(lost_letters("North East South West North ast South est", text));
        assert!(lost_letters("Grac", "Grace"));
        for there in [text, "North East", "North East South West North East South Wets", ""] {
            assert!(!lost_letters(there, text), "{there}");
        }
        assert!(!lost_letters("Gre", "Grace"));
    }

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
    fn only_a_browser_that_reads_brotli_gets_the_small_copy() {
        assert!(accepts_brotli("GET / HTTP/1.1\r\nHost: a\r\nAccept-Encoding: gzip, deflate, br, zstd\r\n\r\n"));
        assert!(!accepts_brotli("GET / HTTP/1.1\r\nAccept-Encoding: gzip\r\n\r\n"));
        assert!(!accepts_brotli("GET /br HTTP/1.1\r\nHost: br\r\n\r\n"));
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
        const BAR: &str = "[data-onecalc=\"formula\"]";
        assert_eq!(select(&APPS[1], BAR), BAR);
    }
}
