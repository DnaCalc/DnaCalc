//! WebView2 may disappear as soon as WM_CLOSE returns, before a posted message runs.
//! Record the accepted close in the profile. On startup the page compares it with the
//! owner of its current journal before parking anything for recovery.
//!
//! Each window has a journal of its own (dc-o1yy3). A window beside the first holds the file `dna-window-N` locked while
//! its workbook has changes. Such a file that nobody holds is of a window that went without closing: the program opens
//! that window again, and its page offers what the journal kept.
use std::{
    cell::RefCell,
    fs::File,
    path::{Path, PathBuf},
};

pub(crate) struct DesktopSession {
    profile: PathBuf,
    id: String,
    /// 1 is the program's first window.
    window: u32,
    /// The held file that names this window as one to open again.
    held: RefCell<Option<File>>,
}

/// More windows than anyone opens; the journals of those above it are not looked for.
const MOST: u32 = 64;

fn mark(profile: &Path, window: u32) -> PathBuf {
    profile.join(format!("dna-window-{window}"))
}

/// The windows beside the first that went without closing, by number.
pub(crate) fn lost_windows(profile: &Path) -> Vec<u32> {
    let lost = |window: &u32| File::open(mark(profile, *window)).is_ok_and(|file| file.try_lock().is_ok());
    (2..=MOST).filter(lost).collect()
}

/// A number for a new window beside the first: none that is `taken`, that another DNA Calc holds or that went without
/// closing.
pub(crate) fn free_window(profile: &Path, taken: &[u32]) -> u32 {
    (2..=MOST).find(|window| !taken.contains(window) && !mark(profile, *window).exists()).unwrap_or(MOST + 1)
}

impl DesktopSession {
    pub(crate) fn new(profile: &Path, window: u32) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            profile: profile.to_owned(),
            id: format!("{}-{stamp}", std::process::id()),
            window,
            held: RefCell::default(),
        }
    }

    pub(crate) fn window(&self) -> u32 {
        self.window
    }

    fn closed_path(&self) -> PathBuf {
        match self.window {
            1 => self.profile.join("dna-journal-closed"),
            window => self.profile.join(format!("dna-journal-closed-{window}")),
        }
    }

    pub(crate) fn startup_script(&self) -> String {
        let closed = std::fs::read_to_string(self.closed_path())
            .ok()
            .filter(|id| id.len() <= 64 && id.bytes().all(|c| c.is_ascii_digit() || c == b'-'));
        let window = if self.window == 1 { String::new() } else { format!("window.__dnaDesktopWindow='{}';", self.window) };
        format!(
            "{window}window.__dnaDesktopSession='{}';window.__dnaDesktopClosed={};",
            self.id,
            serde_json::json!(closed)
        )
    }

    /// The workbook of this window has changes, so that the window has to come back if the program is lost.
    pub(crate) fn has_changes(&self) -> std::io::Result<()> {
        if self.window == 1 || self.held.borrow().is_some() {
            return Ok(());
        }
        let file = File::create(mark(&self.profile, self.window))?;
        // A profile on a drive without locks has the file all the same.
        let _ = file.try_lock();
        *self.held.borrow_mut() = Some(file);
        Ok(())
    }

    pub(crate) fn closed(&self) -> std::io::Result<()> {
        std::fs::write(self.closed_path(), &self.id)?;
        if self.window != 1 {
            drop(self.held.take());
            match std::fs::remove_file(mark(&self.profile, self.window)) {
                Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(why),
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: uses a private desktop profile on disk.
    #[test]
    fn only_a_confirmed_close_marks_its_own_session() {
        let root = std::env::temp_dir().join(format!(
            "dna-profile-{}",
            DesktopSession::new(Path::new(""), 1).id
        ));
        std::fs::create_dir(&root).unwrap();
        let first = DesktopSession::new(&root, 1);
        assert!(first.startup_script().contains("__dnaDesktopClosed=null"));
        first.closed().unwrap();
        let crashed = DesktopSession::new(&root, 1);
        assert_ne!(first.id, crashed.id);
        assert!(
            crashed
                .startup_script()
                .contains(&format!("__dnaDesktopClosed=\"{}\"", first.id))
        );
        let next = DesktopSession::new(&root, 1);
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
        let (second, third) = (DesktopSession::new(&root, 2), DesktopSession::new(&root, 3));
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
        std::fs::remove_dir_all(root).unwrap();
    }
}
