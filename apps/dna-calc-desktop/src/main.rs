//! DNA Calc on the desktop: the workbook composition over CalcHost, with the add-ins
//! loaded through `calc-addin-host` and the window chain and WebView2 host from
//! `calc-platform-desktop`. On Linux it is the program with its window (`app.rs`, feature `window`), and nothing
//! below that needs COM. On Windows it has two modes:
//! - `--app`: the DNA Calc page in WebView2 over the native workbook worker (`app.rs`);
//! - `--engine`: the command-line harness through CalcHost's checked route (`engine.rs`), whose
//!   case files are the same ones the OneCalc harness runs (`dna-onecalc-desktop`).
//!
//! `--register-com`, `--unregister-com` and `--com-status` manage the per-user COM registration of
//! `DnaCalc.Application` (`com_cli.rs`).
//!
//! This executable does not depend on `dna-onecalc`; OneCalc's harness is the other executable.
//! Each exports its own `MdCallBack12` and carries its own version resource.
#[cfg(target_arch = "wasm32")]
compile_error!("dna-calc-desktop is native-only");
#[allow(unused_imports)]
#[macro_use(eprintln, println)]
extern crate calc_platform_desktop;
#[cfg(any(windows, feature = "window", test))]
mod addins;
#[cfg(any(windows, feature = "window"))]
mod app;
#[cfg(windows)]
mod automation;
#[cfg(windows)]
mod com_cli;
#[cfg(any(windows, feature = "window"))]
mod embedded;
#[cfg(windows)]
mod engine;
#[cfg(any(windows, feature = "window"))]
mod fetch;
#[cfg(any(windows, feature = "window", test))]
mod office;
mod agent_door;
mod carrier;
#[cfg(all(not(windows), any(feature = "window", test)))]
#[cfg(all(target_os = "linux", any(feature = "window", test)))]
mod desktop_look;
#[cfg(all(target_os = "linux", any(feature = "window", test)))]
mod desktop_shell;
#[cfg(all(target_os = "linux", any(feature = "window", test)))]
mod desktop_bar;
#[cfg(any(windows, feature = "window", test))]
mod journal;
mod code_editor;
mod macro_editing;
mod file_import;
mod origin;
#[cfg(any(windows, feature = "window", test))]
mod updates;
#[cfg(any(windows, feature = "window"))]
mod page_files;
mod vba_debug;
#[cfg(any(windows, test))]
// Debug VBA's test (vba_debug.rs): the IDE's side of the real adapter, and calc-doc's helper that
// replaces a test workbook's module texts.
#[cfg(test)]
#[path = "../../../crates/calc-vba-debug/tests/support/ide.rs"]
mod ide;
#[cfg(test)]
#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/mod.rs"]
#[allow(dead_code)]
mod support;
#[cfg(test)]
#[path = "../../../crates/calc-doc/tests/cdoc_m1_1_support/vba_project.rs"]
#[allow(dead_code)]
mod vba_project;
mod workbooks;
mod visual_studio;
mod workshop;

#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MdCallBack12(
    function: i32,
    count: i32,
    args: *const *mut calc_xll_abi::XlOper12,
    result: *mut calc_xll_abi::XlOper12,
) -> i32 {
    unsafe { calc_xll_host::dispatch(function, count, args, result) }
}

#[cfg(windows)]
fn run() -> Result<(), String> {
    use calc_addin_host::{AddinHost, Document};
    use calc_platform_desktop::Shell;
    use std::path::PathBuf;
    let all: Vec<String> = std::env::args().skip(1).collect();
    if let Some(done) = updates::finishes(&all) {
        return done;
    }
    if all.first().map(String::as_str) == Some("--version") {
        println!("DNA Calc {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // Mode 1 COM registration (dc-aei0r): per-user keys of DNA Calc's own, nothing else.
    if let Some(command) = all.first().filter(|arg| com_cli::is_command(arg)) {
        return com_cli::run(command);
    }
    // No arguments at all, in a build that carries its page, is a person double-clicking the
    // program. `--open FILE` and a file path as the first argument are app mode too: the page with
    // that workbook.
    let started_by_hand = all.is_empty() && embedded::has_page();
    let first_is_file = all.first().is_some_and(|arg| !arg.starts_with("--"));
    if started_by_hand
        || first_is_file
        || all.iter().any(|arg| {
            matches!(arg.as_str(), "--app" | "--open" | "--automation")
                || arg.eq_ignore_ascii_case("-Embedding")
        })
    {
        return app::run(&all);
    }
    let mut xlls = Vec::new();
    let mut formula = "=MyAdd(1,2)".to_owned();
    let mut cases_file = None;
    let mut early_execution = Vec::new();
    let mut commands = Vec::new();
    let mut early_commands = Vec::new();
    let mut engine = false;
    let mut ribbon_ui = false;
    let mut sheet_name = "X1".to_owned();
    let mut workbook_name = "Book1".to_owned();
    let mut wait = None;
    let mut ready = None;
    let mut startup_ack = None;
    let mut finished = None;
    let mut release = None;
    let mut workbook = None;
    let mut enable_macros = false;
    let mut trust_macros = false;
    let mut macros_level = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--xll" => xlls.push(PathBuf::from(args.next().ok_or("--xll needs a path")?)),
            "--formula" => formula = args.next().ok_or("--formula needs text")?,
            "--self-test" => {}
            "--cases" => {
                cases_file = Some(PathBuf::from(args.next().ok_or("--cases needs a path")?))
            }
            "--sheet" => sheet_name = args.next().ok_or("--sheet needs a name")?,
            "--workbook-name" => {
                workbook_name = args.next().ok_or("--workbook-name needs a name")?
            }
            "--early-execution" => {
                early_execution.push(args.next().ok_or("--early-execution needs a name")?)
            }
            "--engine" => engine = true,
            // Commands run after the cases, as the Excel run's Application.Run calls.
            "--command" => commands.push(args.next().ok_or("--command needs a name")?),
            "--early-command" => {
                early_commands.push(args.next().ok_or("--early-command needs a name")?)
            }
            "--workbook" => {
                workbook = Some(PathBuf::from(args.next().ok_or("--workbook needs a path")?))
            }
            // The person enables the --workbook file's own VBA project (dc-0f1k.22); without it the
            // project is held, not run, as the page holds it until its bar's Enable macros.
            "--enable-macros" => enable_macros = true,
            // The macro security level pinned to Unguarded, for scripts and agents (dc-15dk); the
            // environment variable DNACALC_TRUST_ALL_MACROS=1 does the same.
            "--trust-macros" => trust_macros = true,
            "--macros" => {
                let text = args
                    .next()
                    .ok_or("--macros needs off, guarded or unguarded")?;
                macros_level = Some(
                    calc_macro_security::MacroSecurity::parse(&text)
                        .ok_or(format!("--macros is off, guarded or unguarded, not {text}"))?,
                )
            }
            "--ribbon-ui" => ribbon_ui = true,
            "--ready" => ready = Some(PathBuf::from(args.next().ok_or("--ready needs a path")?)),
            "--wait" => wait = Some(PathBuf::from(args.next().ok_or("--wait needs a path")?)),
            "--startup-ack" => {
                startup_ack = Some(PathBuf::from(
                    args.next().ok_or("--startup-ack needs a path")?,
                ))
            }
            "--finished" => {
                finished = Some(PathBuf::from(args.next().ok_or("--finished needs a path")?))
            }
            "--release" => {
                release = Some(PathBuf::from(args.next().ok_or("--release needs a path")?))
            }
            "--help" => {
                println!(
                    "dna-calc-desktop --register-com | --unregister-com | --com-status | [FILE | --open FILE] --app (--assets DIR | --url URL | a `page` folder beside the executable) [--xll PATH ...] [--trust-macros | --macros off|guarded|unguarded] | --engine --xll PATH [--xll PATH ...] (PATH an .xll or a VBA .xlam) [--workbook FILE [--enable-macros | --trust-macros]] [--formula TEXT | --cases PATH] [--sheet NAME] [--workbook-name NAME] [--early-execution NAME] [--command NAME ...] [--early-command NAME ...]"
                );
                return Ok(());
            }
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    if !engine {
        return Err("choose --app (the page) or --engine (the CalcHost harness); the OneCalc harness is dna-onecalc-desktop".into());
    }
    if workbook_name.is_empty()
        || workbook_name
            .chars()
            .any(|c| c.is_control() || c == '[' || c == ']')
    {
        return Err(
            "--workbook-name needs a nonempty workbook name without brackets or control characters"
                .into(),
        );
    }
    if xlls.is_empty() && workbook.is_none() {
        return Err("provide --xll PATH or --workbook PATH".into());
    }
    let shell = Shell::new(calc_identity::THIS.name)?;
    if let Some(path) = ready {
        std::fs::write(path, "ready").map_err(|e| e.to_string())?;
    }
    if let Some(path) = wait {
        shell.wait_for(&path)?;
    }
    // The add-in set is dropped before the shell, so add-ins close while their windows exist.
    // The engine names its sheets once its workbook exists.
    let mut addins = AddinHost::new(
        &shell,
        &Document {
            workbook: &workbook_name,
            active_sheet: Some(&sheet_name),
            sheets: &[],
        },
    )?;
    let policy = calc_platform_desktop::macro_security::policy(
        &calc_platform_desktop::macro_security::default_folder(),
        trust_macros,
        macros_level,
    );
    addins.projection_handle().set_registered_com_addins(
        policy.level() == calc_macro_security::MacroSecurity::Unguarded,
    )?;
    // The workbook and its object model exist before the add-ins load, as in Excel.
    let (book, opened) = engine::open(
        &sheet_name,
        &workbook_name,
        workbook.as_deref(),
        enable_macros,
        policy,
        engine::automatic_cases(cases_file.as_deref())?,
    )?;
    let session = std::rc::Rc::new(std::cell::RefCell::new(book));
    let runtime = calc_host::automation::HostRuntime::thread_default();
    runtime.set_linked_files(std::rc::Rc::new(calc_skin_host::read_linked_file));
    let workbook = runtime.adopt(session.clone());
    let (_automation, observer) = automation::bind_automation(
        &addins,
        automation::SessionAccess::Session(std::rc::Rc::downgrade(&session)),
        &runtime,
        workbook,
    )?;
    session
        .borrow_mut()
        .set_workbook_event_observer(Some(observer));
    addins.bind_sheet(opened.sheet, &opened.sheet_name);
    addins.set_active_sheet(&opened.sheet_name)?;
    let mut vba_addins = calc_host_vba::VbaAddins::default();
    for xll in &xlls {
        for note in addins::load_named(
            &mut addins, &mut vba_addins, &calc_host::automation::HostRuntime::thread_default(), policy.level(), xll, false,
        )? {
            eprintln!("dna-calc-desktop: {}: {note}", xll.display());
        }
    }
    if let Some(path) = startup_ack {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        while !path.is_file() {
            if std::time::Instant::now() > deadline {
                // Said before the add-ins are torn down, which a failed start can crash.
                let why = format!(
                    "add-in startup event acknowledgment expired (session event failures {:?})",
                    session.borrow().workbook_event_failures()
                );
                eprintln!("dna-calc-desktop: {why}");
                return Err(why);
            }
            shell.pump_for(std::time::Duration::from_millis(10));
            // As the Excel run calls Calculate: AfterCalculate comes from the session.
            engine::calculate_now(&shell, &session)?;
        }
    }
    let early_execution = early_execution
        .iter()
        .map(|name| {
            addins
                .active_registration_id(name)
                .ok_or_else(|| format!("no active early-execution registration: {name}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let ribbons = if ribbon_ui {
        addins.ribbons()?
    } else {
        Vec::new()
    };
    let mut output = engine::run(
        &shell,
        &mut addins,
        &vba_addins,
        &session,
        opened,
        &workbook_name,
        cases_file,
        formula,
        &early_execution,
        &commands,
        &early_commands,
    )?;
    output["ribbons"] = serde_json::json!(ribbons);
    addins.close_addins()?;
    println!("{output}");
    if let Some(path) = finished {
        std::fs::write(path, "finished").map_err(|e| e.to_string())?;
    }
    if let Some(path) = release {
        shell.wait_for(&path)?;
    }
    Ok(())
}

#[cfg(all(not(windows), feature = "window"))]
const HELP: &str = "\
usage: dna-calc [workbook] [options]
  --open <file>       the workbook to open, the same as naming it first
  --macros <level>    off, guarded or unguarded, for this run instead of the level chosen in the program
  --addin <file>      load an add-in for this run (repeatable): .xlam or .xla, an Office Add-in's .zip or manifest,
                      or a .so or .xll built for Linux, which needs --macros unguarded
  --windows-compatibility   for this run, try what was made for Windows as it is. Macros find Windows paths and stand-ins
                      for some of Windows' own functions, and an --addin .xll made with Excel-DNA loads.
                      What it can do changes from version to version
  --size <w>x<h>      the size of the window
  --debug-vba         let an IDE debug the workbook's macros
  --debugging         started by a debugger that may end it: no recovery and no updates in this run
  --edit-macros       write the workbook's macros to a folder for a code editor, and take its edits into the workbook
  --editor <program>  open macros in this editor in this run, whatever is chosen in the Workshop
  --version, --help";

fn main() -> std::process::ExitCode {
    // Before this process creates threads or loads any add-in (see `prepare_process`).
    #[cfg(windows)]
    {
        calc_addin_host::prepare_process();
        calc_platform_desktop::keep_output();
        match run() {
            Ok(()) => {
                calc_xll_host::end_process(0);
                std::process::ExitCode::SUCCESS
            }
            Err(why) => {
                eprintln!("dna-calc-desktop: {why}");
                // The packaged executable has no console to print to: say it in a box (a missing
                // WebView2 has said its own message already). A run with a test flag only
                // reports on stderr and by its exit code.
                let scripted = std::env::args().any(|a| {
                    [
                        "--debug-port",
                        "--save-dir",
                        "--probe",
                        "--hidden",
                        "--message-file",
                        "--register-com",
                        "--unregister-com",
                        "--com-status",
                        calc_update::finish::ARGUMENT,
                    ]
                    .contains(&a.as_str())
                });
                if embedded::has_page()
                    && !scripted
                    && !why.starts_with("DNA Calc shows its window")
                {
                    calc_platform_desktop::dialogs::message(
                        std::ptr::null_mut(),
                        calc_identity::THIS.name,
                        &why,
                        calc_platform_desktop::dialogs::Buttons::Ok,
                        true,
                    );
                }
                std::process::ExitCode::FAILURE
            }
        }
    }
    #[cfg(all(not(windows), feature = "window"))]
    {
        calc_addin_host::prepare_process();
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let Some(done) = updates::finishes(&args) {
            return if done.is_ok() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE };
        }
        if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
            println!("{HELP}");
            return std::process::ExitCode::SUCCESS;
        }
        if args.first().map(String::as_str) == Some("--version") {
            println!("DNA Calc {}", env!("CARGO_PKG_VERSION"));
            return std::process::ExitCode::SUCCESS;
        }
        #[cfg(target_os = "linux")]
        if args.first().map(String::as_str) == Some("--desktop") {
            print!("{}", app::describe_desktop());
            return std::process::ExitCode::SUCCESS;
        }
        match app::run(&args) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(why) => {
                eprintln!("dna-calc-desktop: {why}");
                // Started from the desktop's menu, the program has no terminal to say it in.
                if embedded::has_page() && !std::io::IsTerminal::is_terminal(&std::io::stderr()) {
                    use calc_platform_desktop::dialogs::{Buttons, message};
                    message(std::ptr::null_mut(), calc_identity::THIS.name, &why, Buttons::Ok, true);
                }
                std::process::ExitCode::FAILURE
            }
        }
    }
    #[cfg(all(not(windows), not(feature = "window")))]
    {
        eprintln!("dna-calc-desktop: this build has no window; build it with --features window");
        std::process::ExitCode::FAILURE
    }
}
