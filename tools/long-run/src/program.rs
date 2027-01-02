//! One DNA Calc that this run started, with folders of its own, and the ways to work with it: its object model over
//! COM, its pages, its windows. It ends with this value, whatever happened.
use crate::counters;
use crate::page::{self, Page};
use model_drive::com::{Client, block, cell, object};
use model_drive::value::Cell as Held;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::IDispatch;
use windows::Win32::System::Variant::VARIANT;
use windows::core::BSTR;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOZORDER, SetWindowPos, ShowWindowAsync,
};

/// A step that takes longer than this is stuck, and the program is ended so that the run goes on.
const STUCK: Duration = Duration::from_secs(150);

pub struct Options {
    pub program: PathBuf,
    /// The page's folder, for a program built without its page.
    pub assets: Option<PathBuf>,
    /// An add-in the scenario loads and unloads.
    pub addin: Option<PathBuf>,
}

pub type Result<T> = std::result::Result<T, String>;

struct Watched {
    doing: String,
    since: Instant,
    over: bool,
    stuck: Option<String>,
}

pub struct Program {
    child: Child,
    port: u16,
    pub folder: PathBuf,
    /// What the Add-ins window calls the add-in of this run: its file's name.
    pub addin: String,
    client: Option<Client>,
    pages: Vec<Page>,
    watched: Arc<Mutex<Watched>>,
}

pub fn text(value: &str) -> VARIANT {
    VARIANT::from(BSTR::from(value))
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: the length is the buffer's.
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), 64) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

struct Search {
    process: u32,
    class: &'static str,
    inside: bool,
    found: Vec<HWND>,
}

unsafe extern "system" fn visit(window: HWND, with: LPARAM) -> i32 {
    // SAFETY: `windows_of` gives a pointer to its own `Search`, which outlives the call.
    unsafe {
        let search = &mut *(with as *mut Search);
        let mut process = 0;
        GetWindowThreadProcessId(window, &mut process);
        if process == search.process {
            if class_of(window) == search.class {
                search.found.push(window);
            } else if search.inside {
                EnumChildWindows(window, Some(visit), with);
            }
        }
    }
    1
}

fn windows_of(process: u32, class: &'static str, inside: bool) -> Vec<HWND> {
    let mut search = Search { process, class, inside, found: Vec::new() };
    // SAFETY: the search lives until the call has returned.
    unsafe { EnumWindows(Some(visit), (&raw mut search) as LPARAM) };
    search.found.sort();
    search.found.dedup();
    search.found
}

fn end(process: u32) {
    // SAFETY: the process is one that this run started, or one of its browser's.
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, 0, process);
        if !handle.is_null() {
            TerminateProcess(handle, 1);
            windows_sys::Win32::Foundation::CloseHandle(handle);
        }
    }
}

impl Program {
    pub fn start(options: &Options, folder: &Path) -> Result<Program> {
        let _ = std::fs::remove_dir_all(folder);
        for part in ["settings", "page", "temp", "files"] {
            std::fs::create_dir_all(folder.join(part)).map_err(|why| format!("{}: {why}", folder.display()))?;
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|free| free.local_addr()).map_err(|why| why.to_string())?.port();
        let log = std::fs::File::create(folder.join("program.log")).map_err(|why| why.to_string())?;
        let mut command = Command::new(&options.program);
        command.args(["--app", "--macros", "unguarded", "--no-print-ui", "--size", "1280x900", "--debug-port", &port.to_string()]);
        if let Some(assets) = &options.assets {
            command.arg("--assets").arg(assets);
        }
        if let Some(addin) = &options.addin {
            command.arg("--addin").arg(addin);
        }
        // Nobody's settings are read or changed, and what it leaves in the temporary folder can be counted.
        command.env("LOCALAPPDATA", folder.join("settings")).env("DNACALC_WEBVIEW2_DATA", folder.join("page"));
        command.env("TEMP", folder.join("temp")).env("TMP", folder.join("temp"));
        command.stdin(Stdio::null()).stdout(log.try_clone().map_err(|why| why.to_string())?).stderr(log);
        let child = command.spawn().map_err(|why| format!("{}: {why}", options.program.display()))?;
        let watched = Arc::new(Mutex::new(Watched { doing: "the start".into(), since: Instant::now(), over: false, stuck: None }));
        let addin = options.addin.as_ref().and_then(|path| path.file_stem()).unwrap_or_default().to_string_lossy().into_owned();
        let mut program = Program { child, port, folder: folder.to_owned(), addin, client: None, pages: Vec::new(), watched };
        program.watch();
        program.wait_for(1)?;
        let sheet = *windows_of(program.id(), "EXCEL7", true).first().ok_or("the program has no workbook window")?;
        program.client = Some(Client::of_workbook_window(windows::Win32::Foundation::HWND(sheet.cast::<c_void>()))?);
        Ok(program)
    }

    /// Ends the program when one step takes too long: a call over COM has no time limit of its own.
    fn watch(&self) {
        let (watched, id) = (self.watched.clone(), self.id());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let mut watched = watched.lock().expect("the watch");
            if watched.over {
                return;
            }
            if watched.since.elapsed() > STUCK {
                watched.stuck = Some(watched.doing.clone());
                watched.over = true;
                end(id);
                return;
            }
        });
    }

    /// What the run does now, for the report when it gets no further.
    pub fn doing(&self, what: &str) {
        let mut watched = self.watched.lock().expect("the watch");
        what.clone_into(&mut watched.doing);
        watched.since = Instant::now();
    }

    /// Why the scenario ended, in better words than the failed call's.
    pub fn explain(&mut self, why: String) -> String {
        let watched = self.watched.lock().expect("the watch");
        if let Some(doing) = &watched.stuck {
            return format!("stuck for {} s during {doing}, and ended by this run", STUCK.as_secs());
        }
        let doing = watched.doing.clone();
        drop(watched);
        match self.child.try_wait() {
            Ok(Some(code)) => format!("THE PROGRAM ENDED by itself during {doing} ({code}): {why}"),
            _ => format!("during {doing}: {why}"),
        }
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Takes in the pages that came and lets those go that closed.
    fn look(&mut self) -> Result<usize> {
        let now = page::list(self.port)?;
        self.pages.retain(|page| now.iter().any(|(id, _)| *id == page.id));
        for (id, address) in &now {
            if !self.pages.iter().any(|page| page.id == *id) {
                self.pages.push(Page::open(self.port, id, address)?);
            }
        }
        Ok(self.pages.len())
    }

    /// Waits until the program shows `count` pages, each with a worksheet.
    pub fn wait_for(&mut self, count: usize) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(120);
        let mut last = String::new();
        while Instant::now() < end {
            if let Ok(Some(code)) = self.child.try_wait() {
                return Err(format!("the program ended ({code})"));
            }
            let ready = self.look().and_then(|pages| {
                if pages != count {
                    return Err(format!("{pages} pages instead of {count}"));
                }
                for page in &mut self.pages {
                    if page.script("!!document.querySelector('[data-cell=A1]') && document.querySelector('[data-cell=A1]').getClientRects().length > 0")? != true {
                        return Err("a page has no worksheet yet".into());
                    }
                }
                Ok(())
            });
            match ready {
                Ok(()) => return Ok(()),
                Err(why) => last = why,
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Err(format!("the windows are not ready: {last}"))
    }

    pub fn page(&mut self) -> Result<&mut Page> {
        self.pages.last_mut().ok_or_else(|| "no page shows".into())
    }

    pub fn pages(&mut self) -> &mut [Page] {
        &mut self.pages
    }

    fn client(&self) -> Result<&Client> {
        self.client.as_ref().ok_or_else(|| "not connected".into())
    }

    /// An object that a property or a method gives.
    pub fn of(&self, kind: &'static str, on: &IDispatch, name: &str, with: Vec<VARIANT>) -> Result<IDispatch> {
        object(&self.client()?.get(kind, on, name, with)?)
    }

    pub fn call(&self, kind: &'static str, on: &IDispatch, name: &str, with: Vec<VARIANT>) -> Result<VARIANT> {
        self.client()?.get(kind, on, name, with)
    }

    pub fn put(&self, kind: &'static str, on: &IDispatch, name: &str, value: VARIANT) -> Result<()> {
        self.client()?.put(kind, on, name, value)
    }

    pub fn application(&self) -> Result<IDispatch> {
        Ok(self.client()?.application().clone())
    }

    /// An object of the application: `Workbooks`, `ActiveWorkbook`, `ActiveSheet`.
    pub fn top(&self, name: &str) -> Result<IDispatch> {
        self.of("Application", &self.application()?, name, vec![])
    }

    pub fn range(&self, sheet: &IDispatch, address: &str) -> Result<IDispatch> {
        self.of("Worksheet", sheet, "Range", vec![text(address)])
    }

    pub fn number(&self, range: &IDispatch) -> Result<f64> {
        match cell(&self.call("Range", range, "Value2", vec![])?)? {
            Held::Number(number) => Ok(number),
            other => Err(format!("a number was expected, not {other:?}")),
        }
    }

    /// Writes numbers into a block that begins at row 1 of `first` and ends at `last` and `rows`.
    pub fn fill(&self, sheet: &IDispatch, rows: u32, columns: u32, seed: f64) -> Result<IDispatch> {
        let last = char::from(b'A' + (columns - 1) as u8);
        let range = self.range(sheet, &format!("A1:{last}{rows}"))?;
        let cells: Vec<Held> = (0..rows * columns).map(|at| Held::Number(f64::from(at) * 0.37 + seed)).collect();
        self.put("Range", &range, "Value2", block(rows, columns, &cells)?)?;
        Ok(range)
    }

    fn frames(&self) -> Vec<HWND> {
        // SAFETY: a plain question about a window.
        windows_of(self.id(), "XLMAIN", false).into_iter().filter(|window| unsafe { IsWindowVisible(*window) } != 0).collect()
    }

    pub fn resize(&self, width: i32, height: i32) -> Result<()> {
        let frame = *self.frames().first().ok_or("no window shows")?;
        // SAFETY: a window of the program; a refused call is an error.
        match unsafe { SetWindowPos(frame, std::ptr::null_mut(), 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) } {
            0 => Err("the window keeps its size".into()),
            _ => Ok(()),
        }
    }

    pub fn minimize(&self, away: bool) -> Result<()> {
        let frame = *self.frames().first().ok_or("no window shows")?;
        // SAFETY: as above.
        unsafe { ShowWindowAsync(frame, if away { SW_MINIMIZE } else { SW_RESTORE }) };
        Ok(())
    }

    /// Ends the program as a person does, and says what it left running.
    pub fn leave(&mut self) -> Result<Duration> {
        self.doing("the end of the program");
        let family = counters::family(self.id());
        let application = self.application()?;
        self.put("Application", &application, "DisplayAlerts", VARIANT::from(false))?;
        self.call("Application", &application, "Quit", vec![])?;
        drop(application);
        self.client = None;
        self.pages.clear();
        let began = Instant::now();
        while self.child.try_wait().map_err(|why| why.to_string())?.is_none() {
            if began.elapsed() > Duration::from_secs(40) {
                return Err("Application.Quit did not end the program within 40 s".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let code = self.child.wait().map_err(|why| why.to_string())?;
        if !code.success() {
            return Err(format!("the program ended with {code}"));
        }
        let took = began.elapsed();
        // The browser takes a moment longer.
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let left: Vec<_> = family.iter().skip(1).filter(|one| counters::runs(one)).map(|one| one.role.clone()).collect();
            if left.is_empty() {
                return Ok(took);
            }
            if Instant::now() > until {
                return Err(format!("20 s after the program these processes of it still run: {}", left.join(", ")));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let family = counters::family(self.id());
        // A client that lets go of an ended program waits for it.
        self.watched.lock().expect("the watch").over = true;
        let _ = self.child.kill();
        let _ = self.child.wait();
        for one in family.iter().skip(1).filter(|one| counters::runs(one)) {
            end(one.id);
        }
        self.pages.clear();
        self.client = None;
    }
}
