//! WebView2 may disappear as soon as WM_CLOSE returns, before a posted message runs.
//! Record the accepted close in the profile. On startup the page compares it with the
//! owner of its current journal before parking anything for recovery.
//!
//! Each window has a journal of its own (dc-o1yy3). A window beside the first holds the file `dna-window-N` locked while
//! its workbook has changes. Such a file that nobody holds is of a window that went without closing: the program opens
//! that window again, and its page offers what the journal kept. The numbers are shared by all DNA Calcs that run: see
//! [`Number`].
use calc_update::Held;
use std::{
    cell::RefCell,
    fs::File,
    path::{Path, PathBuf},
};

pub(crate) struct DesktopSession {
    profile: PathBuf,
    id: String,
    /// 1 is the first window of the DNA Calc that was started first.
    number: Number,
    /// The held file that names this window as one to open again.
    held: RefCell<Option<Held>>,
}

/// More windows than anyone opens; the journals of those above it are not looked for.
const MOST: u32 = 64;
/// The windows of a program under a debugger have the numbers from here, so nobody looks for what they leave.
const DEBUGGED: u32 = 100;
/// The one session of all such windows. It counts as closed, so the next page with the same number drops what is there.
const DEBUGGED_SESSION: &str = "0-0";

/// In the address of a page that takes the place of one that ended while its workbook stayed open.
pub(crate) const AGAIN: &str = "again";

fn mark(profile: &Path, window: u32) -> PathBuf {
    profile.join(format!("dna-window-{window}"))
}

/// The windows beside the first that went without closing, by number.
pub(crate) fn lost_windows(profile: &Path) -> Vec<u32> {
    let lost = |window: &u32| File::open(mark(profile, *window)).map(Held::from).is_ok_and(|file| file.try_lock().is_ok());
    (2..=MOST).filter(lost).collect()
}

/// The number of a window, and with it a journal, that no other open window has, in this DNA Calc or another.
pub(crate) struct Number {
    window: u32,
    /// Locked for as long as the window is open. Only the lock says so, never that the file is there.
    _open: Option<Held>,
}

impl Number {
    /// `window`, unless a window that is open has it. On a drive without locks nobody can tell, and it is given.
    fn claim(profile: &Path, window: u32) -> Option<Self> {
        let path = profile.join(format!("dna-window-{window}-open"));
        let open = std::fs::create_dir_all(profile).and_then(|()| File::options().create(true).truncate(false).write(true).open(path)).map(Held::from);
        let open = match open {
            Ok(file) => match file.try_lock() {
                Err(std::fs::TryLockError::WouldBlock) => return None,
                _ => Some(file),
            },
            Err(_) => None,
        };
        Some(Self { window, _open: open })
    }

    /// The program's first window: 1, or a free number while another DNA Calc runs. With 1 for both, each would offer the
    /// other's unsaved edits as its own.
    /// `debugging`: a debugger may end the program at any moment, which is no crash.
    pub(crate) fn first(profile: &Path, debugging: bool) -> Self {
        let first = if debugging { None } else { Self::claim(profile, 1) };
        first.unwrap_or_else(|| Self::free(profile, &[], debugging))
    }

    /// A window beside the first: a number that is not `taken`, not of an open window and not of one that went without closing.
    pub(crate) fn free(profile: &Path, taken: &[u32], debugging: bool) -> Self {
        let untouched = |window: &u32| !taken.contains(window) && !mark(profile, *window).exists();
        let first = if debugging { DEBUGGED } else { 2 };
        let numbers = first..first + MOST - 1;
        numbers.clone().filter(untouched).find_map(|window| Self::claim(profile, window)).unwrap_or(Self { window: numbers.end, _open: None })
    }

    /// The window that went without closing, to be opened again. None when another DNA Calc is quicker.
    pub(crate) fn again(profile: &Path, window: u32) -> Option<Self> {
        Self::claim(profile, window)
    }
}

impl DesktopSession {
    pub(crate) fn new(profile: &Path, number: Number) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            profile: profile.to_owned(),
            id: format!("{}-{stamp}", std::process::id()),
            number,
            held: RefCell::default(),
        }
    }

    pub(crate) fn window(&self) -> u32 {
        self.number.window
    }

    fn debugged(&self) -> bool {
        self.window() >= DEBUGGED
    }

    fn closed_path(&self) -> PathBuf {
        match self.window() {
            1 => self.profile.join("dna-journal-closed"),
            window => self.profile.join(format!("dna-journal-closed-{window}")),
        }
    }

    pub(crate) fn startup_script(&self) -> String {
        let closed = std::fs::read_to_string(self.closed_path())
            .ok()
            .filter(|id| id.len() <= 64 && id.bytes().all(|c| c.is_ascii_digit() || c == b'-'));
        let (id, closed) = if self.debugged() { (DEBUGGED_SESSION, Some(DEBUGGED_SESSION.into())) } else { (&*self.id, closed) };
        let window = if self.window() == 1 { String::new() } else { format!("window.__dnaDesktopWindow='{}';", self.window()) };
        // A page that comes back has the workbook as it was: nothing of its journal is to be recovered.
        format!(
            "{window}window.__dnaDesktopSession='{}';window.__dnaDesktopClosed={};\
             {{let at=new URL(location.href);if(at.searchParams.has('{AGAIN}')){{\
             window.__dnaDesktopClosed=window.__dnaDesktopSession;at.searchParams.delete('{AGAIN}');history.replaceState(null,'',at);}}}}",
            id,
            serde_json::json!(closed)
        )
    }

    /// The workbook of this window has changes, so that the window has to come back if the program is lost.
    pub(crate) fn has_changes(&self) -> std::io::Result<()> {
        if self.window() == 1 || self.debugged() || self.held.borrow().is_some() {
            return Ok(());
        }
        let file = Held::from(File::create(mark(&self.profile, self.window()))?);
        // A profile on a drive without locks has the file all the same.
        let _ = file.try_lock();
        *self.held.borrow_mut() = Some(file);
        Ok(())
    }

    /// What the window had to recover is restored or discarded: only new changes bring it back.
    pub(crate) fn settled(&self) -> std::io::Result<()> {
        if self.window() == 1 || self.debugged() || self.held.borrow().is_some() {
            return Ok(());
        }
        self.forget_mark()
    }

    fn forget_mark(&self) -> std::io::Result<()> {
        match std::fs::remove_file(mark(&self.profile, self.window())) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(why),
            _ => Ok(()),
        }
    }

    pub(crate) fn closed(&self) -> std::io::Result<()> {
        if self.debugged() {
            return Ok(());
        }
        std::fs::write(self.closed_path(), &self.id)?;
        if self.window() != 1 {
            drop(self.held.take());
            self.forget_mark()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(profile: &Path, window: u32) -> DesktopSession {
        DesktopSession::new(profile, Number { window, _open: None })
    }

    fn free_window(profile: &Path, taken: &[u32]) -> u32 {
        Number::free(profile, taken, false).window
    }

    /// Native-only: file locks. A second DNA Calc has journals of its own for as long as the first is open.
    #[test]
    fn two_programs_never_share_a_journal() {
        let root = std::env::temp_dir().join(format!("dna-two-programs-{}", std::process::id()));
        let (first, second) = (Number::first(&root, false), Number::first(&root, false));
        let beside = Number::free(&root, &[], false);
        assert_eq!((first.window, second.window, beside.window), (1, 2, 3));
        assert!(Number::again(&root, 2).is_none());
        drop((first, second));
        assert_eq!(Number::first(&root, false).window, 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Native-only: file locks. Stop Debugging ends the program without a close, again and again.
    #[test]
    fn a_program_that_a_debugger_ended_leaves_nothing_to_recover() {
        let root = std::env::temp_dir().join(format!("dna-debugged-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        session(&root, 2).has_changes().unwrap();
        for _ in 0..2 {
            let (first, second) = (Number::first(&root, true), Number::first(&root, true));
            assert_eq!((first.window, second.window), (DEBUGGED, DEBUGGED + 1));
            let debugged = DesktopSession::new(&root, first);
            debugged.has_changes().unwrap();
            let script = debugged.startup_script();
            assert!(script.contains("Session='0-0'") && script.contains("Closed=\"0-0\"") && script.contains("Window='100'"), "{script}");
        }
        assert_eq!(lost_windows(&root), [2], "what the person lost before is still theirs");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Native-only: uses a private desktop profile on disk.
    #[test]
    fn only_a_confirmed_close_marks_its_own_session() {
        let root = std::env::temp_dir().join(format!("dna-profile-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let first = session(&root, 1);
        assert!(first.startup_script().contains("__dnaDesktopClosed=null"));
        // A page that took the place of an ended one recovers nothing of its own session, and says so once.
        let again = "if(at.searchParams.has('again')){window.__dnaDesktopClosed=window.__dnaDesktopSession;at.searchParams.delete('again');";
        assert!(first.startup_script().contains(again), "{}", first.startup_script());
        first.closed().unwrap();
        let crashed = session(&root, 1);
        assert_ne!(first.id, crashed.id);
        assert!(
            crashed
                .startup_script()
                .contains(&format!("__dnaDesktopClosed=\"{}\"", first.id))
        );
        let next = session(&root, 1);
        assert!(!next.startup_script().contains(&crashed.id));
        assert!(next.startup_script().contains(&first.id));
        std::fs::remove_file(first.closed_path()).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    /// Native-only: file locks. A window whose workbook had changes comes back when its program was lost, and not when
    /// it closed or another DNA Calc has it.
    #[test]
    fn dc_o1yy3__a_window_with_changes_that_did_not_close_is_found() {
        let root = std::env::temp_dir().join(format!("dna-windows-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(free_window(&root, &[]), 2);
        assert_eq!(free_window(&root, &[2]), 3);
        let (second, third) = (session(&root, 2), session(&root, 3));
        assert!(second.startup_script().contains("__dnaDesktopWindow='2'"));
        assert!(lost_windows(&root).is_empty(), "a window without changes has nothing to bring back");
        second.has_changes().unwrap();
        third.has_changes().unwrap();
        assert!(lost_windows(&root).is_empty(), "both are open");
        assert_eq!(free_window(&root, &[]), 4);
        third.closed().unwrap();
        drop(second);
        assert_eq!(lost_windows(&root), [2]);
        assert_eq!(free_window(&root, &[]), 3);
        // It came back, and the person discarded what it had.
        let again = session(&root, 2);
        again.settled().unwrap();
        assert!(lost_windows(&root).is_empty());
        again.has_changes().unwrap();
        again.settled().unwrap();
        drop(again);
        assert_eq!(lost_windows(&root), [2], "its new changes bring it back");
        std::fs::remove_dir_all(root).unwrap();
    }
}
