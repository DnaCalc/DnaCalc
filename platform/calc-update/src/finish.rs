//! The exchange of the files. The prepared program does it, started from the folder where it was prepared: that it runs at
//! all is the first proof that it can. It waits until no DNA Calc runs from the installation, exchanges the files, the
//! program itself last, and starts it with the workbooks that were open. A new program that ends before its window is up
//! is taken back out, and the old one opens again.
//!
//! A file in use (Windows keeps one that runs or that a virus scanner reads) is tried again for a while. What cannot be
//! exchanged leaves everything as it was.
use crate::{
    place::{EXCHANGING, FINISHING, JOURNAL, KEPT, Kind, LIST, Place, Program, lock_file},
    release::{self, NewFile, Release},
    sha256_of,
    stage::clear,
};
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

/// The program's own argument for this work.
pub const ARGUMENT: &str = "--finish-update";

/// When the update is installed: now, with every DNA Calc closing and coming back, or after the last one has closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Now,
    Closed,
}

/// How long the parts may take.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// For the person to answer about changed workbooks.
    pub answer: Duration,
    /// For programs that nobody can ask to close.
    pub clients: Duration,
    /// For a file in use.
    pub locked: Duration,
    /// For the new program's window.
    pub start: Duration,
    /// Between two looks.
    pub look: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        let seconds = Duration::from_secs;
        Self { answer: seconds(3600), clients: seconds(30), locked: seconds(20), start: seconds(120), look: Duration::from_millis(150) }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Updated,
    /// The person kept DNA Calc open: the update stays prepared.
    Waits,
    /// Nothing changed, and why.
    Failed(String),
    /// The new program did not start, and the old one is back.
    WentBack,
}

/// Starts the prepared program to finish the update. The caller closes, or has closed.
pub fn start(place: &Place, how: How) -> io::Result<()> {
    let program = place.ready_folder().join(&place.exe);
    let release = place.ready().ok_or_else(|| io::Error::other("no update is prepared"))?;
    // What was prepared a while ago is still what the signature covers.
    let listed = release.files.iter().find(|file| file.name == place.exe).map(|file| file.sha256.as_str());
    if listed != Some(sha256_of(&program)?.as_str()) {
        clear(&place.ready_folder())?;
        return Err(io::Error::other("the prepared update has changed on disk; DNA Calc will fetch it again"));
    }
    if how == How::Now {
        place.ask_to_close()?;
    }
    let started = Command::new(program)
        .arg(ARGUMENT)
        .arg(if how == How::Now { "now" } else { "closed" })
        .args([place.state(), &place.install])
        .arg(&place.exe)
        .current_dir(place.state())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if started.is_err() {
        place.stay_open();
    }
    started.map(drop)
}

/// The work that [`start`] asked for, by the arguments after [`ARGUMENT`].
pub fn run(program: Program, args: &[String]) -> Result<Outcome, String> {
    let [how, state, install, exe] = args else { return Err(format!("{ARGUMENT} is DNA Calc's own")) };
    let how = match how.as_str() {
        "now" => How::Now,
        "closed" => How::Closed,
        _ => return Err(format!("{ARGUMENT} is DNA Calc's own")),
    };
    Ok(finish(&Place::told(program, Path::new(install), exe, Path::new(state)), how, &Patience::default()))
}

/// Waits, exchanges the files and starts DNA Calc again.
pub fn finish(place: &Place, how: How, patience: &Patience) -> Outcome {
    let Ok(one) = lock_file(&place.state.join(FINISHING)) else { return Outcome::Failed("the update's folder is gone".into()) };
    let since = Instant::now();
    while one.try_lock().is_err() {
        // Somebody looks whether an update is being finished, or one is.
        if since.elapsed() > Duration::from_secs(2) {
            return Outcome::Waits;
        }
        sleep(Duration::from_millis(20));
    }
    let list = fs::read(place.ready_folder().join(LIST)).map_err(|why| why.to_string());
    // The program runs that the update brings, so its product may have another name since.
    let Program { product, formerly, .. } = &place.program;
    let read = |list: Vec<u8>| {
        release::read(&list, product).or_else(|why| formerly.as_ref().map_or(Err(why), |product| release::read(&list, product)))
    };
    let release = match list.and_then(read) {
        Ok(release) => release,
        Err(why) => return Outcome::Failed(why),
    };
    let outcome = wait_and_exchange(place, how, &release, patience);
    place.stay_open();
    match &outcome {
        Outcome::Updated => place.set_when_closed(false),
        Outcome::Failed(why) => place.tell(&format!("DNA Calc was not updated: {why}")),
        _ => {}
    }
    if how == How::Closed {
        return outcome;
    }
    match outcome {
        Outcome::Updated => start_the_new_one(place, &release, patience),
        other => {
            open_again(place);
            other
        }
    }
}

fn wait_and_exchange(place: &Place, how: How, release: &Release, patience: &Patience) -> Outcome {
    let Ok(exchanging) = lock_file(&place.state.join(EXCHANGING)) else { return Outcome::Failed("the update's folder is gone".into()) };
    let (since, mut only_clients, mut only_inner) = (Instant::now(), None, None);
    let mut attempts = 0;
    loop {
        if how == How::Now && !place.asked() {
            return Outcome::Waits;
        }
        let others = place.others();
        if others.is_empty() && let Some(folder) = in_the_way(place, release) {
            // Files of two versions would meet in it. The person has to close it, and only the next close of DNA Calc can wait.
            if how == How::Now && only_inner.get_or_insert_with(Instant::now).elapsed() > patience.clients {
                return Outcome::Failed(format!("a program of {folder} is open. Close it, and update again"));
            }
        } else if others.is_empty() {
            // From here on a DNA Calc that starts ends at once; one that came just before is seen by this second look.
            if exchanging.try_lock().is_ok() {
                if place.others().is_empty() {
                    return match exchange(place, release, patience, &|new, old| fs::rename(new, old)) {
                        Ok(()) => Outcome::Updated,
                        Err(why) => Outcome::Failed(why),
                    };
                }
                let _ = exchanging.unlock();
            }
            attempts += 1;
            if attempts > 100 {
                return Outcome::Failed("another DNA Calc kept starting".into());
            }
        } else if !others.contains(&Kind::Window) {
            if only_clients.get_or_insert_with(Instant::now).elapsed() > patience.clients {
                return Outcome::Failed("another program is using DNA Calc. Close that program, and update again".into());
            }
        } else {
            only_clients = None;
        }
        // The person opened DNA Calc again: the update waits for the next time that it closes.
        let long = if how == How::Closed { Duration::from_secs(10).min(patience.answer) } else { patience.answer };
        if since.elapsed() > long {
            return Outcome::Waits;
        }
        sleep(patience.look);
    }
}

/// A program in a folder of the installation that is open while the release changes files of that folder: the folder's name.
/// Programs beside DNA Calc itself and those in a folder of helpers have no such parts, and are put aside while they run.
pub fn in_the_way(place: &Place, release: &Release) -> Option<String> {
    let own = Path::new(&place.exe).parent().unwrap_or(Path::new(""));
    let folder = |name: &str| Some(Path::new(name).strip_prefix(own).ok()?.parent()?.components().next()?.as_os_str().to_owned());
    let mut folders: Vec<_> = release.files.iter().filter_map(|file| folder(&file.name)).collect();
    folders.sort();
    folders.dedup();
    folders.retain(|folder| !place.program.helpers.iter().any(|helpers| folder == helpers.as_str()));
    folders.into_iter().find_map(|within| {
        let files = || release.files.iter().filter(|file| folder(&file.name).as_ref() == Some(&within));
        let open = files().any(|file| file.name.ends_with(".exe") && runs(&place.install.join(&file.name)));
        let changes = || files().any(|file| sha256_of(&place.install.join(&file.name)).ok().as_ref() != Some(&file.sha256));
        (open && changes()).then(|| within.to_string_lossy().into_owned())
    })
}

/// Whether a program runs from this file: the system then lets nobody write to it.
/// macOS does not refuse, so updates for Macs need another way to ask here.
fn runs(program: &Path) -> bool {
    let opened = fs::OpenOptions::new().write(true).open(program);
    opened.is_err_and(|why| why.kind() == io::ErrorKind::ExecutableFileBusy || cfg!(windows) && why.raw_os_error() == Some(32))
}

fn beside(place: &Place, name: &str, ending: &str) -> PathBuf {
    place.install.join(format!("{name}.{ending}"))
}

/// Tries again for as long as the file is in use.
fn patiently<T>(patience: Duration, mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let since = Instant::now();
    loop {
        match act() {
            // Access denied and a sharing or lock violation: how Windows says it.
            Err(why)
                if since.elapsed() < patience
                    && (why.kind() == io::ErrorKind::PermissionDenied || matches!(why.raw_os_error(), Some(32 | 33)) && cfg!(windows)) =>
            {
                sleep(Duration::from_millis(200));
            }
            done => return done,
        }
    }
}

type Replace<'a> = dyn Fn(&Path, &Path) -> io::Result<()> + 'a;

/// Puts the prepared files in the place of the installed ones. When it fails, all is as it was.
pub(crate) fn exchange(place: &Place, release: &Release, patience: &Patience, replace: &Replace<'_>) -> Result<(), String> {
    let same = |file: &&NewFile| sha256_of(&place.install.join(&file.name)).is_ok_and(|sum| sum == file.sha256);
    let mut files: Vec<_> = release.files.iter().filter(|file| !same(file)).collect();
    files.sort_by_key(|file| file.name == place.exe);
    let journal = json!({
        "build": release.build,
        "exe": release.files.iter().find(|file| file.name == place.exe).map(|file| &file.sha256),
        "files": files.iter().map(|file| json!({ "name": file.name, "had": place.install.join(&file.name).exists() })).collect::<Vec<_>>(),
    });
    let say = |name: &str, why: io::Error| {
        let use_ = why.kind() == io::ErrorKind::PermissionDenied || cfg!(windows) && matches!(why.raw_os_error(), Some(32 | 33));
        if use_ { format!("another program is using {name}") } else { format!("{name}: {why}") }
    };
    make_room(place, &files, patience).map_err(|(name, why)| say(name, why))?;
    let result = exchange_files(place, &files, &journal, patience, replace);
    if let Err((name, why)) = result {
        let back = take_back(place, &journal, patience, replace);
        let mut said = say(name, why);
        if let Err(why) = back {
            said = format!("{said}. The next start puts back the old files ({why})");
        }
        return Err(said);
    }
    let _ = fs::rename(place.state.join(JOURNAL), place.state.join(KEPT));
    Ok(())
}

/// The system's own word that DNA Calc itself does not run. The lock files don't show one that another person of this computer
/// has open, and Windows Server 2025 exchanges a program that runs where earlier ones refuse: libraries that it loads later
/// would be of the new version.
fn ended(program: &Path) -> io::Result<()> {
    if runs(program) { Err(io::ErrorKind::PermissionDenied.into()) } else { Ok(()) }
}

/// What has to be so before the first file changes: DNA Calc does not run, and no second name is left from an exchange
/// before, which [`take_back`] would take for the file of this one.
fn make_room<'a>(place: &Place, files: &[&'a NewFile], patience: &Patience) -> Result<(), (&'a str, io::Error)> {
    for file in files {
        let (name, old) = (place.install.join(&file.name), beside(place, &file.name, "old"));
        let free = patiently(patience.locked, || {
            if file.name == place.exe {
                ended(&name)?;
            }
            if !name.exists() || !old.exists() {
                return Ok(());
            }
            // Windows keeps the second name of a program that runs. The same file under it does no harm.
            fs::remove_file(&old).or_else(|why| if sha256_of(&old)? == sha256_of(&name)? { Ok(()) } else { Err(why) })
        });
        free.map_err(|why| (file.name.as_str(), why))?;
    }
    Ok(())
}

fn exchange_files<'a>(
    place: &Place, files: &[&'a NewFile], journal: &Value, patience: &Patience, replace: &Replace<'_>,
) -> Result<(), (&'a str, io::Error)> {
    let journal_file = place.state.join(JOURNAL);
    if let Some(file) = files.first() {
        write_whole(&journal_file, journal.to_string().as_bytes()).map_err(|why| (file.name.as_str(), why))?;
    }
    // All of them stand beside the old ones before the first is exchanged: a full disk is known in time.
    for file in files {
        let new = beside(place, &file.name, "new");
        let copied = fs::create_dir_all(new.parent().unwrap_or(&place.install)).and_then(|()| {
            fs::copy(place.ready_folder().join(&file.name), &new)?;
            fs::OpenOptions::new().write(true).open(&new)?.sync_all()?;
            if sha256_of(&new)? == file.sha256 { Ok(()) } else { Err(io::Error::other("the prepared file has changed on disk")) }
        });
        copied.map_err(|why| (file.name.as_str(), why))?;
    }
    for file in files {
        let (name, new, old) = (place.install.join(&file.name), beside(place, &file.name, "new"), beside(place, &file.name, "old"));
        let exchanged = (|| {
            if file.name != place.exe && runs(&name) {
                // A helper such as calcvba-service runs on for some minutes. Windows lets a program that runs be renamed,
                // not exchanged; it goes on under its second name.
                patiently(patience.locked, || if old.exists() { fs::remove_file(&old) } else { Ok(()) })?;
                fs::rename(&name, &old)?;
            } else if name.exists() {
                let _ = fs::remove_file(&old);
                // The old file gets a second name, so that the first one always has a file.
                if fs::hard_link(&name, &old).is_err() && sha256_of(&old).ok() != Some(sha256_of(&name)?) {
                    patiently(patience.locked, || fs::copy(&name, &old))?;
                }
            }
            patiently(patience.locked, || {
                if file.name == place.exe {
                    ended(&name)?;
                }
                replace(&new, &name)
            })
        })();
        exchanged.map_err(|why| (file.name.as_str(), why))?;
    }
    Ok(())
}

fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let coming = path.with_extension("coming");
    let mut file = fs::File::create(&coming)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(coming, path)
}

/// Puts the old files back that a journal names.
fn take_back(place: &Place, journal: &Value, patience: &Patience, replace: &Replace<'_>) -> io::Result<()> {
    let files = journal["files"].as_array().cloned().unwrap_or_default();
    for file in files.iter().rev() {
        let Some(file_name) = file["name"].as_str() else { continue };
        let (name, new, old) = (place.install.join(file_name), beside(place, file_name, "new"), beside(place, file_name, "old"));
        let _ = fs::remove_file(new);
        if old.exists() && sha256_of(&old)? == sha256_of(&name).unwrap_or_default() {
            // It was not exchanged, perhaps because it runs. Windows then keeps the second name too, and it does no harm.
            let _ = fs::remove_file(&old);
        } else if old.exists() {
            patiently(patience.locked, || replace(&old, &name))?;
        } else if file["had"] == json!(false) && name.exists() {
            patiently(patience.locked, || fs::remove_file(&name))?;
        }
    }
    let _ = fs::remove_file(place.state.join(KEPT));
    match fs::remove_file(place.state.join(JOURNAL)) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

fn read_journal(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// An exchange that was cut off, by a crash or a computer that went off: the program is exchanged last, so when it is the
/// new one all is done, and when it is the old one the rest goes back.
pub(crate) fn settle(place: &Place) {
    let path = place.state.join(JOURNAL);
    let Some(journal) = read_journal(&path) else { return };
    let Ok(exchanging) = lock_file(&place.state.join(EXCHANGING)) else { return };
    if place.finishes() || exchanging.try_lock().is_err() {
        return;
    }
    let done = sha256_of(&place.install.join(&place.exe)).is_ok_and(|sum| journal["exe"].as_str() == Some(&sum));
    let settled = if done {
        fs::rename(&path, place.state.join(KEPT))
    } else {
        let quick = Patience { locked: Duration::from_secs(2), ..Patience::default() };
        take_back(place, &journal, &quick, &|new, old| fs::rename(new, old))
    };
    if let Err(why) = settled {
        eprintln!("DNA Calc's update: an exchange that was cut off is not settled yet: {why}");
    }
}

/// Removes the files of the version before, and a prepared release that is installed.
pub(crate) fn tidy(place: &Place) {
    let kept = place.state.join(KEPT);
    let mut stays = false;
    for file in read_journal(&kept).iter().filter_map(|kept| kept["files"].as_array()).flatten() {
        if let Some(name) = file["name"].as_str() {
            let _ = fs::remove_file(beside(place, name, "old"));
            let _ = fs::remove_file(beside(place, name, "new"));
            stays |= beside(place, name, "old").exists();
        }
    }
    // A program that was put aside and still runs goes at a later start.
    if !stays {
        let _ = fs::remove_file(kept);
    }
    // The program that finished the update still runs from there: the folder goes at a later start.
    if place.ready().is_none() && !place.finishes() {
        let _ = clear(&place.ready_folder());
    }
}

fn open(place: &Place, file: Option<&PathBuf>) -> io::Result<Child> {
    let mut command = Command::new(place.install.join(&place.exe));
    command.args(file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Its folder is what a DNA Calc from the Start menu has; the one of the update must be free to go.
    command.current_dir(&place.install).spawn()
}

/// The DNA Calcs that had closed for the update come back.
fn open_again(place: &Place) {
    let Some(files) = place.take_files() else { return };
    if files.is_empty() && place.others().is_empty() {
        let _ = open(place, None);
    }
    for file in &files {
        let _ = open(place, Some(file));
    }
}

fn start_the_new_one(place: &Place, release: &Release, patience: &Patience) -> Outcome {
    let files = place.take_files().unwrap_or_default();
    place.forget_well();
    place.tell(&format!("DNA Calc is up to date: this is version {}.", release.version));
    let started = open(place, files.first());
    let since = Instant::now();
    let failed = match started {
        Err(_) => true,
        Ok(mut child) => loop {
            if place.started_well() || since.elapsed() > patience.start {
                break false;
            }
            if let Ok(Some(status)) = child.try_wait() {
                break !status.success() && !place.started_well();
            }
            sleep(patience.look);
        },
    };
    let mut outcome = Outcome::Updated;
    if failed {
        place.refuse(release.build);
        let back = lock_file(&place.state.join(EXCHANGING)).and_then(|exchanging| {
            exchanging.lock()?;
            let journal = read_journal(&place.state.join(KEPT)).unwrap_or_default();
            take_back(place, &journal, patience, &|new, old| fs::rename(new, old))
        });
        place.tell(&match back {
            Ok(()) => format!("Version {} did not start, so DNA Calc went back to the version before it.", release.version),
            Err(why) => format!("Version {} did not start, and the version before it could not be put back: {why}", release.version),
        });
        let _ = open(place, files.first());
        outcome = Outcome::WentBack;
    }
    for file in files.iter().skip(1) {
        let _ = open(place, Some(file));
    }
    outcome
}

#[cfg(test)]
mod tests;
