//! One installation: the folder with the program, the folder its updates are prepared in, and who runs from it.
//!
//! Every program that runs from the installation holds a lock on a file of its own in `running` for as long as it lives.
//! The system lets go of it however the program ends, so a crash leaves nobody behind who seems to run.
use crate::release::{self, Release};
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

/// What a program says of itself.
#[derive(Clone, Debug)]
pub struct Program {
    /// What the site calls it: `dnacalc-windows-x64`.
    pub product: String,
    /// The product's name before. This program finishes an update of that name, and looks for none.
    pub formerly: Option<String>,
    /// Folders with helpers, which run on for some minutes: as beside the program, one that runs is put aside by an update.
    pub helpers: Vec<String>,
    pub build: u64,
    /// The public keys whose signatures count.
    pub keys: Vec<String>,
    /// The folder of the product's updates on the site, with a slash at its end.
    pub site: String,
}

/// Who runs: a person's program can be asked to close, one that another program has started cannot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Window,
    Client,
}

impl Kind {
    const ALL: [Self; 2] = [Self::Window, Self::Client];

    fn name(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Client => "client",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Place {
    pub program: Program,
    /// The folder that holds all of the program's files, and the program itself in it, as a release names it (`bin/dna-calc`).
    pub install: PathBuf,
    pub exe: String,
    pub(crate) state: PathBuf,
}

/// Held for as long as the program runs.
#[derive(Debug)]
pub struct Running {
    path: PathBuf,
    // Dropped after `path` is removed on Unix, before it on Windows, where a file that is open stays.
    file: Option<Held>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if cfg!(unix) {
            let _ = fs::remove_file(&self.path);
        }
        drop(self.file.take());
        if cfg!(windows) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// How a start of the program goes on.
#[derive(Debug)]
pub enum Entry {
    Runs(Running),
    /// The files are being exchanged: this start ends at once, and the new program opens what it was given.
    Leaves,
}

/// What the program holds while it exchanges files or prepares them, by its file in the state folder.
pub(crate) const EXCHANGING: &str = "exchanging.lock";
pub(crate) const FINISHING: &str = "finishing.lock";
pub(crate) const PREPARING: &str = "preparing.lock";
const REQUEST: &str = "close-request";
const WHEN_CLOSED: &str = "when-closed";
const REFUSED: &str = "refused-build";
const OUTCOME: &str = "outcome";
/// The exchange that is under way, and the one whose old files are kept until the new program has started well.
pub(crate) const JOURNAL: &str = "exchange.json";
pub(crate) const KEPT: &str = "kept.json";
const WELL: &str = "started-well";
/// The two files of a release's list, in the folder of a prepared one and on the site.
pub const LIST: &str = "release.json";
pub const SIGNATURE: &str = "release.json.minisig";

/// A file whose lock ends with it. On Unix closing the file is not enough: a program that this one is just starting has a
/// copy of every open file for a moment, and the lock with it, so it has to be let go in so many words.
#[derive(Debug)]
pub struct Held(File);

impl From<File> for Held {
    fn from(file: File) -> Self {
        Self(file)
    }
}

impl std::ops::Deref for Held {
    type Target = File;

    fn deref(&self) -> &File {
        &self.0
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

pub(crate) fn lock_file(path: &Path) -> io::Result<Held> {
    OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path).map(Held)
}

/// The path as people and other programs write it. On Windows `canonicalize` puts `\\?\` before it, and a program that is
/// started by such a path has it as its own, for add-ins and scripts to see.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => PathBuf::from(format!(r"\\{share}")),
        (None, Some(local)) => PathBuf::from(local),
        (None, None) => path.to_owned(),
    }
}

/// A file of settings or state, read whole; `None` when there is none.
fn note(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// The state's folder of the installation in `install`, which has the form of `canonicalize`: versions that are out find their
/// state by it.
fn state_of(install: &Path, updates: &Path) -> PathBuf {
    let mut key = install.to_string_lossy().into_owned();
    if cfg!(windows) {
        key = key.to_lowercase();
    }
    updates.join(&crate::sha256(key.as_bytes())[..16])
}

/// Removes the state of an installation that is gone: what was prepared for it can be large. `exe` is where its program was,
/// in a folder beside that of the program that runs, `here`.
pub fn forget(here: &Path, exe: &Path, updates: &Path) -> io::Result<()> {
    let folder = exe.parent().and_then(Path::file_name);
    let here = here.canonicalize()?;
    let Some((folder, beside)) = folder.zip(here.parent().and_then(Path::parent)).filter(|_| !exe.exists()) else { return Ok(()) };
    crate::stage::clear(&state_of(&beside.join(folder), updates))
}

impl Place {
    /// The installation that `exe` belongs to, with its state in a folder of its own under `updates`. The program is in its
    /// main folder, or in `bin` below it.
    pub fn new(program: Program, exe: &Path, updates: &Path) -> io::Result<Self> {
        let exe = exe.canonicalize()?;
        let named = exe.parent().zip(exe.file_name().and_then(|name| name.to_str()));
        let (folder, name) = named.ok_or_else(|| io::Error::other("the program's file has no usable name"))?;
        let above = folder.parent().filter(|_| folder.ends_with("bin"));
        let (install, name) = above.map_or_else(|| (folder, name.to_owned()), |above| (above, format!("bin/{name}")));
        let state = state_of(install, updates);
        fs::create_dir_all(state.join("running"))?;
        fs::create_dir_all(state.join("reopen"))?;
        Ok(Self { program, install: plain(install), exe: name, state })
    }

    /// The installation as the program that finishes its update is told of it. That program runs from the prepared files.
    pub(crate) fn told(program: Program, install: &Path, exe: &str, state: &Path) -> Self {
        Self { program, install: plain(install), exe: exe.to_owned(), state: state.to_owned() }
    }

    pub fn state(&self) -> &Path {
        &self.state
    }

    /// The program is starting, to open `files`. An exchange that was cut off is settled first.
    pub fn enter(&self, kind: Kind, files: &[PathBuf]) -> io::Result<Entry> {
        let running = self.run_as(kind)?;
        let exchanging = lock_file(&self.state.join(EXCHANGING))?;
        let closing = kind == Kind::Window && self.closing();
        if closing || exchanging.try_lock_shared().is_err() {
            if self.finishes() {
                if kind == Kind::Window {
                    self.leave_files(files)?;
                }
                return Ok(Entry::Leaves);
            }
            // Another start settles an exchange that was cut off.
            exchanging.lock_shared()?;
        }
        drop(exchanging);
        crate::finish::settle(self);
        Ok(Entry::Runs(running))
    }

    fn run_as(&self, kind: Kind) -> io::Result<Running> {
        let path = self.state.join("running").join(format!("{}.{}", std::process::id(), kind.name()));
        loop {
            let file = lock_file(&path)?;
            file.lock()?;
            // Whoever cleans up may have taken the file away between the two.
            if path.exists() {
                return Ok(Running { path, file: Some(file) });
            }
        }
    }

    /// The programs that run from this installation, this one aside.
    pub fn others(&self) -> Vec<Kind> {
        let own = format!("{}.", std::process::id());
        let entries = fs::read_dir(self.state.join("running")).into_iter().flatten().flatten();
        let mut found = Vec::new();
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(kind) = Kind::ALL.into_iter().find(|kind| name.ends_with(kind.name())) else { continue };
            if name.starts_with(&own) {
                continue;
            }
            match File::open(entry.path()).map(Held) {
                Ok(file) if file.try_lock().is_ok() => {
                    let _ = fs::remove_file(entry.path());
                }
                Err(why) if why.kind() == io::ErrorKind::NotFound => {}
                _ => found.push(kind),
            }
        }
        found
    }

    /// Whether the person's DNA Calc can write to the folder of the program.
    pub fn can_write(&self) -> bool {
        let beside_program = self.install.join(&self.exe);
        [self.install.as_path(), beside_program.parent().unwrap_or(&self.install)].into_iter().all(|folder| {
            let probe = folder.join(format!(".dna-update-{}", std::process::id()));
            let written = File::create(&probe).is_ok();
            let _ = fs::remove_file(&probe);
            written
        })
    }

    /// The release that is prepared and only waits to be installed.
    pub fn ready(&self) -> Option<Release> {
        let release = release::read(&fs::read(self.ready_folder().join(LIST)).ok()?, &self.program.product).ok()?;
        self.wants(&release).then_some(release)
    }

    /// Whether a release has something for this installation: it is newer, or it is this very build and files of it are not
    /// here. An updater that knew no `more` leaves those out (release.rs); the program it installed then fetches them.
    pub(crate) fn wants(&self, release: &Release) -> bool {
        let missing = || release.files.iter().any(|file| !self.install.join(&file.name).exists());
        let more = release.build > self.program.build || release.build == self.program.build && self.can_write() && missing();
        more && !self.has_refused(release.build)
    }

    pub(crate) fn ready_folder(&self) -> PathBuf {
        self.state.join("ready")
    }

    /// Asks every DNA Calc of this installation to close, for the update.
    pub fn ask_to_close(&self) -> io::Result<()> {
        // What an earlier update left without opening it.
        self.take_files();
        fs::write(self.state.join(REQUEST), "")
    }

    /// Whether the programs are asked to close, and somebody still waits for it.
    pub fn closing(&self) -> bool {
        self.state.join(REQUEST).exists() && self.finishes()
    }

    pub(crate) fn asked(&self) -> bool {
        self.state.join(REQUEST).exists()
    }

    /// Whether a program is at work to finish the update.
    pub(crate) fn finishes(&self) -> bool {
        lock_file(&self.state.join(FINISHING)).is_ok_and(|file| file.try_lock_shared().is_err())
    }

    /// The person keeps a workbook open: nothing closes, and the update waits.
    pub fn stay_open(&self) {
        let _ = fs::remove_file(self.state.join(REQUEST));
    }

    /// What the program had open, for the new one.
    pub fn leave_files(&self, files: &[PathBuf]) -> io::Result<()> {
        let files: Vec<_> = files.iter().filter_map(|file| std::path::absolute(file).ok()?.to_str().map(str::to_owned)).collect();
        fs::write(self.state.join("reopen").join(format!("{}.json", std::process::id())), serde_json::json!(files).to_string())
    }

    /// The files that were left, once; `None` when no program closed for the update.
    pub(crate) fn take_files(&self) -> Option<Vec<PathBuf>> {
        let mut taken = None;
        for entry in fs::read_dir(self.state.join("reopen")).into_iter().flatten().flatten() {
            let files: Vec<String> = note(&entry.path()).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
            taken.get_or_insert_with(Vec::new).extend(files.into_iter().map(PathBuf::from));
            let _ = fs::remove_file(entry.path());
        }
        taken
    }

    /// Whether the update is to be installed when the last DNA Calc closes.
    pub fn when_closed(&self) -> bool {
        self.state.join(WHEN_CLOSED).exists()
    }

    pub fn set_when_closed(&self, wanted: bool) {
        let path = self.state.join(WHEN_CLOSED);
        let _ = if wanted { fs::write(path, "") } else { fs::remove_file(path) };
    }

    /// A build that did not start is not offered again.
    pub(crate) fn has_refused(&self, build: u64) -> bool {
        note(&self.state.join(REFUSED)).is_some_and(|text| text.trim() == build.to_string())
    }

    pub(crate) fn refuse(&self, build: u64) {
        let _ = fs::write(self.state.join(REFUSED), build.to_string());
    }

    /// The program is up: its window shows and its page answers. The files of the one before it go.
    pub fn starts_well(&self) {
        let _ = fs::write(self.state.join(WELL), self.program.build.to_string());
        crate::finish::tidy(self);
    }

    pub(crate) fn started_well(&self) -> bool {
        self.state.join(WELL).exists()
    }

    pub(crate) fn forget_well(&self) {
        let _ = fs::remove_file(self.state.join(WELL));
    }

    /// What the last update came to, a sentence for the person, once.
    pub fn take_outcome(&self) -> Option<String> {
        let path = self.state.join(OUTCOME);
        let text = note(&path)?;
        fs::remove_file(path).ok()?;
        Some(text)
    }

    pub(crate) fn tell(&self, outcome: &str) {
        let _ = fs::write(self.state.join(OUTCOME), outcome);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_started_by_a_plain_path() {
        for (from, to) in [(r"\\?\C:\DNA Calc", r"C:\DNA Calc"), (r"\\?\UNC\server\apps", r"\\server\apps"), (r"C:\DNA Calc", r"C:\DNA Calc"), ("/opt/dna-calc", "/opt/dna-calc")] {
            assert_eq!(plain(Path::new(from)), Path::new(to));
        }
    }
}
