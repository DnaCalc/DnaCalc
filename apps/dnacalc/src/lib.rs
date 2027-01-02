//! The `dnacalc` command: DNA Calc's workbook runner and local browser app, on Linux and Windows.
//!
//! ```text
//! dnacalc serve [--port N] [--assets DIR]       the page in your browser, with the native worker
//! dnacalc tui    [book.xlsx]                    the worksheet in this terminal
//! dnacalc mcp                                   for an agent program: the workbook whose door is open in DNA Calc
//! dnacalc recalc book.xlsx [--out file]         recalculate; report the counts; save with --out
//! dnacalc diff   book.xlsx                      recalculate and compare every formula cell with
//!                                               the file's cached values
//! dnacalc get    book.xlsx [Sheet!]A1 ...       a cell's formula, cached and calculated value
//! dnacalc text   book.xlsx                      names, cells and macros as lines of text, for `git diff`
//! dnacalc set    book.xlsx [Sheet!]A1 TEXT ...  enter cells as typed, recalculate, save with --out
//! dnacalc run    book.xlsm --open [Sheet!]A1   open with macros and report event failures and selected cells
//! dnacalc run    book.xlsm --macro Mod.Proc     run a public VBA Sub or Function of the file's project
//! dnacalc run    book.xlsm --all                run every public entry that needs no argument, one session each
//! dnacalc portability book.xlsm --host all     inspect VBA procedure effects and references without running code
//! ```
//!
//! Options on workbook commands: `--json` (one JSON document on stdout), `--macro-level
//! off|guarded|unguarded` (default `off`). On Linux and macOS macros name files as the
//! computer does, or as Windows does with `--windows-compatibility`; at the level guarded they reach only folders given
//! with `--mounts`. The level controls the policy for other outside capabilities. `diff` takes `--cells`
//! to list the per-cell rows in text mode (JSON always has them). Supply repeatable `--addin FILE`
//! to `run`, `recalc`, `diff`, `get`, `set`, `print` or `serve`.
//!
//! Everything goes through the one session (`calc_host::HostSession`) the applications use, and
//! the value comparison is `calc_verdict::compare`, the one the corpus oracle judges with.
//! Exit codes: 0 done (and, for `diff`, every formula cell matched), 1 done with differing or
//! refused cells, 2 usage or a typed refusal.

#[cfg(target_arch = "wasm32")]
compile_error!("dnacalc is native-only");

#[cfg(windows)]
mod addin_objects;
mod application_addins;
mod cells;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
#[path = "../tests/support/native_addin.rs"]
mod native_addin_fixture;
#[cfg(test)]
#[path = "../tests/support/vba_addin.rs"]
#[allow(dead_code, reason = "the command-line tests use the whole fixture; serve's tests one part")]
mod vba_addin_fixture;
mod diff;
mod office_addins;
mod office_page;
mod portability;
mod fit;
mod print;
#[cfg(target_os = "linux")]
mod sandbox;
mod session;
mod text;
mod mounts;
mod mcp;
pub mod serve;
mod skin;
mod tui;
mod view;

use serde_json::{Value, json};
use std::io::Write;

pub(crate) const WINDOWS_COMPATIBILITY: &str = "--windows-compatibility";
pub(crate) const NOT_ON_WINDOWS: &str =
    "--windows-compatibility is for DNA Calc on other systems: on Windows everything runs as it was built";

pub const USAGE: &str = "usage: dnacalc <command> [arguments] [options]
  serve [--port <n>] [--assets <dir>] [--deployment <file>]   open the printed loopback URL in your browser (Ctrl+C stops it)
         --locale <culture>   the regional settings of its workbooks (default this computer's: the Windows region,
                              or LC_ALL, LC_NUMERIC or LANG)
         --deployment <file>  the views its windows offer and whether that is locked (dna.deployment/1);
                              a dnacalc-deployment.json beside the program holds instead
  tui    [<book>] [--locale <culture>] [--colors terminal|workbook] [--no-mouse]   the worksheet in this terminal, with Excel's keys
  mcp                                                a local MCP server that an agent program starts (dnacalc mcp --help)
  skin validate <document.json> [--workbook <file>]   check a skin, a page, a view, an arrangement or a deployment; with a workbook, its bindings too
  skin anchors <book>                                list the anchors a workbook's cells and ranges are bound under
  skin bind <book> <address>... --out <file>         give cells, ranges or names an anchor each, save, and print the pairs a document writes
  skin blocks                                        list the blocks a page can place
  skin catalogue                                     print the catalogue of blocks, commands and panels
  skin schema <dna.view/1|dna.arrangement/1|dna.skin/1|dna.page/1>   print a document's JSON Schema
  view list <book>                                   print the boards, What-if models and maps that a workbook keeps
  view set <book> <view.json> --out <file>           put one in, or change the one of that name: {\"view\":\"board\",\"name\":\"Jobs\",\"body\":{...}}
  recalc <book> [--out <file>]            recalculate; save the result with --out,
                                          whose name says the format: .xlsx and .xltx hold no macros, .xlsm does
  diff   <book> [--cells]                 recalculate; compare every formula cell, and the cells its result fills, with the file's cached values
  get    <book> <cell>...                 a cell's formula, cached value and calculated value
  text   <book>                           the names, cells, filters, hidden rows and columns, validation rules, links, scenarios
                                          and VBA code as saved, one line each. For git diff:
             git config --global diff.dnacalc.textconv \"dnacalc text\"
             and in .gitattributes: *.xls[xmb] diff=dnacalc
  set    <book> <cell> <text> [<cell> <text>]... [--out <file>]   enter cells as typed, recalculate, save with --out
  run    <book> --open [<cell>...] [--out <file>]   open with macros and report event failures and selected cells
         --select <cell>, --enter <cell> <text>, --key <Excel key>, --click <[Sheet!]button, shape or Module.Proc>, --show <Form[!Button][!Box=text]...>, --calculate   actions after --open, in argument order
  run    <book> --macro <Module.Proc> [--arg <value>]... [--out <file>]   run a public VBA Sub or Function of the file's project
  run    <book> --macro <Command> --addin <file> [<cell>...] [--out <file>]   run a command that a native add-in registered
         --vba-backend vm3|jit  select what runs the file's VBA: the JIT compiler (default) or the interpreter vm3, which gives the same results more slowly
         --jit-report  list each procedure the JIT does not compile, with its line and reason, in macros.jit_declines
  run    <book> --all [--fixtures] [--steps <n>]   run every public entry, each in its own session; --fixtures gives required scalar arguments a documented value (Number 1, Boolean True, Text 1); --steps <n> is the most steps one VBA call may take (default 50000000)
         --answers <file>  JSON answers for VBA command calls. Prompts match by exact text.
             {\"msgbox\":{\"Continue?\":6},\"inputbox\":{\"Name?\":\"Alice\"}}
             \"msgbox_default_button\":true chooses the default button for unmatched MsgBox prompts.
             \"userform_close\":[\"FormName\"] closes those UserForms after their activation.
         --sandbox  confine the run to its mounted folders and those of its files, with no network, sockets or signals to other processes (Linux, Landlock ABI 6 or later)
  print  <book> --out <file.pdf|file.png> [--sheet <name>] [--dpi <n>]   recalculate and print the visible sheets, or one sheet
         a PNG is one page: more pages are written as file-1.png, file-2.png and so on, at --dpi pixels in an inch (default 150)
  portability <book> [--host windows|macos|linux|server|web-hosted|web-wasm|wasi|all]   inspect VBA procedures and references
         --jit-report  compile the project for the JIT, running nothing, and list each procedure it refuses
workbook options: --json  one JSON document on stdout;  --macro-level off|guarded|unguarded  (default off)
         --addin <file>  load an add-in in run, recalc, diff, get, set, print or serve (repeatable)
                         Excel VBA add-ins (.xlam or .xla) require --macro-level guarded or unguarded.
                         An Office add-in is its .zip, or its manifest. Files are found beside the manifest, also those it
                         names by a web address, by the end of that address, and never fetched. For a script,
                         use Namespace.js or Namespace.mjs beside Namespace.json.
                         Office add-ins require --macro-level guarded or unguarded.
                         Native add-ins (.xll, on Linux also .so) require --macro-level unguarded.
         --wait <seconds>  how long a calculation waits for a native add-in's asynchronous functions, and for its live
                         data until its first value, or while a cell that reads it shows #N/A or #GETTING_DATA (default 30). \"waiting\" in
                         the report counts the cells that got no answer. After an add-in's command it is how long
                         the program takes the macros that the command's tasks queue later (default 0).
         --macro-code-access  let macros in run read and change macro code (Workbook.VBProject), as Excel's
                         \"Trust access to the VBA project object model\"; it needs --macro-level unguarded.
         --locale <culture>  the regional settings of the workbook (default en-US; Excel's are not read; serve: see above)
         --windows-compatibility  try what was made for Windows as it is, on macOS and Linux: macros find Windows paths and
                         stand-ins for some of Windows' own functions, and on Linux a Windows .xll made with Excel-DNA
                         loads. What it can do changes from version to version. It gives no rights: --macro-level still
                         decides what code may do. Without it macros use this computer's own paths.
         --mounts <file>  the folders that stand for Windows paths, on macOS and Linux; macros then find Windows paths, and
                          reach these folders at the level guarded too. With --windows-compatibility alone the file is
                          $XDG_CONFIG_HOME/dnacalc/mounts.toml, where there is one.
                          Each [[mount]] has windows, host and optional mode (read or read-write). The same file's
                          native_library_dirs, where a Declare finds its library, hold without these options too.
         NOW and TODAY read this machine's local date and time, as in Excel; with TZ=UTC they are the same on every machine
A cell is A1 or Sheet1!A1 (the first sheet when unqualified).
exit: 0 done (diff: all cells matched), 1 done with differing or refused cells, 2 usage or refusal
for an AI agent: https://dnacalc.com/SKILL.md";

/// A refusal or usage error: the message and the exit code.
pub(crate) struct Failure {
    pub(crate) code: u8,
    pub(crate) message: String,
    /// What `--json` says beside the message: for a refused document, each fault with its path.
    pub(crate) faults: Option<Value>,
}
pub(crate) fn fail(message: impl Into<String>) -> Failure {
    Failure {
        code: 2,
        message: message.into(),
        faults: None,
    }
}

pub(crate) enum RunAction {
    Select(String),
    Enter(String, String),
    Key(String),
    /// The macro of a button on the active sheet.
    Click(String),
    /// A form of the project, then what to press and type in it: `Form!Button!Box=text`.
    Show(String),
    Calculate,
}

/// The parsed command line.
pub(crate) struct Cli {
    pub(crate) command: String,
    pub(crate) book: String,
    pub(crate) positional: Vec<String>,
    pub(crate) out: Option<String>,
    pub(crate) json: bool,
    pub(crate) list_cells: bool,
    pub(crate) level: calc_macro_security::MacroSecurity,
    pub(crate) run_open: bool,
    pub(crate) run_actions: Vec<RunAction>,
    pub(crate) macro_name: Option<String>,
    pub(crate) macro_args: Vec<String>,
    pub(crate) all_macros: bool,
    pub(crate) fixtures: bool,
    pub(crate) steps: u64,
    pub(crate) vba_backend: Option<calc_host_vba::Backend>,
    pub(crate) jit_report: bool,
    pub(crate) locale: String,
    pub(crate) portability_host: Option<String>,
    pub(crate) dialog_answers: Option<String>,
    pub(crate) mounts: Option<String>,
    pub(crate) addins: Vec<String>,
    /// `--windows-compatibility`: best effort for what was made for Windows (docs/architecture/WINDOWS_COMPATIBILITY.md).
    pub(crate) windows_compatibility: bool,
    /// `--macro-code-access`: macros may read and change macro code.
    pub(crate) macro_code_access: bool,
    /// The seconds a calculation waits for add-ins that answer later.
    pub(crate) wait: Option<f64>,
    pub(crate) sandbox: bool,
    pub(crate) sheet: Option<String>,
    pub(crate) dpi: Option<f64>,
    #[cfg(target_os = "linux")]
    pub(crate) sandbox_plan: Option<sandbox::Prepared>,
}

fn parse(args: &[String]) -> Result<Cli, Failure> {
    let mut rest = args.iter();
    let command = rest.next().ok_or_else(|| fail(USAGE))?.clone();
    let mut cli = Cli {
        command,
        book: String::new(),
        positional: Vec::new(),
        out: None,
        json: false,
        list_cells: false,
        level: calc_macro_security::MacroSecurity::Off,
        run_open: false,
        run_actions: Vec::new(),
        macro_name: None,
        macro_args: Vec::new(),
        all_macros: false,
        fixtures: false,
        steps: session::MAX_VBA_STEPS,
        vba_backend: None,
        jit_report: false,
        locale: "en-US".into(),
        portability_host: None,
        dialog_answers: None,
        mounts: None,
        addins: Vec::new(),
        windows_compatibility: false,
        macro_code_access: false,
        wait: None,
        sandbox: false,
        sheet: None,
        dpi: None,
        #[cfg(target_os = "linux")]
        sandbox_plan: None,
    };
    let mut books = Vec::new();
    while let Some(arg) = rest.next() {
        let mut value = |what: &str| {
            rest.next()
                .cloned()
                .ok_or_else(|| fail(format!("{arg} needs {what}")))
        };
        match arg.as_str() {
            "--json" => cli.json = true,
            "--cells" => cli.list_cells = true,
            "--all" => cli.all_macros = true,
            "--fixtures" => cli.fixtures = true,
            "--steps" => {
                let text = value("a step count")?;
                cli.steps = text
                    .replace('_', "")
                    .parse()
                    .map_err(|_| fail(format!("--steps {text:?}: expected a whole number")))?;
            }
            "--out" => cli.out = Some(value("a file")?),
            "--open" if cli.command == "run" => cli.run_open = true,
            "--select" if cli.command == "run" => cli.run_actions.push(RunAction::Select(value("a cell")?)),
            "--enter" if cli.command == "run" => {
                cli.run_actions.push(RunAction::Enter(value("a cell")?, value("cell text")?));
            }
            "--key" if cli.command == "run" => cli.run_actions.push(RunAction::Key(value("an Excel key")?)),
            "--click" if cli.command == "run" => cli.run_actions.push(RunAction::Click(value("a button, shape or Module.Proc")?)),
            "--show" if cli.command == "run" => cli.run_actions.push(RunAction::Show(value("a form")?)),
            "--calculate" if cli.command == "run" => cli.run_actions.push(RunAction::Calculate),
            "--macro" => cli.macro_name = Some(value("Module.Proc")?),
            "--vba-backend" if cli.command == "run" => {
                let backend = value("vm3 or jit")?;
                cli.vba_backend = Some(match backend.as_str() {
                    "vm3" => calc_host_vba::Backend::Interpreter,
                    "jit" => calc_host_vba::Backend::Jit,
                    _ => return Err(fail(format!("--vba-backend {backend:?}: expected vm3 or jit"))),
                });
            }
            "--jit-report" if matches!(cli.command.as_str(), "run" | "portability") => cli.jit_report = true,
            "--arg" => cli.macro_args.push(value("a value")?),
            "--locale" => cli.locale = value("a culture such as en-US")?,
            "--host" if cli.command == "portability" => cli.portability_host = Some(value("a host kind or all")?),
            "--sheet" if cli.command == "print" => cli.sheet = Some(value("a sheet's name")?),
            "--dpi" if cli.command == "print" => {
                let text = value("a number of pixels")?;
                cli.dpi = Some(text.parse().ok().filter(|dpi| (36. ..=1200.).contains(dpi))
                    .ok_or_else(|| fail(format!("--dpi {text:?}: expected a number from 36 to 1200")))?);
            }
            "--answers" if cli.command == "run" => cli.dialog_answers = Some(value("a JSON file")?),
            "--mounts" => cli.mounts = Some(value("a TOML file")?),
            "--wait" if matches!(cli.command.as_str(), "run" | "recalc" | "diff" | "get" | "set" | "print") => {
                let text = value("a number of seconds")?;
                cli.wait = text.parse().ok().filter(|wait| (0. ..=86400.).contains(wait));
                if cli.wait.is_none() {
                    return Err(fail(format!("--wait {text:?}: expected a number of seconds")));
                }
            }
            "--addin" if matches!(cli.command.as_str(), "run" | "recalc" | "diff" | "get" | "set" | "print") => {
                cli.addins.push(value("a file")?);
            }
            WINDOWS_COMPATIBILITY => {
                if cfg!(windows) {
                    return Err(fail(NOT_ON_WINDOWS));
                }
                cli.windows_compatibility = true;
            }
            "--sandbox" if cli.command == "run" => {
                if !cfg!(target_os = "linux") {
                    return Err(fail("--sandbox requires Linux Landlock"));
                }
                cli.sandbox = true;
            }
            "--macro-level" => {
                let text = value("off, guarded or unguarded")?;
                cli.level = calc_macro_security::MacroSecurity::parse(&text).ok_or_else(|| {
                    fail(format!(
                        "--macro-level {text:?}: expected off, guarded or unguarded"
                    ))
                })?;
            }
            // As the box "Trust access to the VBA project object model" in Excel's macro settings.
            "--macro-code-access" if cli.command == "run" => {
                cli.macro_code_access = true;
            }
            other if other.starts_with("--") => return Err(fail(format!("unknown option {other}"))),
            other => books.push(other.to_owned()),
        }
    }
    let mut books = books.into_iter();
    let book = books.next().ok_or_else(|| fail(USAGE))?;
    cli.book = calc_host_vba::macro_files::whole_name(book.into()).to_string_lossy().into_owned();
    cli.positional = books.collect();
    if !cli.run_actions.is_empty() && !cli.run_open {
        return Err(fail("--select, --enter, --key and --calculate require run --open"));
    }
    Ok(cli)
}

/// Runs the command line `args` (without the program name), writing the report to `out`.
pub fn run(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if args.first().is_some_and(|arg| arg == "mcp") && args.iter().any(|a| a == "--help" || a == "-h") {
        let _ = writeln!(out, "{}", mcp::USAGE);
        return 0;
    }
    if args.iter().any(|a| a == "--help" || a == "-h" || a == "help") {
        let _ = writeln!(out, "{USAGE}");
        return 0;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        let _ = writeln!(out, "dnacalc {}", env!("CARGO_PKG_VERSION"));
        return 0;
    }
    if args.first().is_some_and(|arg| arg == "serve") {
        return match serve::run(&args[1..], out) {
            Ok(()) => 0,
            Err(message) => {
                let _ = writeln!(err, "dnacalc serve: {message}");
                2
            }
        };
    }
    if args.first().is_some_and(|arg| arg == "mcp") {
        return match mcp::run(&args[1..]) {
            Ok(()) => 0,
            Err(message) => {
                let _ = writeln!(err, "{message}");
                2
            }
        };
    }
    if args.first().is_some_and(|arg| arg == "tui") {
        return match tui::run(&args[1..]) {
            Ok(()) => 0,
            Err(message) => {
                let _ = writeln!(err, "dnacalc tui: {message}");
                2
            }
        };
    }
    let result = if args.first().is_some_and(|command| command == "skin") {
        // A schema and the catalogue are JSON documents: there is no other way to print them.
        let whole = matches!(args.get(1).map(String::as_str), Some("schema" | "catalogue"));
        let json = whole || args.iter().any(|arg| arg == "--json");
        skin::validate(&args[1..]).map(|mut report| {
            // The view as it was read is for a tool to compare: in the plain report it was one line of
            // thousands of characters.
            if !json && let Some(members) = report.as_object_mut() {
                members.remove("document");
            }
            (json, false, report, 0)
        })
    } else if args.first().is_some_and(|command| command == "view") {
        // What a view keeps is a JSON document: there is no other way to print it.
        view::run(&args[1..]).map(|report| (true, false, report, 0))
    } else {
        parse(args).and_then(|cli| {
            if cli.sandbox {
                return Err(fail("--sandbox needs the dnacalc executable"));
            }
            workbook_command(cli)
        })
    };
    write_result(args, out, err, result)
}

/// Run the command on the CLI process's initial thread.
///
/// # Safety
/// Call before starting any other thread or creating any live file-descriptor owner other than
/// the standard streams. Sandbox setup closes nonstandard descriptors inherited from the launcher.
pub unsafe fn run_process(args: Vec<String>) -> u8 {
    #[cfg(target_os = "linux")]
    // SAFETY: the CLI entry point has not started the worker or acquired other owned descriptors.
    let setup = match unsafe { sandbox::prepare(&args) } {
        Ok(setup) => setup,
        Err(error) => {
            return write_result(&args, &mut std::io::stdout(), &mut std::io::stderr(), Err(error));
        }
    };
    calc_platform_desktop::keep_output();
    // The VBA runtime and evaluator need a larger stack than the main thread provides.
    let child = std::thread::Builder::new()
        .stack_size(256 * 1024 * 1024)
        .spawn(move || {
            calc_host::use_deep_stack_evaluation();
            let (mut out, mut err) = (calc_platform_desktop::own_stdout(), calc_platform_desktop::own_stderr());
            #[cfg(target_os = "linux")]
            if let Some(cli) = setup {
                return write_result(&args, &mut out, &mut err, workbook_command(cli));
            }
            run(&args, &mut out, &mut err)
        })
        .expect("the worker thread starts");
    child.join().unwrap_or(70)
}

fn write_result(
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    result: Result<(bool, bool, Value, u8), Failure>,
) -> u8 {
    match result {
        Ok((json, list, report, code)) => {
            let text = if json {
                serde_json::to_string_pretty(&report).expect("a JSON value serialises")
            } else {
                render_text(&report, list)
            };
            let _ = writeln!(out, "{text}");
            code
        }
        Err(failure) => {
            let wants_json = args.iter().any(|a| a == "--json");
            if wants_json {
                let _ = writeln!(
                    out,
                    "{}",
                    match &failure.faults {
                        Some(faults) => json!({"error": failure.message, "exit": failure.code, "faults": faults}),
                        None => json!({"error": failure.message, "exit": failure.code}),
                    }
                );
            } else {
                let _ = writeln!(err, "dnacalc: {}", failure.message);
            }
            failure.code
        }
    }
}

fn workbook_command(cli: Cli) -> Result<(bool, bool, Value, u8), Failure> {
    let (report, code) = match cli.command.as_str() {
        "recalc" => cells::recalc(&cli)?,
        "diff" => diff::diff(&cli)?,
        "get" => cells::get(&cli)?,
        "text" => text::lines(&cli)?,
        "set" => cells::set(&cli)?,
        "run" => calc_host::automation::with_autofit_measurement(&fit::sizes, || cells::run_macro(&cli))?,
        "print" => print::print(&cli)?,
        "portability" => portability::inspect(&cli)?,
        other => return Err(fail(format!("unknown command {other:?}\n{USAGE}"))),
    };
    Ok((cli.json, cli.list_cells || cli.command != "diff", report, code))
}

/// The text form: one `key: value` line per summary field, then the per-cell rows when asked.
fn render_text(report: &Value, list_cells: bool) -> String {
    if report["command"] == "portability" {
        return portability::text(report);
    }
    if report["command"] == "text" {
        return text::render(report);
    }
    let mut lines = Vec::new();
    if let Some(object) = report.as_object() {
        for (key, value) in object {
            if key == "cells" {
                continue;
            }
            lines.push(format!("{key}: {}", compact(value)));
        }
    }
    if let Some(cells) = report.get("cells").and_then(Value::as_array)
        && list_cells
    {
        for cell in cells {
            lines.push(compact(cell));
        }
    }
    lines.join("\n")
}

fn compact(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
