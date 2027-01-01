//! The Add-ins window's program side with real add-ins: VBA packages, and on Linux an XLL built from C.
use super::*;
use calc_addin_host::Document;
use calc_doc::{SaveFormat, SavePolicy, SourceModule, SourceModuleKind, SpreadsheetFormat};
use calc_host::value::CellKey;
use calc_host::{HostSession, MemorySource, ProjectedValue, ProjectionRequest, SkinIntent};
use calc_skin_host::SkinHost;
use std::sync::Arc;

fn xlam(module: &str) -> Vec<u8> {
    xlam_with_ribbon(module, None)
}

fn xlam_with_ribbon(module: &str, ribbon: Option<&str>) -> Vec<u8> {
    xlam_with(module, "", ribbon)
}

/// `book`: the code of its ThisWorkbook.
fn xlam_with(module: &str, book: &str, ribbon: Option<&str>) -> Vec<u8> {
    let modules = [
        SourceModule { name: "Module1", kind: SourceModuleKind::Standard, source: module },
        SourceModule { name: "ThisWorkbook", kind: SourceModuleKind::Workbook, source: book },
    ];
    let ribbon = calc_doc::SourceRibbon { office_2007: None, office_2010: ribbon.map(str::as_bytes), saved_toolbar: None };
    let book = calc_doc::source_vba_package_with_ribbon(&modules, ribbon).unwrap();
    let source = calc_doc::open(Arc::new(MemorySource::new(book)), &Default::default()).unwrap();
    let policy = SavePolicy { format: SaveFormat::Spreadsheet(SpreadsheetFormat::Xlam), ..Default::default() };
    let mut bytes = Vec::new();
    calc_doc::write(calc_doc::prepare_save(&source.snapshot(), &policy).unwrap(), &mut bytes).unwrap();
    bytes
}

const BESIDE: &str =
    "Public Function Beside() As String\n Beside = ThisWorkbook.Path & \"|\" & ThisWorkbook.Name\nEnd Function\n";

/// An empty folder of its own for each call: the tests run at the same time, and two may choose the same name.
fn folder(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("dnacalc-addins-{name}-{}-{number}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::canonicalize(folder).unwrap()
}

/// The program as its window runs it, without the window: one workbook, the file the person chooses next, and the
/// COM add-ins it was asked to connect or that got a press.
struct Program {
    #[cfg(windows)]
    _shell: calc_platform_desktop::Shell,
    native: Rc<RefCell<AddinHost>>,
    host: SkinHost,
    chosen: RefCell<Option<PathBuf>>,
    connected: RefCell<Vec<(String, bool)>>,
    policy: Cell<MacroPolicy>,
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
    fn macro_policy(&self) -> MacroPolicy {
        self.policy.get()
    }
    fn connect_com(&self, progid: &str, connect: bool) -> Result<(), String> {
        self.connected.borrow_mut().push((progid.into(), connect));
        Ok(())
    }
    fn press_com(&self, progid: &str, press: &RibbonPress) -> Result<(), String> {
        self.connected.borrow_mut().push((format!("{progid} {}", press.control), true));
        Ok(())
    }
    fn run_command(&self, addin: &str, command: &str, workbook: WorkbookId) -> Result<(), String> {
        run_on(&self.native, &self.macros, &self.host, addin, command, workbook)
    }
    #[cfg(not(windows))]
    fn unload(&self, path: &Path) -> Result<(), String> {
        unload_on(&self.native, &self.macros, &self.host, path)
    }
    fn forget(&self, addin: &str) {
        self.macros.forget(addin);
    }
}

impl Program {
    fn start(folder: &Path, level: MacroSecurity) -> Self {
        Self::start_with(folder, MacroPolicy::stored(level))
    }

    fn start_with(folder: &Path, policy: MacroPolicy) -> Self {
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
        let addins = Addins::new(runtime, &native, VbaAddins::default(), folder, true, policy);
        host.set_rtd_connector(crate::office::beside(&addins.office.borrow(), native_data));
        let (native, macros) = (Rc::new(RefCell::new(native)), AddinMacros::default());
        #[cfg(not(windows))]
        {
            let native = Rc::downgrade(&native);
            macros.runs_at_once(Rc::new(move |_, command, workbook| run_now(&native.upgrade().unwrap(), command, workbook)));
        }
        Self {
            #[cfg(windows)]
            _shell: shell,
            native,
            host,
            chosen: RefCell::default(),
            connected: RefCell::default(),
            policy: Cell::new(policy),
            macros,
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
        self.policy.set(MacroPolicy::stored(level));
        self.addins().desk.ask(command, self.policy.get())?;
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
    let shown = if cfg!(windows) { calc_host_vba::excel_path(&folder) } else { folder.to_string_lossy().into_owned() };
    let there = format!("{shown}|Beside.xlam");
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

/// Native-only: writes an add-in and the per-user list. The code of a VBA add-in finds the computer's own paths until the
/// person turns Windows compatibility on for it, and the list keeps that choice.
#[cfg(not(windows))]
#[test]
fn a_vba_add_in_finds_windows_paths_with_windows_compatibility() {
    let folder = folder("vba-windows");
    let file = folder.join("Beside.xlam");
    std::fs::write(&file, xlam(BESIDE)).unwrap();
    let own = folder.to_string_lossy().into_owned();
    let windows = format!("Z:{}|Beside.xlam", own.replace('/', "\\"));
    let settings = folder.join("settings");
    let level = MacroSecurity::Unguarded;

    let program = Program::start(&settings, level);
    program.enter(1, "=Beside()");
    program.browse(&file, level);
    let loaded = program.only();
    assert_eq!((loaded.state, loaded.windows_compatibility), (AddinState::Loaded, Some(false)));
    assert_eq!(program.shown(1), format!("{own}|Beside.xlam"));
    program.ask(AddinCommand::Unload { id: loaded.id.clone() }, level).unwrap();
    program.ask(AddinCommand::WindowsCompatibility { id: loaded.id.clone(), on: true }, level).unwrap();
    program.ask(AddinCommand::Load { id: loaded.id, approved: false }, level).unwrap();
    program.settle();
    assert_eq!((program.only().state, program.only().windows_compatibility), (AddinState::Loaded, Some(true)));
    assert_eq!(program.shown(1), windows);
    drop(program);

    let program = Program::start(&settings, level);
    program.settle();
    program.enter(1, "=Beside()");
    program.settle();
    assert_eq!((program.shown(1), program.only().windows_compatibility), (windows, Some(true)));
    drop(program);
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
    assert!(held.approval.unwrap().contains("coming from the internet"));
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

/// Native-only: writes add-ins and the per-user list. Each add-in has the level its person chose for it (dc-15dk), and the
/// default holds for the others.
#[test]
fn an_add_in_keeps_the_macro_security_its_person_chose() {
    use MacroSecurity::{Guarded, Off, Unguarded};
    let folder = folder("security");
    let files = ["One.xlam", "Two.xlam"].map(|name| folder.join(name));
    for (file, code) in files.iter().zip([BESIDE.to_owned(), BESIDE.replace("Beside", "Below")]) {
        std::fs::write(file, xlam(&code)).unwrap();
    }
    let settings = folder.join("settings");
    let addin = |program: &Program, at: usize| program.list().addins.into_iter().nth(at).unwrap();
    let guarded = |addin: &AddinSummary| addin.notes.iter().any(|note| note.contains("guarded"));
    let set = |program: &Program, at: usize, level, default| {
        program.ask(AddinCommand::MacroSecurity { id: addin(program, at).id, level }, default)
    };
    let load = |program: &Program, at: usize, approved, default| {
        program.ask(AddinCommand::Load { id: addin(program, at).id, approved }, default).unwrap();
        addin(program, at)
    };

    let program = Program::start(&settings, Off);
    program.browse(&files[0], Off);
    program.browse(&files[1], Off);
    let one = addin(&program, 0);
    assert_eq!(one.security, Some(AddinSecurity { own: None, levels: vec![Off, Guarded, Unguarded], default: None }));
    assert!(guarded(&one) && guarded(&addin(&program, 1)), "{:?}", program.list());
    assert!(set(&program, 0, Some(Unguarded), Off).unwrap_err().contains("already loaded"));
    for at in [0, 1] {
        program.ask(AddinCommand::Unload { id: addin(&program, at).id }, Off).unwrap();
    }
    set(&program, 0, Some(Unguarded), Off).unwrap();
    set(&program, 1, Some(Off), Off).unwrap();
    assert!(!guarded(&load(&program, 0, false, Off)));
    let refused = load(&program, 1, false, Unguarded);
    assert_eq!(refused.state, AddinState::Failed);
    assert!(refused.error.unwrap().contains("Macro security is Off for Two"));
    drop(program);

    // The next start has the choices, and the default doesn't touch them.
    let program = Program::start(&settings, Guarded);
    program.settle();
    let states: Vec<_> = program.list().addins.into_iter().map(|addin| (addin.state, addin.security.unwrap().own)).collect();
    assert_eq!(states, [(AddinState::Loaded, Some(Unguarded)), (AddinState::NotLoaded, Some(Off))]);
    assert!(!guarded(&addin(&program, 0)));
    drop(program);

    // Another file in its place: the person is asked again, and until then nothing of it runs.
    std::fs::write(&files[0], xlam("Public Function Other() As Long\n Other = 1\nEnd Function\n")).unwrap();
    let program = Program::start(&settings, Off);
    program.settle();
    let held = addin(&program, 0);
    assert_eq!((held.state, held.security.unwrap().own), (AddinState::Held, None));
    assert!(held.approval.unwrap().contains("has changed since you chose Unguarded"));
    let approved = load(&program, 0, true, Off);
    assert_eq!((approved.state, approved.security.clone().unwrap().own), (AddinState::Loaded, Some(Guarded)));
    assert!(guarded(&approved));
    drop(program);

    // A level that the program was started with holds for all of them, and nobody chooses beside it.
    let policy = MacroPolicy::resolve(Off, false, None, Some(Guarded));
    let program = Program::start_with(&settings, policy);
    program.settle();
    assert!(program.list().addins.iter().all(|addin| addin.security.is_none()));
    assert!(guarded(&addin(&program, 0)));
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: the list of the program's COM add-ins, which only Windows fills. Each is a program with all rights, so without Unguarded as the
/// default each waits for its person. The ones that are gone leave the list, and loading one asks the object model.
#[test]
fn com_add_ins_load_when_their_person_admits_them() {
    let folder = folder("com");
    let program = Program::start(&folder, MacroSecurity::Off);
    let (off, unguarded) = (MacroPolicy::stored(MacroSecurity::Off), MacroPolicy::stored(MacroSecurity::Unguarded));
    let refused = |program: &Program| {
        matches!(program.list().way(AddinKind::Com), Some(AddinWay::Refused { reason }) if reason.contains("all your rights"))
    };
    assert!(!refused(&program));
    let entry = |progid: &str, connected| ComEntry {
        progid: progid.into(), name: String::new(), connected, error: None,
    };
    program.addins().list_com(Some(vec![entry("Sample.One", true), entry("Sample.Two", false)]), unguarded);
    let states = |program: &Program| program.list().addins.iter().map(|addin| addin.state).collect::<Vec<_>>();
    assert_eq!(states(&program), [AddinState::Loaded, AddinState::NotLoaded]);
    program.ask(AddinCommand::Load { id: "com:Sample.Two".into(), approved: false }, MacroSecurity::Unguarded).unwrap();
    program.ask(AddinCommand::Unload { id: "com:Sample.One".into() }, MacroSecurity::Unguarded).unwrap();
    assert_eq!(*program.connected.borrow(), [("Sample.Two".into(), true), ("Sample.One".into(), false)]);
    assert_eq!(states(&program), [AddinState::NotLoaded, AddinState::Loaded]);
    let one = AddinCommand::Remove { id: "com:Sample.One".into() };
    assert!(program.ask(one, MacroSecurity::Unguarded).unwrap_err().contains("registered"));
    assert_eq!(program.addins().com_admission(off), ComAdmission::Chosen { others: false, except: vec![] });

    // With another default the person approves each, which is kept for it.
    program.ask(AddinCommand::Unload { id: "com:Sample.Two".into() }, MacroSecurity::Off).unwrap();
    program.ask(AddinCommand::Load { id: "com:Sample.Two".into(), approved: false }, MacroSecurity::Off).unwrap();
    assert_eq!(states(&program), [AddinState::NotLoaded, AddinState::Held]);
    program.addins().list_com(Some(vec![entry("Sample.One", false), entry("Sample.Two", false)]), off);
    assert_eq!(states(&program), [AddinState::NotLoaded, AddinState::Held]);
    program.ask(AddinCommand::Load { id: "com:Sample.Two".into(), approved: true }, MacroSecurity::Off).unwrap();
    let chosen = ComAdmission::Chosen { others: false, except: vec!["Sample.Two".into()] };
    assert_eq!((states(&program)[1], program.addins().com_admission(off)), (AddinState::Loaded, chosen));

    // The person can also choose the level of a registered add-in, which has no file to read.
    program.ask(AddinCommand::MacroSecurity { id: "com:Sample.One".into(), level: Some(MacroSecurity::Off) }, MacroSecurity::Unguarded).unwrap();
    program.ask(AddinCommand::Load { id: "com:Sample.One".into(), approved: false }, MacroSecurity::Unguarded).unwrap();
    assert_eq!(states(&program)[0], AddinState::Failed);
    assert_eq!(program.addins().com_admission(unguarded), ComAdmission::Chosen { others: true, except: vec!["Sample.One".into()] });

    program.addins().list_com(None, off);
    assert_eq!(refused(&program), cfg!(windows));
    assert!(program.list().addins.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

/// Native-only: where there is no COM, a COM add-in is a file that the person chooses. Without Windows compatibility it is refused,
/// with the reason, and so is a library that is none.
#[cfg(target_os = "linux")]
#[test]
fn a_com_add_in_is_a_file_off_windows() {
    let (folder, level) = (folder("com-file"), MacroSecurity::Unguarded);
    let program = Program::start(&folder, level);
    assert_eq!(program.list().way(AddinKind::Com), Some(&AddinWay::Browse));
    let library = folder.join("AddIn.dll");
    std::fs::write(&library, b"MZ and nothing else").unwrap();
    program.browse(&library, level);
    let refused = program.only();
    assert_eq!((refused.kind, refused.state, refused.windows_compatibility), (AddinKind::Com, AddinState::Failed, Some(false)));
    let error = refused.error.unwrap();
    assert!(error.contains("Windows compatibility"), "{error}");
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
    assert_eq!((refused.state, refused.security.unwrap().levels), (AddinState::Held, vec![MacroSecurity::Off, MacroSecurity::Unguarded]));
    assert!(refused.approval.unwrap().contains("all your rights") && lines().is_empty(), "nothing of it ran");
    std::fs::write(folder.join("live_addin.so:Zone.Identifier"), "[ZoneTransfer]\nZoneId=3").unwrap();
    program.ask(AddinCommand::Load { id: refused.id, approved: false }, MacroSecurity::Unguarded).unwrap();
    let held = program.only();
    assert_eq!(held.state, AddinState::Held);
    assert!(held.approval.unwrap().contains("all your rights") && lines().is_empty(), "nothing of it ran");
    program.ask(AddinCommand::Load { id: held.id.clone(), approved: true }, MacroSecurity::Unguarded).unwrap();
    let loaded = program.only();
    assert_eq!(loaded.state, AddinState::Loaded, "{loaded:?}");
    assert_eq!(loaded.security.unwrap().own, Some(MacroSecurity::Unguarded), "the person's yes is for this add-in");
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

    // Loaded again, the same formulas calculate again. The person's yes still holds, whatever the default is.
    program.ask(AddinCommand::Load { id: held.id, approved: false }, MacroSecurity::Off).unwrap();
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
    // It runs guarded, so choosing it is enough at any default.
    program.browse(&archive, MacroSecurity::Off);
    let loaded = program.only();
    assert_eq!((loaded.state, loaded.kind), (AddinState::Loaded, AddinKind::Office), "{loaded:?}");
    assert_eq!(loaded.features.functions, ["Probe.DOUBLE"]);
    assert_eq!(loaded.features.commands, ["Fill from ribbon", "Show Task Pane"]);
    program.until("it calculates", |program| program.shown(1) == "42");
    program.ask(AddinCommand::Unload { id: loaded.id.clone() }, MacroSecurity::Guarded).unwrap();
    program.until("its functions are gone", |program| program.shown(1).contains("Name"));
    program.ask(AddinCommand::Remove { id: loaded.id }, MacroSecurity::Guarded).unwrap();

    // Named on the command line it is there for this run, and not on the person's list.
    program.addins().load_for_this_run(&archive, false, MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
    program.addins().load_for_this_run(&archive, false, MacroPolicy::stored(MacroSecurity::Guarded)).unwrap();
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
    assert!(refused.error.unwrap().contains("built again for Linux"));
    program.ask(AddinCommand::Remove { id: refused.id }, level).unwrap();

    program.browse(&library, level);
    let loaded = program.only();
    assert_eq!(loaded.features.commands, ["DockOrders", "FillSquares", "OrdersEvent", "ShowOrders", "ShowWeb", "WebEvent"], "{loaded:?}");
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

/// A page that shows the ribbons of the program's add-ins.
#[cfg(unix)]
struct RibbonPage<'a> {
    program: &'a Program,
    page: calc_skin_host::Connection,
    shown: RefCell<BTreeMap<calc_skin::SurfaceId, (u64, u64, Vec<calc_skin::ContributedControl>)>>,
    /// How many task panes were opened, those that aren't shown included.
    pages: std::cell::Cell<usize>,
    /// Those that are open, with their titles.
    panes: RefCell<BTreeMap<calc_skin::SurfaceId, (u64, u64, String)>>,
    /// What the add-ins gave the panes since the test last looked.
    posted: RefCell<Vec<String>>,
}

#[cfg(unix)]
impl<'a> RibbonPage<'a> {
    fn open(program: &'a Program) -> Self {
        use calc_skin::*;
        let origin = calc_host_vba::FileOrigin::Local;
        program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(MacroSecurity::Unguarded), origin).unwrap();
        program.host.offer_addins(program.addins().desk.clone());
        let page = program.host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
        page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
        Self { program, page, shown: RefCell::default(), pages: std::cell::Cell::new(0), panes: RefCell::default(), posted: RefCell::default() }
    }

    /// Let the program go on for a turn of the window's timer.
    fn tick(&self) {
        use calc_skin::*;
        run_queued(&self.program.native.borrow(), &self.program.macros, &self.program.host);
        self.program.macros.tell_events(&self.program.host, &self.program.addins().desk);
        // As the program does between its other work.
        if let Some(ran) = self.program.host.runtime().run_due_scheduled_macro(true) {
            ran.unwrap();
        }
        self.program.tick();
        for packet in self.page.next_packets().unwrap() {
            let mut shown = self.shown.borrow_mut();
            match packet.envelope.message {
                Message::Surface(SurfaceMessage::Open(SurfaceRequest { id, incarnation, revision, body: SurfaceBody::Contribution(own), .. })) => {
                    shown.insert(id, (incarnation, revision, own.controls));
                }
                Message::Surface(SurfaceMessage::Open(SurfaceRequest { id, incarnation, revision, body: SurfaceBody::Pane(pane), .. })) => {
                    self.pages.set(self.pages.get() + 1);
                    self.panes.borrow_mut().insert(id, (incarnation, revision, pane.title));
                }
                Message::Surface(SurfaceMessage::Update { id, incarnation, revision, patch: SurfacePatch::Contribution(own) }) => {
                    shown.insert(id, (incarnation, revision, own.controls));
                }
                Message::Surface(SurfaceMessage::Cancel { id, .. }) => {
                    shown.remove(&id);
                    self.panes.borrow_mut().remove(&id);
                }
                Message::Surface(SurfaceMessage::Posted { text, .. }) => self.posted.borrow_mut().push(text),
                _ => {}
            }
        }
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let started = Instant::now();
        while !done(self) {
            assert!(started.elapsed() < Duration::from_secs(20), "{what}: {:#?} {:?}", self.shown.borrow(), self.program.list());
            self.tick();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The control named `label`, and what a page says when the person uses it.
    fn find(&self, label: &str) -> Option<(calc_skin::ContributedControl, calc_skin::SurfaceId, u64, u64)> {
        fn within<'a>(controls: &'a [calc_skin::ContributedControl], label: &str) -> Option<&'a calc_skin::ContributedControl> {
            controls.iter().find_map(|control| {
                let own = matches!(control.props.get("label"), Some(calc_skin::SurfaceValue::Text(text)) if text == label);
                if own { Some(control) } else { within(&control.children, label) }
            })
        }
        let shown = self.shown.borrow();
        shown.iter().find_map(|(id, (incarnation, revision, controls))| Some((within(controls, label)?.clone(), *id, *incarnation, *revision)))
    }

    fn text(&self, label: &str, name: &str) -> Option<String> {
        match self.find(label)?.0.props.get(name)? {
            calc_skin::SurfaceValue::Text(text) => Some(text.clone()),
            other => Some(format!("{other:?}")),
        }
    }

    fn press(&self, label: &str, how: calc_skin::Invocation) {
        use calc_skin::*;
        let (control, id, incarnation, revision) = self.find(label).unwrap_or_else(|| panic!("no {label}: {:#?}", self.shown.borrow()));
        let input = SurfaceInput::Invoke { action: control.action.unwrap(), how };
        let request = WorkbookRequest::SurfaceInput { id, incarnation, revision, input };
        let answer = self.page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(request)), bytes: None });
        assert!(!matches!(answer.envelope.message, Message::Failure(_)), "{answer:?}");
        self.program.settle();
        self.tick();
        assert!(self.program.list().addins.iter().all(|addin| addin.error.is_none()), "{label}: {:?}", self.program.list());
    }
}

/// Native-only: an add-in in C has a tab on the ribbon and a menu on the Add-ins tab. What the person does there reaches its
/// commands, which change the workbook and the ribbon.
#[cfg(unix)]
#[test]
fn a_recompiled_xll_has_buttons_on_the_ribbon() {
    use calc_skin::Invocation;
    let folder = folder("ribbon");
    let library = build(&folder, "crates/calc-xll-host/tests/fixtures/ribbon_addin.c");
    let program = Program::start(&folder, MacroSecurity::Unguarded);
    let page = RibbonPage::open(&program);
    program.browse(&library, MacroSecurity::Unguarded);
    page.tick();
    let said = || {
        let shown = program.shown(1);
        serde_json::from_str::<serde_json::Value>(&shown).unwrap_or_else(|why| panic!("{why}: {shown}"))
    };
    page.press("Go", Invocation::Click);
    assert_eq!(said(), serde_json::json!({ "id": "go", "tag": "t1", "action": "OnGo", "event": "click" }));
    assert!(page.find("Go").is_none() && page.find("Go again").is_some());
    page.press("Follow", Invocation::Toggle(true));
    assert_eq!(said()["value"], true);
    assert_eq!(page.text("Follow", "pressed").as_deref(), Some("Boolean(true)"));
    page.press("Day", Invocation::Select("tue".into()));
    assert_eq!((&said()["value"], &said()["index"]), (&"tue".into(), &1.into()));
    assert_eq!(page.text("Day", "text").as_deref(), Some("Tuesday"));
    page.press("Say it", Invocation::Click);
    assert_eq!(program.shown(1), "from the menu");

    // On Windows an XLL can bring a COM add-in, whose ribbon stands beside its own.
    let xml = br#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui"><ribbon><tabs><tab id="t" label="From COM">
        <group id="g" label="Work"><button id="mine" label="Ask COM" onAction="Go"/></group></tab></tabs></ribbon>
        <contextMenus><contextMenu idMso="ContextMenuCell"><button id="entry" label="Cell entry" onAction="Go"/></contextMenu></contextMenus></customUI>"#;
    let of_com = |file: &Path| crate::addins::XllComRibbon {
        file: file.into(),
        progid: "Own.Ribbon".into(),
        ribbon: calc_doc::RibbonDocument::parse(&calc_doc::XmlPart::from_bytes("ribbon", xml.to_vec())).unwrap(),
        wrong: Vec::new(),
    };
    program.addins.as_ref().unwrap().set_xll_com_ribbons(vec![of_com(&library)]);
    page.tick();
    assert!(page.find("Go again").is_some() && page.find("Ask COM").is_some() && page.find("Cell entry").is_some());
    page.press("Go again", Invocation::Click);
    page.tick();
    assert!(page.find("Cell entry").is_some(), "a press of the XLL's own button keeps the others");
    page.press("Cell entry", Invocation::Click);
    assert_eq!(program.connected.take(), [("Own.Ribbon entry".to_owned(), true)]);
    program.addins.as_ref().unwrap().set_xll_com_ribbons(Vec::new());
    page.tick();
    assert!(page.find("Ask COM").is_none());

    program.ask(AddinCommand::Unload { id: program.only().id }, MacroSecurity::Unguarded).unwrap();
    page.tick();
    assert!(page.shown.borrow().is_empty(), "{:?}", page.shown);
}

/// Native-only: an add-in in C has a toolbar on the Add-ins tab, asks with a dialog box, waits for Escape and asks with
/// message boxes.
#[cfg(unix)]
#[test]
fn a_recompiled_xll_has_a_toolbar_and_a_dialog_box() {
    use calc_host::c_api_macros::{DialogScreen, DialogStep};
    use calc_skin::Invocation;
    use std::cell::Cell;
    let folder = folder("dialog");
    let library = build(&folder, "crates/calc-xll-host/tests/fixtures/dialog_addin.c");
    let program = Program::start(&folder, MacroSecurity::Unguarded);
    let runtime = program.host.runtime();
    // The events of each dialog box, until it closes.
    let person = Rc::new(RefCell::new(Vec::<&str>::new()));
    let events = person.clone();
    let show = Rc::new(move |form: &str, hear: &mut dyn FnMut(&str) -> DialogStep| {
        assert!(form.contains(r#""focus":"item3""#) && form.contains("Saute"), "{form}");
        events.borrow_mut().drain(..).any(|event| hear(event) == DialogStep::Close)
    });
    runtime.set_dialog_box(DialogScreen { show, files: true });
    let cell = |row| match program.shown(row) {
        own if own.contains("Logical(true)") => "TRUE".to_owned(),
        own if own.contains("Logical(false)") => "FALSE".to_owned(),
        own if own.contains("Error(NA)") => "#N/A".to_owned(),
        own => own,
    };
    let page = RibbonPage::open(&program);
    program.browse(&library, MacroSecurity::Unguarded);
    page.tick();
    *person.borrow_mut() = vec![
        r#"{"event":"changed","id":"item3","value":"Cake"}"#, r#"{"event":"changed","id":"item5","value":"1.5"}"#,
        r#"{"event":"pressed","id":"item1"}"#, r#"{"event":"changed","id":"item5","value":"40"}"#, r#"{"event":"changed","id":"item7","value":"b3"}"#,
        r#"{"event":"changed","id":"item11","value":true}"#, r#"{"event":"changed","id":"item17","value":[1]}"#, r#"{"event":"accept"}"#,
    ];
    page.press("Order", Invocation::Click);
    let shown: Vec<_> = [1, 4, 6, 8, 11, 14, 15, 16, 17, 18].map(cell).into();
    assert_eq!(shown, ["1", "Cake", "40", "R3C2", "1", "TRUE", "2", "3", "Broil", "#N/A"]);
    *person.borrow_mut() = vec![r#"{"event":"cancel"}"#];
    page.press("Order", Invocation::Click);
    assert_eq!(cell(1), "FALSE");

    let pumped = Cell::new(0);
    runtime.set_wait_pump(move || pumped.replace(pumped.get() + 1) == 3);
    page.press("Wait for Esc", Invocation::Click);
    assert_eq!(cell(1), "1110");
    let asked = Cell::new(0);
    runtime.set_message_box(Rc::new(move |_, _, buttons| {
        assert_eq!(buttons, 33);
        Some(asked.replace(asked.get() + 1) + 1)
    }));
    page.press("Ask twice", Invocation::Click);
    assert_eq!((cell(1), cell(2)), ("TRUE".to_owned(), "FALSE".to_owned()));

    // A cell's function hears of Escape too: the key is down at first. FALSE forgets it.
    let keys = RefCell::new(vec![(false, false), (false, false), (false, false), (true, true)]);
    let watch = crate::addins::escape_watch(move || keys.borrow_mut().pop().unwrap_or_default(), std::time::Duration::from_secs(60));
    program.native.borrow().native().set_escape_watch(watch);
    program.enter(1, "=EscapeSeen()");
    program.settle();
    assert_eq!(program.shown(1), "1110");

    program.ask(AddinCommand::Unload { id: program.only().id }, MacroSecurity::Unguarded).unwrap();
    page.tick();
    assert!(page.shown.borrow().is_empty(), "{:?}", page.shown);
}

/// A press of Escape from before the function began to ask doesn't stop it. One made while it runs does.
#[test]
fn an_old_escape_stops_no_function() {
    let keys = RefCell::new(vec![(false, false), (false, true), (false, true)]);
    let watch = crate::addins::escape_watch(move || keys.borrow_mut().pop().unwrap_or_default(), std::time::Duration::from_secs(60));
    assert_eq!([watch(false), watch(false), watch(false)], [false, true, false]);
}

/// Native-only: the VBA of an add-in file says what its tab and its entries of the cell menu show, fills a menu each time
/// it opens, and hears what the person does there.
#[cfg(unix)]
#[test]
fn a_vba_add_in_has_its_ribbon_and_its_entries_of_the_cell_menu() {
    use calc_skin::{Invocation, SurfaceValue};
    const MENU: &str = r#"
        Private ui As IRibbonUI, count As Long
        Public Sub Loaded(ribbon As IRibbonUI)
            Set ui = ribbon
        End Sub
        Public Sub LabelOf(control As IRibbonControl, ByRef returned)
            returned = control.Tag & " " & count
        End Sub
        Public Sub Recent(control As IRibbonControl, ByRef returned)
            count = count + 1
            returned = "<menu xmlns=""http://schemas.microsoft.com/office/2009/07/customui"">" & _
                "<button id=""again"" tag=""T"" label=""Again " & count & """ onAction=""Go""/></menu>"
        End Sub
        Public Sub Go(control As IRibbonControl)
            ActiveCell.Value = control.ID & "/" & control.Tag
            ui.InvalidateControl "label"
        End Sub
        Public Sub Follow(control As IRibbonControl, pressed As Boolean)
            ActiveCell.Value = "pressed " & pressed
        End Sub
    "#;
    let xml = r#"<customUI xmlns="http://schemas.microsoft.com/office/2009/07/customui" onLoad="Loaded">
        <ribbon><tabs><tab id="mine" label="Mine"><group id="g" label="Work">
            <button id="label" tag="Run" getLabel="LabelOf" onAction="Go"/>
        </group></tab></tabs></ribbon>
        <contextMenus><contextMenu idMso="ContextMenuCell">
            <button idMso="FormatCellsDialog" visible="false"/>
            <toggleButton id="follow" label="Follow" insertBeforeMso="Cut" onAction="Follow"/>
            <dynamicMenu id="recent" label="Recent" getContent="Recent" invalidateContentOnDrop="true"/>
        </contextMenu></contextMenus></customUI>"#;
    let folder = folder("vba-ribbon");
    let file = folder.join("Menus.xlam");
    std::fs::write(&file, xlam_with_ribbon(MENU, Some(xml))).unwrap();
    let program = Program::start(&folder, MacroSecurity::Unguarded);
    // As the program does: only then do the macros of an add-in reach the person's workbook.
    program.host.follow_active_workbook();
    let page = RibbonPage::open(&program);
    program.browse(&file, MacroSecurity::Unguarded);
    page.until("its entries", |page| page.find("Recent").is_some());
    assert!(page.find("Run 0").is_some(), "the menu is not asked for before it opens: {:#?}", page.shown);
    // The page says that the menu opens.
    page.press("Recent", Invocation::Click);
    page.until("the menu", |page| page.find("Again 1").is_some());

    page.press("Again 1", Invocation::Click);
    assert_eq!(program.shown(1), "again/T");
    page.until("the new label", |page| page.find("Run 1").is_some());
    page.press("Follow", Invocation::Toggle(true));
    assert_eq!(program.shown(1), "pressed True");
    page.until("the mark", |page| page.find("Follow").unwrap().0.props.get("pressed") == Some(&SurfaceValue::Boolean(true)));

    page.press("Recent", Invocation::Click);
    page.until("the menu filled again", |page| page.find("Again 2").is_some());

    program.ask(AddinCommand::Unload { id: program.only().id }, MacroSecurity::Unguarded).unwrap();
    page.until("the unloading", |page| page.shown.borrow().is_empty());
}

/// As add-ins of before the ribbon do (dc-sr88m): a menu in the old menu bar and an entry of the cell menu, made when
/// the add-in opens and taken away when it closes.
#[cfg(unix)]
#[test]
fn a_vba_add_in_puts_its_menu_in_the_old_menu_bar() {
    use calc_skin::Invocation;
    const BOOK: &str = r#"
        Private Sub Workbook_Open()
            Dim menu As CommandBarPopup
            Set menu = Application.CommandBars("Worksheet Menu Bar").Controls.Add(Type:=msoControlPopup, Before:=9, Temporary:=True)
            menu.Caption = "&Old tools"
            With menu.Controls.Add(Type:=msoControlButton)
                .Caption = "&Fill it": .OnAction = "FillIt": .Tag = "old": .FaceId = 59
            End With
            With Application.CommandBars("Cell").Controls.Add(Type:=msoControlButton, Temporary:=True)
                .Caption = "Fill from here": .OnAction = "'" & ThisWorkbook.Name & "'!FillIt": .Tag = "cell"
            End With
        End Sub
        Private Sub Workbook_BeforeClose(Cancel As Boolean)
            On Error Resume Next
            Application.CommandBars("Worksheet Menu Bar").Controls("&Old tools").Delete
            Application.CommandBars.FindControl(Tag:="cell").Delete
        End Sub
    "#;
    const MODULE: &str = "Public Sub FillIt()\n ActiveCell.Value = Application.CommandBars.ActionControl.Tag\nEnd Sub\n";
    let folder = folder("vba-old-menus");
    let file = folder.join("Old.xlam");
    std::fs::write(&file, xlam_with(MODULE, BOOK, None)).unwrap();
    let program = Program::start(&folder, MacroSecurity::Unguarded);
    program.host.follow_active_workbook();
    let page = RibbonPage::open(&program);
    program.browse(&file, MacroSecurity::Unguarded);
    page.until("its entries", |page| page.find("Fill it").is_some() && page.find("Fill from here").is_some());

    page.press("Fill it", Invocation::Click);
    page.until("the first macro", |_| program.shown(1) == "old");
    page.press("Fill from here", Invocation::Click);
    page.until("the second macro", |_| program.shown(1) == "cell");

    program.ask(AddinCommand::Unload { id: program.only().id }, MacroSecurity::Unguarded).unwrap();
    page.until("the unloading", |page| page.shown.borrow().is_empty());
}

/// Native-only: the ribbon class of an Excel-DNA add-in rebuilt for Linux is asked for its labels, states and pictures as
/// Excel asks it, and hears what the person does.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build with its samples: EXCELDNA_LINUX_BUILD"]
fn a_recompiled_excel_dna_add_in_has_its_ribbon() {
    use calc_skin::Invocation;
    let samples = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("samples");
    let program = Program::start(&folder("excel-dna-ribbon"), MacroSecurity::Unguarded);
    let page = RibbonPage::open(&program);
    program.browse(&samples.join("RibbonExample/bin/packed/RibbonExample.xll"), MacroSecurity::Unguarded);
    page.until("its tab", |page| page.find("Sales").is_some());
    // The first is Excel-DNA's own, by which its task panes hear of the person. People are not shown it.
    assert_eq!(program.only().features.commands, ["_EXCELDNA.PANES", "ExampleMacro"]);
    assert!(page.text("Total", "image").unwrap().starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(page.text("Total", "supertip").as_deref(), Some("Writes the region and a number into the active cell."));
    assert_eq!(page.text("Region", "text").as_deref(), Some("North"));

    page.press("Total", Invocation::Click);
    assert_eq!(program.shown(1), "North 1");
    page.until("the new label", |page| page.find("Total (1)").is_some());
    page.press("Region", Invocation::Select("region.2".into()));
    assert_eq!(page.text("Region", "text").as_deref(), Some("West"));
    page.press("Capitals", Invocation::Toggle(true));
    assert_eq!(page.text("Capitals", "pressed").as_deref(), Some("Boolean(true)"));
    page.press("Total (1)", Invocation::Click);
    assert_eq!(program.shown(1), "WEST 2");
    page.press("Note", Invocation::Text("late".into()));
    assert_eq!((program.shown(1).as_str(), page.text("Note", "text").as_deref()), ("NOTE: LATE", Some("late")));
    // A dynamic menu, RunTagMacro, and the entry of an [ExcelCommand] on the Add-ins tab.
    page.press("Press 2", Invocation::Click);
    assert_eq!(program.shown(1), "RECENT 2");
    page.press("Run a macro", Invocation::Click);
    assert!(program.shown(1).starts_with("from a macro at 2"), "{}", program.shown(1));
    program.enter(1, "again");
    page.press("Example macro", Invocation::Click);
    assert!(program.shown(1).starts_with("from a macro at 2"), "{}", program.shown(1));
}

/// Native-only: the buttons of an Office Add-in stand on the ribbon where its manifest puts them, and run its functions.
#[cfg(unix)]
#[test]
fn an_office_add_in_has_its_buttons_on_the_ribbon() {
    let folder = folder("office-ribbon");
    let archive = folder.join("Probe.zip");
    std::fs::write(&archive, PROBE).unwrap();
    let program = Program::start(&folder, MacroSecurity::Unguarded);
    let page = RibbonPage::open(&program);
    program.browse(&archive, MacroSecurity::Unguarded);
    page.until("its buttons", |page| page.find("Fill from ribbon").is_some());
    let tabs: Vec<_> = page.shown.borrow().values().flat_map(|(_, _, tabs)| tabs.clone()).collect();
    assert_eq!(tabs[0].props.get("idMso"), Some(&calc_skin::SurfaceValue::Text("TabHome".into())), "{tabs:?}");
    // The page of the add-in runs the function: this one is asked for with the button's name.
    page.press("Fill from ribbon", calc_skin::Invocation::Click);
    page.until("the page that runs it", |page| page.pages.get() > 0);
    program.ask(AddinCommand::Unload { id: program.only().id }, MacroSecurity::Unguarded).unwrap();
    page.until("the unloading", |page| page.shown.borrow().is_empty());
}

/// Native-only: a Python add-in puts a tab on the ribbon with xlOil's ExcelGUI, and hears what the person does there.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD"]
fn a_python_add_in_has_its_ribbon() {
    use calc_skin::Invocation;
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit");
    let mine = folder("python-ribbon");
    for name in ["Ribbon.py", "Ribbon.xll", "MyFunctions.py", "MyFunctions.xll"] {
        std::fs::copy(kit.join(name), mine.join(name)).unwrap();
    }
    std::os::unix::fs::symlink(kit.join("lib"), mine.join("lib")).unwrap();
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&mine, level);
    let page = RibbonPage::open(&program);
    program.browse(&mine.join("Ribbon.xll"), level);
    page.until("its tab", |page| page.find("Total").is_some());
    assert!(program.only().features.commands.iter().all(|name| name.starts_with('_')), "{:?}", program.only().features);
    assert!(page.text("Total", "image").unwrap().starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(page.text("Region", "text").as_deref(), Some("North"));

    // Another Python add-in, opened later, runs the queue that both share. The ribbon stays with the first.
    program.browse(&mine.join("MyFunctions.xll"), level);
    page.press("Total", Invocation::Click);
    assert_eq!(program.shown(1), "North 1");
    page.until("the new label", |page| page.find("Total (1)").is_some());
    page.press("Region", Invocation::Select("region.2".into()));
    page.press("Capitals", Invocation::Toggle(true));
    page.press("Total (1)", Invocation::Click);
    assert_eq!(program.shown(1), "WEST 2");
    page.press("Note", Invocation::Text("late".into()));
    assert_eq!(program.shown(1), "NOTE: LATE");
    page.press("In a moment", Invocation::Click);
    page.until("the async function", |_| program.shown(1) == "LATER");

    // Its file is saved with another label: the old tab goes and the new one comes.
    let source = std::fs::read_to_string(mine.join("Ribbon.py")).unwrap();
    std::fs::write(mine.join("Ribbon.py"), source.replace("Python sales", "Python again").replace("In a moment", "Soon")).unwrap();
    page.until("the changed file", |page| page.find("Soon").is_some() && page.find("In a moment").is_none());

    let id = program.list().addins.into_iter().find(|addin| addin.label == "Ribbon").unwrap().id;
    program.ask(AddinCommand::Unload { id }, level).unwrap();
    page.until("the unloading", |page| page.shown.borrow().is_empty());
}

/// Native-only: xlOil's own test add-in in C++ has its tab, whose buttons run C++, and shows its pane, which is empty in Excel too.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD"]
fn a_cpp_add_in_with_xloil_has_its_ribbon_and_pane() {
    let built = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD"));
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&folder("cpp-ribbon"), level);
    let page = RibbonPage::open(&program);
    program.browse(&built.join("TestAddin.xll"), level);
    page.until("its tab", |page| page.find("ConBold").is_some());
    page.until("its pane", |page| page.panes.borrow().values().any(|(_, _, title)| title == "xloil"));
    page.press("ConBold", calc_skin::Invocation::Click);
    page.press("Combo Box", calc_skin::Invocation::Text("Item 2".into()));

    program.ask(AddinCommand::Unload { id: program.only().id }, level).unwrap();
    page.until("the unloading", |page| page.shown.borrow().is_empty());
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

/// Native-only: an Excel-DNA add-in's custom task pane with a WebView2 in its user control: the page shows the selected cells, what the
/// page posts is written to a cell, and the page calls an object of the add-in.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build with its samples: EXCELDNA_LINUX_BUILD"]
fn a_recompiled_excel_dna_add_in_has_a_web_view_in_its_task_pane() {
    use calc_skin::*;
    use serde_json::{Value, json};
    let samples = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("samples");
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&folder("web-view"), level);
    let page = RibbonPage::open(&program);
    program.enter(1, "12");
    program.enter(2, "=A1*2");
    program.settle();
    program.browse(&samples.join("WebViewPane/bin/packed/WebViewPane.xll"), level);
    let addin = program.only();
    program.addins().desk.ask_run(addin.id, "WEBVIEW.PANE".into(), program.host.workbook()).unwrap();
    page.until("its pane", |page| page.panes.borrow().len() == 1);
    let post = |text: Value| {
        let (id, (incarnation, revision, _)) = page.panes.borrow().iter().map(|(id, pane)| (*id, pane.clone())).next().unwrap();
        let request = WorkbookRequest::SurfaceInput { id, incarnation, revision, input: SurfaceInput::Posted(text.to_string()) };
        let answer = page.page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(request)), bytes: None });
        assert!(!matches!(answer.envelope.message, Message::Failure(_)), "{answer:?}");
    };
    // What the add-in gives the pane from here on: the head before the first ":", and the rest.
    let given = |what: &str, wanted: &dyn Fn(&str, &str) -> bool| {
        let found = RefCell::new(None);
        page.until(what, |page| {
            for text in page.posted.borrow_mut().drain(..) {
                let text: Value = serde_json::from_str(&text).unwrap();
                let Some((head, rest)) = text["form"].as_str().and_then(|form| form.split_once(':')) else { continue };
                if found.borrow().is_none() && wanted(head, rest) {
                    *found.borrow_mut() = Some((head.to_owned(), rest.to_owned()));
                }
            }
            found.borrow().is_some()
        });
        found.take().unwrap()
    };
    post(json!({ "ready": true }));
    let (head, content) = given("the page", &|head, _| head.starts_with("web#"));
    let (view, content) = (&head[4..], serde_json::from_str::<Value>(&content).unwrap());
    assert!(content["files"].as_object().is_some_and(|files| files.len() == 1), "{content}");
    let number = std::cell::Cell::new(0);
    let say = |text: &str| {
        number.set(number.get() + 1);
        post(json!({ "number": number.get(), "event": { "event": "message", "id": view, "text": text } }));
    };
    // The page has loaded: the first one of this WebView2.
    say(r#"!{"loaded":1,"title":""}"#);
    given("the selected cell", &|head, text| head.starts_with("message#") && text.contains(r#""address":"A1""#) && text.contains(r#""text":"12""#));
    say(r#""1 1 30""#);
    page.until("the cell that the page changed", |page| page.program.shown(2) == "60");
    given("the page hears of it", &|_, text| text.contains(r#""text":"30""#));
    say(r#"!{"name":"workbook","path":["Evaluate"],"call":["A1+A2"],"id":1}"#);
    given("the answer of the add-in's object", &|_, text| text.starts_with('!') && text.contains(r#""value":"90""#));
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

/// A workbook without a title is not saved, and a new sheet has one: SaveCheck, in C# and in Python.
#[cfg(target_os = "linux")]
fn check_saves(library: &Path, folder: &Path) {
    use calc_skin::query::Query;
    use calc_skin::*;
    let level = MacroSecurity::Unguarded;
    let program = Program::start(folder, level);
    // The queued macros wait while macros are off, as a workbook has them at first.
    let origin = calc_host_vba::FileOrigin::Local;
    program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), origin).unwrap();
    program.browse(library, level);
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let started = Instant::now();
        while !done() {
            if started.elapsed() > Duration::from_secs(20) {
                let failures = program.session(|session| format!("{:?}", session.workbook_event_failures()));
                panic!("{what}: {:?} {} {failures}", program.list(), program.shown_at(1, 1));
            }
            program.macros.tell_events(&program.host, &program.addins().desk);
            run_queued(&program.native.borrow(), &program.macros, &program.host);
            program.tick();
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let file = folder.join("Checked.xlsx");
    let save = || program.host.save_as(file.to_str().unwrap(), SpreadsheetFormat::Xlsx, |bytes| std::fs::write(&file, bytes).map_err(|why| why.to_string()));
    until("it listens", &|| {
        let stopped = save() == Ok(false);
        if !stopped {
            let _ = std::fs::remove_file(&file);
        }
        stopped
    });
    assert_eq!(program.shown_at(1, 2), "Write a title in A1, then save");
    assert!(!file.exists());
    program.enter(1, "Orders");
    assert_eq!(save(), Ok(true));
    assert!(file.exists());
    // The person inserts a sheet, which comes first.
    let page = program.host.connect(Origin::User { view: ViewId("classic".into()) }, WritePolicy::Commit);
    page.handle(Packet { envelope: Envelope::hello(1), bytes: None });
    let before = program.session(|session| calc_skin::grid::Sheet::of(session.host().sheets()[0].id()));
    let stamp = query::Summary::decode(page.ask(query::Summary.request(), Budget { cells: 100, nodes: 100, edges: 100, bytes: 1 << 20, millis: 10_000 }).unwrap()).unwrap().stamp;
    let insert = Batch {
        id: "1".into(), workbook: Some(stamp.workbook), base: Some(stamp.model), expects: Vec::new(), selection_seq: None, label: None,
        changes: vec![Change::Model(ModelChange::InsertWorksheetBefore { before })],
    };
    page.handle(Packet { envelope: Envelope::new(2, Message::WorkbookRequest(WorkbookRequest::Commit(insert))), bytes: None });
    until("the title", &|| program.shown_at(1, 1) == "Title of Sheet2");
}

/// Native-only: an Excel-DNA add-in rebuilt for Linux answers `WorkbookBeforeSave` before the workbook is saved.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build with its samples: EXCELDNA_LINUX_BUILD"]
fn a_recompiled_excel_dna_add_in_stops_a_save() {
    let samples = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD")).join("samples");
    check_saves(&samples.join("SaveCheck/bin/packed/SaveCheck.xll"), &folder("excel-dna-save"));
}

/// Native-only: a Python add-in answers `WorkbookBeforeSave` before the workbook is saved.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD"]
fn a_python_add_in_stops_a_save() {
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit");
    check_saves(&kit.join("SaveCheck.xll"), &folder("python-save"));
}

/// Native-only: a Python add-in hears a right click before DNA Calc shows its menu, and can keep the menu away.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs xlOil built for Linux: XLOIL_LINUX_BUILD"]
fn a_python_add_in_hears_a_right_click() {
    let kit = PathBuf::from(std::env::var("XLOIL_LINUX_BUILD").expect("XLOIL_LINUX_BUILD")).join("kit");
    let (mine, level) = (folder("python-click"), MacroSecurity::Unguarded);
    std::fs::copy(kit.join("xlOil.xll"), mine.join("Clicks.xll")).unwrap();
    std::os::unix::fs::symlink(kit.join("lib"), mine.join("lib")).unwrap();
    let code = "import xloil as xlo\ndef clicked(sheet, target, cancel):\n    xlo.active_workbook()[sheet]['A1'] = target.address(local=True)\n    \
                cancel.value = True\nxlo.event.SheetBeforeRightClick += clicked\n";
    std::fs::write(mine.join("Clicks.py"), code).unwrap();
    let program = Program::start(&mine, level);
    let origin = calc_host_vba::FileOrigin::Local;
    program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), origin).unwrap();
    program.browse(&mine.join("Clicks.xll"), level);
    let started = Instant::now();
    loop {
        program.macros.tell_events(&program.host, &program.addins().desk);
        run_queued(&program.native.borrow(), &program.macros, &program.host);
        program.tick();
        let stopped = program.session(|session| {
            let at = calc_host::value::CellKey::new(session.host().sheets()[0].id(), 3, 2).unwrap();
            session.hears_clicks(true) && session.notify_before_right_click(vec![calc_host::value::GridArea::cell(at)]).unwrap() == Some(true)
        });
        if stopped {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{:?}", program.list());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(program.shown_at(1, 1), "B3");
}

/// The help page's table of which add-ins load in this program is what the program offers.
#[test]
fn the_help_page_says_which_addins_load_here() {
    let place = if cfg!(windows) {
        "Windows app"
    } else if cfg!(target_os = "macos") {
        "Mac app"
    } else {
        "Linux app"
    };
    let guide = include_str!("../../../docs/user/add-ins.md");
    for route in routes(cfg!(windows)) {
        let loads = !matches!(route.way, AddinWay::Refused { .. });
        let says = calc_skin_host::guide_says_it_loads(guide, route.kind, place);
        assert_eq!(says, Some(loads), "docs/user/add-ins.md, column {place}, {:?}", route.kind);
    }
}

/// Native-only: an Excel-DNA add-in as Windows has it (migration/exceldna-linux/windows-addin), refused at first and then
/// loaded with Windows compatibility, which the list keeps for the next start.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build: EXCELDNA_LINUX_BUILD"]
fn a_windows_excel_dna_add_in_loads_with_windows_compatibility() {
    let build = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    // SAFETY: the tests that load .NET run one at a time.
    unsafe { std::env::set_var("DNACALC_EXCEL_DNA", build.join("excel-dna")) };
    let xll = build.join("windows-addin/embed-true/bin/Release/net472/publish/WindowsAddIn-AddIn64-packed.xll");
    let (folder, level) = (folder("windows-compatibility"), MacroSecurity::Unguarded);
    let program = Program::start(&folder, level);
    let origin = calc_host_vba::FileOrigin::Local;
    program.host.start_file_macros(calc_skin_host::MacroCarrier::Desktop, MacroPolicy::stored(level), origin).unwrap();
    program.host.offer_addins(program.addins().desk.clone());
    program.browse(&xll, level);
    program.settle();
    let refused = program.only();
    assert_eq!((refused.state, refused.windows_compatibility), (AddinState::Failed, Some(false)));
    let error = refused.error.unwrap();
    assert!(error.contains("Windows compatibility"), "{error}");

    program.ask(AddinCommand::WindowsCompatibility { id: refused.id.clone(), on: true }, level).unwrap();
    program.settle();
    assert_eq!((program.only().state, program.only().windows_compatibility), (AddinState::NotLoaded, Some(true)));
    program.ask(AddinCommand::Load { id: refused.id.clone(), approved: false }, level).unwrap();
    program.settle();
    let loaded = program.only();
    assert_eq!((loaded.state, &loaded.error, &loaded.notes), (AddinState::Loaded, &None, &Vec::new()));
    assert_eq!(loaded.features.functions, ["WinAdd"]);
    assert_eq!(loaded.features.commands[1..], ["_EXCELDNA.PANES", "WinListen", "WinReport"], "after the add-in's own for events");
    let now = AddinCommand::WindowsCompatibility { id: refused.id.clone(), on: false };
    assert!(program.ask(now, level).is_err(), "it is loaded");
    program.enter(1, "=WinAdd(2,3)");
    program.until("the function", |program| program.shown(1) == "5");

    // An event of Excel's, heard through the interfaces that the compiler put into the add-in.
    let command = |name: &str| {
        program.addins().desk.ask_run(refused.id.clone(), name.into(), program.host.workbook()).unwrap();
        program.settle();
        assert_eq!(program.only().error, None);
    };
    command("WinListen");
    program.enter(3, "8");
    program.until("the event", |program| {
        program.macros.tell_events(&program.host, &program.addins().desk);
        program.shown_at(1, 7) == "changed A3"
    });
    command("WinReport");
    assert_eq!((program.shown(3), program.shown_at(5, 2), program.shown_at(1, 4)), ("Coffee".into(), "50".into(), "50".into()));

    program.ask(AddinCommand::Unload { id: refused.id.clone() }, level).unwrap();
    program.settle();
    assert_eq!(program.only().state, AddinState::NotLoaded);
    program.ask(AddinCommand::Load { id: refused.id, approved: false }, level).unwrap();
    program.settle();
    assert_eq!(program.only().state, AddinState::Loaded);
    drop(program);
    let again = Program::start(&folder, level);
    again.settle();
    assert_eq!((again.only().state, again.only().windows_compatibility), (AddinState::Loaded, Some(true)));
}

/// Native-only: a COM add-in in C# as Windows has it (migration/exceldna-linux/com-addin): its ribbon, a report through Excel's
/// objects, early and late bound, an event, and leaving. It finds Excel's types in itself, beside it, or not at all.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build: EXCELDNA_LINUX_BUILD"]
fn a_com_add_in_runs_with_windows_compatibility() {
    use calc_skin::Invocation;
    let build = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    // SAFETY: the tests that load .NET run one at a time.
    unsafe { std::env::set_var("DNACALC_EXCEL_DNA", build.join("excel-dna")) };
    let level = MacroSecurity::Unguarded;
    for interop in ["embed", "beside", "office"] {
        let program = Program::start(&folder(&format!("com-{interop}")), level);
        let page = RibbonPage::open(&program);
        program.browse(&build.join(format!("com-addins/{interop}/bin/Release/net472/ReportComAddIn.dll")), level);
        let id = program.only().id;
        program.ask(AddinCommand::WindowsCompatibility { id: id.clone(), on: true }, level).unwrap();
        program.ask(AddinCommand::Load { id: id.clone(), approved: false }, level).unwrap();
        page.until("its tab", |page| page.find("Report").is_some());
        assert_eq!((program.only().state, &program.only().notes), (AddinState::Loaded, &Vec::new()), "{interop}");
        page.until("its start", |page| page.program.shown_at(1, 8) == "ReportComAddIn.Connect True");

        page.press("Title", Invocation::Text("Drinks".into()));
        page.press("Report", Invocation::Click);
        page.until("the new label", |page| page.find("Report again").is_some());
        let shown: Vec<_> = [(1, 1), (2, 1), (3, 2), (5, 2), (1, 4), (2, 4), (3, 4), (4, 4), (5, 4)]
            .map(|(row, column)| program.shown_at(row, column)).into();
        assert_eq!(shown, ["Drinks", "Tea", "30", "50", "by name", "2", "late Sheet1 D3", "100", "Cell bar, btnReport"], "{interop}");

        page.press("Watch changes", Invocation::Toggle(true));
        program.enter(9, "8");
        page.until("the event", |page| page.program.shown_at(1, 7) == "changed A9");

        program.ask(AddinCommand::Unload { id: id.clone() }, level).unwrap();
        page.tick();
        assert_eq!((program.only().state, page.shown.borrow().len()), (AddinState::NotLoaded, 0), "{interop}");
        program.enter(10, "8");
        page.tick();
        assert_eq!(program.shown_at(1, 7), "changed A9", "it no longer listens");
        program.ask(AddinCommand::Load { id, approved: false }, level).unwrap();
        page.until("its tab again", |page| page.find("Report").is_some());

        assert_eq!(program.shown_at(2, 8), "ended at 8");
        program.enter(9, "9");
        close_com_addins(&program.native, &program.macros, &program.host, &program.list());
        assert_eq!(program.shown_at(2, 8), "ended at 9", "{interop}");
    }
}

/// Some add-ins have only their ribbon in .NET, and pass its control on to a macro of a VBA add-in. The same button reads the add-in's
/// settings with .NET Framework's System.Configuration, which today's .NET has in a package.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the Excel-DNA Linux build: EXCELDNA_LINUX_BUILD"]
fn a_com_add_in_passes_its_ribbon_control_to_a_macro() {
    let build = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    // SAFETY: the tests that load .NET run one at a time.
    unsafe { std::env::set_var("DNACALC_EXCEL_DNA", build.join("excel-dna")) };
    let (folder, level) = (folder("com-macro"), MacroSecurity::Unguarded);
    let program = Program::start(&folder, level);
    let page = RibbonPage::open(&program);
    let macros = folder.join("Asked.xlam");
    let asked = "Public Function WhoAsked(ByVal control As IRibbonControl) As String\n WhoAsked = control.Id & \"/\" & control.Tag & \"/\" & TypeName(control.Context)\n ActiveSheet.Range(\"F3\").Value = \"the macro\"\nEnd Function\n";
    std::fs::write(&macros, xlam(asked)).unwrap();
    program.browse(&macros, level);
    program.browse(&build.join("com-addins/embed/bin/Release/net472/ReportComAddIn.dll"), level);
    let id = program.list().addins.into_iter().find(|addin| addin.kind == AddinKind::Com).unwrap().id;
    program.ask(AddinCommand::WindowsCompatibility { id: id.clone(), on: true }, level).unwrap();
    program.ask(AddinCommand::Load { id, approved: false }, level).unwrap();
    page.until("its tab", |page| page.find("Ask").is_some());
    page.press("Ask", calc_skin::Invocation::Click);
    page.until("the macro's answer", |page| page.program.shown_at(1, 6) == "btnAsk/today/Window");
    assert_eq!((program.shown_at(2, 6), program.shown_at(3, 6)), ("0 settings".into(), "the macro".into()));
    close_com_addins(&program.native, &program.macros, &program.host, &program.list());
}

/// A COM add-in for today's .NET makes a task pane with Office's calls. Its content is a control of the add-in, by its ProgID. The add-in
/// hears when the pane is shown or hidden, by itself or by the person.
#[cfg(unix)]
#[test]
#[ignore = "needs .NET and migration/linux-addins.sh build exceldna"]
fn a_com_add_in_has_a_task_pane() {
    use calc_skin::*;
    use serde_json::{Value, json};
    let build = PathBuf::from(std::env::var("EXCELDNA_LINUX_BUILD").expect("EXCELDNA_LINUX_BUILD"));
    // SAFETY: the tests that load .NET run one at a time.
    unsafe { std::env::set_var("DNACALC_EXCEL_DNA", build.join("excel-dna")) };
    let level = MacroSecurity::Unguarded;
    let program = Program::start(&folder("com-pane"), level);
    let page = RibbonPage::open(&program);
    program.browse(&build.join("com-addins/pane/bin/Release/net10.0-windows/PaneComAddIn.dll"), level);
    let id = program.only().id;
    program.ask(AddinCommand::WindowsCompatibility { id: id.clone(), on: true }, level).unwrap();
    program.ask(AddinCommand::Load { id: id.clone(), approved: false }, level).unwrap();
    page.until("its pane", |page| page.panes.borrow().len() == 1);
    // Its properties, then what each event found.
    page.until("its start", |page| page.program.shown_at(1, 1) == "Prices 0 300 0 False PriceControl");
    // Excel's sizes: new, too narrow, at the top, floating.
    assert_eq!(program.shown_at(6, 1), "sizes 0 0, 80, 0 80, 216 242");
    assert_eq!(program.shown_at(2, 1), "shown True");
    assert_eq!(program.shown_at(4, 1), "The ActiveX control Shell.Explorer.2 is refused.");

    let (pane, incarnation, revision, title) = page.panes.borrow().iter().map(|(id, (at, revision, title))| (*id, *at, *revision, title.clone())).next().unwrap();
    assert_eq!(title, "Prices");
    let post = |text: Value| {
        let request = WorkbookRequest::SurfaceInput { id: pane, incarnation, revision, input: SurfaceInput::Posted(text.to_string()) };
        let answer = page.page.handle(Packet { envelope: Envelope::new(7, Message::WorkbookRequest(request)), bytes: None });
        assert!(!matches!(answer.envelope.message, Message::Failure(_)), "{answer:?}");
    };
    post(json!({ "ready": true }));
    post(json!({ "number": 1, "event": { "event": "pressed", "id": "tea" } }));
    page.until("what the button writes", |page| page.program.shown_at(3, 1) == "tea");

    // The person moves it and makes it wider, closes it, which only hides it, and the add-in shows it again.
    let placed = |number: u32, visible: bool| json!({ "number": number, "event": { "event": "placed", "visible": visible, "dock": "right", "width": 300, "height": 300 } });
    post(placed(2, true));
    page.until("where the person put it", |page| page.program.shown_at(5, 1) == "moved 2 400 0");
    post(placed(3, false));
    page.until("hidden by the person", |page| page.program.shown_at(2, 1) == "shown False");
    page.press("Pane", Invocation::Click);
    page.until("back", |page| page.program.shown_at(2, 1) == "shown True");
    assert_eq!(page.panes.borrow().len(), 1);

    page.press("Pane", Invocation::Click);
    page.until("hidden", |page| page.panes.borrow().is_empty() && page.program.shown_at(2, 1) == "shown False");
    page.press("Pane", Invocation::Click);
    page.until("shown again", |page| page.panes.borrow().len() == 1 && page.program.shown_at(2, 1) == "shown True");
    let (again, incarnation, revision) = page.panes.borrow().iter().map(|(id, (at, revision, _))| (*id, *at, *revision)).next().unwrap();
    let request = WorkbookRequest::SurfaceInput { id: again, incarnation, revision, input: SurfaceInput::Closed };
    page.page.handle(Packet { envelope: Envelope::new(8, Message::WorkbookRequest(request)), bytes: None });
    page.panes.borrow_mut().clear();
    page.until("closed by the person", |page| page.program.shown_at(2, 1) == "shown False");

    page.press("Pane", Invocation::Click);
    page.until("shown once more", |page| page.panes.borrow().len() == 1);
    program.ask(AddinCommand::Unload { id }, level).unwrap();
    page.tick();
    assert_eq!((program.only().state, page.panes.borrow().len()), (AddinState::NotLoaded, 0));
}

/// Native-only: builds and loads a shared library. `Application.RegisterXLL` loads an XLL as the person's own choice for
/// it says, or else the default, and never past them; the person's list stays as it was (dc-3z08o).
#[cfg(unix)]
#[test]
fn register_xll_loads_what_the_macro_security_of_the_add_in_allows() {
    use MacroSecurity::{Guarded, Off, Unguarded};
    let folder = folder("register");
    let library = build(&folder, "apps/dna-calc-preview/tests/fixtures/page_xll.c");
    let settings = folder.join("settings");
    let register = |program: &Program, default: MacroPolicy| {
        program.policy.set(default);
        program.addins().register_xll(&library, program)
    };
    let stored = MacroPolicy::stored;
    let command = |id: &str, approved| AddinCommand::Load { id: id.into(), approved };

    // The default asks first. What asks nobody gets no further, however often it comes.
    let program = Program::start(&settings, Guarded);
    for default in [Guarded, Off, Guarded] {
        assert_eq!(register(&program, stored(default)), Ok(false));
        let held = program.only();
        assert_eq!(held.state, AddinState::Held);
        assert!(held.approval.unwrap().contains("all your rights") && program.native.borrow().xlls().is_empty());
    }
    let id = program.only().id;
    for nothing in [folder.join("none.xll"), folder.join("settings")] {
        assert_eq!(program.addins().register_xll(&nothing, &program), Ok(false));
    }
    assert_eq!(program.list().addins.len(), 1, "a file that is not there is not on the list");

    // The person's Off holds against a default that lets everything load, also at the next start.
    program.ask(AddinCommand::MacroSecurity { id: id.clone(), level: Some(Off) }, Unguarded).unwrap();
    assert_eq!(register(&program, stored(Unguarded)), Ok(false));
    assert!(program.only().error.unwrap().contains("Off"));
    drop(program);
    let program = Program::start(&settings, Unguarded);
    program.settle();
    assert_eq!(register(&program, stored(Unguarded)), Ok(false));
    assert!(program.native.borrow().xlls().is_empty());
    // The person's yes holds too, whatever the default is, and for the file as it is now.
    program.ask(AddinCommand::MacroSecurity { id: id.clone(), level: Some(Unguarded) }, Off).unwrap();
    assert_eq!(register(&program, stored(Off)), Ok(true));
    assert_eq!(register(&program, stored(Off)), Ok(true), "it is loaded");
    program.ask(AddinCommand::Unload { id: id.clone() }, Off).unwrap();
    // Started with a level of its own, the program loads none below Unguarded.
    assert_eq!(register(&program, MacroPolicy::resolve(Unguarded, false, None, Some(Guarded))), Ok(false));
    program.policy.set(stored(Off));
    program.ask(command(&id, false), Off).unwrap();
    assert_eq!(program.only().state, AddinState::Loaded);
    drop(program);
    // The person loaded it last, so it stays.
    let program = Program::start(&settings, Off);
    program.settle();
    assert_eq!(program.only().state, AddinState::Loaded);
    drop(program);

    // Where the default allows it, it loads at once, and the next start does not load it again.
    let settings = folder.join("others");
    let program = Program::start(&settings, Unguarded);
    program.enter(1, "=PAGE.HYPOTENUSE(3,4)");
    assert_eq!(register(&program, stored(Unguarded)), Ok(true));
    program.settle();
    assert_eq!(program.only().state, AddinState::Loaded);
    assert_eq!(program.shown(1), "5", "the workbook has its functions");
    program.ask(AddinCommand::Unload { id: program.only().id }, Unguarded).unwrap();
    assert_eq!(register(&program, stored(Unguarded)), Ok(true));
    drop(program);
    assert!(Program::start(&settings, Unguarded).list().addins.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}
