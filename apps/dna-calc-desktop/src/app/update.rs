//! Updates in the running program: it looks for one, has it prepared, tells its windows, and closes when the person wants
//! it installed. What is done to files is `calc-update`'s; the page's part is dna-shell's workbook/update.rs.
//!
//! Every DNA Calc of an installation does this for itself. Asked to close, each asks about its changed workbooks as ever,
//! and one Cancel calls the update off for all of them.
use super::{App, Options};
use calc_platform_desktop::{Background, folders, http};
use calc_update::{Entry, Found, Kind, Place, Release, Running, finish, release::UNSIGNED};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// The first look after a start, and the time between two.
const FIRST: Duration = Duration::from_secs(8);
const AGAIN: Duration = Duration::from_secs(3 * 3600);
/// How often the program looks whether another DNA Calc asks it to close or has an update ready.
const LOOK: Duration = Duration::from_millis(500);
/// The time a download may take.
const DOWNLOAD: Duration = Duration::from_secs(1800);
const OFFLINE: &str = "no answer came from the site of the updates";
/// The person's choice that DNA Calc does not look by itself, by a file in the settings folder.
const OFF: &str = "updates-off";

pub(super) struct Updates {
    /// The installation, and this program's place among those that run from it. None in a build that does not update.
    here: Option<Place>,
    running: RefCell<Option<Running>>,
    /// Whether this program looks and asks: one that a client or a test drives does not.
    asks: bool,
    off: PathBuf,
    /// Somebody who looks after this computer has switched updates off.
    forbidden: bool,
    /// The program is in the folder of before: only its installer can move it, and no update comes there.
    left_behind: bool,
    jobs: Background<Result<Found, String>>,
    state: RefCell<State>,
    next: Cell<Instant>,
    looked: Cell<Instant>,
    /// An update that brought DNA Kode made no Start menu entry for it; that is looked after once per start.
    #[cfg(windows)]
    entered: Cell<bool>,
    /// The files that were open when the program was asked to close; the update opens them again.
    closing: RefCell<Option<Vec<PathBuf>>>,
}

#[derive(Default)]
struct State {
    ready: Option<Release>,
    elsewhere: Option<Release>,
    looking: bool,
    /// The person asked, and waits for an answer.
    wanted: bool,
    /// What the last update or the last look came to.
    said: Option<String>,
    /// `offline`, `unsigned` or `other`.
    problem: Option<&'static str>,
}

impl Updates {
    /// The program starts. `None`: its files are being exchanged, and the new program opens what this one was given.
    pub(super) fn enter(options: &Options, settings: &Path) -> Option<Self> {
        let client = options.automation || options.headless;
        let driven = options.probe.is_some() || options.hidden || options.debug_port.is_some() || options.save_dir.is_some() || options.debugging;
        let kind = if client || driven { Kind::Client } else { Kind::Window };
        let place = crate::updates::program().filter(|_| crate::embedded::has_page()).and_then(|program| {
            let exe = std::env::current_exe().ok()?;
            Place::new(program, &exe, &folders::updates()).map_err(|why| eprintln!("dna-calc-desktop: no updates: {why}")).ok()
        });
        let files: Vec<_> = options.open.iter().cloned().collect();
        let (here, running) = match place.map(|place| (place.enter(kind, &files), place)) {
            Some((Ok(Entry::Leaves), _)) => return None,
            Some((Ok(Entry::Runs(running)), place)) => (Some(place), Some(running)),
            Some((Err(why), _)) => {
                eprintln!("dna-calc-desktop: no updates: {why}");
                (None, None)
            }
            None => (None, None),
        };
        let forbidden = std::env::var("DNACALC_UPDATES").is_ok_and(|value| value.eq_ignore_ascii_case("off"));
        let (asks, now) = (kind == Kind::Window && here.is_some(), Instant::now());
        let mut state = State::default();
        if asks && let Some(place) = &here {
            state.said = place.take_outcome();
            state.ready = place.ready();
        }
        let left_behind = here.as_ref().is_some_and(|place| crate::updates::in_old_folder(&place.install.join(&place.exe)));
        if left_behind {
            state.ready = None;
            state.elsewhere = Some(Release { version: env!("CARGO_PKG_VERSION").into(), build: 0, notes: vec![], files: vec![] });
        }
        Some(Self {
            left_behind, here, running: RefCell::new(running), asks, forbidden, off: settings.join(OFF), jobs: Background::new(), state: RefCell::new(state),
            next: Cell::new(now + FIRST), looked: Cell::new(now), closing: RefCell::default(),
            #[cfg(windows)]
            entered: Cell::default(),
        })
    }

    fn place(&self) -> Option<&Place> {
        self.here.as_ref().filter(|_| self.asks)
    }

    fn off(&self) -> bool {
        self.forbidden || self.off.exists()
    }

    fn look_now(&self) {
        let Some(place) = self.place().cloned() else { return };
        if self.forbidden || self.left_behind || std::mem::replace(&mut self.state.borrow_mut().looking, true) {
            return;
        }
        self.next.set(Instant::now() + AGAIN);
        self.jobs.spawn(move || {
            place.check(&|url, most| {
                let answer = http::download(url, usize::try_from(most).unwrap_or(usize::MAX), DOWNLOAD).ok_or(OFFLINE)?;
                match answer.status {
                    200 => Ok(Some(answer.body)),
                    404 => Ok(None),
                    status => Err(format!("the answer was {status} for {url}")),
                }
            })
        });
    }

    fn take_answers(&self) {
        for answer in self.jobs.take() {
            let mut state = self.state.borrow_mut();
            state.looking = false;
            state.problem = None;
            match answer {
                Ok(Found::Ready(release)) => (state.ready, state.elsewhere) = (Some(release), None),
                Ok(Found::Elsewhere(release)) => state.elsewhere = Some(release),
                Ok(Found::Nothing) => state.elsewhere = None,
                Err(why) => {
                    eprintln!("dna-calc-desktop: looking for an update: {why}");
                    state.problem = Some(match why.as_str() {
                        OFFLINE => "offline",
                        UNSIGNED => "unsigned",
                        _ => "other",
                    });
                }
            }
        }
    }

    /// What the page shows, or `None` in a build that does not update.
    fn told(&self) -> Option<String> {
        let place = self.place()?;
        let state = self.state.borrow();
        let release = state.ready.as_ref().or(state.elsewhere.as_ref());
        Some(json!({
            "current": env!("CARGO_PKG_VERSION"),
            "version": release.map(|release| &release.version),
            "notes": release.map(|release| &release.notes),
            "ready": state.ready.is_some(),
            "when_closed": state.ready.is_some() && place.when_closed(),
            "off": self.off(),
            "forbidden": self.forbidden,
            "looking": state.looking,
            "wanted": state.wanted,
            "said": state.said,
            "problem": state.problem,
        }).to_string())
    }

    /// The program ends, and holds nothing of its installation any more.
    pub(super) fn leave(&self) {
        let closing = self.closing.take();
        let Some(place) = &self.here else { return };
        if let Some(files) = closing
            && let Err(why) = place.leave_files(&files)
        {
            eprintln!("dna-calc-desktop: the update does not know the open files: {why}");
        }
        self.running.take();
        if self.asks && place.when_closed() && !place.closing() && place.others().is_empty()
            && place.ready().is_some()
            && let Err(why) = finish::start(place, finish::How::Closed)
        {
            eprintln!("dna-calc-desktop: the update could not start: {why}");
        }
    }
}

impl App {
    /// Once per tick.
    pub(super) fn tend_updates(&self) {
        let updates = &self.updates;
        if updates.here.is_none() {
            return;
        }
        updates.take_answers();
        if updates.looked.get().elapsed() < LOOK {
            return;
        }
        updates.looked.set(Instant::now());
        let Some(place) = updates.place() else { return };
        #[cfg(windows)]
        if !updates.entered.replace(true)
            && let Err(why) = crate::code_editor::enter_start_menu(&self.settings)
        {
            eprintln!("dna-calc-desktop: DNA Kode has no entry in the Start menu: {why}");
        }
        if updates.next.get() <= Instant::now() && !updates.off() {
            updates.look_now();
        }
        if !updates.left_behind && updates.state.borrow().ready.is_none() {
            // Another DNA Calc may have prepared it.
            let ready = place.ready();
            updates.state.borrow_mut().ready = ready;
        }
        self.close_for_update(place);
        self.tell_windows_of_update(place);
    }

    /// Somebody wants the update now: this program closes, and asks about its changes first.
    fn close_for_update(&self, place: &Place) {
        let updates = &self.updates;
        let asked = place.closing();
        let going = updates.closing.borrow().is_some();
        if asked && !going {
            updates.closing.replace(Some(self.open_files()));
            if self.quit_all(true) {
                self.quit.set(true);
            }
        } else if going && !self.quit.get() && (!asked || !self.is_quitting()) {
            // The person keeps a workbook open, here or in another DNA Calc. What had closed by then opens again.
            place.stay_open();
            self.stops_quitting();
            let open = self.open_files();
            let closed = updates.closing.take().unwrap_or_default();
            for file in closed.iter().filter(|file| !open.contains(file)) {
                let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(file).spawn());
                if let Err(why) = started {
                    eprintln!("dna-calc-desktop: {} does not open again: {why}", file.display());
                }
            }
        }
    }

    fn open_files(&self) -> Vec<PathBuf> {
        let windows = self.open_windows();
        windows.iter().filter_map(|window| {
            let _for = self.serving(window);
            self.shown_file()?.location
        }).collect()
    }

    fn tell_windows_of_update(&self, place: &Place) {
        let Some(told) = self.updates.told() else { return };
        for window in self.open_windows() {
            let connected = window.skin.try_borrow().is_ok_and(|skin| skin.has_primary());
            if !connected || *window.update_told.borrow() == told {
                continue;
            }
            if window.update_told.replace(told.clone()).is_empty() {
                // A window whose page has its workbook: this version works.
                place.starts_well();
            }
            let _for = self.serving(&window);
            self.post(&format!("desktop:update:{told}"), None);
        }
    }

    /// `desktop:update.<command>` of the page.
    pub(super) fn update_command(&self, command: &str) -> Result<(), String> {
        let updates = &self.updates;
        let place = updates.place().ok_or("This DNA Calc does not update itself.")?;
        match command {
            "restart" => {
                let open = updates.state.borrow().ready.as_ref().and_then(|release| finish::in_the_way(place, release));
                if let Some(folder) = open {
                    let program = if folder == crate::code_editor::DNA_KODE { "DNA Kode" } else { &folder };
                    return Err(format!("{program} is open, and the update changes it too. Close {program}, then choose Restart now again."));
                }
                finish::start(place, finish::How::Now).map_err(|why| {
                    updates.state.borrow_mut().ready = None;
                    format!("The update could not start: {why}")
                })
            }
            "when-closed" => {
                place.set_when_closed(!place.when_closed());
                Ok(())
            }
            "look" => {
                updates.state.borrow_mut().wanted = true;
                updates.look_now();
                Ok(())
            }
            "off" => std::fs::create_dir_all(updates.off.parent().unwrap_or(Path::new(""))).and_then(|()| std::fs::write(&updates.off, ""))
                .map_err(|why| format!("The choice could not be kept: {why}")),
            "on" => {
                updates.next.set(Instant::now());
                std::fs::remove_file(&updates.off).map_err(|why| format!("The choice could not be kept: {why}"))
            }
            "page" => {
                if let Some(updates) = calc_identity::THIS.updates {
                    calc_platform_desktop::dialogs::open_url(updates.page);
                }
                Ok(())
            }
            other => Err(format!("DNA Calc has no command {other:?}")),
        }
    }
}
