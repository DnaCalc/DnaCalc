//! The Add-ins window's program side with real add-ins: VBA packages, and on Linux an XLL built from C.
use super::*;
use calc_addin_host::Document;
use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
use calc_host::value::CellKey;
use calc_host::{HostSession, MemorySource, ProjectedValue, ProjectionRequest, SkinIntent};
use calc_skin::AddinList;
use calc_skin_host::SkinHost;
use std::sync::Arc;

fn xlam(module: &str) -> Vec<u8> {
    let book = calc_doc::source_vba_package(&[
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: module },
        SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: "" },
    ])
    .unwrap();
    let source = calc_doc::open(Arc::new(MemorySource::new(book)), &Default::default()).unwrap();
    let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
    let mut bytes = Vec::new();
    calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut bytes).unwrap();
    bytes
}

const BESIDE: &str =
    "Public Function Beside() As String\n Beside = ThisWorkbook.Path & \"|\" & ThisWorkbook.Name\nEnd Function\n";

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("dnacalc-addins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::canonicalize(folder).unwrap()
}

/// The program as its window runs it, without the window: one workbook, the file the person chooses next, and the
/// COM add-ins it was asked to connect.
struct Program {
    #[cfg(windows)]
    _shell: calc_platform_desktop::Shell,
    native: RefCell<AddinHost>,
    host: SkinHost,
    chosen: RefCell<Option<PathBuf>>,
    connected: RefCell<Vec<(String, bool)>>,
    macros: AddinMacros,
    addins: Option<Addins>,
}

impl AddinProgram for Program {
    fn native(&self) -> &RefCell<AddinHost> {
        &self.native
    }
    fn choose_file(&self) -> Result<Option<PathBuf>, String> {
        Ok(self.chosen.take())
    }
    fn publish(&self, functions: CallableTable) -> Result<(), String> {
        self.host.set_external_functions(functions)
    }
    fn with_workbook(&self, with: &mut dyn FnMut(&mut HostSession)) {
        self.session(with);
    }
    fn with_page(&self, with: &mut dyn FnMut(&SkinHost)) {
        with(&self.host);
    }
    fn connect_com(&self, progid: &str, connect: bool) -> Result<(), String> {
        self.connected.borrow_mut().push((progid.into(), connect));
        Ok(())
    }
    fn run_command(&self, addin: &str, command: &str, workbook: WorkbookId) -> Result<(), String> {
        run_on(&self.native, &self.macros, &self.host, addin, command, workbook)
    }
    fn forget(&self, addin: &str) {
        self.macros.forget(addin);
    }
}

impl Program {
    fn start(folder: &Path, level: MacroSecurity) -> Self {
        let runtime = HostRuntime::new();
        let blank = Arc::new(MemorySource::new(calc_host::blank_package()));
        let session = HostSession::open(blank, &Default::default(), Default::default()).unwrap();
        let sheet = session.host().sheets()[0].id();
        let document = Document { workbook: "Book1", active_sheet: Some("Sheet1"), sheets: &[(sheet, "Sheet1")] };
        #[cfg(windows)]
        let shell = calc_platform_desktop::Shell::new("add-ins test").unwrap();
        #[cfg(windows)]
        let mut native = AddinHost::new(&shell, &document).unwrap();
        #[cfg(not(windows))]
        let mut native = AddinHost::new(&document).unwrap();
        native.enable_async_continuations().unwrap();
        let native_data = native.enable_rtd().unwrap();
        let workbook = runtime.adopt(Rc::new(RefCell::new(session)));
        let profile = calc_host::portability::HostProfile::new(calc_host::portability::HostKind::local());
        let host = SkinHost::attach(runtime.clone(), workbook, false, profile).unwrap();
        let policy = MacroPolicy::stored(level);
        let addins = Addins::new(runtime, &native, VbaAddins::default(), folder, true, policy);
        host.set_rtd_connector(crate::office::beside(&addins.office.borrow(), native_data));
        Self {
            #[cfg(windows)]
            _shell: shell,
            native: RefCell::new(native),
            host,
            chosen: RefCell::default(),
            connected: RefCell::default(),
            macros: AddinMacros::default(),
            addins: Some(addins),
        }
    }

    fn addins(&self) -> &Addins {
        self.addins.as_ref().unwrap()
    }

    fn list(&self) -> AddinList {
        self.addins().desk.list()
    }

    fn only(&self) -> AddinSummary {
        let addins = self.list().addins;
        assert_eq!(addins.len(), 1, "{addins:?}");
        addins.into_iter().next().unwrap()
    }

    /// What the window's timer does: native results, calculation, then the add-in list.
    fn tick(&self) {
        let returns = self.native.borrow().take_async_returns();
        let evaluating = self.host.has_pending_calculation();
        let inputs = self.native.borrow().poll_rtd(evaluating).unwrap();
        self.session(|session| {
            for returned in returns {
                let waiting = session.host().pending_async();
                if let Some(token) = waiting.into_iter().find(|token| token.request == returned.request) {
                    session.complete_async(&token, returned.value.unwrap());
                }
            }
            for input in inputs {
                session.update_rtd(input.topic, input.lease, input.sequence, input.value);
            }
        });
        crate::office::tend(&self.addins().office.borrow(), &self.host);
        self.host.advance();
        self.addins().serve(self);
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !done(self) {
            assert!(started.elapsed() < Duration::from_secs(20), "{what}: {:?}", self.list());
            self.tick();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn settle(&self) {
        self.until("nothing left to do", |program| {
            !program.addins().desk.waits() && !program.host.has_pending_calculation()
        });
    }

    fn ask(&self, command: AddinCommand, level: MacroSecurity) -> Result<(), String> {
        self.addins().desk.ask(command, MacroPolicy::stored(level))?;
        self.settle();
        Ok(())
    }

    fn browse(&self, path: &Path, level: MacroSecurity) {
        *self.chosen.borrow_mut() = Some(path.to_owned());
        self.ask(AddinCommand::Browse, level).unwrap();
    }

    fn session<T>(&self, call: impl FnOnce(&mut HostSession) -> T) -> T {
        self.host.with_session(calc_skin::SelectionCause::Open, call)
    }

    fn enter(&self, row: u32, text: &str) {
        self.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), row, 1).unwrap();
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
        });
    }

    fn shown(&self, row: u32) -> String {
        self.shown_at(row, 1)
    }

    fn shown_at(&self, row: u32, column: u32) -> String {
        self.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), row, column).unwrap();
            let page = calc_host::project(session.host(), &ProjectionRequest { cells: vec![at] }).unwrap();
            match page.cells()[0].value() {
                ProjectedValue::Calculated { value, .. } | ProjectedValue::Literal(value) => value
                    .as_number()
                    .map(|number| number.to_string())
                    .or_else(|| value.as_text().map(|text| text.to_string_lossy()))
                    .unwrap_or_else(|| format!("{value:?}")),
                other => format!("{other:?}"),
            }
        })
    }
}

/// Native-only: writes an add-in and the per-user list. A function that opens a file beside its add-in, as Yahoo
/// Finance's does with its database, reads `ThisWorkbook.Path`; and the add-in is back at the next start.
#[test]
fn a_vba_add_in_loads_from_the_window_and_comes_back_with_the_next_start() {
    let folder = folder("vba");
    let file = folder.join("Beside.xlam");
    std::fs::write(&file, xlam(BESIDE)).unwrap();
    let there = format!("{}|Beside.xlam", calc_host_vba::excel_path(&folder));
    let settings = folder.join("settings");

    let program = Program::start(&settings, MacroSecurity::Off);
    program.enter(1, "=Beside()");
    program.browse(&file, MacroSecurity::Off);
    let loaded = program.only();
    assert_eq!((loaded.state, loaded.kind, loaded.label.as_str()), (AddinState::Loaded, AddinKind::Vba, "Beside"));
    assert!(loaded.notes.iter().any(|note| note.contains("guarded")), "{loaded:?}");
    assert_eq!(program.shown(1), there);
    // The same file again is one add-in still.
    program.browse(&file, MacroSecurity::Off);
    assert_eq!(program.list().notice.as_deref(), Some("Beside is already loaded."));
    assert_eq!(program.only().state, AddinState::Loaded);
    drop(program);

    let program = Program::start(&settings, MacroSecurity::Off);
    program.settle();
    program.enter(1, "=Beside()");
    program.settle();
    assert_eq!(program.shown(1), there);
    let id = program.only().id;
    program.ask(AddinCommand::Unload { id }, MacroSecurity::Off).unwrap();
    assert_eq!(program.only().state, AddinState::NotLoaded);
    assert!(program.shown(1).contains("Name"), "{}", program.shown(1));
    drop(program);

    // Unloaded, it stays on the list and stays unloaded, until the person removes it.
    let program = Program::start(&settings, MacroSecurity::Off);
    program.settle();
    let kept = program.only();
    assert_eq!(kept.state, AddinState::NotLoaded);
    program.ask(AddinCommand::Remove { id: kept.id }, MacroSecurity::Off).unwrap();
    drop(program);
    assert!(Program::start(&settings, MacroSecurity::Off).list().addins.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: writes files. A file from the internet waits for the person, and an add-in that took the program
/// down is not loaded by itself again.
#[test]
fn a_marked_file_and_one_that_ended_the_program_wait_for_the_person() {
    let folder = folder("held");
    let file = folder.join("Beside.xlam");
    std::fs::write(&file, xlam(BESIDE)).unwrap();
    let settings = folder.join("settings");
    let program = Program::start(&settings, MacroSecurity::Off);
    std::fs::write(folder.join("Beside.xlam:Zone.Identifier"), "[ZoneTransfer]\nZoneId=3").unwrap();
    program.browse(&file, MacroSecurity::Off);
    let held = program.only();
    assert_eq!(held.state, AddinState::Held);
    assert!(held.approval.unwrap().contains("Mark of the Web"));
    program.ask(AddinCommand::Load { id: held.id.clone(), approved: true }, MacroSecurity::Off).unwrap();
    assert_eq!(program.only().state, AddinState::Loaded);
    drop(program);

    // Approved once, it loads with the next start.
    let program = Program::start(&settings, MacroSecurity::Off);
    program.settle();
    assert_eq!(program.only().state, AddinState::Loaded);
    program.addins().kept.borrow_mut().change(&held.place, |kept| kept.trying = true);
    drop(program);

    let program = Program::start(&settings, MacroSecurity::Off);
    program.settle();
    let failed = program.only();
    assert_eq!(failed.state, AddinState::Failed);
    assert!(failed.error.unwrap().contains("ended while it was loading"));
    program.ask(AddinCommand::Load { id: failed.id, approved: true }, MacroSecurity::Off).unwrap();
    assert_eq!(program.only().state, AddinState::Loaded);

    let other = folder.join("notes.txt");
    std::fs::write(&other, "text").unwrap();
    program.browse(&other, MacroSecurity::Off);
    assert!(program.list().notice.unwrap().contains("not an add-in file"));
    assert_eq!(program.list().addins.len(), 1);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: the list of the program's COM add-ins, which only Unguarded admits. The ones that are gone leave
/// the list, and loading one asks the object model.
#[cfg(windows)]
#[test]
fn com_add_ins_are_listed_only_when_macro_security_admits_them() {
    let folder = folder("com");
    let program = Program::start(&folder, MacroSecurity::Off);
    let refused = |program: &Program| {
        matches!(program.list().way(AddinKind::Com), Some(AddinWay::Refused { reason }) if reason.contains("Unguarded"))
    };
    assert!(refused(&program));
    let entry = |progid: &str, connected| ComEntry {
        progid: progid.into(), name: String::new(), connected, error: None,
    };
    program.addins().list_com(Some(vec![entry("Sample.One", true), entry("Sample.Two", false)]));
    let states = |program: &Program| program.list().addins.iter().map(|addin| addin.state).collect::<Vec<_>>();
    assert_eq!(states(&program), [AddinState::Loaded, AddinState::NotLoaded]);
    program.ask(AddinCommand::Load { id: "com:Sample.Two".into(), approved: false }, MacroSecurity::Unguarded).unwrap();
    program.ask(AddinCommand::Unload { id: "com:Sample.One".into() }, MacroSecurity::Unguarded).unwrap();
    assert_eq!(*program.connected.borrow(), [("Sample.Two".into(), true), ("Sample.One".into(), false)]);
    assert_eq!(states(&program), [AddinState::NotLoaded, AddinState::Loaded]);
    let one = AddinCommand::Remove { id: "com:Sample.One".into() };
    assert!(program.ask(one, MacroSecurity::Unguarded).unwrap_err().contains("registered"));
    program.addins().list_com(None);
    assert!(refused(&program) && program.list().addins.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: the program's list of add-ins. Where there is no COM, a COM add-in is refused at every level, with the reason.
#[cfg(not(windows))]
#[test]
fn com_add_ins_are_refused_where_there_is_no_com() {
    let folder = folder("com");
    for level in [MacroSecurity::Off, MacroSecurity::Unguarded] {
        let program = Program::start(&folder, level);
        assert!(matches!(
            program.list().way(AddinKind::Com),
            Some(AddinWay::Refused { reason }) if reason == "COM add-ins need Windows."
        ));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

/// Builds the add-in of `source`, a C file of the repository, as a Linux shared library.
#[cfg(unix)]
fn build(folder: &Path, source: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let include = root.join("crates/calc-xll-abi/include");
    let library = folder.join(Path::new(source).with_extension("so").file_name().unwrap());
    let built = std::process::Command::new(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC", "-fshort-wchar", "-pthread", "-I"])
        .arg(&include)
        .arg(root.join(source))
        .arg(include.join("xlcall.c"))
        .args(["-lm", "-ldl", "-o"])
        .arg(&library)
        .output()
        .expect("a C compiler (cc) is required");
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    library
}

/// Native-only: builds and loads a shared library. Its live data and its unfinished asynchronous call end before
/// its code goes, and its functions leave the workbook.
#[cfg(unix)]
#[test]
fn a_native_add_in_ends_its_live_data_and_its_calls_when_it_is_unloaded() {
    let folder = folder("native");
    let library = build(&folder, "crates/calc-xll-host/tests/fixtures/live_addin.c");
    let log = folder.join("log.txt");
    // SAFETY: no other test of this program reads or sets this variable, and no add-in thread runs yet.
    unsafe { std::env::set_var("DNA_LIVE_LOG", &log) };
    let lines = || std::fs::read_to_string(&log).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let program = Program::start(&folder, MacroSecurity::Guarded);

    program.browse(&library, MacroSecurity::Guarded);
    let refused = program.only();
    assert_eq!(refused.state, AddinState::Failed);
    assert!(refused.error.unwrap().contains("Unguarded") && lines().is_empty(), "nothing of it ran");
    std::fs::write(folder.join("live_addin.so:Zone.Identifier"), "[ZoneTransfer]\nZoneId=3").unwrap();
    program.ask(AddinCommand::Load { id: refused.id, approved: false }, MacroSecurity::Unguarded).unwrap();
    let held = program.only();
    assert_eq!(held.state, AddinState::Held);
    assert!(held.approval.unwrap().contains("all your rights") && lines().is_empty(), "nothing of it ran");
    program.ask(AddinCommand::Load { id: held.id.clone(), approved: true }, MacroSecurity::Unguarded).unwrap();
    let loaded = program.only();
    assert_eq!(loaded.state, AddinState::Loaded, "{loaded:?}");
    assert_eq!(loaded.features.functions, ["DnaLiveSlow", "DnaLiveTicks"]);

    program.enter(1, "=DnaLiveTicks()");
    program.enter(2, "=DnaLiveSlow(20)");
    program.until("the add-in calculates", |program| program.shown(1) == "7" && program.shown(2) == "20");
    program.browse(&library, MacroSecurity::Unguarded);
    assert_eq!(program.list().notice.as_deref(), Some("live_addin is already loaded."));

    // A cell that reads the server by itself, cleared again, holds nothing. The next ones do: a call that is not
    // done yet, and live data that would go on for ever.
    program.enter(4, "=RTD(\"dna.live\",,\"alone\")");
    program.until("it is connected", |_| lines().iter().filter(|line| *line == "connected").count() == 2);
    program.enter(4, "");
    program.enter(3, "=DnaLiveSlow(400)");
    program.until("the call starts", |_| lines().iter().filter(|line| *line == "called").count() == 2);
    program.ask(AddinCommand::Unload { id: held.id.clone() }, MacroSecurity::Unguarded).unwrap();
    assert_eq!(program.only().state, AddinState::NotLoaded, "{:?}", program.only());
    let ended: Vec<_> = lines().into_iter().filter(|line| line != "called" && line != "returned").collect();
    assert_eq!(ended, [
            "open", "server started", "connected", "server started", "connected", // One server for each ProgID.
            "disconnected", "server ended", "disconnected", "server ended", "remove", "close",
        ]);
    for row in 1..=3 {
        assert!(program.shown(row).contains("Name"), "A{row} is {}", program.shown(row));
    }
    assert_eq!(program.native.borrow().native().outstanding_native_calls(), 0);

    // Loaded again, the same formulas calculate again.
    program.ask(AddinCommand::Load { id: held.id, approved: true }, MacroSecurity::Unguarded).unwrap();
    program.until("it calculates again", |program| program.shown(1) == "7" && program.shown(3) == "400");
    std::fs::remove_dir_all(folder).unwrap();
}

/// The files of the browser's test add-in, a manifest in a folder of its own.
const PROBE: &[u8] = include_bytes!("../../dna-calc-preview/tests/fixtures/office-probe.zip");

/// Native-only: reads an add-in's files and runs its functions in a native engine.
#[test]
fn an_office_add_in_loads_from_its_archive_and_from_its_folder() {
    let folder = folder("office");
    let archive = folder.join("Probe.zip");
    std::fs::write(&archive, PROBE).unwrap();
    let program = Program::start(&folder, MacroSecurity::Guarded);
    program.enter(1, "=Probe.DOUBLE(21)");
    program.browse(&archive, MacroSecurity::Off);
    assert!(program.only().error.unwrap().contains("Guarded"));
    program.ask(AddinCommand::Load { id: program.only().id, approved: false }, MacroSecurity::Guarded).unwrap();
    let loaded = program.only();
    assert_eq!((loaded.state, loaded.kind), (AddinState::Loaded, AddinKind::Office), "{loaded:?}");
    assert_eq!(loaded.features.functions, ["Probe.DOUBLE"]);
    assert_eq!(loaded.features.commands, ["Fill from ribbon", "Show Task Pane"]);
    program.until("it calculates", |program| program.shown(1) == "42");
    program.ask(AddinCommand::Unload { id: loaded.id.clone() }, MacroSecurity::Guarded).unwrap();
    program.until("its functions are gone", |program| program.shown(1).contains("Name"));
    program.ask(AddinCommand::Remove { id: loaded.id }, MacroSecurity::Guarded).unwrap();

    // Named on the command line it is there for this run, and not on the person's list.
    program.addins().load_for_this_run(&archive, MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    program.addins().load_for_this_run(&archive, MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    program.until("it calculates", |program| program.shown(1) == "42");
    let named = program.only();
    assert_eq!((named.state, named.origin), (AddinState::Loaded, AddinOrigin::Startup));
    assert!(!std::fs::read_to_string(folder.join("addins.json")).unwrap().contains("Probe.zip"));
    program.ask(AddinCommand::Unload { id: named.id.clone() }, MacroSecurity::Guarded).unwrap();
    program.ask(AddinCommand::Remove { id: named.id }, MacroSecurity::Guarded).unwrap();

    // The same add-in where its author works on it, with a folder of packages beside it.
    let own = folder.join("own");
    for (name, content) in OfficeAddins::archive(PROBE).unwrap() {
        let file = own.join(name.rsplit_once("office-addin/").map_or(name.as_str(), |(_, name)| name));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
    let packages = own.join("node_modules/some");
    std::fs::create_dir_all(&packages).unwrap();
    for number in 0..1_100 {
        std::fs::write(packages.join(format!("{number}.js")), "").unwrap();
    }
    let manifest = own.join(if own.join("manifest.xml").exists() { "manifest.xml" } else { "manifest.json" });
    program.browse(&manifest, MacroSecurity::Guarded);
    assert_eq!(program.only().state, AddinState::Loaded, "{:?}", program.only());
    program.until("it calculates", |program| program.shown(1) == "42");
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: a native engine runs the add-in's timers and Promises, which the program's tick hands to the workbook.
#[test]
fn functions_of_an_office_add_in_answer_later_and_stream() {
    let folder = folder("office-later");
    let own = folder.join("Later.zip");
    let script = "CustomFunctions.associate('SLOW', async x => { await new Promise(done => setTimeout(done, 5)); return x * 2; });
        CustomFunctions.associate('TICKS', info => { let n = 0; const t = setInterval(() => info.setResult(++n), 3); info.onCanceled = () => clearInterval(t); });";
    let metadata = r#"{"functions":[{"id":"SLOW","name":"SLOW","parameters":[{"name":"x"}],"result":{}},
        {"id":"TICKS","name":"TICKS","parameters":[],"result":{},"options":{"stream":true}}]}"#;
    let files = [("Later.js", script.as_bytes()), ("Later.json", metadata.as_bytes())];
    std::fs::write(&own, calc_doc::new_archive(&files).unwrap()).unwrap();
    let program = Program::start(&folder, MacroSecurity::Guarded);
    program.browse(&own, MacroSecurity::Guarded);
    assert_eq!(program.only().state, AddinState::Loaded, "{:?}", program.only());
    program.enter(1, "=Later.SLOW(4)+1");
    program.enter(2, "=Later.TICKS()");
    program.until("the Promise answers", |program| program.shown(1) == "9");
    program.until("the stream goes on", |program| program.shown(2).parse::<f64>().is_ok_and(|ticks| ticks > 3.0));
    program.enter(2, "");
    let addins = program.addins();
    program.until("the stream has ended", |_| addins.office.borrow().streams.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: builds and loads a shared library. A person runs its commands from the Add-ins window: one edits the
/// workbook, one shows a pane whose event the add-in hears, and a file for Windows says that it is one.
#[cfg(target_os = "linux")]
#[test]
fn a_native_add_ins_commands_edit_the_workbook_and_show_panes() {
    let folder = folder("commands");
    let library = build(&folder, "apps/dna-calc-preview/tests/fixtures/page_xll.c");
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&folder, level);
    let origin = calc_host_vba::FileOrigin::Local;
    program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), origin).unwrap();
    let windows = folder.join("windows.xll");
    std::fs::write(&windows, b"MZ\x90\0").unwrap();
    program.browse(&windows, level);
    let refused = program.only();
    assert!(refused.error.unwrap().contains("must be rebuilt for Linux"));
    program.ask(AddinCommand::Remove { id: refused.id }, level).unwrap();

    program.browse(&library, level);
    let loaded = program.only();
    assert_eq!(loaded.features.commands, ["FillSquares", "OrdersEvent", "ShowOrders", "ShowWeb", "WebEvent"], "{loaded:?}");
    let run = |command: &str| {
        program.addins().desk.ask_run(loaded.id.clone(), command.into(), program.host.workbook()).unwrap();
        program.settle();
        assert_eq!(program.only().error, None, "{command}");
    };
    run("FillSquares");
    program.enter(1, "=G3+H1");
    program.settle();
    assert_eq!(program.shown(1), "107", "9 in G3 and 98 in H1");
    run("ShowOrders");
}

/// Native-only: Excel-DNA add-ins rebuilt for Linux show their panes in the program: a chart in a web page, which
/// follows the cells and changes them, and a form.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build with its samples: EXCELDNA_LINUX_BUILD"]
fn recompiled_excel_dna_add_ins_show_a_chart_and_a_form() {
    use calc_skin::*;
    use serde_json::{Value, json};
    let samples = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("samples");
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&folder("excel-dna"), level);
    let origin = calc_host_vba::FileOrigin::Local;
    program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), origin).unwrap();
    program.host.offer_addins(program.addins().desk.clone());
    let page = program.host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    let heard = || -> Vec<SurfaceMessage> {
        program.macros.tell_events(&program.host, &program.addins().desk);
        program.tick();
        let packets = page.next_packets().unwrap().into_iter();
        packets.filter_map(|packet| match packet.envelope.message {
            Message::Surface(message) => Some(message),
            _ => None,
        }).collect()
    };
    let wait = |what: &str, found: &dyn Fn(&SurfaceMessage) -> bool| {
        let started = Instant::now();
        loop {
            if let Some(message) = heard().into_iter().find(found) {
                return message;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "{what}: {:?}", program.list());
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let says = |text: &str| {
        let text = text.to_owned();
        move |message: &SurfaceMessage| matches!(message, SurfaceMessage::Posted { text: posted, .. }
            if serde_json::from_str::<Value>(posted).unwrap()["form"].as_str().is_some_and(|form| form.contains(&text)))
    };
    let show = |sample: &str, command: &str| {
        let addin = program.list().addins.into_iter().find(|addin| addin.label.contains(sample)).unwrap();
        assert!(addin.features.commands.iter().any(|known| known == command), "{addin:?}");
        program.addins().desk.ask_run(addin.id, command.into(), program.host.workbook()).unwrap();
        let SurfaceMessage::Open(pane) = wait(command, &|message| matches!(message, SurfaceMessage::Open(_))) else { unreachable!() };
        pane
    };
    let post = |pane: &SurfaceRequest, text: Value| {
        let SurfaceRequest { id, incarnation, revision, .. } = *pane;
        let request = WorkbookRequest::SurfaceInput { id, incarnation, revision, input: SurfaceInput::Posted(text.to_string()) };
        let answer = page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(request)), bytes: None });
        assert!(!matches!(answer.envelope.message, Message::Failure(_)), "{answer:?}");
    };
    let amount = |text: &str| {
        program.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), 1, 2).unwrap();
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
        });
    };

    program.enter(1, "Nuts");
    amount("12");
    program.settle();
    // Beside another add-in made with Excel-DNA, loaded later: each has its own events.
    for sample in ["HtmlPaneExample", "OrderPane"] {
        program.browse(&samples.join(format!("{sample}/bin/packed/{sample}.xll")), level);
    }
    let chart = show("HtmlPaneExample", "CHART.PANE");
    post(&chart, json!({ "ready": true }));
    wait("the page", &says("html:"));
    post(&chart, json!({ "number": 1, "event": { "event": "message", "text": "\"start\"" } }));
    wait("its first bar", &says("\"label\":\"Nuts\",\"value\":12"));
    amount("30");
    wait("the bar that follows its cell", &says("\"value\":30"));
    post(&chart, json!({ "number": 2, "event": { "event": "message", "text": "\"0 45\"" } }));
    wait("the bar after a drag", &says("\"value\":45"));
    program.enter(2, "=B1*2");
    program.settle();
    assert_eq!(program.shown(2), "90");

    // It goes on following them after its own change, and beside another Excel-DNA add-in's pane.
    amount("31");
    wait("the bar after both changed the cell", &says("\"value\":31"));

    let orders = show("OrderPane", "ORDER.PANE");
    post(&orders, json!({ "ready": true }));
    wait("the form", &says("Save order"));
    amount("32");
    wait("the bar beside the form", &says("\"value\":32"));
}

/// Native-only: a Python file beside a copy of xlOil's .xll, in the program: functions that keep changing, a command
/// that writes a sheet and hands over work from another thread, an event of the sheet, and unloading and loading again.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the xlOil_Python Linux build: XLOIL_LINUX_BUILD"]
fn a_python_add_in_follows_the_sheet_and_writes_it() {
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit");
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&folder("python"), level);
    let origin = calc_host_vba::FileOrigin::Local;
    program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), origin).unwrap();
    program.host.offer_addins(program.addins().desk.clone());
    let until = |row: u32, column: u32, wanted: &str| {
        let started = Instant::now();
        loop {
            program.macros.tell_events(&program.host, &program.addins().desk);
            let changed = run_queued(&program.native.borrow(), &program.macros, &program.host);
            if changed {
                program.addins().registered_again(&program).unwrap();
            }
            program.tick();
            let shown = program.shown_at(row, column);
            if shown == wanted {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "{row},{column}: {shown}, not {wanted}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };

    // Its own copy of the folder, because the test changes a file of it.
    let mine = folder("python-kit");
    for name in ["LiveFunctions.py", "LiveFunctions.xll", "MyFunctions.py", "MyFunctions.xll"] {
        std::fs::copy(kit.join(name), mine.join(name)).unwrap();
    }
    std::os::unix::fs::symlink(kit.join("lib"), mine.join("lib")).unwrap();
    program.browse(&mine.join("LiveFunctions.xll"), level);
    program.enter(1, "=TWICE_LATER(21)");
    program.enter(2, "=COUNT_TO(4)");
    program.enter(3, "=SHARED_CLOCK(\"clock\")");
    program.enter(4, "=SHARED_CLOCK(\"clock\")&\"!\"");
    until(1, 1, "42");
    until(2, 1, "4");
    until(3, 1, "clock 3");
    until(4, 1, "clock 3!");

    let addin = program.only();
    assert_eq!(addin.features.commands.iter().filter(|name| !name.starts_with('_')).collect::<Vec<_>>(), ["FillSheet"]);
    program.addins().desk.ask_run(addin.id, "FillSheet".into(), program.host.workbook()).unwrap();
    // The sheet is a new one before the first.
    until(4, 2, "6.5");
    until(6, 1, "from another thread");
    let price = |column: u32, text: &str| {
        program.session(|session| {
            let at = CellKey::new(session.host().sheets()[0].id(), 2, column).unwrap();
            assert!(session.dispatch(SkinIntent::EnterCell { at, text: text.into() }).accepted());
        });
    };
    price(2, "3");
    until(2, 3, "changed");
    until(4, 2, "7");

    // A second Python add-in shares Python with the first, and the first goes on when it is unloaded.
    program.browse(&mine.join("MyFunctions.xll"), level);
    program.enter(8, "=GREET(\"DNA\")");
    until(8, 1, "Hello, DNA!");
    let second = program.list().addins.into_iter().find(|addin| addin.label == "MyFunctions").unwrap();
    program.ask(AddinCommand::Unload { id: second.id.clone() }, level).unwrap();
    let state = |id: &str| program.list().addins.into_iter().find(|addin| addin.id == id).unwrap();
    assert_eq!(state(&second.id).state, AddinState::NotLoaded, "{:?}", state(&second.id));
    price(3, "before");
    price(2, "4");
    until(2, 3, "changed");
    program.ask(AddinCommand::Load { id: second.id, approved: false }, level).unwrap();
    program.enter(9, "=GREET(\"again\")");
    until(9, 1, "Hello, again!");

    // A file that is saved is loaded again: its new functions are there.
    let source = std::fs::read_to_string(mine.join("LiveFunctions.py")).unwrap();
    std::fs::write(mine.join("LiveFunctions.py"), source + "\n@xlo.func\ndef ADDED():\n    return 'new'\n").unwrap();
    program.enter(10, "=ADDED()");
    until(10, 1, "new");
}

/// The help page's table of which add-ins load in this program is what the program offers.
#[test]
fn the_help_page_says_which_addins_load_here() {
    let place = if cfg!(windows) { "Windows app" } else { "Linux app" };
    let guide = include_str!("../../../docs/user/add-ins.md");
    for route in routes(cfg!(windows)) {
        let loads = !matches!(route.way, AddinWay::Refused { .. });
        let says = calc_skin_host::guide_says_it_loads(guide, route.kind, place);
        assert_eq!(says, Some(loads), "docs/user/add-ins.md, column {place}, {:?}", route.kind);
    }
}
