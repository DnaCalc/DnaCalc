//! COM add-ins that others made, connected on Windows as DNA Calc connects them: NetOffice's own samples (migration/netoffice).
//!
//! `NETOFFICE_BUILD` is the folder that migration/netoffice/build.py filled. Each add-in is registered for this user while its test
//! runs, with LoadBehavior 0 so that an Excel started meanwhile doesn't load it, and a key that exists already is never touched.
#![cfg(windows)]

use calc_com_host::{IUnknown, NoWorksheetAddins, PanePlace, Projection, TaskPanes};
use calc_host::automation::{AutomationHost, HostRuntime, WorkbookAutomation, busy};
use calc_host::{HostSession, MemorySource, ProjectionRequest, blank_package, project};
use calc_value::CellKey;
use calc_object_model::profile::ApplicationHost;
use calc_object_model::{AutoError, AutoValue};
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CLSIDFromProgID, CLSIDFromString, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING};

/// An add-in's keys, for as long as this lives.
struct Registered(Vec<String>);

impl Registered {
    fn new(progid: &str, class: &str, name: &str, assembly: &str, file: &str, controls: &str) -> Self {
        // Wine doesn't show this user's classes in HKEY_CLASSES_ROOT: CLASSES=HKLM\Software\Classes there.
        let classes = std::env::var("CLASSES").unwrap_or(r"HKCU\Software\Classes".into());
        let mut made = Self(Vec::new());
        made.class(&classes, progid, class, name, assembly, file);
        for control in controls.split_whitespace() {
            let (name, class) = control.split_once('|').unwrap();
            made.class(&classes, name, class, name, assembly, file);
        }
        let addin = format!(r"HKCU\Software\Microsoft\Office\Excel\Addins\{progid}");
        made.key(&addin);
        value(&addin, "LoadBehavior", "REG_DWORD", "0");
        made
    }

    fn key(&mut self, key: &str) {
        assert!(!reg(&["query", key]), "{key} exists already: the add-in is installed here, and this test leaves it alone");
        assert!(reg(&["add", key, "/f"]), "{key}");
        self.0.push(key.into());
    }

    /// What regasm writes for a class.
    fn class(&mut self, classes: &str, progid: &str, class: &str, name: &str, assembly: &str, file: &str) {
        let (named, server) = (format!(r"{classes}\{progid}"), format!(r"{classes}\CLSID\{{{class}}}"));
        self.key(&named);
        self.key(&server);
        value(&format!(r"{named}\CLSID"), "", "REG_SZ", &format!("{{{class}}}"));
        let server = format!(r"{server}\InprocServer32");
        value(&server, "", "REG_SZ", "mscoree.dll");
        value(&server, "ThreadingModel", "REG_SZ", "Both");
        let version = assembly.split("Version=").nth(1).unwrap().split(',').next().unwrap();
        for key in [server.clone(), format!(r"{server}\{version}")] {
            value(&key, "Class", "REG_SZ", name);
            value(&key, "Assembly", "REG_SZ", assembly);
            value(&key, "RuntimeVersion", "REG_SZ", "v4.0.30319");
            value(&key, "CodeBase", "REG_SZ", &format!("file:///{}", file.replace('\\', "/")));
        }
    }
}

fn value(key: &str, name: &str, kind: &str, data: &str) {
    let named: &[&str] = if name.is_empty() { &["/ve"] } else { &["/v", name] };
    assert!(reg(&[&["add", key], named, &["/t", kind, "/d", data, "/f"]].concat()), "{key} {name}");
}

impl Drop for Registered {
    fn drop(&mut self) {
        for key in &self.0 {
            reg(&["delete", key, "/f"]);
        }
    }
}

fn reg(arguments: &[&str]) -> bool {
    Command::new("reg").args(arguments).output().is_ok_and(|done| done.status.success())
}

/// Closes the message boxes and dialogs that this process shows, and keeps what they said.
struct Answers {
    said: Arc<Mutex<Vec<String>>>,
    done: Arc<AtomicBool>,
}

impl Answers {
    /// With `accept` it presses OK first. Otherwise it only closes: a question about trust is then answered with no.
    fn new(accept: bool) -> Self {
        let (said, done) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
        let (heard, ended) = (said.clone(), done.clone());
        std::thread::spawn(move || {
            while !ended.load(Ordering::Relaxed) {
                let mut open: Vec<HWND> = Vec::new();
                let _ = unsafe { EnumWindows(Some(dialogs), LPARAM(&raw mut open as isize)) };
                for window in open {
                    let mut texts = vec![text(window)];
                    let _ = unsafe { EnumChildWindows(Some(window), Some(children), LPARAM(&raw mut texts as isize)) };
                    texts.retain(|text| !text.is_empty());
                    heard.lock().unwrap().push(texts.join(" | "));
                    unsafe {
                        if accept {
                            let _ = PostMessageW(Some(window), WM_COMMAND, WPARAM(1), LPARAM(0));
                        }
                        let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(300));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        Self { said, done }
    }
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.said.lock().unwrap())
    }
}

impl Drop for Answers {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Relaxed);
    }
}

fn text(window: HWND) -> String {
    let mut buffer = [0u16; 2000];
    let mut length = 0;
    unsafe {
        let to = LPARAM(buffer.as_mut_ptr() as isize);
        SendMessageTimeoutW(window, WM_GETTEXT, WPARAM(buffer.len()), to, SMTO_ABORTIFHUNG, 1000, Some(&mut length));
    }
    String::from_utf16_lossy(&buffer[..length.min(buffer.len() - 1)]).trim().to_owned()
}

unsafe extern "system" fn children(window: HWND, texts: LPARAM) -> BOOL {
    unsafe { &mut *(texts.0 as *mut Vec<String>) }.push(text(window));
    true.into()
}

unsafe extern "system" fn dialogs(window: HWND, open: LPARAM) -> BOOL {
    let mut process = 0;
    let mut class = [0u16; 80];
    let class = unsafe {
        GetWindowThreadProcessId(window, Some(&mut process));
        let length = GetClassNameW(window, &mut class);
        String::from_utf16_lossy(&class[..length as usize])
    };
    let ours = process == unsafe { GetCurrentProcessId() } && unsafe { IsWindowVisible(window) }.as_bool();
    if ours && (class == "#32770" || class.starts_with("WindowsForms10.Window")) {
        unsafe { &mut *(open.0 as *mut Vec<HWND>) }.push(window);
    }
    true.into()
}

/// The application: one workbook, whose session nothing else holds.
struct Host(Rc<RefCell<HostSession>>);

impl ApplicationHost for Host {
    fn hwnd(&self) -> isize {
        0
    }
    fn run(&self, _: &str, _: &[AutoValue]) -> Result<AutoValue, AutoError> {
        Err(AutoError::Disconnected)
    }
    fn events_enabled(&self) -> bool {
        true
    }
    fn set_events_enabled(&self, _: bool) {}
}

impl AutomationHost for Host {
    fn with_invocation(
        &self,
        _: &mut dyn FnMut(&mut dyn calc_func::UserFunctionContext) -> Result<AutoValue, AutoError>,
    ) -> Option<Result<AutoValue, AutoError>> {
        None
    }
    fn with_session(&self, call: &mut dyn FnMut(&HostSession) -> Result<AutoValue, AutoError>) -> Result<AutoValue, AutoError> {
        call(&*self.0.try_borrow().map_err(|_| busy())?)
    }
    fn with_session_mut(
        &self,
        call: &mut dyn FnMut(&mut HostSession) -> Result<AutoValue, AutoError>,
    ) -> Result<AutoValue, AutoError> {
        call(&mut *self.0.try_borrow_mut().map_err(|_| busy())?)
    }
}

/// Makes the controls of the panes, without a window around them.
#[derive(Default)]
struct Panes {
    log: RefCell<Vec<String>>,
}

impl TaskPanes for Panes {
    fn create(&self, _: u64, control: &str, title: &str, _: PanePlace) -> Result<IUnknown, i32> {
        let name = HSTRING::from(control);
        let class = if control.starts_with('{') { unsafe { CLSIDFromString(&name) } } else { unsafe { CLSIDFromProgID(&name) } };
        let made = class.and_then(|class| unsafe { CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER) });
        self.log.borrow_mut().push(format!("{title}: {control} {}", if made.is_ok() { "made" } else { "refused" }));
        made.map_err(|error| error.code().0)
    }
    fn change(&self, _: u64, place: PanePlace) {
        self.log.borrow_mut().push(format!("shown {} dock {} {}x{}", place.visible, place.dock, place.width, place.height));
    }
    fn delete(&self, _: u64) {
        self.log.borrow_mut().push("deleted".into());
    }
    fn room(&self) -> Option<(i32, i32)> {
        Some((1000, 600))
    }
    fn screen(&self) -> Option<i32> {
        Some(1920)
    }
}

/// DNA Calc's application with one new workbook, as far as an add-in meets it.
struct App {
    projection: Rc<Projection>,
    panes: Rc<Panes>,
    session: Rc<RefCell<HostSession>>,
    _model: Rc<WorkbookAutomation>,
    _runtime: Rc<HostRuntime>,
}

impl App {
    fn new() -> Self {
        let runtime = HostRuntime::new();
        let blank = Arc::new(MemorySource::new(blank_package()));
        let session = Rc::new(RefCell::new(HostSession::open(blank, &Default::default(), Default::default()).unwrap()));
        let workbook = runtime.adopt(session.clone());
        let projection = Rc::new(Projection::new(0, Rc::new(NoWorksheetAddins)).unwrap());
        let model = Rc::new(WorkbookAutomation::with_runtime(Rc::new(Host(session.clone())), &runtime));
        model.context_changed_from_host_in(session.borrow().host(), "Book1", Some(workbook));
        projection.bind_model(model.clone()).unwrap();
        session.borrow_mut().set_workbook_event_observer(Some(model.observer(projection.clone())));
        let panes = Rc::new(Panes::default());
        projection.set_task_panes(panes.clone());
        projection.set_registered_com_addins(true).unwrap();
        projection.com_addins().unwrap();
        Self { projection, panes, session, _model: model, _runtime: runtime }
    }
}

/// The id and label of each button that can be used, in the menus too.
fn buttons(ribbons: &[calc_com_host::ComRibbon]) -> Vec<(String, String)> {
    fn within(element: &calc_xml::RibbonElement, found: &mut Vec<(String, String)>) {
        if ["enabled", "visible"].iter().any(|name| element.attribute(name) == Some("false")) {
            return;
        }
        if let (calc_xml::RibbonKind::Button, Some(id), Some(_)) = (element.kind, element.attribute("id"), element.attribute("onAction")) {
            found.push((id.into(), element.attribute("label").unwrap_or(id).into()));
        }
        element.children.iter().for_each(|child| within(child, found));
    }
    let mut found = Vec::new();
    ribbons.iter().for_each(|shown| {
        assert!(shown.errors.is_empty(), "{}: {:?}", shown.progid, shown.errors);
        within(&shown.ribbon.root, &mut found);
    });
    found
}

#[test]
#[ignore = "needs the key name of an installed VSTO add-in for Excel in VSTO_ADDIN, and Microsoft's VSTO runtime"]
fn an_installed_vsto_addin_connects_with_microsofts_runtime() {
    let progid = std::env::var("VSTO_ADDIN").expect("VSTO_ADDIN");
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().unwrap();
    let answers = Answers::new(false);
    let app = App::new();
    let connected = app.projection.connect_com_addin(&progid, true);
    let object = app.projection.com_addins().unwrap().into_iter().find(|addin| addin.progid.eq_ignore_ascii_case(&progid));
    println!("{progid}: {connected:?} {object:?}\n  said {:?}", answers.take());
    let buttons = app.projection.com_ribbons().map(|ribbons| buttons(&ribbons));
    println!("  buttons {buttons:?}");
    // Its commands are somebody's own, so only the one named here is run.
    let press = std::env::var("VSTO_PRESS").unwrap_or_default();
    for (id, _) in buttons.iter().flatten().filter(|(_, label)| !press.is_empty() && *label == press) {
        let clicked = app.projection.use_ribbon(&progid, id, calc_xml::RibbonInput::Click);
        std::thread::sleep(std::time::Duration::from_millis(200));
        println!("  {press}: {clicked:?} {:?}", answers.take());
        let session = app.session.borrow();
        let sheet = session.host().sheets()[0].id();
        let cells = (1..=4).map(|row| CellKey::new(sheet, row, 1).unwrap()).collect();
        for cell in project(session.host(), &ProjectionRequest { cells }).unwrap().cells() {
            println!("  {:?}", cell.value());
        }
    }
    println!("  ribbon {:?}", app.projection.ribbons());
    println!("  panes {:?}", app.panes.log.borrow());
    let ended = app.projection.connect_com_addin(&progid, false);
    println!("  ended {ended:?} {:?}", answers.take());
    connected.unwrap();
    buttons.unwrap();
    ended.unwrap();
}

#[test]
#[ignore = "needs migration/netoffice/build.py's folder in NETOFFICE_BUILD; writes keys for this user while it runs"]
fn netoffice_samples_connect_show_their_ribbon_and_answer_its_buttons() {
    let build = PathBuf::from(std::env::var("NETOFFICE_BUILD").expect("NETOFFICE_BUILD"));
    let only = std::env::var("ADDIN").unwrap_or_default();
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().unwrap();
    let mut failed = Vec::new();
    for line in std::fs::read_to_string(build.join("addins.tsv")).unwrap().lines() {
        let [progid, class, name, assembly, file, controls] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        if !progid.contains(&only) {
            continue;
        }
        // build.py's compiler keeps pictures in a form whose reader .NET looks for beside the program, not beside the add-in.
        for library in std::fs::read_dir(PathBuf::from(file).parent().unwrap()).unwrap().map(|entry| entry.unwrap().path()) {
            let name = library.file_name().unwrap().to_owned();
            if name.to_string_lossy().starts_with("System.") {
                std::fs::copy(&library, std::env::current_exe().unwrap().with_file_name(name)).unwrap();
            }
        }
        let _keys = Registered::new(progid, class, name, assembly, file, controls);
        let answers = Answers::new(true);
        let app = App::new();
        let (projection, panes) = (&app.projection, &app.panes);

        let connected = projection.connect_com_addin(progid, true);
        let buttons = projection.com_ribbons().map(|ribbons| buttons(&ribbons));
        println!("{progid}: {connected:?}\n  buttons {buttons:?}");
        let said = answers.take();
        println!("  said {said:?}");
        // The samples show a message box for whatever goes wrong in them.
        let mut worked = connected.is_ok() && buttons.is_ok() && said.is_empty();
        for (id, label) in buttons.unwrap_or_default() {
            let clicked = projection.use_ribbon(progid, &id, calc_xml::RibbonInput::Click);
            std::thread::sleep(std::time::Duration::from_millis(200));
            println!("  {label}: {clicked:?} {:?}", answers.take());
            worked &= clicked.is_ok();
        }
        println!("  panes {:?}", panes.log.borrow());
        let ended = projection.connect_com_addin(progid, false);
        println!("  ended {ended:?} {:?}", answers.take());
        worked &= ended.is_ok() && !panes.log.borrow().iter().any(|pane| pane.ends_with("refused"));
        if !worked {
            failed.push(progid.to_owned());
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
